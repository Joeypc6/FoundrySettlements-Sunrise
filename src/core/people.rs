//! What makes a colonist a person: memory, relationships, levels, perks, traits and mood.
//!
//! All of it is saved with the camp (server-authoritative); views for players are built from it.

use super::{Line, WORKS, Work};
use crate::line;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, VecDeque};

/// Events a colonist keeps in full; older ones are folded into [`Memory::tally`].
pub const MEMORY_CAP: usize = 32;
/// Highest skill and character level.
pub const MAX_LEVEL: u32 = 10;
/// Relationship scores run -100..=100.
pub const BOND_MAX: i32 = 100;

/// Something that happened to a colonist.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum EventKind {
    Joined,
    LevelUp { work: Work, level: u32 },
    Perk { name: String },
    /// Hurt by a player (uuid) or a creature (type id).
    Attacked { by: String },
    /// A player gave it something.
    Gift { from: u128, item: String },
    /// Saw a camp member die.
    SawDeath { name: String },
    /// Made a friend or a rival of another colonist.
    Friend { name: String },
    Rival { name: String },
    Built { what: String },
    Treated { by: String },
    Defended { against: String },
    /// Stopped mid-task because its site unloaded; resumed later.
    Suspended,
    Resumed,
    /// Came as a traveller and was welcomed in.
    Welcomed,
    /// Brought back with a revival serum.
    Revived,
    /// Was turned, cured and taken back in.
    Cured,
    /// Had a mental break (the break's word, `mind::BreakKind::word`).
    Broke { what: String },
    /// BP2: an organ was cut out of a living prisoner (`who`), or out of a dead colonist's body.
    OrganHarvest { who: String },
}

