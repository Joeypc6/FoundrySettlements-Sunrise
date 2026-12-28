//! #85: the battle of a PvP raid: preparation, the march on the stores, the fight, and what each side sees of it.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use super::body::Rng;
use super::camp::{Camp, Colonist, Task, TaskKind, block_of};
use super::claims::Claim;
use super::damage::Cause as Wreck;
use super::fire::{self, Cause as Blaze};
use super::jobs::{Action, JobKey, Stage};
use super::pvp::{self, PvpPhase};
use super::raid_move::{self, Action as Unstick, DOOR_TICKS, STUCK_EVERY, STUCK_MOVE};
use super::raid_run;
use super::raids::{self, Bar};
use super::{ColonistId, Creature, Pos, Vec3, Work, World, raid_fire_units};
use crate::line;

/// How long a fighter has to hold the stores before the party has sacked them.
pub const SACK_TICKS: u64 = 600;
const SACK_REACH: f64 = 3.5;
/// How often, and how many blocks round an attacker, the doors it must not open are told to the world.
const LEAVE_EVERY: u64 = 5;
const LEAVE_REACH: i32 = 4;
/// How close a defender must be for a marching fighter to turn on it.
const FIGHT_REACH: f64 = 16.0;
/// The same while the party still waits to march.
const CORNERED: f64 = 4.0;
const WAYPOINT: f64 = 20.0;
const HORN: &str = "foundry_settlements:raid.raid_alert";
/// Colony badge colours, as chat colour names.
const COLOURS: [&str; 12] = [
    "red",
    "gold",
    "yellow",
    "green",
    "aqua",
    "blue",
    "light_purple",
    "dark_red",
    "dark_green",
    "dark_aqua",
    "dark_blue",
    "dark_purple",
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Battle {
    /// When the party arrived.
    pub started: u64,
    /// The preparation window ends here, or earlier at the first blow.
    pub ready_at: u64,
    /// The party's size on arrival.
    pub initial: u32,
    pub engaged: bool,
    /// Since when a fighter has held the stores.
    pub breach_since: Option<u64>,
    /// The party sacked the stores: only a won battle takes anything.
    pub won: bool,
}

impl Battle {
    pub fn arrive(now: u64, party: usize, approach: Pos, heart: Pos) -> Battle {
        Battle {
            started: now,
            ready_at: now.saturating_add(raid_run::preparation(approach, heart)),
            initial: party as u32,
            ..Battle::default()
        }
    }

    pub fn preparing(&self, now: u64) -> bool {
        !self.engaged && now < self.ready_at
    }
}

/// What the attacking colony's tick is told about the colony it fights.
#[derive(Clone, Debug, Default)]
pub struct Assault {
    /// The defenders able to fight.
    pub foes: Vec<u128>,
    /// The defending colony's own players, who fight beside its guards.
    pub players: Vec<u128>,
    /// Where a stuck party member walks round to, by its uuid.
    pub detours: HashMap<u128, Pos>,
    pub stores: Vec<Pos>,
}

/// What the defending colony's tick is told about the party fighting it.
#[derive(Clone, Debug, Default)]
pub struct Siege {
    pub from: String,
    /// The attackers still standing.
    pub party: Vec<u128>,
    pub initial: u32,
    pub started: u64,
    pub preparing: bool,
    pub approach: Pos,
}

/// Unsaved: what the defending colony remembers of the fight under way.
#[derive(Clone, Debug, Default)]
pub struct SiegeRt {
    bar: Option<(Pos, u64)>,
    marching: bool,
    doors: HashMap<u128, (Pos, u32)>,
    torches: HashMap<u128, (Option<(Pos, u64)>, u64)>,
    stuck: HashMap<u128, Stuck>,
}

/// The mob raid's stuck check, kept for one party member.
#[derive(Clone, Copy, Debug)]
struct Stuck {
    since: u64,
    from: Vec3,
    best: f64,
    level: u8,
    turns: u8,
    detour: Option<Pos>,
}

impl SiegeRt {
    fn detours(&self) -> HashMap<u128, Pos> {
        self.stuck
            .iter()
            .filter_map(|(&uuid, s)| Some((uuid, s.detour?)))
            .collect()
    }
}

/// The mob raid's end condition: nobody, or under a tenth of the party, still stands.
pub(super) fn beaten(camp: &Camp) -> bool {
    let Some(raid) = camp
        .pvp
        .outgoing
        .as_ref()
        .filter(|r| r.phase == PvpPhase::Arrived && r.landed)
    else {
        return false;
    };
    let standing = standing(camp, &raid.party).count();
    let initial = if raid.battle.initial == 0 {
        raid.party.len()
    } else {
        raid.battle.initial as usize
    };
    standing == 0 || standing < initial / 10
}

/// The party members on their feet.
fn standing<'a>(camp: &'a Camp, party: &'a [ColonistId]) -> impl Iterator<Item = &'a Colonist> {
    party
        .iter()
        .filter(move |&&id| !camp.colonist_downed(id))
        .filter_map(move |&id| camp.index(id).map(|i| &camp.colonists[i]))
}

/// The colonists of `camp` who fight off a party: guards and the drafted, on their feet at home.
fn defenders(camp: &Camp, now: u64) -> Vec<u128> {
    (0..camp.colonists.len())
        .filter(|&i| {
            let c = &camp.colonists[i];
            (c.hired == Some(Work::Guard) || c.drafted)
                && c.prisoner.is_none()
                && !c.is_child(now)
                && !camp.colonist_downed(c.id)
                && !camp.colonist_away_on_pvp(i)
                && !camp.colonist_away_on_caravan(i)
        })
        .map(|i| camp.colonists[i].uuid)
        .collect()
}

/// The players of `camp`'s own: its owner, officers and friends.
fn members(camp: &Camp) -> impl Iterator<Item = u128> + '_ {
    std::iter::once(camp.owner)
        .chain(camp.permissions.players.iter().map(|&(p, _)| p))
        .filter(|&p| camp.permissions.is_member(p, camp.owner))
}

