//! Recreation: a colonist's need for play, the breakdown when it runs out, and the activities that
//! fill it again (MINECOLONIES-PLAN.md, row R1).
//!
//! The meter runs 0..=100 like food and rest: it drains while the colonist is awake and not playing,
//! and feeds mood. Below [`SEEK`] a colonist plays before it works; an idle one plays below
//! [`IDLE_FUN`]. At 0 it breaks down ([`breakdown`]): it refuses work, or it turns destructive (mild
//! mischief: a flower trampled, a carried item thrown away) until the meter is back over
//! [`RECOVERED`].
//!
//! Skills: there is no shooting or intellectual skill of its own, so shooting trains the guard's work
//! skill and intellectual the researcher's ([`Skill::work`]).

use super::camp::{Camp, Colonist, Task, TaskKind, block_of, idle};
use super::jobs::{Action, REACH2, Stage};
use super::{BlockView, ColonistId, Line, Pos, Reason, Vec3, Work, World, dist2, hazard, manhattan, short};
use crate::line;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The meter's top.
pub const FULL: f32 = 100.0;
/// Lost per waking tick when not playing (45 a day).
pub const DECAY_PER_TICK: f32 = 45.0 / 24000.0;
/// Gained per tick of play (a full session gives about half the meter).
pub const GAIN_PER_TICK: f32 = 0.08;
/// A walk gives this much at each waypoint instead.
pub const WALK_GAIN: f32 = 12.0;
/// Below this a colonist plays before it takes work.
pub const SEEK: f32 = 40.0;
/// An idle colonist (no work for it) plays below this.
pub const IDLE_FUN: f32 = 90.0;
/// A breakdown ends once the meter is back over this.
pub const RECOVERED: f32 = 30.0;
/// Ticks one session of play lasts.
pub const SESSION: u64 = 600;
/// How long a billiards player waits for a partner before giving up.
pub const WAIT_LIMIT: u64 = 400;
/// Ticks between a destructive colonist's acts.
pub const MISCHIEF_EVERY: u64 = 600;
/// Swimming and reading need more rest and food than this (percent).
pub const REST_MIN: f32 = 33.0;
pub const FOOD_MIN: f32 = 29.0;
/// A visitor sits on a chair facing the patient no further than this (blocks, centre to centre).
pub const VISIT_REACH: f64 = 2.2;
/// A colonist this hurt (health fraction) takes to its bed; it gets up again once over [`WELL`].
pub const SICK: f32 = 0.5;
pub const WELL: f32 = 0.9;
/// Bed rest heals the sick this much every [`HEAL_EVERY`] ticks (doctors heal faster).
pub const BED_REST_HEAL: f32 = 1.0;
/// In a hospital bed, rest heals this many times faster.
pub const HOSPITAL_REST: f32 = 2.0;
pub const HEAL_EVERY: u64 = 200;
/// Hoopstone and horseshoe throwing spots: this far out from the ring or pin.
pub const THROW_DISTANCE: i32 = 5;

/// Skill training in XP per tick of play. Poker trains twice as fast as chess, the game of Ur more
/// slowly than chess.
pub const CHESS_RATE: f32 = 1.0 / 400.0;
pub const POKER_RATE: f32 = 2.0 * CHESS_RATE;
pub const UR_RATE: f32 = 0.5 * CHESS_RATE;
pub const SHOOTING_RATE: f32 = 1.0 / 400.0;

pub const CHAIR: &str = "foundry_settlements:chair";

/// Foundry's chair, in wood or a material.
pub fn is_chair(id: &str) -> bool {
    id == CHAIR || id.strip_prefix("foundry_settlements:").is_some_and(|path| path.ends_with("_chair"))
}
/// Books a colonist may read (the reading policy picks among them).
pub const BOOKS: [&str; 4] = ["minecraft:book", "minecraft:writable_book", "minecraft:written_book", "minecraft:enchanted_book"];
/// Book sources besides the stockpile: a shelf of books reads as a plain book.
pub const SHELVES: [&str; 2] = ["minecraft:bookshelf", "minecraft:chiseled_bookshelf"];

/// What colonists do for fun.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Activity {
    Snowman,
    VisitSick,
    Walk,
    Swim,
    Meditate,
    Billiards,
    Chess,
    Hoopstone,
    Horseshoes,
    Poker,
    Ur,
    Read,
    Skygaze,
    /// At a colony feast (#173).
    Feast,
    /// At a wedding, a party or a funeral (`social_events.rs`).
    Gathering,
}

impl Activity {
    /// By its name in any case (`chess`, `visitsick`, `skygaze`).
    pub fn parse(s: &str) -> Option<Activity> {
        Activity::ALL.into_iter().find(|a| format!("{a:?}").eq_ignore_ascii_case(s))
    }

    /// How the colonist's model is posed while it plays here (`on_chair`: its spot is a chair).
    pub fn pose(self, on_chair: bool) -> Pose {
        match self {
            Activity::Chess | Activity::Poker | Activity::VisitSick if on_chair => Pose::Chair,
            Activity::Chess | Activity::Poker | Activity::Ur | Activity::Read => Pose::Ground,
            Activity::Meditate => Pose::Meditate,
            Activity::Skygaze => Pose::Lie,
            Activity::Hoopstone | Activity::Horseshoes => Pose::Throw,
            Activity::Billiards => Pose::Cue,
            _ => Pose::Stand,
        }
    }

    /// What a colonist holds while it plays (drawn in its hand): a book, a hand of cards, the cue,
    /// a stone to throw, a snowball.
    pub fn prop(self) -> Option<&'static str> {
        match self {
            Activity::Read => Some("minecraft:book"),
            Activity::Poker => Some("minecraft:paper"),
            Activity::Billiards => Some("minecraft:stick"),
            Activity::Hoopstone => Some("minecraft:flint"),
            Activity::Snowman => Some("minecraft:snowball"),
            _ => None,
        }
    }
}

/// A colonist's body pose, drawn by the client's citizen model, which sits, lies and throws by itself (the
/// entity's own pose is set only for a body on the ground, `engine/prone.rs`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Pose {
    Stand = 0,
    /// On a chair: legs forward, hips on the seat.
    Chair = 1,
    /// On the ground, legs forward.
    Ground = 2,
    /// On its back, face up.
    Lie = 3,
    /// Throwing underarm, again and again.
    Throw = 4,
    /// Cross-legged, hands on the knees.
    Meditate = 5,
    /// Bent over a table with both arms forward.
    Cue = 6,
    /// Face down, dragging itself along by the arms (a downed colonist on the move).
    Crawl = 7,
}

