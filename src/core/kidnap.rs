//! RAIDS R6: kidnapping, the one-day ransom and kidnapped thoughts (`KIDNAP.md` 0.1).

use super::camp::{Camp, Colonist};
use super::death_thoughts::MY_RIVAL_LOST;
use super::downed_fate::{self, DAY, KIDNAP_DEMAND_AFTER, Kidnapped};
use super::factions::FactionKind;
use super::line::Line;
use super::people::{self, Standing, Trait};
use super::raid_ai::{self, KIDNAP_SEEK};
use super::raid_fate;
use super::raid_run;
use super::raids::{Culture, Phase};
use super::thoughts::ThoughtDef;
use super::traders::{self, EMERALD};
use super::{ColonistId, Pos, Slot, Vec3, World};
use crate::line;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// How often kidnappers look for a target or advance ransom deadlines.
const STEP: u64 = 20;
const CARRY_SPEED: f64 = 1.2;
const APPROACH_SPEED: f64 = 1.2;

/// How long a ransom demand stays open once made (one in-game day).
pub const DEMAND_OPEN: u64 = DAY;
/// The non-friend kidnapped thought caps at six days while held.
pub const COLONIST_THOUGHT_CAP: u64 = 6 * DAY;
/// Span of the "while held" kidnapped thoughts before the social pass refreshes them.
const HELD_SPAN: u64 = 2 * DAY;

const fn def(key: &'static str, lang: &'static str, en: &'static str, raw: i32, days: u64, nullified_by: &'static [Trait]) -> ThoughtDef {
    ThoughtDef { key, lang, en, raw, span: days * DAY, stack_limit: 5, stack_mult: 0.75, nullified_by }
}

pub const KIDNAPPED_COLONIST: ThoughtDef = def("kidnapped_colonist", "thought.foundry_settlements.kidnapped_colonist", "Colonist kidnapped", -3, 2, &[Trait::Psychopath]);
pub const KIDNAPPED_FRIEND: ThoughtDef = def("kidnapped_friend", "thought.foundry_settlements.kidnapped_friend", "My friend was kidnapped", -8, 2, &[Trait::Psychopath]);
pub const HOME_COLONIST: ThoughtDef = def("home_colonist", "thought.foundry_settlements.home_colonist", "Kidnapped colonist came home", 4, 6, &[Trait::Psychopath]);
pub const HOME_FRIEND: ThoughtDef = def("home_friend", "thought.foundry_settlements.home_friend", "My friend came home", 10, 6, &[Trait::Psychopath]);

pub const THOUGHT_DEFS: [&ThoughtDef; 4] = [&KIDNAPPED_COLONIST, &KIDNAPPED_FRIEND, &HOME_COLONIST, &HOME_FRIEND];

const TAKEN_KEYS: [&str; 5] = ["kidnapped_colonist", "kidnapped_friend", "kidnapped_family", "kidnapped_lover", "my_rival_lost"];