impl EventKind {
    /// A short tag the tally counts by.
    pub fn tag(&self) -> &'static str {
        match self {
            EventKind::Joined => "joined",
            EventKind::LevelUp { .. } => "level-ups",
            EventKind::Perk { .. } => "perks",
            EventKind::Attacked { .. } => "attacks",
            EventKind::Gift { .. } => "gifts",
            EventKind::SawDeath { .. } => "deaths seen",
            EventKind::Friend { .. } => "friendships",
            EventKind::Rival { .. } => "rivalries",
            EventKind::Built { .. } => "buildings",
            EventKind::Treated { .. } => "treatments",
            EventKind::Defended { .. } => "fights",
            EventKind::Suspended => "suspensions",
            EventKind::Resumed => "resumptions",
            EventKind::Welcomed => "welcomes",
            EventKind::Revived => "revivals",
            EventKind::Cured => "cures",
            EventKind::Broke { .. } => "mental breaks",
            EventKind::OrganHarvest { .. } => "organ harvests",
        }
    }

    pub fn describe(&self) -> Line {
        use super::short;
        match self {
            EventKind::Joined => line!("event.foundry_settlements.joined", "joined the camp"),
            EventKind::LevelUp { work, level } => line!("event.foundry_settlements.level_up", "reached %s level %s", work.title_line(), *level),
            EventKind::Perk { name } => line!("event.foundry_settlements.perk", "learned %s", perk_line(name)),
            EventKind::Attacked { by } => line!("event.foundry_settlements.attacked", "was attacked by %s", short(by)),
            EventKind::Gift { item, .. } => line!("event.foundry_settlements.gift", "was given %s", crate::core::Arg::item(item)),
            EventKind::SawDeath { name } => line!("event.foundry_settlements.saw_death", "mourned %s", name),
            EventKind::Friend { name } => line!("event.foundry_settlements.friend", "became friends with %s", name),
            EventKind::Rival { name } => line!("event.foundry_settlements.rival", "fell out with %s", name),
            EventKind::Built { what } => line!("event.foundry_settlements.built", "helped build the %s", what),
            EventKind::Treated { by } => line!("event.foundry_settlements.treated", "was treated by %s", by),
            EventKind::Welcomed => line!("event.foundry_settlements.welcomed", "came as a traveller and stayed"),
            EventKind::Revived => line!("event.foundry_settlements.revived", "was brought back from the dead"),
            EventKind::Cured => line!("event.foundry_settlements.cured", "was cured and came back"),
            EventKind::Defended { against } => line!("event.foundry_settlements.defended", "fought off the %s", short(against)),
            EventKind::Suspended => line!("event.foundry_settlements.suspended", "waited while the site was unloaded"),
            EventKind::Resumed => line!("event.foundry_settlements.resumed", "picked up work again"),
            EventKind::OrganHarvest { who } => line!("event.foundry_settlements.organ_harvest", "an organ was harvested from %s", who),
            EventKind::Broke { what } => line!("event.foundry_settlements.broke", "had a mental break (%s)", super::mind::BreakKind::parse(what).map_or_else(|| super::Line::new("", what.as_str()), |k| k.line())),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Event {
    pub time: u64,
    pub kind: EventKind,
}

/// A colonist's event log: the newest [`MEMORY_CAP`] in full, the rest counted.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Memory {
    pub recent: VecDeque<Event>,
    pub tally: BTreeMap<String, u32>,
}

impl Memory {
    pub fn record(&mut self, time: u64, kind: EventKind) {
        self.recent.push_back(Event { time, kind });
        while self.recent.len() > MEMORY_CAP {
            if let Some(old) = self.recent.pop_front() {
                *self.tally.entry(old.kind.tag().to_owned()).or_default() += 1;
            }
        }
    }

    /// All events of a tag ever, kept or folded.
    pub fn count(&self, tag: &str) -> u32 {
        self.tally.get(tag).copied().unwrap_or(0) + self.recent.iter().filter(|e| e.kind.tag() == tag).count() as u32
    }
}

/// Personality traits, fixed at recruitment (picked from the entity UUID, so the same colonist always
/// has the same ones).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Trait {
    /// Works 15% faster.
    Diligent,
    /// Works 10% slower, rests faster.
    Easygoing,
    /// Gets hungry 30% faster.
    BigEater,
    /// Guards hit harder; never flees.
    Brave,
    /// Flees from monsters sooner.
    Timid,
    /// Makes friends twice as fast.
    Friendly,
    /// Falls out with others more easily.
    Prickly,
    /// Learns 25% faster.
    Quick,
    // The colony sim's traits (see `core::traits`); the eight above are old saves' names for some of them.
    Sanguine,
    Optimist,
    Pessimist,
    Depressive,
    IronWilled,
    Steadfast,
    Nervous,
    Volatile,
    Industrious,
    HardWorker,
    Lazy,
    Slothful,
    Jogger,
    FastWalker,
    Slowpoke,
    Beautiful,
    Pretty,
    Ugly,
    StaggeringlyUgly,
    Neurotic,
    VeryNeurotic,
    NightOwl,
    Undergrounder,
    Gourmand,
    Ascetic,
    Greedy,
    Jealous,
    Pyromaniac,
    Bloodlust,
    Psychopath,
    Kind,
    Abrasive,
    AnnoyingVoice,
    CreepyBreathing,
    Recluse,
    Nimble,
    Brawler,
    Tough,
    Wimp,
    Delicate,
    TooSmart,
    FastLearner,
    SlowLearner,
    QuickSleeper,
    TorturedArtist,
    GreatMemory,
    Abstainer,
    TonicCurious,
    TonicCraver,
}