/// The two play skills, trained through the closest work skill.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Skill {
    Shooting,
    Intellectual,
}

impl Skill {
    /// The work skill it trains: guards shoot and fight, researchers think.
    pub fn work(self) -> Work {
        match self {
            Skill::Shooting => Work::Guard,
            Skill::Intellectual => Work::Research,
        }
    }
}

impl Activity {
    pub const ALL: [Activity; 15] = [
        Activity::Snowman,
        Activity::VisitSick,
        Activity::Walk,
        Activity::Swim,
        Activity::Meditate,
        Activity::Billiards,
        Activity::Chess,
        Activity::Hoopstone,
        Activity::Horseshoes,
        Activity::Poker,
        Activity::Ur,
        Activity::Read,
        Activity::Skygaze,
        Activity::Feast,
        Activity::Gathering,
    ];

    /// The skill it trains and how fast (XP per tick of play).
    pub fn training(self) -> Option<(Skill, f32)> {
        match self {
            Activity::Billiards | Activity::Hoopstone | Activity::Horseshoes => Some((Skill::Shooting, SHOOTING_RATE)),
            Activity::Chess => Some((Skill::Intellectual, CHESS_RATE)),
            Activity::Poker => Some((Skill::Intellectual, POKER_RATE)),
            Activity::Ur => Some((Skill::Intellectual, UR_RATE)),
            _ => None,
        }
    }

    /// What the colonist is shown doing, `elapsed` ticks into it.
    pub fn label(self, elapsed: u64) -> Line {
        match self {
            Activity::Snowman => line!("recreation.foundry_settlements.snowman", "Building a snowman"),
            Activity::VisitSick => line!("recreation.foundry_settlements.visit", "Visiting a sick friend"),
            Activity::Walk => line!("recreation.foundry_settlements.walk", "Out for a walk"),
            Activity::Swim => line!("recreation.foundry_settlements.swim", "Swimming"),
            Activity::Meditate => line!("recreation.foundry_settlements.meditate", "Meditating"),
            Activity::Billiards => line!("recreation.foundry_settlements.billiards", "Playing billiards"),
            Activity::Chess => line!("recreation.foundry_settlements.chess", "Playing chess"),
            Activity::Hoopstone => line!("recreation.foundry_settlements.hoopstone", "Throwing stones through the hoop"),
            Activity::Horseshoes => line!("recreation.foundry_settlements.horseshoes", "Pitching horseshoes"),
            Activity::Poker => line!("recreation.foundry_settlements.poker", "Playing poker"),
            Activity::Ur => line!("recreation.foundry_settlements.ur", "Playing the game of Ur"),
            Activity::Read => line!("recreation.foundry_settlements.read", "Reading"),
            Activity::Skygaze => skygaze_label(elapsed),
            Activity::Feast => line!("recreation.foundry_settlements.feast", "At the colony feast"),
            Activity::Gathering => line!("recreation.foundry_settlements.gathering", "At a gathering"),
        }
    }
}

/// Skygazing reads differently as it goes on.
pub fn skygaze_label(elapsed: u64) -> Line {
    match (elapsed / 150) % 5 {
        0 => line!("recreation.foundry_settlements.sky_0", "Lying back to watch the sky"),
        1 => line!("recreation.foundry_settlements.sky_1", "Watching the clouds drift by"),
        2 => line!("recreation.foundry_settlements.sky_2", "Finding shapes in the clouds"),
        3 => line!("recreation.foundry_settlements.sky_3", "Following a bird across the sky"),
        _ => line!("recreation.foundry_settlements.sky_4", "Lost in the endless blue"),
    }
}

/// Blocks that hold a game, and how they are played.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Venue {
    Billiards,
    Chess,
    Poker,
    Ur,
    Hoopstone,
    Horseshoes,
}

impl Venue {
    pub const ALL: [Venue; 6] = [Venue::Billiards, Venue::Chess, Venue::Poker, Venue::Ur, Venue::Hoopstone, Venue::Horseshoes];

    pub fn block(self) -> &'static str {
        match self {
            Venue::Billiards => "foundry_settlements:billiards_table",
            Venue::Chess => "foundry_settlements:chess_table",
            Venue::Poker => "foundry_settlements:poker_table",
            Venue::Ur => "foundry_settlements:game_of_ur_board",
            Venue::Hoopstone => "foundry_settlements:hoopstone_ring",
            Venue::Horseshoes => "foundry_settlements:horseshoe_pin",
        }
    }

    pub fn of_block(id: &str) -> Option<Venue> {
        Venue::ALL.into_iter().find(|v| v.block() == id)
    }

    /// Most players at once. Billiards needs exactly this many to play.
    pub fn capacity(self) -> usize {
        match self {
            Venue::Billiards | Venue::Chess | Venue::Ur => 2,
            Venue::Hoopstone | Venue::Horseshoes => 3,
            Venue::Poker => 4,
        }
    }

    pub fn activity(self) -> Activity {
        match self {
            Venue::Billiards => Activity::Billiards,
            Venue::Chess => Activity::Chess,
            Venue::Poker => Activity::Poker,
            Venue::Ur => Activity::Ur,
            Venue::Hoopstone => Activity::Hoopstone,
            Venue::Horseshoes => Activity::Horseshoes,
        }
    }
}

/// What happens when the meter hits 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Breakdown {
    /// Stops working until it has played enough.
    Refuse,
    /// Keeps working, but now and then breaks something small or throws an item away.
    Destructive,
}

/// The breakdown a colonist's traits lead to: pyromaniacs, the bloodthirsty, the abrasive, the
/// volatile and psychopaths lash out (`traits::destructive`); everyone else downs tools.
pub fn breakdown(c: &Colonist) -> Breakdown {
    if super::traits::destructive(&c.traits) { Breakdown::Destructive } else { Breakdown::Refuse }
}

/// Which books a colonist will read: anything in `denied` never, and when `allowed` lists any, only
/// those. Empty lists allow every book.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadingPolicy {
    #[serde(default)]
    pub allowed: Vec<String>,
    #[serde(default)]
    pub denied: Vec<String>,
}

impl ReadingPolicy {
    pub fn permits(&self, book: &str) -> bool {
        !self.denied.iter().any(|b| b == book) && (self.allowed.is_empty() || self.allowed.iter().any(|b| b == book))
    }

    pub fn allow(&mut self, book: &str) {
        self.denied.retain(|b| b != book);
        if !self.allowed.iter().any(|b| b == book) {
            self.allowed.push(book.to_owned());
        }
    }