/// The part that spans colonies, run by the world tick: tells both sides who they fight.
pub(super) fn brief(camps: &mut [Camp], now: u64) {
    for camp in camps.iter_mut() {
        camp.rt.pvp.assault = None;
        camp.rt.pvp.siege = None;
    }
    for a in 0..camps.len() {
        let Some(raid) = camps[a]
            .pvp
            .outgoing
            .as_ref()
            .filter(|r| r.phase == PvpPhase::Arrived)
        else {
            continue;
        };
        let Some(d) = camps.iter().position(|c| pvp::is_target(c, raid)) else {
            continue;
        };
        let landed = raid.landed;
        let siege = Siege {
            from: camps[a].name.clone(),
            party: standing(&camps[a], &raid.party).map(|c| c.uuid).collect(),
            initial: raid.battle.initial.max(1),
            started: raid.battle.started,
            preparing: raid.battle.preparing(now),
            approach: raid.approach,
        };
        let heart = pvp::heart(&camps[d]);
        let stores = if camps[d].rt.stockpiles.is_empty() {
            vec![heart]
        } else {
            camps[d].rt.stockpiles.clone()
        };
        let assault = Assault {
            foes: defenders(&camps[d], now),
            players: members(&camps[d])
                .filter(|&p| !camps[a].permissions.is_member(p, camps[a].owner))
                .collect(),
            detours: camps[d].rt.pvp.battle.detours(),
            stores,
        };
        if landed {
            camps[d].rt.pvp.siege = Some(siege);
        }
        camps[a].rt.pvp.assault = Some(assault);
    }
}

fn flat(a: Vec3, b: Pos) -> f64 {
    (a[0] - f64::from(b[0]) - 0.5).hypot(a[2] - f64::from(b[2]) - 0.5)
}

fn nearest_store(stores: &[Pos], from: Vec3) -> Option<Pos> {
    stores
        .iter()
        .copied()
        .min_by(|a, b| flat(from, *a).total_cmp(&flat(from, *b)))
}

/// Reads where the attacked colony's fighters are, for the party's own colonists to reach.
pub(super) fn sight(camp: &mut Camp, w: &dyn World) {
    let Some(assault) = &camp.rt.pvp.assault else {
        camp.rt.pvp.foes.clear();
        return;
    };
    let colonists = assault.foes.iter().filter_map(|&u| w.raider_creature(u));
    let players = assault.players.iter().filter_map(|&p| w.player_foe(p));
    let foes = colonists.chain(players).collect();
    camp.rt.pvp.foes = foes;
}