/// Every perk: its lang key and English name (perks are saved by English name).
pub const PERKS: [(&str, &str); super::WORKS * 3] = [
    ("perk.foundry_settlements.steady_hands", "Steady Hands"),
    ("perk.foundry_settlements.scaffold_sense", "Scaffold Sense"),
    ("perk.foundry_settlements.master_builder", "Master Builder"),
    ("perk.foundry_settlements.green_thumb", "Green Thumb"),
    ("perk.foundry_settlements.seed_saver", "Seed Saver"),
    ("perk.foundry_settlements.harvest_moon", "Harvest Moon"),
    ("perk.foundry_settlements.prospector", "Prospector"),
    ("perk.foundry_settlements.tunnel_rat", "Tunnel Rat"),
    ("perk.foundry_settlements.deep_delver", "Deep Delver"),
    ("perk.foundry_settlements.strong_back", "Strong Back"),
    ("perk.foundry_settlements.pack_mule", "Pack Mule"),
    ("perk.foundry_settlements.logistician", "Logistician"),
    ("perk.foundry_settlements.bellows", "Bellows"),
    ("perk.foundry_settlements.fine_temper", "Fine Temper"),
    ("perk.foundry_settlements.master_smith", "Master Smith"),
    ("perk.foundry_settlements.hearty_meals", "Hearty Meals"),
    ("perk.foundry_settlements.spice_rack", "Spice Rack"),
    ("perk.foundry_settlements.head_chef", "Head Chef"),
    ("perk.foundry_settlements.vigilant", "Vigilant"),
    ("perk.foundry_settlements.shield_wall", "Shield Wall"),
    ("perk.foundry_settlements.veteran", "Veteran"),
    ("perk.foundry_settlements.bandager", "Bandager"),
    ("perk.foundry_settlements.field_medic", "Field Medic"),
    ("perk.foundry_settlements.surgeon", "Surgeon"),
    ("perk.foundry_settlements.timber", "Timber!"),
    ("perk.foundry_settlements.replanter", "Replanter"),
    ("perk.foundry_settlements.forester", "Forester"),
    ("perk.foundry_settlements.notetaker", "Notetaker"),
    ("perk.foundry_settlements.theorist", "Theorist"),
    ("perk.foundry_settlements.scholar", "Scholar"),
    ("perk.foundry_settlements.animal_whisperer", "Animal Whisperer"),
    ("perk.foundry_settlements.shepherd", "Shepherd"),
    ("perk.foundry_settlements.breeder", "Breeder"),
    ("perk.foundry_settlements.machinist", "Machinist"),
    ("perk.foundry_settlements.line_tender", "Line Tender"),
    ("perk.foundry_settlements.engineer", "Engineer"),
    ("perk.foundry_settlements.bucket_line", "Bucket Line"),
    ("perk.foundry_settlements.fire_eater", "Fire Eater"),
    ("perk.foundry_settlements.fire_warden", "Fire Warden"),
    ("perk.foundry_settlements.tracker", "Tracker"),
    ("perk.foundry_settlements.clean_kill", "Clean Kill"),
    ("perk.foundry_settlements.master_hunter", "Master Hunter"),
    ("perk.foundry_settlements.tidy", "Tidy"),
    ("perk.foundry_settlements.broom_hand", "Broom Hand"),
    ("perk.foundry_settlements.spotless", "Spotless"),
    ("perk.foundry_settlements.needlework", "Needlework"),
    ("perk.foundry_settlements.fine_stitch", "Fine Stitch"),
    ("perk.foundry_settlements.master_tailor", "Master Tailor"),
    ("perk.foundry_settlements.handy", "Handy"),
    ("perk.foundry_settlements.quick_hands", "Quick Hands"),
    ("perk.foundry_settlements.artisan", "Artisan"),
    ("perk.foundry_settlements.sketcher", "Sketcher"),
    ("perk.foundry_settlements.sculptor", "Sculptor"),
    ("perk.foundry_settlements.masterpiece", "Masterpiece"),
    // Warden (RC1).
    ("perk.foundry_settlements.stern", "Stern"),
    ("perk.foundry_settlements.persuasive", "Persuasive"),
    ("perk.foundry_settlements.iron_warden", "Iron Warden"),
    // Fisher (H1).
    ("perk.foundry_settlements.patient_angler", "Patient Angler"),
    ("perk.foundry_settlements.deep_caster", "Deep Caster"),
    ("perk.foundry_settlements.master_angler", "Master Angler"),
    ("perk.foundry_settlements.grounded", "Grounded"),
    ("perk.foundry_settlements.circuit_savant", "Circuit Savant"),
    ("perk.foundry_settlements.master_electrician", "Master Electrician"),
];