    pub fn deny(&mut self, book: &str) {
        self.allowed.retain(|b| b != book);
        if !self.denied.iter().any(|b| b == book) {
            self.denied.push(book.to_owned());
        }
    }

    pub fn clear(&mut self, book: &str) {
        self.allowed.retain(|b| b != book);
        self.denied.retain(|b| b != book);
    }
}

/// One session of play under way (runtime only).
#[derive(Clone, Debug, PartialEq)]
pub struct Session {
    pub activity: Activity,
    pub started: u64,
    pub until: u64,
    /// When it actually began playing (billiards waits for a partner first).
    pub playing_since: Option<u64>,
    pub look: Option<Vec3>,
    pub patient: Option<ColonistId>,
    pub built: bool,
}

/// A colonist's recreation: the meter, any breakdown, skill training carried over and its reading
/// policy.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Recreation {
    pub level: f32,
    #[serde(default)]
    pub breakdown: Option<Breakdown>,
    /// Fractions of an XP point earned in play, per work skill.
    #[serde(default)]
    pub training: BTreeMap<Work, f32>,
    #[serde(default)]
    pub reading: ReadingPolicy,
    #[serde(skip)]
    pub session: Option<Session>,
    #[serde(skip)]
    pub last_mischief: u64,
}

impl Default for Recreation {
    fn default() -> Self {
        Recreation { level: FULL, breakdown: None, training: BTreeMap::new(), reading: ReadingPolicy::default(), session: None, last_mischief: 0 }
    }
}

impl Recreation {
    /// Whether it refuses work now.
    pub fn refuses(&self) -> bool {
        self.breakdown == Some(Breakdown::Refuse)
    }

    /// Adds training XP; the whole points earned now.
    pub fn train(&mut self, work: Work, xp: f32) -> u32 {
        let t = self.training.entry(work).or_default();
        *t += xp;
        // A hair of slack: 400 steps of 1/400 make one point, rounding or not.
        let whole = (*t + 1e-4).floor();
        *t -= whole;
        whole as u32
    }

    pub fn on_eat(&mut self, item: &str) {
        let bonus = super::infest::jelly::raw_recreation(item);
        self.gain(bonus);
    }

    pub fn gain(&mut self, bonus: f32) {
        if bonus > 0.0 {
            self.level = (self.level + bonus).min(FULL);
            if self.level > RECOVERED {
                self.breakdown = None;
            }
        }
    }
}

/// The meter after `dt` ticks: it drains while awake and not playing.
pub fn decay(level: f32, dt: f32, awake: bool, playing: bool) -> f32 {
    if awake && !playing { (level - DECAY_PER_TICK * dt).max(0.0) } else { level }
}

/// What the meter adds to mood: -15 at empty, +15 at full.
pub fn mood_bonus(level: f32) -> i32 {
    ((level - 50.0) * 0.3).round() as i32
}

/// Extra mood lost while a recreation breakdown lasts: running out of play is one cause of the mind's
/// mental breaks (MB1), on top of the meter's own pull.
pub const BREAKDOWN_MOOD: i32 = -20;

/// All the mood recreation gives: the meter's, and the breakdown's extra.
pub fn mood_input(r: &Recreation) -> i32 {
    mood_bonus(r.level) + if r.breakdown.is_some() { BREAKDOWN_MOOD } else { 0 }
}

/// The breakdown state after a meter change: it starts at 0 and ends over [`RECOVERED`].
pub fn next_breakdown(level: f32, now: Option<Breakdown>, kind: Breakdown) -> Option<Breakdown> {
    match now {
        None if level <= 0.0 => Some(kind),
        Some(_) if level > RECOVERED => None,
        b => b,
    }
}

/// Swimming: indoor water always; outdoors only rested and fed enough.
pub fn may_swim(rest: f32, food: f32, indoor: bool) -> bool {
    indoor || (rest > REST_MIN && food > FOOD_MIN)
}

/// Reading needs rest and food.
pub fn may_read(rest: f32, food: f32) -> bool {
    rest > REST_MIN && food > FOOD_MIN
}

/// The weather at a spot, as the camp sees it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Weather {
    /// The biome's base temperature (vanilla: snow falls below 0.15).
    pub temperature: f32,
    /// Whether it rains or snows in the biome at all.
    pub precipitation: bool,
    /// Whether the level has rain (snow in a cold biome) now.
    pub raining: bool,
}

/// A snowy biome on a snowy day.
pub fn snowy_day(w: Weather) -> bool {
    w.precipitation && w.temperature < 0.15 && w.raining
}

/// Horizontal neighbours: the four sides.
pub const SIDES: [[i32; 2]; 4] = [[0, -1], [1, 0], [0, 1], [-1, 0]];

fn offset(p: Pos, dx: i32, dz: i32) -> Pos {
    [p[0] + dx, p[1], p[2] + dz]
}

/// Chairs a chess player may take: any horizontally adjacent one, corners too.
pub fn chess_seats(table: Pos, chairs: &[Pos]) -> Vec<Pos> {
    chairs.iter().copied().filter(|c| c[1] == table[1] && *c != table && (c[0] - table[0]).abs() <= 1 && (c[2] - table[2]).abs() <= 1).collect()
}

/// Chairs a poker player may take: one on a side of the table (no corners).
pub fn poker_seats(table: Pos, chairs: &[Pos]) -> Vec<Pos> {
    chairs.iter().copied().filter(|c| c[1] == table[1] && manhattan(*c, table) == 1).collect()
}

/// Billiards is played only with exactly two at the table.
pub fn billiards_on(players_at_table: usize) -> bool {
    players_at_table == 2
}

/// The four 1x3 throwing areas round a ring or pin: one on each side, [`THROW_DISTANCE`] out, the long
/// side across the line to the ring. Middle cell first. North, east, south, west.
pub fn throw_areas(ring: Pos) -> [[Pos; 3]; 4] {
    SIDES.map(|[dx, dz]| {
        let mid = offset(ring, dx * THROW_DISTANCE, dz * THROW_DISTANCE);
        // Across the line to the ring: swap the axis.
        let (ax, az) = (dz.abs(), dx.abs());
        [mid, offset(mid, -ax, -az), offset(mid, ax, az)]
    })
}

/// Areas (indices into [`throw_areas`]) every cell of which can be stood in. The ring is usable when
/// there is at least one.
pub fn usable_areas(ring: Pos, standable: impl Fn(Pos) -> bool) -> Vec<usize> {
    throw_areas(ring).iter().enumerate().filter(|(_, a)| a.iter().all(|&p| standable(p))).map(|(i, _)| i).collect()
}