/// The next place to walk to on the way to `to`, at most [`WAYPOINT`] ahead.
fn waypoint(w: &dyn World, pos: Vec3, to: Pos) -> Pos {
    let far = flat(pos, to);
    if far <= WAYPOINT + 4.0 {
        return to;
    }
    let here = block_of(pos);
    let along = |a: i32, b: i32| a + (f64::from(b - a) * WAYPOINT / far).round() as i32;
    let part = [
        along(here[0], to[0]),
        along(here[1], to[1]),
        along(here[2], to[2]),
    ];
    raids::floor_near(w, part, 2, 16).unwrap_or(part)
}

/// Walks member `i` toward `to` and stands there, keeping a leg already under way; a `detour` is walked to as it is.
fn march(
    camp: &mut Camp,
    i: usize,
    w: &mut dyn World,
    pos: Vec3,
    to: Pos,
    detour: bool,
    now: u64,
) {
    let under_way = camp.colonists[i]
        .task
        .as_ref()
        .filter(|t| t.kind == TaskKind::Draft)
        .and_then(|t| t.stages.front())
        .is_some_and(|s| {
            s.at == to
                || (!detour
                    && flat(pos, s.at) > 2.0
                    && flat(pos, s.at) <= WAYPOINT + 8.0
                    && flat(center(s.at), to) < flat(pos, to))
        });
    if !under_way {
        let at = if detour { to } else { waypoint(w, pos, to) };
        camp.abort(i);
        camp.colonists[i].task = Some(Task::new(
            TaskKind::Draft,
            vec![Stage::new(at, Action::Hold)],
            vec![],
            now,
        ));
    }
    camp.run_stage(i, w, pos, now);
}

fn center(p: Pos) -> Vec3 {
    [
        f64::from(p[0]) + 0.5,
        f64::from(p[1]),
        f64::from(p[2]) + 0.5,
    ]
}

/// The tick of party member `i`, in place of the colony's own work.
pub(super) fn step(camp: &mut Camp, i: usize, w: &mut dyn World, now: u64) {
    camp.colonists[i].status = line!("status.foundry_settlements.on_pvp_raid", "On a colony raid");
    let Some(raid) = camp
        .pvp
        .outgoing
        .as_ref()
        .filter(|r| r.landed && r.phase != PvpPhase::Marching)
    else {
        return;
    };
    let (phase, approach, preparing) = (raid.phase, raid.approach, raid.battle.preparing(now));
    let id = camp.colonists[i].id;
    if camp.colonist_downed(id) {
        return;
    }
    let Some(pos) = w.colonist_pos(id) else {
        camp.abort(i);
        return;
    };
    if phase == PvpPhase::Arrived {
        let fighting = match camp.colonists[i].task.as_ref().map(|t| &t.kind) {
            Some(TaskKind::Job(JobKey::Defend { target })) => {
                camp.rt.pvp.foes.iter().any(|f| f.handle == *target)
            }
            _ => false,
        };
        if !fighting {
            let reach = if preparing { CORNERED } else { FIGHT_REACH };
            let near = |c: &&Creature| (0..3).map(|k| (c.pos[k] - pos[k]).powi(2)).sum::<f64>();
            let foe = camp
                .rt
                .pvp
                .foes
                .iter()
                .filter(|c| near(c) <= reach * reach)
                .min_by(|a, b| near(a).total_cmp(&near(b)))
                .cloned();
            if let Some(foe) = foe {
                camp.engage(i, &foe, now);
                if let Some(raid) = camp.pvp.outgoing.as_mut() {
                    raid.battle.engaged = true;
                }
            }
        }
        if matches!(
            camp.colonists[i].task.as_ref().map(|t| &t.kind),
            Some(TaskKind::Job(JobKey::Defend { .. }))
        ) {
            camp.run_stage(i, w, pos, now);
            camp.colonists[i].status =
                line!("status.foundry_settlements.on_pvp_raid", "On a colony raid");
            return;
        }
    }
    let store = camp
        .rt
        .pvp
        .assault
        .as_ref()
        .and_then(|a| nearest_store(&a.stores, pos))
        .filter(|_| phase == PvpPhase::Arrived && !preparing);
    let (goal, up) = store.map_or((approach, 16), |s| (s, 3));
    let uuid = camp.colonists[i].uuid;
    let detour = camp
        .rt
        .pvp
        .assault
        .as_ref()
        .and_then(|a| a.detours.get(&uuid).copied())
        .filter(|_| phase == PvpPhase::Arrived);
    let to = detour.unwrap_or_else(|| raids::floor_near(w, goal, 2, up).unwrap_or(goal));
    march(camp, i, w, pos, to, detour.is_some(), now);
    camp.colonists[i].status = line!("status.foundry_settlements.on_pvp_raid", "On a colony raid");
}