/// A perk a colonist earns at skill levels 3, 6 and 9 of a work type.
pub fn perk(work: Work, level: u32) -> Option<&'static str> {
    let tier = match level {
        3 => 0,
        6 => 1,
        9 => 2,
        _ => return None,
    };
    Some(PERKS[work.index() * 3 + tier].1)
}

/// A saved perk name as a translatable line (unknown names stay as they are).
pub fn perk_line(name: &str) -> Line {
    match PERKS.iter().find(|p| p.1 == name) {
        Some((key, en)) => Line::new(key, en),
        None => Line::lit(name),
    }
}

/// XP needed to reach `level` in a work type: 0, 4, 12, 24, 40... (each level 4 more than the last).
pub fn xp_for(level: u32) -> u32 {
    let l = level.saturating_sub(1);
    2 * l * (l + 1)
}

/// The skill level (1..=MAX_LEVEL) for an XP total.
pub fn level_for(xp: u32) -> u32 {
    (1..=MAX_LEVEL).rev().find(|&l| xp >= xp_for(l)).unwrap_or(1)
}

/// Character level from all work XP: grows with total experience, capped at MAX_LEVEL.
pub fn character_level(xp: &[u32; WORKS]) -> u32 {
    let total: u32 = xp.iter().sum();
    level_for(total / 3)
}

/// Work speed multiplier (higher is faster) from skill level, mood and traits.
pub fn speed(level: u32, mood: i32, traits: &[Trait]) -> f32 {
    let mut s = 1.0 + 0.05 * (level.saturating_sub(1)) as f32;
    s *= 1.0 + mood.clamp(-50, 50) as f32 / 250.0;
    s * super::traits::work_mult(traits)
}

/// How many items a hauler carries per trip at a skill level (Strong Back and Pack Mule add more).
pub fn carry(level: u32) -> u32 {
    let mut n = 16 + 4 * level.saturating_sub(1);
    if level >= 3 {
        n += 8;
    }
    if level >= 6 {
        n += 16;
    }
    n.min(64)
}

/// Relationships: colonists by camp id, players by UUID. Scores -100..=100.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bonds {
    pub colonists: BTreeMap<u32, i32>,
    pub players: BTreeMap<u128, i32>,
    /// What recently moved each colonist bond, oldest first.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub causes: BTreeMap<u32, Vec<BondCause>>,
}

/// Most partners a colonist keeps a bond with (kin are never dropped).
pub const BOND_CAP: usize = 24;
/// Causes remembered per partner.
pub const CAUSE_CAP: usize = 3;
/// Days without a new cause before a bond starts fading by one a day.
pub const BOND_GRACE_DAYS: u64 = 3;
/// Days a cause stays on the Social tab.
pub const CAUSE_DAYS: u64 = 20;

/// An observed interaction that moved a bond.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CauseKind {
    Worked,
    Quarrel,
    Meal,
    Visit,
    Care,
    BadCare,
    Insulted,
    Attacked,
    Couple,
    Family,
    Station,
    Gathering,
    Affair,
    Brawl,
}