/// A chair's facing as a horizontal step (`north` is -z).
pub fn facing_step(facing: &str) -> Option<[i32; 2]> {
    Some(match facing {
        "north" => [0, -1],
        "south" => [0, 1],
        "east" => [1, 0],
        "west" => [-1, 0],
        _ => return None,
    })
}

/// Where to visit a patient in bed at `bed`: a free chair facing the patient within [`VISIT_REACH`]
/// (the nearest), else a free cell beside the bed that can be stood in.
pub fn visit_spot(bed: Pos, chairs: &[(Pos, Option<[i32; 2]>)], taken: &[Pos], standable: impl Fn(Pos) -> bool) -> Option<Pos> {
    let mut seats: Vec<(f64, Pos)> = chairs
        .iter()
        .filter(|(p, _)| !taken.contains(p))
        .filter_map(|&(p, facing)| {
            let f = facing?;
            let (dx, dy, dz) = ((bed[0] - p[0]) as f64, (bed[1] - p[1]) as f64, (bed[2] - p[2]) as f64);
            let d = (dx * dx + dy * dy + dz * dz).sqrt();
            let flat = (dx * dx + dz * dz).sqrt();
            // Faces the patient: the seat's front points within 45 degrees of the bed.
            let faces = flat > 0.0 && (f[0] as f64 * dx + f[1] as f64 * dz) / flat >= 0.7;
            (d <= VISIT_REACH && faces).then_some((d, p))
        })
        .collect();
    seats.sort_by(|a, b| a.0.total_cmp(&b.0));
    if let Some((_, p)) = seats.first() {
        return Some(*p);
    }
    SIDES.iter().map(|[dx, dz]| offset(bed, *dx, *dz)).find(|p| !taken.contains(p) && standable(*p))
}

/// Small things a destructive colonist may break: plants and flowers, never part of a building.
pub fn mild_target(id: &str) -> bool {
    let p = short(id);
    matches!(
        p,
        "short_grass" | "tall_grass" | "fern" | "large_fern" | "dead_bush" | "dandelion" | "poppy" | "blue_orchid" | "allium" | "azure_bluet"
            | "oxeye_daisy" | "cornflower" | "lily_of_the_valley" | "sunflower" | "lilac" | "rose_bush" | "peony" | "snow"
    ) || p.ends_with("_tulip")
}

/// A cell a colonist can stand in: air with air above and something solid (and safe) below.
/// The cells `r` steps out round `p` (a square ring), nearest sides first.
pub fn ring(p: Pos, r: i32) -> Vec<Pos> {
    let mut out: Vec<Pos> = Vec::new();
    for dx in -r..=r {
        for dz in -r..=r {
            if dx.abs().max(dz.abs()) == r {
                out.push(offset(p, dx, dz));
            }
        }
    }
    out.sort_by_key(|q| (q[0] - p[0]).abs() + (q[2] - p[2]).abs());
    out
}

pub fn standable(w: &dyn World, p: Pos) -> bool {
    let below = w.block([p[0], p[1] - 1, p[2]]);
    matches!(w.block(p), BlockView::Air)
        && matches!(w.block([p[0], p[1] + 1, p[2]]), BlockView::Air)
        && matches!(&below, BlockView::Block { id, .. } if !hazard(id) && !id.ends_with("water"))
}