/// A blow landed on a party member: the waiting is over.
pub(super) fn struck(camp: &mut Camp, i: usize) {
    if camp.colonist_away_on_pvp(i) {
        if let Some(raid) = camp
            .pvp
            .outgoing
            .as_mut()
            .filter(|r| r.phase == PvpPhase::Arrived && r.landed)
        {
            raid.battle.engaged = true;
        }
    }
}

/// The attacking colony's part: whether the stores are sacked, and leaving a peaceful world.
pub(super) fn assault_tick(camp: &mut Camp, w: &mut dyn World) {
    let now = w.time();
    let Some(raid) = camp
        .pvp
        .outgoing
        .as_ref()
        .filter(|r| r.phase != PvpPhase::Returning)
    else {
        return;
    };
    if w.peaceful() {
        if let Some(raid) = camp.pvp.outgoing.as_mut() {
            pvp::turn_back(raid, now);
        }
        camp.rt.jail.notes.push(line!(
            "message.foundry_settlements.pvp_peaceful",
            "The world is peaceful: your raid party is heading home."
        ));
        return;
    }
    if raid.phase != PvpPhase::Arrived
        || !raid.landed
        || raid.battle.won
        || raid.battle.preparing(now)
    {
        return;
    }
    let Some(assault) = &camp.rt.pvp.assault else {
        return;
    };
    let holding = standing(camp, &raid.party)
        .filter_map(|c| w.colonist_pos(c.id))
        .any(|p| {
            assault
                .stores
                .iter()
                .any(|&s| flat(p, s) <= SACK_REACH && (p[1] - f64::from(s[1])).abs() <= 3.0)
        });
    let Some(raid) = camp.pvp.outgoing.as_mut() else {
        return;
    };
    if holding {
        let since = *raid.battle.breach_since.get_or_insert(now);
        raid.battle.won = now.saturating_sub(since) >= SACK_TICKS;
    } else {
        raid.battle.breach_since = None;
    }
}

/// The defending colony's part: the bar and horn, and the doors, walls and fires the party works on.
pub(super) fn siege_tick(camp: &mut Camp, w: &mut dyn World) {
    let Some(siege) = camp.rt.pvp.siege.clone() else {
        if let Some(key) = camp.rt.pvp.battle.bar.take() {
            w.raid_bar_remove(key);
        }
        camp.rt.pvp.battle = SiegeRt::default();
        raid_run::put_back(w, &mut camp.pvp.camp_fires);
        return;
    };
    let now = w.time();
    if siege.preparing && camp.pvp.camp_fires.is_empty() {
        let at = raids::floor_near(w, siege.approach, 2, 16).unwrap_or(siege.approach);
        let mut rng = Rng::new(siege.started ^ (at[0] as u64).rotate_left(21) ^ at[2] as u64);
        camp.pvp.camp_fires = raid_run::light_fires(w, at, siege.initial, &mut rng).1;
    }
    let mut rt = std::mem::take(&mut camp.rt.pvp.battle);
    let key = (camp.center, siege.started);
    if rt.bar != Some(key) || now % 20 == 0 {
        let heart = pvp::heart(camp);
        w.raid_bar(&Bar {
            key,
            title: line!(
                "raid.foundry_settlements.pvp_bar",
                "Raiders of %s - %s",
                siege.from.clone(),
                raid_run::direction(heart, siege.approach)
            ),
            progress: (siege.party.len() as f32 / siege.initial.max(1) as f32).min(1.0),
            players: raid_run::receivers(camp),
        });
        rt.bar = Some(key);
    }
    if !siege.preparing {
        if !rt.marching {
            rt.marching = true;
            camp.rt.jail.notes.push(line!(
                "message.foundry_settlements.pvp_marching_in",
                "The raiders of %s are attacking!",
                siege.from.clone()
            ));
            w.raid_sound(&raid_run::receivers(camp), HORN);
        }
        breach(camp, w, &mut rt, &siege);
        burn(camp, w, &mut rt, &siege);
    }
    camp.rt.pvp.battle = rt;
}