impl CauseKind {
    pub fn key(self) -> &'static str {
        match self {
            CauseKind::Worked => "ui.foundry_settlements.social_cause_worked",
            CauseKind::Quarrel => "ui.foundry_settlements.social_cause_quarrel",
            CauseKind::Meal => "ui.foundry_settlements.social_cause_meal",
            CauseKind::Visit => "ui.foundry_settlements.social_cause_visit",
            CauseKind::Care => "ui.foundry_settlements.social_cause_care",
            CauseKind::BadCare => "ui.foundry_settlements.social_cause_bad_care",
            CauseKind::Insulted => "ui.foundry_settlements.social_cause_insulted",
            CauseKind::Attacked => "ui.foundry_settlements.social_cause_attacked",
            CauseKind::Couple => "ui.foundry_settlements.social_cause_couple",
            CauseKind::Family => "ui.foundry_settlements.social_cause_family",
            CauseKind::Station => "ui.foundry_settlements.social_cause_station",
            CauseKind::Gathering => "ui.foundry_settlements.social_cause_gathering",
            CauseKind::Affair => "ui.foundry_settlements.social_cause_affair",
            CauseKind::Brawl => "ui.foundry_settlements.social_cause_brawl",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BondCause {
    pub kind: CauseKind,
    pub day: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub station: Option<super::Pos>,
}

/// Where a bond stands, for views and effects.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Standing {
    Rival,
    Cold,
    Neutral,
    Friendly,
    Friend,
}

pub fn standing(score: i32) -> Standing {
    match score {
        i32::MIN..=-40 => Standing::Rival,
        -39..=-10 => Standing::Cold,
        -9..=19 => Standing::Neutral,
        20..=49 => Standing::Friendly,
        _ => Standing::Friend,
    }
}

impl Standing {
    pub fn name(self) -> &'static str {
        match self {
            Standing::Rival => "rival",
            Standing::Cold => "cold",
            Standing::Neutral => "neutral",
            Standing::Friendly => "friendly",
            Standing::Friend => "friend",
        }
    }

    pub fn line(self) -> Line {
        let key = match self {
            Standing::Rival => "mood.foundry_settlements.standing_rival",
            Standing::Cold => "mood.foundry_settlements.standing_cold",
            Standing::Neutral => "mood.foundry_settlements.standing_neutral",
            Standing::Friendly => "mood.foundry_settlements.standing_friendly",
            Standing::Friend => "mood.foundry_settlements.standing_friend",
        };
        Line::new(key, self.name())
    }
}

impl Bonds {
    /// Changes the bond with colonist `other`; returns the new standing if it crossed into
    /// friend or rival.
    pub fn adjust_colonist(&mut self, other: u32, delta: i32) -> Option<Standing> {
        let e = self.colonists.entry(other).or_insert(0);
        let before = standing(*e);
        *e = (*e + delta).clamp(-BOND_MAX, BOND_MAX);
        let after = standing(*e);
        (before != after && matches!(after, Standing::Friend | Standing::Rival)).then_some(after)
    }

    pub fn adjust_player(&mut self, player: u128, delta: i32) {
        let e = self.players.entry(player).or_insert(0);
        *e = (*e + delta).clamp(-BOND_MAX, BOND_MAX);
    }

    /// Remembers why the bond with `other` moved; a repeated kind moves to the newest place.
    pub fn note(&mut self, other: u32, kind: CauseKind, now: u64) {
        let list = self.causes.entry(other).or_default();
        list.retain(|c| c.kind != kind);
        list.push(BondCause { kind, day: now / super::thoughts::DAY, station: None });
        if list.len() > CAUSE_CAP {
            list.remove(0);
        }
    }

    /// A `CauseKind::Station` cause at `station`.
    pub fn note_station(&mut self, other: u32, station: super::Pos, now: u64) {
        self.note(other, CauseKind::Station, now);
        if let Some(cause) = self.causes.get_mut(&other).and_then(|l| l.last_mut()) {
            cause.station = Some(station);
        }
    }

    /// The daily pass: old causes expire, quiet bonds fade, and the weakest are dropped past the cap.
    pub fn settle(&mut self, now: u64, kin: impl Fn(u32) -> bool) {
        let today = now / super::thoughts::DAY;
        let colonists = &mut self.colonists;
        self.causes.retain(|id, list| {
            list.retain(|c| c.day + CAUSE_DAYS >= today);
            colonists.contains_key(id) && !list.is_empty()
        });
        let causes = &self.causes;
        let last = |id: u32| causes.get(&id).and_then(|l| l.last()).map(|c| c.day);
        colonists.retain(|&id, score| {
            if kin(id) {
                return true;
            }
            if last(id).is_none_or(|d| d + BOND_GRACE_DAYS < today) {
                *score -= score.signum();
            }
            *score != 0 || last(id).is_some()
        });
        if colonists.len() > BOND_CAP {
            let mut order: Vec<(bool, i32, Option<u64>, u32)> =
                colonists.iter().map(|(&id, &s)| (kin(id), s.abs(), last(id), id)).collect();
            order.sort_unstable_by(|a, b| b.cmp(a));
            for &(is_kin, _, _, id) in &order[BOND_CAP..] {
                if !is_kin {
                    colonists.remove(&id);
                }
            }
            self.causes.retain(|id, _| colonists.contains_key(id));
        }
    }