/// Deterministic pick: a well-mixed number from a seed (splitmix64).
pub fn roll(seed: u64) -> u64 {
    let mut z = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// What the camp knows of its recreation grounds, rescanned now and then.
#[derive(Clone, Debug, Default)]
pub struct Grounds {
    /// Chairs and the way each faces.
    pub chairs: Vec<(Pos, Option<[i32; 2]>)>,
    pub venues: Vec<(Venue, Pos)>,
    /// Ground snow (snow layers), and water with air above it (indoor: no sky over it).
    pub snow: Vec<Pos>,
    pub water: Vec<(Pos, bool)>,
    pub shelves: Vec<Pos>,
    pub scanned: Option<u64>,
}

/// Ticks between rescans of the grounds.
pub const SCAN_EVERY: u64 = 400;
/// Most snow cells and water cells remembered.
pub const MAX_CELLS: usize = 64;

impl Grounds {
    pub fn scan(center: Pos, radius: i32, w: &dyn World) -> Grounds {
        let mut g = Grounds::default();
        let r = radius.min(16);
        let of_use = |id: &str| is_chair(id) || Venue::of_block(id).is_some() || matches!(id, "minecraft:snow" | "minecraft:water") || SHELVES.contains(&id);
        for p in w.find_blocks([center[0] - r, center[1] - 4, center[2] - r], [center[0] + r, center[1] + 4, center[2] + r], &of_use) {
            let Some(id) = w.block_id(p) else { continue };
            if is_chair(&id) {
                let facing = w.property(p, "facing").and_then(|f| facing_step(&f));
                g.chairs.push((p, facing));
            } else if let Some(v) = Venue::of_block(&id) {
                g.venues.push((v, p));
            } else if id == "minecraft:snow" {
                if g.snow.len() < MAX_CELLS {
                    g.snow.push(p);
                }
            } else if id == "minecraft:water" {
                let above = [p[0], p[1] + 1, p[2]];
                if g.water.len() < MAX_CELLS && w.block_id(above).is_none() {
                    g.water.push((p, !w.open_sky(above)));
                }
            } else if SHELVES.contains(&id.as_str()) {
                g.shelves.push(p);
            }
        }
        g
    }
}

/// One way a colonist could play now.
#[derive(Clone, Debug, PartialEq)]
pub struct PlayOption {
    pub activity: Activity,
    pub venue: Option<Pos>,
    /// Where it plays (walks: the first waypoint).
    pub spot: Pos,
    /// More waypoints (walks).
    pub more: Vec<Pos>,
    pub look: Option<Vec3>,
    pub patient: Option<ColonistId>,
    /// Extra weight in the random pick (a billiards partner waiting).
    pub weight: u32,
}

pub(super) fn centre(p: Pos) -> Vec3 {
    [p[0] as f64 + 0.5, p[1] as f64 + 0.5, p[2] as f64 + 0.5]
}

fn bed_status(c: &super::camp::Colonist) -> super::Line {
    if super::exposure::stage(c.exposure.hypo) == super::exposure::Stage::None {
        line!("status.foundry_settlements.sick_in_bed", "Sick in bed")
    } else {
        line!("status.foundry_settlements.sick_in_bed_hypothermia", "Sick in bed (hypothermia)")
    }
}

impl Camp {
    /// Recreation's part of a colonist's tick: the meter, breakdowns, sickness in bed, mischief.
    pub(crate) fn rec_step(&mut self, i: usize, w: &mut dyn World, pos: Vec3, now: u64, dt: f32) {
        let playing = match self.colonists[i].task.as_ref().map(|t| &t.kind) {
            Some(TaskKind::Recreate { activity, .. }) => Some(*activity),
            _ => None,
        };
        // A session whose task ended some other way (eating, a threat) is over.
        let stale = matches!(&self.colonists[i].recreation.session, Some(s) if Some(s.activity) != playing);
        if stale {
            self.colonists[i].recreation.session = None;
        }
        let kind = breakdown(&self.colonists[i]);
        let c = &mut self.colonists[i];
        c.recreation.level = decay(c.recreation.level, dt, !c.asleep, playing.is_some());
        let before = c.recreation.breakdown;
        // Mood breaks are the mind's (MB1); the meter at 0 is one more cause of the same system.
        c.recreation.breakdown = next_breakdown(c.recreation.level, before, kind);
        if before.is_none() && c.recreation.breakdown.is_some() {
            c.recreation.last_mischief = now;
            let c = &self.colonists[i];
            if c.recreation.refuses() && c.task.as_ref().is_some_and(|t| matches!(t.kind, TaskKind::Job(_))) {
                self.abort(i);
                self.colonists[i].status = line!("status.foundry_settlements.breakdown_refuse", "Refusing to work: needs recreation");
            }
        }
        self.sick_step(i, w, now);
        let c = &self.colonists[i];
        if c.recreation.breakdown == Some(Breakdown::Destructive) && !c.asleep && now >= c.recreation.last_mischief + MISCHIEF_EVERY {
            self.colonists[i].recreation.last_mischief = now;
            self.mischief(i, w, pos, now);
        }
    }

    /// Badly hurt colonists rest in bed until mostly healed; the bed is kept even by day.
    fn sick_step(&mut self, i: usize, w: &mut dyn World, now: u64) {
        let c = &self.colonists[i];
        let frac = c.health.map_or(1.0, |(h, m)| if m > 0.0 { h / m } else { 1.0 });
        let id = c.id;
        if c.sick {
            // BP2: open surgery bills keep the patient in bed even when healthy.
            if frac >= WELL && !c.body.needs_bed() && !self.has_open_bills(i) && !self.rt.downed.contains(&id) {
                self.colonists[i].sick = false;
                self.colonists[i].sickbed = None;
                if self.colonists[i].asleep && !self.bedtime(i, w) {
                    let _ = w.sleep(id, None);
                    self.colonists[i].asleep = false;
                    self.abort(i);
                    self.colonists[i].status = idle();
                }
            } else if c.asleep {
                if now % HEAL_EVERY == 0 {
                    w.heal(id, if c.sickbed.is_some() { BED_REST_HEAL * HOSPITAL_REST } else { BED_REST_HEAL });
                }
                // A villager's brain gets up by day: lay it down again.
                if now % 100 == 0 {
                    // The bed it sleeps in: a carried patient may lie in one that is not its own.
                    let lies = c.task.as_ref().and_then(|t| t.stages.front()).and_then(|st| match st.action {
                        super::jobs::Action::Sleep { bed } => Some(bed),
                        _ => None,
                    });
                    if let Some(bed) = lies.or(c.sickbed).or(c.bed) {
                        let _ = w.sleep(id, Some(bed));
                    }
                }
                let sick = bed_status(&self.colonists[i]);
                // "Hungry in bed: no food" says more than being sick.
                if self.colonists[i].status != sick && !self.rt.unfed.contains_key(&id) {
                    self.colonists[i].status = sick;
                }
            }
            return;
        }
        let busy = matches!(c.task.as_ref().map(|t| &t.kind), Some(TaskKind::Flee | TaskKind::Sleep | TaskKind::Eat | TaskKind::Job(super::jobs::JobKey::Defend { .. }))) || self.tends_self(i);
        // With a hospital and a doctor, the injured go to bed sooner: only there are they treated.
        let threshold = if self.has_doctor() && !self.hospital_beds().is_empty() { super::work::INJURED } else { SICK };
        if (frac < threshold || c.body.needs_bed()) && !busy && !c.asleep && !c.drafted {
            if let Some(task) = self.plan_sickbed(i, now) {
                self.abort(i);
                self.colonists[i].task = Some(task);
                self.colonists[i].sick = true;
                self.colonists[i].status = bed_status(&self.colonists[i]);
            }
        }
    }

    /// A destructive colonist's act: throw away something it carries, or break a small plant nearby.
    pub(crate) fn mischief(&mut self, i: usize, w: &mut dyn World, pos: Vec3, now: u64) {
        let id = self.colonists[i].id;
        let here = block_of(pos);
        let pick = roll(now ^ ((id.0 as u64) << 32));
        let cargo = w.cargo(id);
        let throwable: Vec<&String> = cargo.keys().filter(|k| !super::camp::keeps(k, self.colonists[i].hired, self.colonists[i].guards()) && !super::camp::keeps_profiled_melee(w, k, self.colonists[i].hired, self.colonists[i].guards())).collect();
        if !throwable.is_empty() && pick % 2 == 0 {
            let item = throwable[(pick / 2) as usize % throwable.len()].clone();
            let yaw = (pick % 360) as f64 * std::f64::consts::PI / 180.0;
            let at = [pos[0] + yaw.cos() * 4.0, pos[1] + 1.0, pos[2] + yaw.sin() * 4.0];
            if w.throw(id, &item, at).is_ok() {
                self.colonists[i].status = line!("status.foundry_settlements.mischief_throw", "Threw away %s in a temper", crate::core::Arg::item(&item));
                return;
            }
        }
        let mut targets = Vec::new();
        for dy in -1..=1 {
            for dx in -2..=2 {
                for dz in -2..=2 {
                    let p = [here[0] + dx, here[1] + dy, here[2] + dz];
                    if dist2(pos, p) > REACH2 || self.protected(p) {
                        continue;
                    }
                    if w.block_id(p).is_some_and(|b| mild_target(&b)) {
                        targets.push(p);
                    }
                }
            }
        }
        if targets.is_empty() {
            return;
        }
        let p = targets[(pick as usize) % targets.len()];
        if w.harvest(id, p).is_ok() {
            self.colonists[i].status = line!("status.foundry_settlements.mischief_break", "Trampled a plant in a temper");
        }
    }

    /// Part of a building, a zone or a workplace: never a target for mischief.
    pub(crate) fn protected(&self, p: Pos) -> bool {
        self.orders.iter().any(|o| {
            let (a, b) = o.bounds();
            (0..3).all(|k| p[k] >= a[k] && p[k] <= b[k])
        }) || self.zones.iter().any(|z| z.contains(p))
            || self.restricted(p)
    }

    /// Whether colonist `i` should play now: low meter, a breakdown, or (idle) below [`IDLE_FUN`].
    pub fn wants_play(&self, i: usize, idle: bool) -> bool {
        let r = &self.colonists[i].recreation;
        r.level < SEEK || r.breakdown.is_some() || (idle && r.level < IDLE_FUN)
    }

    /// Every way colonist `i` could play now.
    pub fn play_options(&self, i: usize, w: &dyn World) -> Vec<PlayOption> {
        let c = &self.colonists[i];
        let here = w.colonist_pos(c.id).map(block_of).unwrap_or(self.center);
        let g = &self.rt.grounds;
        // Where others play now: their spots, and how many at each venue.
        let mut taken: Vec<Pos> = Vec::new();
        let mut players: BTreeMap<Pos, usize> = BTreeMap::new();
        for o in self.colonists.iter().filter(|o| o.id != c.id) {
            if let Some(TaskKind::Recreate { venue, spot, .. }) = o.task.as_ref().map(|t| &t.kind) {
                taken.push(*spot);
                if let Some(v) = venue {
                    *players.entry(*v).or_default() += 1;
                }
            }
        }
        let may = |p: Pos| !super::infest::forbids(self, c, p);
        let stand = |p: Pos| standable(w, p) && may(p);
        let mut out = Vec::new();
        let opt = |activity, venue, spot, look| PlayOption { activity, venue, spot, more: Vec::new(), look, patient: None, weight: 1 };
        // Snowmen: in a snowy biome on a snowy day, from ground snow beside a free cell.
        if snowy_day(w.weather(here)) {
            let snow = g.snow.iter().filter(|s| !taken.contains(s) && may(**s)).min_by_key(|s| manhattan(**s, here));
            if let Some(&s) = snow {
                if let Some(spot) = SIDES.iter().map(|[dx, dz]| offset(s, *dx, *dz)).find(|p| !taken.contains(p) && stand(*p)) {
                    let mut o = opt(Activity::Snowman, None, spot, Some(centre(s)));
                    o.more = vec![s];
                    out.push(o);
                }
            }
        }
        // Visiting the sick.
        let chairs: Vec<Pos> = g.chairs.iter().map(|c| c.0).collect();
        for p in self.colonists.iter().filter(|o| o.id != c.id && o.sick && o.asleep) {
            let Some(bed) = p.sickbed.or_else(|| super::bed_convert::sleep_bed(p)).or(p.bed) else { continue };
            if let Some(spot) = visit_spot(bed, &g.chairs, &taken, stand) {
                let mut o = opt(Activity::VisitSick, None, spot, Some(centre(bed)));
                o.patient = Some(p.id);
                out.push(o);
            }
        }
        // Walks: three of the camp's places.
        let mut places: Vec<Pos> = vec![self.center];
        places.extend(self.workplaces.iter().map(|wp| wp.station));
        places.extend(self.rt.beds.iter().copied());
        places.extend(self.rt.stockpiles.iter().copied().take(4));
        places.retain(|p| may(*p));
        places.sort();
        places.dedup();
        let seed = roll(w.time() ^ ((c.id.0 as u64) << 40) ^ c.uuid as u64);
        if !places.is_empty() {
            let pick: Vec<Pos> = (0..3).map(|k| places[(roll(seed + k) as usize) % places.len()]).collect();
            let mut o = opt(Activity::Walk, None, pick[0], None);
            o.more = pick[1..].to_vec();
            out.push(o);
        }
        // Swimming.
        let water: Vec<Pos> = g.water.iter().filter(|(p, indoor)| !taken.contains(p) && may(*p) && may_swim(c.rest, c.hunger, *indoor)).map(|x| x.0).collect();
        if !water.is_empty() {
            out.push(opt(Activity::Swim, None, water[(seed as usize) % water.len()], None));
        }
        // Free ground where it stands, or the nearest beside it when it stands on a seat or a table
        // (a colonist just up from a chair is still in the chair's block).
        let ground = |p: Pos| stand(p) && !taken.contains(&p);
        let free_here = if ground(here) {
            Some(here)
        } else {
            (1..=3).flat_map(|r| ring(here, r)).flat_map(|p| [p, [p[0], p[1] + 1, p[2]], [p[0], p[1] - 1, p[2]]]).find(|p| ground(*p))
        };
        // Meditating there.
        if let Some(spot) = free_here {
            out.push(opt(Activity::Meditate, None, spot, None));
        }
        // Games.
        for &(v, at) in &g.venues {
            let n = players.get(&at).copied().unwrap_or(0);
            if n >= v.capacity() {
                continue;
            }
            let look = Some(centre(at));
            let spot = match v {
                Venue::Billiards => {
                    // Two opposite sides of the table, both standable.
                    let pairs = [[offset(at, 1, 0), offset(at, -1, 0)], [offset(at, 0, 1), offset(at, 0, -1)]];
                    pairs.iter().find(|pair| pair.iter().all(|p| stand(*p))).and_then(|pair| pair.iter().copied().find(|p| !taken.contains(p)))
                }
                Venue::Chess => chess_seats(at, &chairs).into_iter().find(|p| !taken.contains(p) && may(*p)),
                Venue::Poker => poker_seats(at, &chairs).into_iter().find(|p| !taken.contains(p) && may(*p)),
                Venue::Ur => SIDES.iter().map(|[dx, dz]| offset(at, *dx, *dz)).find(|p| !taken.contains(p) && stand(*p)),
                Venue::Hoopstone | Venue::Horseshoes => {
                    let areas = throw_areas(at);
                    usable_areas(at, stand).into_iter().map(|k| areas[k]).find(|a| !a.iter().any(|p| taken.contains(p))).map(|a| a[0])
                }
            };
            if let Some(spot) = spot {
                let mut o = opt(v.activity(), Some(at), spot, look);
                // A lone billiards player waiting: join them first.
                if v == Venue::Billiards && n == 1 {
                    o.weight = 6;
                }
                out.push(o);
            }
        }
        // Reading a book the policy allows, from the stockpile or a shelf.
        if may_read(c.rest, c.hunger) {
            let mut books: Vec<(Pos, String)> = Vec::new();
            for &s in &self.rt.stockpiles {
                for (item, n) in w.container(s).unwrap_or_default() {
                    if n > 0 && BOOKS.contains(&item.as_str()) && c.recreation.reading.permits(&item) {
                        books.push((s, item));
                    }
                }
            }
            if c.recreation.reading.permits("minecraft:book") {
                books.extend(g.shelves.iter().map(|s| (*s, "minecraft:book".to_owned())));
            }
            books.retain(|(at, _)| may(*at));
            if !books.is_empty() {
                let (at, _) = &books[(roll(seed + 7) as usize) % books.len()];
                if let Some(spot) = SIDES.iter().map(|[dx, dz]| offset(*at, *dx, *dz)).find(|p| !taken.contains(p) && stand(*p)) {
                    out.push(opt(Activity::Read, None, spot, Some(centre(*at))));
                }
            }
        }
        // Skygazing: where it stands if the sky is open, else at an open place of the camp.
        let open = if let Some(p) = free_here.filter(|p| w.open_sky(*p)) { Some(p) } else { places.iter().copied().map(|p| [p[0], p[1] + 1, p[2]]).find(|p| w.open_sky(*p) && stand(*p)) };
        if let Some(spot) = open {
            out.push(opt(Activity::Skygaze, None, spot, None));
        }
        out
    }

    /// Picks an activity for colonist `i` and stages it, when it wants to play.
    pub(crate) fn plan_recreation(&mut self, i: usize, w: &dyn World, now: u64, idle: bool) -> Option<Task> {
        if self.colonists[i].sick {
            return None;
        }
        // A work hour is left for play only in a breakdown, idle or not; free time is spent playing.
        let hour = self.hour_kind(i, w);
        let on_shift = hour == super::schedule::HourKind::Work && self.colonists[i].recreation.breakdown.is_none();
        let free_time = idle && hour == super::schedule::HourKind::Leisure;
        if idle && let Some(task) = self.plan_feast(i, w, now) {
            return Some(task);
        }
        // An idle friend takes a waiting meal round, whatever their own meter says.
        let meal_due = |camp: &Camp, p: ColonistId| camp.friend_meal_due(w, i, p, now);
        let round = idle && self.colonists.iter().any(|p| meal_due(self, p.id));
        let plays = !on_shift && (free_time || self.wants_play(i, idle));
        if !round && !plays {
            return None;
        }
        let options = self.play_options(i, w);
        if let Some(pick) = options.iter().find(|o| o.patient.is_some_and(|p| meal_due(self, p))) {
            let pick = pick.clone();
            return self.start_clear_of_hives(i, pick, w, now);
        }
        if !plays {
            return None;
        }
        let total: u32 = options.iter().map(|o| o.weight).sum();
        if total == 0 {
            return None;
        }
        let c = &self.colonists[i];
        let mut r = (roll(now ^ ((c.id.0 as u64) << 24) ^ 0x5EED) % total as u64) as u32;
        let pick = options.into_iter().find(|o| {
            if r < o.weight {
                true
            } else {
                r -= o.weight;
                false
            }
        })?;
        self.start_clear_of_hives(i, pick, w, now)
    }

    pub(super) fn start_clear_of_hives(&mut self, i: usize, pick: PlayOption, w: &dyn World, now: u64) -> Option<Task> {
        let task = self.start_option(i, pick, w, now);
        let task = super::infest::hive_free(self, i, task);
        if task.is_none() {
            self.colonists[i].recreation.session = None;
        }
        task
    }

    /// Sends colonist `i` to a running feast it has not been to yet.
    pub(crate) fn plan_feast(&mut self, i: usize, w: &dyn World, now: u64) -> Option<Task> {
        let at = self.trade.events.feast_at(now)?;
        let c = &self.colonists[i];
        if c.prisoner.is_some() || c.sick || c.thoughts.list.iter().any(|t| t.key == super::easy_events::FEAST_THOUGHT && t.active(now)) {
            return None;
        }
        let taken: Vec<Pos> = self
            .colonists
            .iter()
            .filter(|o| o.id != c.id)
            .filter_map(|o| match o.task.as_ref().map(|t| &t.kind) {
                Some(TaskKind::Recreate { spot, .. }) => Some(*spot),
                _ => None,
            })
            .collect();
        let spot = (1..=4).flat_map(|r| ring(at, r)).find(|p| !taken.contains(p) && standable(w, *p) && !super::infest::forbids(self, c, *p))?;
        let pick = PlayOption { activity: Activity::Feast, venue: None, spot, more: Vec::new(), look: Some(centre(at)), patient: None, weight: 1 };
        Some(self.start_option(i, pick, w, now))
    }

    /// Plays `activity` now if the camp has a place for it (tests and admins: `foundry play`).
    pub fn force_play(&mut self, i: usize, w: &dyn World, activity: Activity, now: u64) -> Option<Task> {
        let pick = self.play_options(i, w).into_iter().find(|o| o.activity == activity)?;
        Some(self.start_option(i, pick, w, now))
    }

    fn start_option(&mut self, i: usize, pick: PlayOption, w: &dyn World, now: u64) -> Task {
        let a = pick.activity;
        let mut stages: Vec<Stage> = if a == Activity::Walk {
            std::iter::once(pick.spot).chain(pick.more.iter().copied()).map(|p| Stage::new(p, Action::Recreate { activity: a })).collect()
        } else {
            vec![Stage::new(pick.spot, Action::Recreate { activity: a })]
        };
        let mut reserved = Vec::new();
        let mut meal_for = None;
        if let Some(patient) = pick.patient.filter(|&p| self.friend_meal_due(w, i, p, now)) {
            let mut meal = Vec::new();
            if self.stage_feeding(w, i, patient.0, &mut meal, &mut reserved).is_ok() {
                for (pos, item, n) in &reserved {
                    self.reserve(*pos, item, *n);
                }
                meal.append(&mut stages);
                stages = meal;
                meal_for = self.index(patient).map(|p| self.colonists[p].name.clone());
            }
        }
        let built_at = if a == Activity::Snowman { pick.more.first().copied() } else { None };
        let c = &mut self.colonists[i];
        c.recreation.session = Some(Session {
            activity: a,
            started: now,
            until: now + SESSION,
            playing_since: None,
            look: pick.look.or(built_at.map(centre)),
            patient: pick.patient,
            built: false,
        });
        c.status = meal_for.map_or_else(|| a.label(0), |name| line!("job.foundry_settlements.feed_patient", "Bring a meal to %s", name));
        Task::new(TaskKind::Recreate { activity: a, venue: pick.venue, spot: pick.spot }, stages, reserved, now)
    }

    /// One tick of play at the spot. `Ok(true)` when this stage is done.
    pub(crate) fn play(&mut self, i: usize, w: &mut dyn World, activity: Activity, now: u64) -> Result<bool, Reason> {
        if activity == Activity::Gathering {
            return Ok(self.attend(i, w, now));
        }
        let id = self.colonists[i].id;
        let (venue, spot) = match self.colonists[i].task.as_ref().map(|t| &t.kind) {
            Some(TaskKind::Recreate { venue, spot, .. }) => (*venue, *spot),
            _ => (None, block_of(w.colonist_pos(id).unwrap_or([0.0; 3]))),
        };
        // A chair: onto its seat, facing the table (or the patient), when beside it.
        if w.block(spot).id().is_some_and(is_chair) {
            if let Some(p) = w.colonist_pos(id) {
                let seat = [spot[0] as f64 + 0.5, spot[1] as f64 + 0.625, spot[2] as f64 + 0.5];
                let off = (p[0] - seat[0]).abs() + (p[2] - seat[2]).abs() + (p[1] - seat[1]).abs();
                if off > 0.2 && dist2(p, spot) < 6.25 {
                    let face = venue.map_or([seat[0], seat[1] + 1.0, seat[2] - 1.0], |v| [v[0] as f64 + 0.5, v[1] as f64 + 1.0, v[2] as f64 + 0.5]);
                    w.sit(id, seat, face);
                }
            }
        }
        if self.colonists[i].recreation.session.as_ref().is_none_or(|s| s.activity != activity) {
            self.colonists[i].recreation.session =
                Some(Session { activity, started: now, until: now + SESSION, playing_since: None, look: None, patient: None, built: false });
        }
        if activity == Activity::Walk {
            let c = &mut self.colonists[i];
            c.recreation.level = (c.recreation.level + WALK_GAIN).min(FULL);
            return Ok(true);
        }
        // Billiards waits for its second player, at the table.
        if activity == Activity::Billiards {
            let at_table = 1 + self
                .colonists
                .iter()
                .filter(|o| o.id != id)
                .filter(|o| matches!(o.task.as_ref().map(|t| &t.kind), Some(TaskKind::Recreate { venue: v, .. }) if *v == venue))
                .filter(|o| match (o.task.as_ref().map(|t| &t.kind), w.colonist_pos(o.id)) {
                    (Some(TaskKind::Recreate { spot, .. }), Some(p)) => dist2(p, *spot) < 2.5,
                    _ => false,
                })
                .count();
            if !billiards_on(at_table) {
                let s = self.colonists[i].recreation.session.as_mut().expect("session set above");
                if s.playing_since.is_none() && now > s.started + WAIT_LIMIT {
                    self.colonists[i].recreation.session = None;
                    return Ok(true);
                }
                s.until += 1;
                self.colonists[i].status = line!("status.foundry_settlements.billiards_wait", "Waiting for a billiards partner");
                return Ok(false);
            }
        }
        let s = self.colonists[i].recreation.session.clone().expect("session set above");
        let since = s.playing_since.unwrap_or(now);
        if s.playing_since.is_none() {
            if let Some(sess) = self.colonists[i].recreation.session.as_mut() {
                sess.playing_since = Some(since);
            }
        }
        // First tick: what the activity does to the world.
        if !s.built {
            if let Some(sess) = self.colonists[i].recreation.session.as_mut() {
                sess.built = true;
            }
            if activity == Activity::Snowman {
                let at = s.look.map(block_of).unwrap_or(spot);
                if let Err(r) = w.snowman(id, at) {
                    self.colonists[i].recreation.session = None;
                    return Err(r);
                }
            }
        }
        // Look at the game (the sky, for skygazers); throwers and players swing now and then.
        let elapsed = now.saturating_sub(since);
        if elapsed % 40 == 0 {
            let swing = matches!(activity, Activity::Billiards | Activity::Hoopstone | Activity::Horseshoes | Activity::Chess | Activity::Poker | Activity::Ur | Activity::Snowman);
            let look = match activity {
                Activity::Skygaze => w.colonist_pos(id).map(|p| [p[0] + 0.3, p[1] + 40.0, p[2]]),
                _ => s.look.or_else(|| venue.map(centre)),
            };
            if let Some(at) = look {
                w.gesture(id, at, swing && elapsed > 0);
            }
        }
        let c = &mut self.colonists[i];
        c.recreation.level = (c.recreation.level + GAIN_PER_TICK).min(FULL);
        let label = activity.label(elapsed);
        if c.status != label {
            c.status = label;
        }
        if let Some((skill, rate)) = activity.training() {
            let work = skill.work();
            let n = c.recreation.train(work, rate);
            if n > 0 {
                self.gain(i, work, n, now);
            }
        }
        // The patient enjoys the company too, at the usual rate.
        if let Some(p) = s.patient.and_then(|p| self.index(p)) {
            let r = &mut self.colonists[p].recreation;
            r.level = (r.level + GAIN_PER_TICK).min(FULL);
        }
        if now < s.until && self.colonists[i].recreation.level < FULL {
            return Ok(false);
        }
        // Done: friends made over a game or a visit.
        let mut company: Vec<ColonistId> = self
            .colonists
            .iter()
            .filter(|o| o.id != id && venue.is_some())
            .filter(|o| matches!(o.task.as_ref().map(|t| &t.kind), Some(TaskKind::Recreate { venue: v, .. }) if *v == venue))
            .map(|o| o.id)
            .collect();
        company.extend(s.patient);
        for o in company {
            self.bond(id, o, 2, super::people::CauseKind::Visit, now);
        }
        self.colonists[i].recreation.session = None;
        Ok(true)
    }
}

/// Recreation on a sheet: the meter, and a breakdown if there is one.
pub fn need_line(c: &Colonist) -> Line {
    match c.recreation.breakdown {
        Some(Breakdown::Refuse) => line!("screen.foundry_settlements.recreation_refuse", "Recreation %s (refusing work)", format!("{:.0}", c.recreation.level)),
        Some(Breakdown::Destructive) => line!("screen.foundry_settlements.recreation_destructive", "Recreation %s (destructive)", format!("{:.0}", c.recreation.level)),
        None => line!("screen.foundry_settlements.recreation_line", "Recreation %s", format!("{:.0}", c.recreation.level)),
    }
}