pub const FLAG_DEMAND_MADE: u8 = 1 << 0;
pub const FLAG_RUMOUR_USED: u8 = 1 << 1;
pub const FLAG_OUTPOST_RESCUE: u8 = 1 << 2;
pub const FLAG_ESCAPED: u8 = 1 << 3;
pub const FLAG_DEATH_NEWS_ROLLED: u8 = 1 << 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DeathCause {
    Wounds,
    Executed,
    Walked,
    Outpost,
    Raid,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum CaptiveState {
    #[default]
    Held,
    Escorted { player: u128 },
    Escaping { arrives: u32, safe: bool },
    Turned { raids: u8 },
    Betrayed { entity: u128 },
    Dead { cause: DeathCause },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum NewsKind {
    #[default]
    Alive,
    Unknown,
    Dead,
    Joined,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct News {
    pub what: NewsKind,
    pub hour: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Demand {
    pub amount: u32,
    pub until: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rumour {
    pub due: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reveal {
    pub pos: Pos,
    pub until: u32,
    pub named: bool,
    pub guards: u8,
    pub built: bool,
    pub sleeper: bool,
    pub spied: bool,
}

#[derive(Deserialize)]
struct RawKidnappedRecord {
    info: Kidnapped,
    colonist: Colonist,
    #[serde(default)]
    look: u128,
    #[serde(default)]
    state: CaptiveState,
    #[serde(default)]
    state_hour: u32,
    #[serde(default)]
    hours: u32,
    #[serde(default)]
    rem: u16,
    #[serde(default)]
    done: u32,
    #[serde(default)]
    seen_at: Option<u64>,
    #[serde(default)]
    news: News,
    #[serde(default)]
    demand: Option<Demand>,
    #[serde(default)]
    rumour: Option<Rumour>,
    #[serde(default)]
    reveal: Option<Reveal>,
    #[serde(default)]
    flags: u8,
}

/// A colonist carried off (saved on the camp): the captors' demand and the colonist's own record.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(from = "RawKidnappedRecord")]
pub struct KidnappedRecord {
    pub info: Kidnapped,
    pub colonist: Colonist,
    pub look: u128,
    pub state: CaptiveState,
    pub state_hour: u32,
    pub hours: u32,
    pub rem: u16,
    pub done: u32,
    pub seen_at: u64,
    pub news: News,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub demand: Option<Demand>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rumour: Option<Rumour>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reveal: Option<Reveal>,
    pub flags: u8,
}

// Migrates R6 saves on load so `look`, `seen_at`, and any already-made demand start valid.
impl From<RawKidnappedRecord> for KidnappedRecord {
    fn from(raw: RawKidnappedRecord) -> Self {
        let look = if raw.look != 0 { raw.look } else { raw.colonist.look_id() };
        let seen_at = raw.seen_at.unwrap_or(raw.info.since);
        let mut flags = raw.flags;
        let mut demand = raw.demand;
        if raw.info.demanded && demand.is_none() && (flags & FLAG_DEMAND_MADE) == 0 {
            demand = Some(Demand { amount: raw.info.ransom, until: raw.hours.saturating_add(24) });
            flags |= FLAG_DEMAND_MADE;
        }
        KidnappedRecord {
            info: raw.info,
            colonist: raw.colonist,
            look,
            state: raw.state,
            state_hour: raw.state_hour,
            hours: raw.hours,
            rem: raw.rem,
            done: raw.done,
            seen_at,
            news: raw.news,
            demand,
            rumour: raw.rumour,
            reveal: raw.reveal,
            flags,
        }
    }
}

impl KidnappedRecord {
    pub fn new(info: Kidnapped, colonist: Colonist, look: u128, now: u64) -> KidnappedRecord {
        KidnappedRecord {
            info,
            colonist,
            look,
            state: CaptiveState::Held,
            state_hour: 0,
            hours: 0,
            rem: 0,
            done: 0,
            seen_at: now,
            news: News { what: NewsKind::Alive, hour: 0 },
            demand: None,
            rumour: None,
            reveal: None,
            flags: 0,
        }
    }
}

/// An active carry in progress during a raid (runtime only).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Carry {
    pub carrier: u128,
    pub captive: ColonistId,
    pub exit: Pos,
    pub pickup: Pos,
    pub by_kind: String,
}

/// Runtime kidnapping state held on [`Camp::rt`].
#[derive(Clone, Debug, Default)]
pub struct KidnapRt {
    pub carrying: Vec<Carry>,
    pub seeking: BTreeSet<u128>,
    pub expired_noted: BTreeSet<u32>,
}

/// Maps a raid culture to its default captor faction when a raid carries no faction id.
pub fn faction_for_culture(culture: Culture) -> u8 {
    match culture {
        Culture::Pirate => FactionKind::Pirates.slot(),
        Culture::Amazon => FactionKind::FierceTribe.slot(),
        Culture::Barbarian => FactionKind::Barbarians.slot(),
        Culture::Egyptian => FactionKind::DesertRaiders.slot(),
        Culture::Norsemen => FactionKind::Norsemen.slot(),
    }
}

/// Whether the one-day ransom demand for `record` is currently open.
pub fn demand_open(record: &KidnappedRecord, now: u64) -> bool {
    record.info.demanded && now < record.info.since.saturating_add(KIDNAP_DEMAND_AFTER + DEMAND_OPEN)
}

/// Whether `carrier` is currently carrying off a colonist.
pub fn is_carrying(camp: &Camp, carrier: u128) -> bool {
    camp.rt.kidnap.carrying.iter().any(|c| c.carrier == carrier)
}

/// Whether `raider` is busy seeking or carrying a captive (R3 leaves its walk target alone).
pub fn busy(camp: &Camp, raider: u128) -> bool {
    is_carrying(camp, raider) || camp.rt.kidnap.seeking.contains(&raider)
}

/// Whether colonist `id` is currently carried by a raider.
pub fn is_captive(camp: &Camp, id: ColonistId) -> bool {
    camp.rt.kidnap.carrying.iter().any(|c| c.captive == id)
}

fn block_of(p: Vec3) -> Pos {
    [p[0].floor() as i32, p[1].floor() as i32, p[2].floor() as i32]
}

fn centre(p: Pos) -> Vec3 {
    [f64::from(p[0]) + 0.5, f64::from(p[1]), f64::from(p[2]) + 0.5]
}

fn flat(a: Vec3, b: Vec3) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

fn dist(a: Vec3, b: Vec3) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

pub(crate) fn faction_title(camp: &Camp, faction: u8) -> Line {
    if let Some(f) = camp.factions.get(faction) {
        if !f.name.is_empty() {
            return Line::lit(f.name.clone());
        }
    }
    FactionKind::from_id(faction).map_or_else(|| line!("raid.foundry_settlements.barbarian", "Barbarians"), FactionKind::title)
}

/// Clears transient fields on a colonist record stored in captivity (`KIDNAP.md` 1).
pub fn slim(c: &mut Colonist) {
    c.task = None;
    c.order = None;
    c.intent = None;
    c.bed = None;
    c.sickbed = None;
    c.hired = None;
    c.workplace = None;
    c.ops.clear();
    c.duty = None;
    c.thoughts = Default::default();
    c.mind.active = None;
    c.hand = None;
    c.asleep = false;
    c.sick = false;
    c.burning = None;
    c.status = Line::lit(String::new());
}

/// Applies the strongest-tie kidnapped thought (`KIDNAP.md` 4.1) to every non-prisoner observer.
pub fn on_taken(camp: &mut Camp, taken: ColonistId, now: u64) {
    let source = Some(taken.0);
    for c in &mut camp.colonists {
        if c.id == taken || c.prisoner.is_some() {
            continue;
        }
        let score = c.bonds.colonists.get(&taken.0).copied().unwrap_or(0);
        let def = match people::standing(score) {
            Standing::Friend | Standing::Friendly => &KIDNAPPED_FRIEND,
            Standing::Rival => &MY_RIVAL_LOST,
            _ => &KIDNAPPED_COLONIST,
        };
        c.thoughts.add_def(def, def.raw, now, &c.traits, source);
    }
}

/// Extends active "while held" kidnapped thoughts on the social pass before pruning (`KIDNAP.md` 4.1).
pub fn refresh_thoughts(camp: &mut Camp, now: u64) {
    if camp.kidnapped.is_empty() {
        return;
    }
    let open: Vec<(u32, u64)> = camp
        .kidnapped
        .iter()
        .filter(|r| !matches!(r.news.what, NewsKind::Dead | NewsKind::Joined))
        .map(|r| (r.info.record_id, r.info.since))
        .collect();
    for c in &mut camp.colonists {
        if c.prisoner.is_some() {
            continue;
        }
        for t in &mut c.thoughts.list {
            let Some(src) = t.source else { continue };
            let Some(&(_, since)) = open.iter().find(|(id, _)| *id == src) else { continue };
            match t.key.as_str() {
                "kidnapped_friend" => t.until = t.until.max(now + HELD_SPAN),
                "kidnapped_colonist" => {
                    let cap = since.saturating_add(COLONIST_THOUGHT_CAP);
                    if now < cap {
                        t.until = t.until.max((now + HELD_SPAN).min(cap));
                    }
                }
                _ => {}
            }
        }
    }
}

/// Removes kidnapped thoughts for `id`, gives the returnee `RESCUED`, and cheers the colony (`KIDNAP.md` 4.2).
pub fn on_home(camp: &mut Camp, id: ColonistId, now: u64) {
    let source = Some(id.0);
    for c in &mut camp.colonists {
        c.thoughts.list.retain(|t| !(t.source == source && TAKEN_KEYS.contains(&t.key.as_str())));
    }
    camp.on_colonist_rescued(id, now);
    for c in &mut camp.colonists {
        if c.id == id || c.prisoner.is_some() {
            continue;
        }
        let score = c.bonds.colonists.get(&id.0).copied().unwrap_or(0);
        let def = match people::standing(score) {
            Standing::Friend | Standing::Friendly => Some(&HOME_FRIEND),
            Standing::Rival => None,
            _ => Some(&HOME_COLONIST),
        };
        if let Some(def) = def {
            c.thoughts.add_def(def, def.raw, now, &c.traits, source);
        }
    }
}

fn free_one(camp: &mut Camp, w: &mut dyn World, captive: ColonistId) {
    w.kidnap_drop(captive);
    if let Some(i) = camp.index(captive) {
        let name = camp.colonists[i].name.clone();
        camp.rt.jail.notes.push(line!("message.foundry_settlements.captive_freed", "%s was freed.", name));
    }
}

/// Drops every carried captive where they are (called when a raid ends before raiders are discarded).
pub fn free_all(camp: &mut Camp, w: &mut dyn World) {
    let carries = std::mem::take(&mut camp.rt.kidnap.carrying);
    camp.rt.kidnap.seeking.clear();
    for carry in carries {
        free_one(camp, w, carry.captive);
    }
}

pub(crate) fn drop_belongings(camp: &mut Camp, w: &mut dyn World, id: ColonistId, at: Pos) {
    let worn: Vec<(Slot, String)> = w.equipment(id).into_iter().collect();
    for (slot, item) in worn {
        if w.equip(id, slot, None).is_err() {
            w.stock_spill(at, &item, 1);
        }
    }
    for (item, n) in w.cargo(id) {
        if n > 0 {
            w.stock_spill(at, &item, n);
        }
    }
    camp.rt.carry.remove(&id);
    if let Some(i) = camp.index(id) {
        if let Some(hp) = camp.colonists[i].hand.take() {
            w.stock_spill(at, &hp.item, 1);
        }
    }
}

fn take_captive(camp: &mut Camp, w: &mut dyn World, carry: Carry, now: u64) {
    let Some(i) = camp.index(carry.captive) else { return };
    let faction = camp
        .raids
        .active
        .as_ref()
        .map(|r| r.faction.unwrap_or_else(|| faction_for_culture(r.culture)))
        .unwrap_or_else(|| FactionKind::Barbarians.slot());
    drop_belongings(camp, w, carry.captive, carry.pickup);
    let mut saved = camp.colonists[i].clone();
    let look = saved.look_id();
    let name = saved.name.clone();
    let level = saved.level();
    slim(&mut saved);
    let info = Kidnapped {
        record_id: saved.id.0,
        name: name.clone(),
        faction,
        by_kind: carry.by_kind,
        since: now,
        ransom: downed_fate::ransom_cost(level),
        demanded: false,
    };
    camp.kidnapped.push(KidnappedRecord::new(info, saved, look, now));
    w.kidnap_drop(carry.captive);
    w.dismiss(carry.captive);
    camp.colonist_taken_at(carry.captive, now);
    camp.rt.jail.notes.push(line!("message.foundry_settlements.colonist_kidnapped", "%s was carried off by raiders!", name));
    w.raider_remove(carry.carrier);
    raid_run::drop_member(camp, carry.carrier);
    camp.raid_ai.fates.forget(carry.carrier);
    camp.raid_ai.fates.loot.retain(|l| l.carrier != carry.carrier);
}

fn follow_and_check(camp: &mut Camp, w: &mut dyn World, now: u64) {
    if camp.rt.kidnap.carrying.is_empty() {
        return;
    }
    let carries = std::mem::take(&mut camp.rt.kidnap.carrying);
    let mut kept = Vec::with_capacity(carries.len());
    for carry in carries {
        if camp.index(carry.captive).is_none() {
            continue;
        }
        if !camp.colonist_downed(carry.captive) {
            free_one(camp, w, carry.captive);
            continue;
        }
        let active_carrier = camp.raids.active.is_some()
            && raid_run::on_roster(camp, carry.carrier)
            && !camp.raid_ai.fates.is_down(carry.carrier);
        let Some(rpos) = active_carrier.then(|| w.raider_pos(carry.carrier)).flatten() else {
            free_one(camp, w, carry.captive);
            continue;
        };
        if !w.kidnap_carry(carry.carrier, carry.captive) {
            free_one(camp, w, carry.captive);
            continue;
        }
        if raid_ai::leaves_map(flat(rpos, centre(carry.exit)), flat(rpos, centre(camp.center))) {
            take_captive(camp, w, carry, now);
            continue;
        }
        if now % STEP == 0 {
            w.raider_walk(carry.carrier, carry.exit, CARRY_SPEED);
        }
        kept.push(carry);
    }
    camp.rt.kidnap.carrying = kept;
}

fn seek_and_pickup(camp: &mut Camp, w: &mut dyn World) {
    camp.rt.kidnap.seeking.clear();
    if !camp.rt.raid_settings.kidnapping {
        return;
    }
    let max_records = camp.rt.rules.captive_max_records.max(1) as usize;
    if camp.kidnapped.len() + camp.rt.kidnap.carrying.len() >= max_records {
        return;
    }
    let now = w.time();
    let Some(raid) = camp.raids.active.as_ref().filter(|r| r.phase == Phase::Raiding) else { return };
    let defenders: Vec<(ColonistId, Vec3)> = camp
        .colonists
        .iter()
        .filter(|c| c.prisoner.is_none() && !camp.colonist_downed(c.id))
        .filter_map(|c| Some((c.id, w.colonist_pos(c.id)?)))
        .collect();
    let mut targets: Vec<(ColonistId, Vec3)> = camp
        .colonists
        .iter()
        .filter(|c| {
            c.prisoner.is_none()
                && !c.is_child(now)
                && camp.colonist_downed(c.id)
                && !is_captive(camp, c.id)
                && !camp.rt.carrying.iter().any(|(p, _)| *p == c.id)
        })
        .filter_map(|c| {
            let pos = w.colonist_pos(c.id)?;
            let dists: Vec<f64> = defenders.iter().filter(|(id, _)| *id != c.id).map(|(_, dpos)| dist(pos, *dpos)).collect();
            raid_ai::kidnap_clear(&dists).then_some((c.id, pos))
        })
        .collect();
    if targets.is_empty() {
        return;
    }
    let candidates: Vec<(u128, Pos, String)> = raid
        .points
        .iter()
        .flat_map(|p| p.members.iter().map(move |m| (m.uuid, p.spawn, m.kind.clone())))
        .collect();
    for (uuid, exit, by_kind) in candidates {
        if targets.is_empty() || camp.kidnapped.len() + camp.rt.kidnap.carrying.len() >= max_records {
            break;
        }
        if camp.raid_ai.fates.is_down(uuid) || is_carrying(camp, uuid) || camp.raid_ai.fates.carrying.iter().any(|c| c.0 == uuid) {
            continue;
        }
        let h = raid_fate::handle(uuid);
        if !camp.raid_ai.groups.iter().any(|g| g.kidnappers.contains(&h)) {
            continue;
        }
        let Some(rpos) = w.raider_pos(uuid) else { continue };
        let fleeing = raid_fate::fleeing(camp, uuid);
        let best = targets
            .iter()
            .enumerate()
            .map(|(idx, (cid, pos))| (idx, *cid, *pos, dist(rpos, *pos)))
            .filter(|(_, _, _, d)| *d <= KIDNAP_SEEK)
            .min_by(|a, b| a.3.total_cmp(&b.3));
        let Some((idx, cid, cpos, d)) = best else { continue };
        if raid_ai::kidnap_reached(d) {
            if w.kidnap_carry(uuid, cid) {
                camp.rt.kidnap.carrying.push(Carry { carrier: uuid, captive: cid, exit, pickup: block_of(cpos), by_kind });
                w.raider_walk(uuid, exit, CARRY_SPEED);
                targets.remove(idx);
            }
        } else if !fleeing {
            w.raider_walk(uuid, block_of(cpos), APPROACH_SPEED);
            camp.rt.kidnap.seeking.insert(uuid);
        }
    }
}

fn ransom_pass(camp: &mut Camp, now: u64) {
    let mut notes = Vec::new();
    for i in 0..camp.kidnapped.len() {
        let info = &camp.kidnapped[i].info;
        let close_at = info.since.saturating_add(KIDNAP_DEMAND_AFTER + DEMAND_OPEN);
        if info.demand_due(now) {
            let (id, name, faction, ransom) = (info.record_id, info.name.clone(), info.faction, info.ransom);
            camp.kidnapped[i].info.demanded = true;
            if now < close_at {
                let who = faction_title(camp, faction);
                notes.push(line!(
                    "message.foundry_settlements.ransom_demand",
                    "%s demand %s emeralds for %s (open for one day; /foundry ransom pay %s).",
                    who,
                    ransom,
                    name.clone(),
                    name
                ));
            } else {
                camp.rt.kidnap.expired_noted.insert(id);
            }
        } else if info.demanded && now >= close_at && camp.rt.kidnap.expired_noted.insert(info.record_id) {
            notes.push(line!("message.foundry_settlements.ransom_expired", "%s's captors stopped waiting.", info.name.clone()));
        }
    }
    camp.rt.jail.notes.extend(notes);
}

/// Pays the open ransom for `name` from the camp's stockpiles and brings the colonist home.
pub fn pay_ransom(camp: &mut Camp, w: &mut dyn World, name: &str) -> Result<Line, Line> {
    let spaced = name.replace('_', " ");
    let Some(idx) = camp.kidnapped.iter().position(|r| r.info.name.eq_ignore_ascii_case(name) || r.info.name.eq_ignore_ascii_case(&spaced)) else {
        return Err(line!("error.foundry_settlements.ransom_unknown", "No captive named %s.", name));
    };
    let now = w.time();
    let rec = &camp.kidnapped[idx];
    if !rec.info.demanded {
        return Err(line!("error.foundry_settlements.ransom_not_yet", "No ransom has been demanded for %s yet.", rec.info.name.clone()));
    }
    if !demand_open(rec, now) {
        return Err(line!("error.foundry_settlements.ransom_closed", "The ransom offer for %s has expired.", rec.info.name.clone()));
    }
    let cost = rec.info.ransom;
    let have: u32 = camp.rt.stockpiles.iter().filter_map(|&p| w.container(p)).map(|c| c.get(EMERALD).copied().unwrap_or(0)).sum();
    if have < cost {
        return Err(line!("error.foundry_settlements.ransom_short", "Not enough emeralds in the stockpile: need %s, have %s.", cost, have));
    }
    let record_id = rec.info.record_id;
    let captive_name = rec.info.name.clone();
    let spot = camp.edge_spot(w, u64::from(record_id) ^ now).unwrap_or_else(|| camp.hall.unwrap_or(camp.center));
    let uuid = w.guest_spawn(&captive_name, traders::centre(spot)).map_err(|_| {
        line!("error.foundry_settlements.ransom_spawn", "Could not return %s right now; try again.", captive_name.clone())
    })?;
    let mut left = cost;
    for &p in &camp.rt.stockpiles {
        if left == 0 {
            break;
        }
        left -= w.stock_take(p, EMERALD, left).min(left);
    }
    let rec = camp.kidnapped.remove(idx);
    let mut restored = rec.colonist;
    restored.uuid = uuid;
    restored.look_uuid = Some(rec.look);
    let cid = restored.id;
    camp.next_id = camp.next_id.max(cid.0 + 1);
    camp.colonists.push(restored);
    camp.rt.downed_seen = false;
    super::captive_thoughts::on_home(camp, cid, now, false);
    let msg = line!("message.foundry_settlements.ransom_paid", "%s was ransomed for %s emeralds and returned home.", captive_name, cost);
    camp.rt.jail.notes.push(msg.clone());
    Ok(msg)
}

/// Every camp tick: carried captives follow their carrier; kidnappers seek downed colonists; ransom windows run.
pub fn tick(camp: &mut Camp, w: &mut dyn World) {
    let now = w.time();
    follow_and_check(camp, w, now);
    if now % STEP != 0 {
        return;
    }
    seek_and_pickup(camp, w);
    ransom_pass(camp, now);
}