    pub fn colonist(&self, other: u32) -> i32 {
        self.colonists.get(&other).copied().unwrap_or(0)
    }

    pub fn player(&self, player: u128) -> i32 {
        self.players.get(&player).copied().unwrap_or(0)
    }
}

/// Mood -100..=100 from needs, health, bonds with the camp's people and the owner's care.
pub fn mood(hunger: f32, rest: f32, health_frac: f32, bonds: &Bonds, owner: u128) -> i32 {
    let mut m = 0.0;
    m += (hunger - 50.0) * 0.4;
    m += (rest - 50.0) * 0.3;
    m += (health_frac - 1.0) * 40.0;
    if !bonds.colonists.is_empty() {
        let avg = bonds.colonists.values().sum::<i32>() as f32 / bonds.colonists.len() as f32;
        m += avg * 0.3;
    }
    m += bonds.player(owner) as f32 * 0.3;
    (m.round() as i32).clamp(-100, 100)
}

/// What a mood reads as.
pub fn mood_word(m: i32) -> &'static str {
    match m {
        i32::MIN..=-40 => "miserable",
        -39..=-10 => "unhappy",
        -9..=19 => "content",
        20..=49 => "happy",
        _ => "joyful",
    }
}

/// What a mood reads as, as a translatable line.
pub fn mood_line(m: i32) -> Line {
    let key = match m {
        i32::MIN..=-40 => "mood.foundry_settlements.miserable",
        -39..=-10 => "mood.foundry_settlements.unhappy",
        -9..=19 => "mood.foundry_settlements.content",
        20..=49 => "mood.foundry_settlements.happy",
        _ => "mood.foundry_settlements.joyful",
    };
    Line::new(key, mood_word(m))
}

/// The words after "died of" for a cause the camp's own rules wrote down; `None` for a creature or a damage
/// type. Older saves hold `generic_kill` where the body had ended the colonist: that cause is not known.
pub fn cause_line(cause: &str) -> Option<Line> {
    Some(match super::short(cause) {
        "brain" => line!("message.foundry_settlements.cause_brain", "a brain injury"),
        "torso" => line!("message.foundry_settlements.cause_torso", "a crushed torso"),
        "neck" => line!("message.foundry_settlements.cause_neck", "a severed neck"),
        "heart" => line!("message.foundry_settlements.cause_heart", "heart failure"),
        "breathing" => line!("message.foundry_settlements.cause_breathing", "suffocation"),
        "filtration" => line!("message.foundry_settlements.cause_filtration", "organ failure"),
        "blood" => line!("message.foundry_settlements.cause_blood", "blood loss"),
        "infection" => line!("message.foundry_settlements.cause_infection", "infection"),
        "disease" => line!("message.foundry_settlements.cause_disease", "disease"),
        "unknown" | "generic_kill" => line!("message.foundry_settlements.cause_unknown", "unknown causes"),
        "hypothermia" => line!("message.foundry_settlements.cause_hypothermia", "hypothermia"),
        "heatstroke" => line!("message.foundry_settlements.cause_heatstroke", "heatstroke"),
        "ash_sickness" => line!("message.foundry_settlements.cause_ash_sickness", "ash sickness"),
        "finished" => line!("message.foundry_settlements.cause_finished", "a finishing blow"),
        "everflame" => line!("message.foundry_settlements.cause_everflame", "want of the Everflame Elixir"),
        "taken" | "taken away" => line!("message.foundry_settlements.cause_taken", "being carried off"),
        _ => return None,
    })
}