/// Closed doors in a raider's way break as under a mob raid; one that cannot get on climbs the raid's stuck ladder.
fn breach(camp: &mut Camp, w: &mut dyn World, rt: &mut SiegeRt, siege: &Siege) {
    let now = w.time();
    let settings = camp.rt.raid_settings;
    let claim = Claim::of(camp);
    let stores = if camp.rt.stockpiles.is_empty() {
        vec![pvp::heart(camp)]
    } else {
        camp.rt.stockpiles.clone()
    };
    let breaks_doors = settings.break_doors && w.difficulty_id() >= 2;
    let mut fighters: Vec<Vec3> = camp
        .colonists
        .iter()
        .filter(|c| c.hired == Some(Work::Guard) || c.drafted)
        .filter_map(|c| w.colonist_pos(c.id))
        .collect();
    fighters.extend(members(camp).filter_map(|p| w.player_foe(p)).map(|c| c.pos));
    for &uuid in &siege.party {
        let Some(at) = w.raider_pos(uuid) else {
            continue;
        };
        let Some(goal) = nearest_store(&stores, at) else {
            continue;
        };
        // An attacker's walk opens doors on its way like any colonist's: not the ones it is to break.
        if breaks_doors && now % LEAVE_EVERY == 0 {
            let shut: Vec<Pos> = raid_move::shut_doors_near(w, at, LEAVE_REACH)
                .filter(|&d| claim.holds(d) && !raid_move::spared(camp, w, d))
                .collect();
            for door in shut {
                w.raider_leaves_shut(uuid, door);
            }
        }
        let door = raid_move::door_ahead(w, at, center(goal))
            .filter(|&p| breaks_doors && claim.holds(p) && !raid_move::spared(camp, w, p));
        match door {
            Some(door) => {
                let entry = rt.doors.entry(uuid).or_insert((door, 0));
                if entry.0 != door {
                    *entry = (door, 0);
                }
                let chance = raid_move::door_chance(
                    w.hardness(door).unwrap_or(0.0),
                    siege.party.len() as u32,
                );
                if Rng::new(now ^ (uuid as u64).rotate_left(17) ^ 0x5056_5044).next_u64()
                    % u64::from(chance)
                    == 0
                {
                    entry.1 += 1;
                }
                if entry.1 >= DOOR_TICKS {
                    rt.doors.remove(&uuid);
                    wreck(camp, w, door, false);
                }
            }
            None => {
                rt.doors.remove(&uuid);
            }
        }
        let stuck = rt.stuck.entry(uuid).or_insert(Stuck {
            since: now,
            from: at,
            best: f64::MAX,
            level: 0,
            turns: 0,
            detour: None,
        });
        if now < stuck.since.saturating_add(STUCK_EVERY) {
            continue;
        }
        let from = std::mem::replace(&mut stuck.from, at);
        stuck.since = now;
        stuck.detour = None;
        let fighting = fighters
            .iter()
            .any(|p| (p[0] - at[0]).hypot(p[2] - at[2]) <= CORNERED);
        let left = flat(at, goal);
        if rt.doors.contains_key(&uuid) || fighting || left <= 5.0 {
            stuck.level = 0;
            continue;
        }
        if left <= stuck.best - STUCK_MOVE {
            if stuck.best < f64::MAX {
                stuck.level = 0;
            }
            stuck.best = left;
        }
        let moved = (0..3).map(|k| (at[k] - from[k]).powi(2)).sum::<f64>().sqrt();
        if moved >= STUCK_MOVE {
            continue;
        }
        let seed = now ^ (uuid as u64).rotate_left(29) ^ 0x5056_5053;
        unstick(camp, w, &claim, stuck, at, center(goal), seed);
    }
}

/// One rung of the mob raid's stuck ladder (RAIDS 3.4); the last one only breaks further, no colonist is hurt.
fn unstick(
    camp: &mut Camp,
    w: &mut dyn World,
    claim: &Claim,
    stuck: &mut Stuck,
    at: Vec3,
    aim: Vec3,
    seed: u64,
) {
    let mut rng = Rng::new(seed);
    let (here, d) = (block_of(at), raid_move::heading(at, aim));
    let action = raid_move::stuck_action(stuck.level, rng.f32(), rng.f32());
    stuck.level = raid_move::next_level(stuck.level, rng.next_u64() % 6 == 0);
    match action {
        // The colonist's own walk asks for new paths.
        Unstick::Repath | Unstick::Wait => {}
        Unstick::Sideways => {
            stuck.turns = (stuck.turns + 1) % 4;
            let side = (0..stuck.turns).fold(d, |d, _| raid_move::clockwise(d));
            let out = 20 + (rng.next_u64() % 20) as i32;
            let far = raid_move::offset(here, side, out, 0);
            stuck.detour = Some(raids::floor_near(w, far, 3, 8).unwrap_or(far));
        }
        Unstick::Ladders | Unstick::Bridge => {
            // Kept with the camp fires: all of it goes when the party leaves.
            let mut placed = std::mem::take(&mut camp.pvp.camp_fires);
            if action == Unstick::Ladders {
                raid_move::ladders(camp, w, &mut placed, here, d);
            } else {
                raid_move::bridge(camp, w, &mut placed, here, d);
            }
            camp.pvp.camp_fires = placed;
        }
        Unstick::Break | Unstick::Desperate => {
            if !camp.rt.raid_settings.break_blocks {
                return;
            }
            let (steps, top) = match action {
                Unstick::Desperate => (6, 1),
                _ => (1, if aim[1] - at[1] >= 2.0 { 2 } else { 1 }),
            };
            for s in 1..=steps {
                for h in 0..=top {
                    let p = raid_move::offset(here, d, s, h);
                    if claim.holds(p) && !raid_move::spared(camp, w, p) {
                        wreck(camp, w, p, true);
                    }
                }
            }
        }
    }
}

fn wreck(camp: &mut Camp, w: &mut dyn World, p: Pos, drop: bool) {
    camp.damage(w, p, Wreck::Raider);
    if w.raider_break(p, drop) {
        camp.add_filth(w, p, super::filth::Kind::Rubble, raid_move::BREAK_RUBBLE);
    }
}

/// With `pvp_allow_arson`, one raider in five sets fire to the walls it stands by.
fn burn(camp: &mut Camp, w: &mut dyn World, rt: &mut SiegeRt, siege: &Siege) {
    if !camp.rt.rules.pvp_allow_arson {
        return;
    }
    let now = w.time();
    let claim = Claim::of(camp);
    for &uuid in siege
        .party
        .iter()
        .step_by(fire::raider::TORCH_ONE_IN as usize)
    {
        let Some(at) = w.raider_pos(uuid) else {
            continue;
        };
        let feet = block_of(at);
        let (working, rest) = rt.torches.get(&uuid).copied().unwrap_or((None, 0));
        let next = match working {
            Some((wall, since)) => {
                let valid = raid_fire_units::in_torch_reach(feet, wall)
                    && claim.holds(wall)
                    && camp.fires.at(wall).is_none()
                    && !camp.fires.foamed(wall, now)
                    && camp.flam_at(w, wall) > 0.0;
                if !valid {
                    (None, rest)
                } else if now >= since.saturating_add(u64::from(fire::raider::TORCH_TICKS)) {
                    if Rng::new(now ^ uuid as u64 ^ 0x544F_5243).chance(fire::raider::TORCH_CHANCE)
                    {
                        camp.ignite_at(w, wall, fire::raider::TORCH_SIZE, Blaze::Rival);
                    }
                    (None, now.saturating_add(raid_fire_units::TORCH_COOLDOWN))
                } else {
                    (working, rest)
                }
            }
            None if now >= rest => (
                raid_fire_units::adjacent_wall(camp, w, &claim, feet, now).map(|wall| (wall, now)),
                rest,
            ),
            None => (None, rest),
        };
        rt.torches.insert(uuid, next);
    }
}

impl Camp {
    /// A mob raid or another colony's party is at the colony.
    pub(crate) fn under_attack(&self) -> bool {
        self.raids.active.is_some() || self.rt.pvp.siege.is_some()
    }

    /// The home badge a party member at another colony wears: the colony's name and colour.
    pub fn pvp_badge(&self, c: &Colonist) -> Option<(String, &'static str)> {
        self.pvp
            .outgoing
            .as_ref()
            .filter(|r| r.landed && r.party.contains(&c.id))?;
        let mix = self
            .name
            .bytes()
            .fold(self.owner as u64 ^ (self.owner >> 64) as u64, |h, b| {
                h.wrapping_mul(0x100_0000_01B3) ^ u64::from(b)
            });
        Some((
            self.name.clone(),
            COLOURS[(mix % COLOURS.len() as u64) as usize],
        ))
    }
}