/// A dead colonist, remembered by the camp.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Memorial {
    pub name: String,
    pub died: u64,
    pub at: super::Pos,
    pub cause: String,
    pub level: u32,
    pub profession: Option<Work>,
    /// Their most notable memories.
    pub remembered: Vec<String>,
    /// What the body was left wearing: the underwear only (AP0; death strips the rest).
    #[serde(default = "super::apparel::Apparel::starting")]
    pub apparel: super::apparel::Apparel,
    /// The grave they were laid in, once a hauler buried the body (B-corpses).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub buried: Option<super::Pos>,
    /// Game tick when the colonist was brought back by a revival serum, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revived: Option<u64>,
    /// The burial already called for its one funeral.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub funeral: bool,
}

/// Whether a colonist is drawn as a woman: the camp's own names say so; any other name (a traveller's)
/// goes by its id.
pub fn female(name: &str, uuid: u128) -> bool {
    const WOMEN: [&str; 14] = ["Ada", "Cora", "Esme", "Greta", "Iris", "Kit", "Lena", "Nell", "Pia", "Rhea", "Tess", "Vera", "Wren", "Yara"];
    const MEN: [&str; 10] = ["Bram", "Dov", "Finn", "Hale", "Jory", "Milo", "Otto", "Quill", "Sol", "Ulf"];
    if WOMEN.contains(&name) {
        true
    } else if MEN.contains(&name) {
        false
    } else {
        uuid % 2 == 0
    }
}

/// The first line of `/foundry colonist`: who they are, their job, mood and traits.
pub fn sheet_head(c: &super::camp::Colonist, job: Line) -> Line {
    let mood = super::line::signed(&c.mood.to_string());
    let traits = Line::joined(c.traits.iter().map(|t| t.name_line()).collect(), ", ");
    crate::line!("message.foundry_settlements.sheet_head", "%s - level %s %s - %s (%s) - traits: %s", &c.name, c.level().to_string(), job, mood_line(c.mood), mood, traits)
}

#[cfg(test)]
mod bond_tests {
    use super::*;
    use crate::core::thoughts::DAY;

    #[test]
    fn old_saves_load_without_causes() {
        let b: Bonds = serde_json::from_str(r#"{"colonists":{"2":5},"players":{}}"#).unwrap();
        assert!(b.causes.is_empty());
        assert_eq!(b.colonist(2), 5);
    }

    #[test]
    fn causes_are_capped_and_expire() {
        let mut b = Bonds::default();
        b.adjust_colonist(2, 50);
        for k in [CauseKind::Worked, CauseKind::Meal, CauseKind::Visit, CauseKind::Care, CauseKind::Meal] {
            b.note(2, k, 0);
        }
        let kinds: Vec<CauseKind> = b.causes[&2].iter().map(|c| c.kind).collect();
        assert_eq!(kinds, [CauseKind::Visit, CauseKind::Care, CauseKind::Meal]);
        b.settle((CAUSE_DAYS + 1) * DAY, |_| false);
        assert!(b.causes.is_empty());
    }

    #[test]
    fn quiet_bonds_fade_but_kin_and_recent_ones_stay() {
        let mut b = Bonds::default();
        for id in [1, 2, 3] {
            b.adjust_colonist(id, 1);
        }
        b.note(3, CauseKind::Worked, 10 * DAY);
        b.settle(10 * DAY, |id| id == 2);
        assert_eq!(b.colonists.keys().copied().collect::<Vec<_>>(), [2, 3]);
        assert_eq!((b.colonist(2), b.colonist(3)), (1, 1));
    }

    #[test]
    fn the_weakest_bonds_are_dropped_past_the_cap() {
        let mut b = Bonds::default();
        for id in 0..BOND_CAP as u32 + 6 {
            b.adjust_colonist(id, 10 + id as i32);
            b.note(id, CauseKind::Worked, 0);
        }
        b.settle(0, |id| id == 0);
        assert_eq!(b.colonists.len(), BOND_CAP);
        assert_eq!(b.causes.len(), BOND_CAP);
        assert!(b.colonists.contains_key(&0), "kin survive the cap");
        assert!(!b.colonists.contains_key(&1));
    }
}
