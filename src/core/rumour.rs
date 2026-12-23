//! KIDNAP K7b: rumour roll, carrier "?" / messenger, letter delivery (wired into K7a's reveal),
//! spy offer, sleeper loyalty and betrayal (`specs/KIDNAP.md` §6.2).

use super::body_look;
use super::camp::{Camp, Colonist};
use super::captivity::{self, HOURS_PER_DAY, PURPOSE_RUMOUR, PURPOSE_SLEEPER};
use super::chronicle::What;
use super::diplomacy::Precept;
use super::downed_fate::{self, DAY, Kidnapped};
use super::events::{Guest, Role};
use super::factions::{Status, Why};
use super::kidnap::{
    self, CaptiveState, DeathCause, FLAG_OUTPOST_RESCUE, FLAG_RUMOUR_USED, FLAG_SLEEPER, FLAG_SPIED,
    KidnappedRecord, News, NewsKind, Rumour,
};
use super::people::Trait;
use super::permissions::Action;
use super::prison::{self, Order};
use super::prison_camp;
use super::raids::{self, Culture};
use super::turned::{self, TurnedSpawn};
use super::rules::Rules;
use super::traders::{self, SILVER};
use super::{BlockView, ColonistId, Line, Pos, Vec3, World};
use crate::line;
use serde::{Deserialize, Serialize};

/// Maximum simultaneous waiting rumours + open outposts per camp (`KIDNAP.md` §6.2 / §8).
pub const MAX_ACTIVE_RUMOURS: usize = 2;
/// Maximum distance (blocks) a betrayed sleeper can roam from the town hall before becoming `Turned`.
pub const BETRAYAL_FLEE_RADIUS: f64 = 160.0;
/// Captive hours before an unstopped betrayed sleeper becomes `Turned`.
pub const BETRAYAL_DURATION_HOURS: u32 = HOURS_PER_DAY;
/// How long a spawned messenger lingers at the camp if unread.
pub const MESSENGER_STAY_TICKS: u64 = 2 * DAY;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sleeper {
    pub faction: u8,
    pub due: u64,
}

/// Persisted carrier tracking for a waiting rumour (`Camp.rumour_carriers`), keeping
/// `kidnap::Rumour { due }` frozen while surviving save/reload.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RumourCarrier {
    pub record_id: u32,
    /// Captive hour when a carrier first showed "?" for this rumour (auto-delivers at +24 h).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shown_at: Option<u32>,
    /// Entity UUID of the carrier currently holding the rumour (lead trader, traveller, or messenger).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub carrier: Option<u128>,
}

/// Deferred hook events for sleeper betrayal entities (applied on the next tick when `STATE` is free).
#[derive(Clone, Debug, PartialEq)]
pub enum Note {
    BetrayedDied { uuid: u128, at: Option<Vec3> },
}

/// Number of waiting rumours plus open outposts currently on `camp`.
pub fn active_count(camp: &Camp) -> usize {
    camp.kidnapped
        .iter()
        .filter(|r| r.rumour.is_some() || r.reveal.is_some())
        .count()
}

/// Whole days remaining on an open outpost deadline (at least 1 while open).
pub fn days_left(hours: u32, until: u32) -> u32 {
    let rem = until.saturating_sub(hours);
    rem.div_ceil(HOURS_PER_DAY).max(1)
}

/// Exact spy verdict if the colony has spied on `rec` (`Some(true)` = turned, `Some(false)` = loyal).
pub fn spied_verdict(rec: &KidnappedRecord) -> Option<bool> {
    if let Some(rv) = rec.reveal.as_ref().filter(|rv| rv.spied) {
        return Some(rv.sleeper);
    }
    ((rec.flags & FLAG_SPIED) != 0).then_some((rec.flags & FLAG_SLEEPER) != 0)
}

/// Whether `rec` currently holds an open (unexpired) rumour letter.
pub fn has_letter(rec: &KidnappedRecord) -> bool {
    rec.reveal.as_ref().is_some_and(|rv| rec.hours < rv.until)
}

/// Opens the K7b letter for `record_id` if one is currently active, marking it read.
pub fn open_letter(camp: &mut Camp, record_id: u32) -> bool {
    let Some(rec) = camp.kidnapped.iter_mut().find(|r| r.info.record_id == record_id) else {
        return false;
    };
    let hours = rec.hours;
    let Some(rv) = rec.reveal.as_mut().filter(|rv| hours < rv.until) else {
        return false;
    };
    rv.read = true;
    true
}

/// Sleeper loyalty chance (0..=captive_sleeper_max_percent) at outpost delivery (`KIDNAP.md` §6.2):
/// `(base + day_percent * captive_days) * belief_scales * trait_scales`, capped at `max_percent`.
pub fn sleeper_chance(
    captive_days: u32,
    beliefs: &[Precept],
    traits: &[Trait],
    has_tied_kin: bool,
    rules: &Rules,
) -> u32 {
    let base = rules.captive_sleeper_base_percent.clamp(0, 100) as f64;
    let per_day = rules.captive_sleeper_day_percent.clamp(0, 100) as f64;
    let max_pct = rules.captive_sleeper_max_percent.clamp(0, 100) as u32;
    let mut p = base + per_day * f64::from(captive_days);
    let zealous = f64::from(rules.captive_sleeper_zealous_scale.max(0)) / 100.0;
    let lenient = f64::from(rules.captive_sleeper_lenient_scale.max(0)) / 100.0;
    for &b in beliefs {
        match b {
            Precept::Warlike | Precept::Proud | Precept::Vindictive => p *= zealous,
            Precept::Forgiving | Precept::Mercantile => p *= lenient,
            _ => {}
        }
    }
    if traits.iter().any(|t| matches!(t, Trait::IronWilled | Trait::Steadfast)) {
        p *= f64::from(rules.captive_turn_loyal_scale.max(0)) / 100.0;
    }
    if traits.iter().any(|t| matches!(t, Trait::Nervous | Trait::Volatile | Trait::Psychopath)) {
        p *= f64::from(rules.captive_turn_weak_scale.max(0)) / 100.0;
    }
    if has_tied_kin {
        p *= f64::from(rules.captive_turn_tied_scale.max(0)) / 100.0;
    }
    (p.round().max(0.0) as u32).min(max_pct)
}

/// Deterministic sleeper roll at rumour delivery.
pub fn roll_sleeper(camp: &Camp, record: &KidnappedRecord, world_seed: u64) -> bool {
    let captive_days = record.hours / HOURS_PER_DAY;
    let beliefs = camp
        .factions
        .get(record.info.faction)
        .map(|f| f.beliefs.as_slice())
        .unwrap_or(&[]);
    let cid = ColonistId(record.info.record_id);
    let has_tied = super::kinship::has_live_tie(camp, cid);
    let pct = sleeper_chance(captive_days, beliefs, &record.colonist.traits, has_tied, &camp.rt.rules);
    if pct == 0 {
        return false;
    }
    let mut rng = captivity::roll(
        world_seed,
        camp.seed(),
        record.info.record_id,
        record.info.since,
        PURPOSE_SLEEPER,
        0,
    );
    ((rng.next_u64() % 100) as u32) < pct
}

/// Best non-hostile faction (not the captor) with at least `cost` goodwill to ask for spy intel.
pub fn best_spy_faction(camp: &Camp, captor: u8, cost: i32) -> Option<(u8, String)> {
    let min_gw = cost.max(0) as f32;
    camp.factions
        .list
        .iter()
        .filter(|f| f.id != captor && f.status != Status::Hostile && !f.locked() && f.goodwill >= min_gw)
        .max_by(|a, b| {
            a.goodwill
                .partial_cmp(&b.goodwill)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| b.id.cmp(&a.id))
        })
        .map(|f| (f.id, f.name.clone()))
}

fn count_silver(camp: &Camp, w: &dyn World) -> u32 {
    camp.rt
        .stockpiles
        .iter()
        .filter_map(|&p| w.container(p))
        .map(|c| c.get(SILVER).copied().unwrap_or(0))
        .sum()
}

fn take_silver(camp: &Camp, w: &mut dyn World, cost: u32) {
    let mut left = cost;
    for &p in &camp.rt.stockpiles {
        if left == 0 {
            break;
        }
        left -= w.stock_take(p, SILVER, left).min(left);
    }
}

/// Queues a spy check on an open outpost (`ManageHuts`); processed on the next camp tick so
/// duplicate presses only charge once.
pub fn queue_spy(camp: &mut Camp, record_id: u32, player: u128, use_goodwill: bool) -> Result<(), Line> {
    if !camp.can(player, Action::ManageHuts) {
        return Err(line!("message.foundry_settlements.no_manage_huts", "Your rank may not manage huts."));
    }
    let Some(rec) = camp.kidnapped.iter().find(|r| r.info.record_id == record_id) else {
        return Err(line!("error.foundry_settlements.ransom_unknown", "No captive named %s.", record_id));
    };
    let Some(rev) = rec.reveal.as_ref() else {
        return Err(line!("error.foundry_settlements.captive_no_outpost", "No known camp for %s.", rec.info.name.clone()));
    };
    if rev.spied {
        return Err(line!("error.foundry_settlements.captive_already_spied", "You already have a spy report on %s.", rec.info.name.clone()));
    }
    camp.rt.captivity.spy_queue.push((record_id, player, use_goodwill));
    Ok(())
}

/// Exact spy verdict line for a spied captive.
pub fn spy_verdict_line(name: &str, sleeper: bool) -> Line {
    if sleeper {
        line!("message.foundry_settlements.captive_spy_turned", "%s has been turned.", name)
    } else {
        line!("message.foundry_settlements.captive_spy_loyal", "%s is still one of ours.", name)
    }
}

fn process_one_spy(camp: &mut Camp, w: &mut dyn World, record_id: u32, player: u128, use_goodwill: bool, now: u64) {
    if !camp.can(player, Action::ManageHuts) {
        return;
    }
    let Some(idx) = camp.kidnapped.iter().position(|r| r.info.record_id == record_id) else {
        return;
    };
    let Some(rev) = camp.kidnapped[idx].reveal.as_ref() else {
        return;
    };
    if rev.spied {
        return;
    }
    let captor = camp.kidnapped[idx].info.faction;
    let name = camp.kidnapped[idx].info.name.clone();
    if use_goodwill {
        let cost = camp.rt.rules.captive_spy_goodwill.max(0);
        let Some((fid, _)) = best_spy_faction(camp, captor, cost) else {
            camp.rt.jail.notes.push(line!(
                "error.foundry_settlements.captive_spy_no_faction",
                "No friendly faction has enough goodwill to ask."
            ));
            return;
        };
        camp.factions.change_goodwill(fid, -(cost as f32), Why::Spy, now);
    } else {
        let cost = camp.rt.rules.captive_spy_silver.max(0) as u32;
        let have = count_silver(camp, w);
        if have < cost {
            camp.rt.jail.notes.push(line!(
                "error.foundry_settlements.ransom_short",
                "Not enough silver in the stockpile: need %s, have %s.",
                cost,
                have
            ));
            return;
        }
        take_silver(camp, w, cost);
    }
    let sleeper = if let Some(rev) = camp.kidnapped[idx].reveal.as_mut() {
        rev.spied = true;
        rev.sleeper
    } else {
        false
    };
    camp.rt.jail.notes.push(spy_verdict_line(&name, sleeper));
}

/// Applies all queued spy requests in one step so duplicate clicks charge once.
pub fn process_spy_queue(camp: &mut Camp, w: &mut dyn World, now: u64) {
    if camp.rt.captivity.spy_queue.is_empty() {
        return;
    }
    let queued = std::mem::take(&mut camp.rt.captivity.spy_queue);
    for (record_id, player, use_goodwill) in queued {
        process_one_spy(camp, w, record_id, player, use_goodwill, now);
        camp.rt.captivity.spy_redraw.push(record_id);
    }
}

/// Delivers a waiting rumour for `record_id` by wiring directly into K7a's `prison_camp::reveal_record`,
/// rolling sleeper loyalty once, recording a chronicle entry, and clearing the carrier entry.
pub fn deliver(camp: &mut Camp, w: &mut dyn World, record_id: u32, now: u64, auto: bool) -> Result<Pos, Line> {
    let claim = super::claims::Claim::of(camp);
    let center = camp.center;
    let world_seed = w.world_seed();
    deliver_with_claim_check(camp, record_id, world_seed, now, auto, |p| claim.holds(p) || w.foreign_claim(p, center))
}

/// Core delivery helper shared by `World` callers and `State`-locked hooks (avoids re-entering `STATE`).
pub fn deliver_with_claim_check(
    camp: &mut Camp,
    record_id: u32,
    world_seed: u64,
    now: u64,
    auto: bool,
    in_any_claim: impl Fn(Pos) -> bool,
) -> Result<Pos, Line> {
    let pos = prison_camp::reveal_with_claim_check(camp, record_id, world_seed, in_any_claim)?;
    if let Some(idx) = camp.kidnapped.iter().position(|r| r.info.record_id == record_id) {
        let is_sleeper = roll_sleeper(camp, &camp.kidnapped[idx], world_seed);
        if let Some(rev) = camp.kidnapped[idx].reveal.as_mut() {
            rev.sleeper = is_sleeper;
        }
        let name = camp.kidnapped[idx].info.name.clone();
        camp.chronicle_add(What::Rumour, name.clone(), now);
        if auto {
            camp.rt.jail.notes.push(line!(
                "message.foundry_settlements.captive_rumour_auto",
                "A letter about %s was left for you.",
                name
            ));
        }
    }
    camp.rumour_carriers.retain(|rc| rc.record_id != record_id);
    Ok(pos)
}

/// Player right-clicked a carrier holding a rumour (`AccessHuts`): delivers the rumour into K7a's
/// reveal and returns `(record_id, message)` so the engine opens `Screen::Letter(record_id)`.
pub fn deliver_by_carrier(
    camp: &mut Camp,
    w: &mut dyn World,
    carrier_uuid: u128,
    player: u128,
    now: u64,
) -> Result<(u32, Line), Line> {
    let claim = super::claims::Claim::of(camp);
    let center = camp.center;
    let world_seed = w.world_seed();
    deliver_by_carrier_with_claims(camp, carrier_uuid, player, world_seed, now, |p| {
        claim.holds(p) || w.foreign_claim(p, center)
    })
}

/// Pure variant of [`deliver_by_carrier`] for engine hooks that already hold `State` and can check
/// claims directly without re-entering `STATE`.
pub fn deliver_by_carrier_with_claims(
    camp: &mut Camp,
    carrier_uuid: u128,
    player: u128,
    world_seed: u64,
    now: u64,
    in_any_claim: impl Fn(Pos) -> bool,
) -> Result<(u32, Line), Line> {
    if !camp.can(player, Action::AccessHuts) {
        return Err(line!(
            "error.foundry_settlements.captive_members_only",
            "Only colony members may free %s.",
            ""
        ));
    }
    let Some(record_id) = camp
        .rumour_carriers
        .iter()
        .find(|rc| rc.carrier == Some(carrier_uuid))
        .map(|rc| rc.record_id)
    else {
        return Err(line!("error.foundry_settlements.captive_no_rumour", "No letter is waiting here."));
    };
    let name = camp
        .kidnapped
        .iter()
        .find(|r| r.info.record_id == record_id)
        .map(|r| r.info.name.clone())
        .unwrap_or_default();
    deliver_with_claim_check(camp, record_id, world_seed, now, false, in_any_claim)?;
    open_letter(camp, record_id);
    Ok((
        record_id,
        line!("message.foundry_settlements.captive_letter_delivered", "You received a letter about %s.", name),
    ))
}

/// Whether `uuid` is currently carrying a waiting rumour letter for `camp`.
pub fn is_carrier(camp: &Camp, uuid: u128) -> bool {
    camp.rumour_carriers.iter().any(|rc| rc.carrier == Some(uuid))
}

/// Whether any camp has `uuid` currently carrying a waiting rumour letter.
pub fn carrier_base_name(camp: &Camp, uuid: u128) -> Option<String> {
    if let Some(c) = camp.trade.caravan.as_ref().filter(|c| c.uuid == uuid) {
        return Some(c.name.clone());
    }
    if let Some(v) = camp.visitor.as_ref().filter(|v| v.uuid == uuid) {
        return Some(v.name.clone());
    }
    camp.trade
        .guests
        .iter()
        .find(|g| g.uuid == uuid && matches!(g.role, Role::Messenger))
        .map(|g| g.name.clone())
}

fn carrier_present(camp: &Camp, uuid: u128) -> bool {
    if camp.trade.caravan.as_ref().is_some_and(|c| !c.departing && c.uuid == uuid) {
        return true;
    }
    if camp.visitor.as_ref().is_some_and(|v| v.uuid == uuid) {
        return true;
    }
    camp.trade
        .guests
        .iter()
        .any(|g| g.uuid == uuid && matches!(g.role, Role::Messenger) && !g.leaving)
}

fn pick_existing_carrier(camp: &Camp) -> Option<u128> {
    if let Some(c) = camp.trade.caravan.as_ref().filter(|c| !c.departing && c.uuid != 0) {
        return Some(c.uuid);
    }
    if let Some(v) = camp.visitor.as_ref() {
        return Some(v.uuid);
    }
    camp.trade
        .guests
        .iter()
        .find(|g| matches!(g.role, Role::Messenger) && !g.leaving)
        .map(|g| g.uuid)
}

fn spawn_messenger(camp: &mut Camp, w: &mut dyn World, now: u64, seed: u64) -> Option<u128> {
    let spot = camp.edge_spot(w, seed ^ now).or_else(|| {
        let fallback = camp.hall.unwrap_or(camp.center);
        (w.block(fallback) != BlockView::Unloaded).then_some(fallback)
    })?;
    // #305: the messenger is a person with a name; the role shows on the nameplate ("Ada, Messenger").
    let name = traders::pick_name(camp, seed ^ now);
    let uuid = w.guest_spawn(&name, traders::centre(spot)).ok()?;
    let target = camp.hall.unwrap_or(camp.center);
    w.guest_walk(uuid, target, 1.0);
    camp.trade.guests.push(Guest {
        uuid,
        name,
        role: Role::Messenger,
        arrived: now,
        leaves: now.saturating_add(MESSENGER_STAY_TICKS),
        edge: spot,
        ..Guest::default()
    });
    Some(uuid)
}

/// Debug command helper (`/foundry captive rumour <name>`): makes a rumour wait for a carrier now.
pub fn force_rumour(camp: &mut Camp, name: &str) -> Result<Line, Line> {
    let Some(idx) = captivity::find_record(camp, name) else {
        return Err(line!("error.foundry_settlements.ransom_unknown", "No captive named %s.", name));
    };
    let rec = &camp.kidnapped[idx];
    if rec.state != CaptiveState::Held {
        return Err(line!("error.foundry_settlements.ransom_not_held", "%s is not currently held.", rec.info.name.clone()));
    }
    if rec.reveal.is_some() {
        return Err(line!(
            "error.foundry_settlements.captive_already_revealed",
            "An outpost is already open for %s.",
            rec.info.name.clone()
        ));
    }
    let wait = camp.rt.rules.captive_rumour_wait_hours.max(1) as u32;
    let rec = &mut camp.kidnapped[idx];
    let due = rec.hours.saturating_add(wait);
    rec.demand = None;
    rec.rumour = Some(Rumour { due });
    rec.flags |= FLAG_RUMOUR_USED;
    let cname = rec.info.name.clone();
    Ok(line!(
        "message.foundry_settlements.captive_rumour_started",
        "A rumour about %s is waiting for a carrier.",
        cname
    ))
}

/// Debug command helper (`/foundry captive sleeper <name> <0|1>`): forces the sleeper flag on an
/// open outpost (or escorted/escaping outpost rescuee).
pub fn force_sleeper(camp: &mut Camp, name: &str, value: bool) -> Result<Line, Line> {
    let Some(idx) = captivity::find_record(camp, name) else {
        return Err(line!("error.foundry_settlements.ransom_unknown", "No captive named %s.", name));
    };
    let rec = &mut camp.kidnapped[idx];
    if let Some(rev) = rec.reveal.as_mut() {
        rev.sleeper = value;
    } else if (rec.flags & FLAG_OUTPOST_RESCUE) != 0 {
        if value {
            rec.flags |= FLAG_SLEEPER;
        } else {
            rec.flags &= !FLAG_SLEEPER;
        }
    } else {
        return Err(line!(
            "error.foundry_settlements.captive_no_outpost",
            "No known camp for %s.",
            rec.info.name.clone()
        ));
    }
    let cname = rec.info.name.clone();
    let flag = if value { "1" } else { "0" };
    Ok(line!(
        "message.foundry_settlements.captive_sleeper_set",
        "%s sleeper set to %s.",
        cname,
        flag
    ))
}

/// Applies sleeper arrival rules when an outpost-rescued captive returns home (`KIDNAP.md` §6.2):
/// - Non-outpost rescues (ransom, escape) NEVER produce a sleeper.
/// - Spied sleeper + free prison cot -> arrives jailed as a prisoner (same `ColonistId`, `was_colonist = true`).
/// - Unspied sleeper or no free cot -> arrives as a colonist carrying `Colonist.sleeper`.
/// Returns `true` if the returnee was placed directly into a prison cell.
pub fn apply_arrival(
    camp: &mut Camp,
    w: &mut dyn World,
    restored: &mut Colonist,
    faction: u8,
    flags: u8,
    now: u64,
) -> bool {
    let from_outpost = (flags & FLAG_OUTPOST_RESCUE) != 0;
    let is_sleeper = from_outpost && (flags & FLAG_SLEEPER) != 0;
    let was_spied = (flags & FLAG_SPIED) != 0;
    if !is_sleeper {
        restored.sleeper = None;
        return false;
    }
    let delay_days = camp.rt.rules.captive_sleeper_delay_days.max(0) as u64;
    let due = camp.captive_clock.saturating_add(delay_days.saturating_mul(DAY));
    if was_spied {
        let cells = camp.jail_cells();
        if let Some(cot) = camp.free_cot(&cells) {
            let seed = camp.seed() ^ u64::from(restored.id.0);
            if let Some(cap) = prison::capture_of(seed, u64::from(restored.id.0), prison::Kind::Innocent, Some(faction), true, false, Some(cot)) {
                let mut p = cap.prisoner;
                p.order = Order::Recruit;
                p.was_colonist = true;
                restored.prisoner = Some(p);
                restored.sleeper = Some(Sleeper { faction, due });
                restored.status = line!("status.foundry_settlements.prisoner", "Prisoner");
                w.guest_place(restored.uuid, [f64::from(cot[0]) + 0.5, f64::from(cot[1]), f64::from(cot[2]) + 0.5]);
                return true;
            }
        }
    }
    restored.sleeper = Some(Sleeper { faction, due });
    false
}

fn dist3(a: Vec3, b: Vec3) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

fn block_of(p: Vec3) -> Pos {
    [p[0].floor() as i32, p[1].floor() as i32, p[2].floor() as i32]
}

/// Triggers a returned sleeper's betrayal (`KIDNAP.md` §6.2; also `/foundry captive fate <name> betray`).
pub fn trigger_betrayal(camp: &mut Camp, w: &mut dyn World, id: ColonistId, now: u64) -> Result<Line, Line> {
    let Some(i) = camp.index(id) else {
        return Err(line!("error.foundry_settlements.captive_no_sleeper", "That colonist is not a returned sleeper."));
    };
    let Some(sleeper) = camp.colonists[i].sleeper else {
        return Err(line!("error.foundry_settlements.captive_no_sleeper", "That colonist is not a returned sleeper."));
    };
    if camp.colonists[i].prisoner.is_some() {
        return Err(line!("error.foundry_settlements.captive_no_sleeper", "That colonist is not a returned sleeper."));
    }
    if camp.colonist_away_on_caravan(i) {
        return Err(line!("message.foundry_settlements.colonist_on_caravan", "%s is with a caravan.", camp.colonists[i].name.clone()));
    }
    let at = w.colonist_pos(id).unwrap_or_else(|| {
        let c = camp.hall.unwrap_or(camp.center);
        [f64::from(c[0]) + 0.5, f64::from(c[1]), f64::from(c[2]) + 0.5]
    });
    let col = &camp.colonists[i];
    let level = col.level();
    let name = col.name.clone();
    let colonist_uuid = col.uuid;
    let faction = sleeper.faction;
    let culture = raids::culture_of_faction(faction).unwrap_or(Culture::Barbarian);
    let caps = col.body.capacities();
    let spawn = TurnedSpawn {
        record_id: id.0,
        name: name.clone(),
        faction,
        culture,
        at,
        level,
        diff_mod: 1.0,
        tier: 0,
        ranged: turned::is_ranged(col),
        moving: caps.moving,
        manipulation: caps.manipulation,
        look: col.look_id(),
        limbs: body_look::encode(&body_look::limb_states(&col.body)),
    };
    let entity = w
        .spawn_betrayed_sleeper(camp.center, colonist_uuid, &spawn)
        .unwrap_or_else(|| u128::from(id.0) ^ 0xBE74_A7ED_0000_0000);
    let mut saved = camp.colonists.remove(i);
    let look = saved.look_id();
    saved.sleeper = None;
    kidnap::slim(&mut saved);
    w.dismiss(id);
    let info = Kidnapped {
        record_id: saved.id.0,
        name: name.clone(),
        faction,
        by_kind: "sleeper".to_owned(),
        since: now,
        ransom: downed_fate::ransom_cost(level),
        demanded: false,
    };
    let mut rec = KidnappedRecord::new(info, saved, look, now);
    rec.state = CaptiveState::Betrayed { entity };
    rec.state_hour = 0;
    rec.news = News { what: NewsKind::Joined, hour: 0 };
    rec.flags |= FLAG_RUMOUR_USED;
    camp.kidnapped.push(rec);
    super::captive_thoughts::on_learned_turned(camp, id.0, now);
    let note = line!("message.foundry_settlements.captive_sleeper_betrayed", "%s has turned on you!", name);
    camp.rt.jail.notes.push(note.clone());
    Ok(note)
}

/// Captures a downed betrayed sleeper back into a prison cot, keeping their `ColonistId`, skills,
/// bonds and kin; clears `sleeper` and turned thoughts so the warden's recruit order wins them back
/// for good (`KIDNAP.md` §6.2 / §2.5).
pub fn capture_betrayed(
    camp: &mut Camp,
    w: &mut dyn World,
    record_id: u32,
    cot: Pos,
    now: u64,
) -> Option<ColonistId> {
    let idx = camp
        .kidnapped
        .iter()
        .position(|r| r.info.record_id == record_id && matches!(r.state, CaptiveState::Betrayed { .. }))?;
    let entity = match camp.kidnapped[idx].state {
        CaptiveState::Betrayed { entity } => entity,
        _ => return None,
    };
    let name = camp.kidnapped[idx].info.name.clone();
    let uuid = w
        .guest_spawn(&name, [f64::from(cot[0]) + 0.5, f64::from(cot[1]), f64::from(cot[2]) + 0.5])
        .ok()?;
    w.raider_remove(entity);
    let rec = camp.kidnapped.remove(idx);
    let mut restored = rec.colonist;
    restored.uuid = uuid;
    restored.look_uuid = Some(rec.look);
    restored.sleeper = None;
    let seed = camp.seed() ^ u64::from(restored.id.0);
    let cap = prison::capture_of(seed, u64::from(restored.id.0), prison::Kind::Innocent, Some(rec.info.faction), true, false, Some(cot))?;
    let mut p = cap.prisoner;
    p.order = Order::Recruit;
    p.was_colonist = true;
    restored.prisoner = Some(p);
    restored.status = line!("status.foundry_settlements.prisoner", "Prisoner");
    let cid = restored.id;
    camp.next_id = camp.next_id.max(cid.0 + 1);
    camp.colonists.push(restored);
    super::captive_thoughts::clear_turned(camp, record_id);
    camp.rt.jail.notes.push(line!(
        "message.foundry_settlements.captive_betrayed_captured",
        "%s was captured and placed in a cell.",
        name
    ));
    Some(cid)
}

/// Handles a betrayed sleeper entity's death: lays a named corpse, memorial, mourning (4.3), and closes as `Dead { Raid }`.
pub fn on_betrayed_died(camp: &mut Camp, entity_uuid: u128, at: Option<Vec3>, now: u64) -> bool {
    let Some(idx) = camp
        .kidnapped
        .iter()
        .position(|r| matches!(r.state, CaptiveState::Betrayed { entity } if entity == entity_uuid))
    else {
        return false;
    };
    let record_id = camp.kidnapped[idx].info.record_id;
    let name = camp.kidnapped[idx].info.name.clone();
    let faction = camp.kidnapped[idx].info.faction;
    let hour = camp.kidnapped[idx].hours;
    camp.raid_ai.fates.forget(entity_uuid);
    if let Some(pos) = at {
        camp.raider_died(&name, Some(faction), block_of(pos), now);
    }
    camp.kidnapped[idx].state = CaptiveState::Dead { cause: DeathCause::Raid };
    camp.kidnapped[idx].state_hour = hour;
    camp.kidnapped[idx].news = News { what: NewsKind::Dead, hour };
    super::captive_thoughts::on_learned_death(camp, record_id, &name, now);
    captivity::close_record(camp, idx, NewsKind::Dead, now);
    true
}

/// Social pass (`captivity::social_pass`):
/// 1. Drains queued spy checks.
/// 2. Rolls daily rumours for eligible `Held` captives (once per captive day from `captive_rumour_from_hour`,
///    not on peaceful, capped at 2 active rumours/outposts, blocked while demand/rumour/outpost is open).
/// 3. Assigns carriers (caravan lead trader -> traveller -> messenger), spawns a messenger after
///    `captive_rumour_wait_hours` if no carrier appeared, and auto-delivers letters unread for 24 h.
/// 4. Triggers due sleeper betrayals while a manager is online and the sleeper is loaded, and turns
///    unstopped betrayed sleepers into `Turned` after 1 day or 160 blocks out.
pub fn pass(camp: &mut Camp, w: &mut dyn World, now: u64) {
    process_spy_queue(camp, w, now);

    let peaceful = w.peaceful();
    let world_seed = w.world_seed();
    let camp_seed = camp.seed();
    let rules = camp.rt.rules.clone();
    let from_hour = rules.captive_rumour_from_hour.max(1) as u32;
    let rumour_pct = rules.captive_rumour_percent.clamp(0, 100) as u32;
    let wait_hours = rules.captive_rumour_wait_hours.max(1) as u32;

    // 1. Daily rumour roll for eligible held captives (none starts on peaceful).
    if !peaceful {
        for idx in 0..camp.kidnapped.len() {
            if active_count(camp) >= MAX_ACTIVE_RUMOURS {
                break;
            }
            let rec = &camp.kidnapped[idx];
            if rec.state != CaptiveState::Held
                || (rec.flags & FLAG_RUMOUR_USED) != 0
                || rec.demand.is_some()
                || rec.rumour.is_some()
                || rec.reveal.is_some()
                || rec.hours < from_hour
            {
                continue;
            }
            let day = rec.hours / HOURS_PER_DAY;
            let rid = rec.info.record_id;
            let last_day = camp.rt.captivity.rumour_day.get(&rid).copied().unwrap_or(0);
            if day <= last_day {
                continue;
            }
            camp.rt.captivity.rumour_day.insert(rid, day);
            let mut rng = captivity::roll(world_seed, camp_seed, rid, rec.info.since, PURPOSE_RUMOUR, day);
            if ((rng.next_u64() % 100) as u32) < rumour_pct {
                let due = rec.hours.saturating_add(wait_hours);
                camp.kidnapped[idx].rumour = Some(Rumour { due });
                camp.kidnapped[idx].flags |= FLAG_RUMOUR_USED;
            }
        }
    }

    // 2. Carrier assignment, messenger spawn after wait, and 24h unread auto-delivery.
    camp.rumour_carriers.retain(|rc| {
        camp.kidnapped
            .iter()
            .any(|r| r.info.record_id == rc.record_id && r.rumour.is_some())
    });
    let mut to_auto_deliver: Vec<u32> = Vec::new();
    let rumour_records: Vec<(u32, u32, u32)> = camp
        .kidnapped
        .iter()
        .filter_map(|r| r.rumour.map(|rum| (r.info.record_id, r.hours, rum.due)))
        .collect();
    for (rid, hours, due) in rumour_records {
        let pos = if let Some(p) = camp.rumour_carriers.iter().position(|rc| rc.record_id == rid) {
            p
        } else {
            camp.rumour_carriers.push(RumourCarrier { record_id: rid, shown_at: None, carrier: None });
            camp.rumour_carriers.len() - 1
        };
        let still_here = camp.rumour_carriers[pos]
            .carrier
            .is_some_and(|u| carrier_present(camp, u));
        if !still_here {
            // Carrier left unread or none assigned yet: pass on to an existing carrier, or spawn a messenger once due.
            let next_carrier = pick_existing_carrier(camp).or_else(|| {
                if hours >= due {
                    spawn_messenger(camp, w, now, camp_seed ^ u64::from(rid))
                } else {
                    None
                }
            });
            camp.rumour_carriers[pos].carrier = next_carrier;
        }
        if camp.rumour_carriers[pos].carrier.is_some() && camp.rumour_carriers[pos].shown_at.is_none() {
            camp.rumour_carriers[pos].shown_at = Some(hours);
        }
        if let Some(shown) = camp.rumour_carriers[pos].shown_at {
            if hours >= shown.saturating_add(HOURS_PER_DAY) {
                to_auto_deliver.push(rid);
            }
        }
    }
    for rid in to_auto_deliver {
        let _ = deliver(camp, w, rid, now, true);
    }

    // Release any messenger guest no longer carrying a rumour.
    for g in &mut camp.trade.guests {
        if matches!(g.role, Role::Messenger) && !g.leaving {
            let held = camp.rumour_carriers.iter().any(|rc| rc.carrier == Some(g.uuid));
            if !held {
                g.leaving = true;
            }
        }
    }

    // 3. Sleeper betrayal when due (while a manager is online and the sleeper is loaded).
    let online = w.managers_online(&camp.permissions, camp.owner);
    if online {
        let due_sleepers: Vec<ColonistId> = camp
            .colonists
            .iter()
            .filter_map(|c| {
                let s = c.sleeper?;
                (c.prisoner.is_none() && camp.captive_clock >= s.due && w.colonist_pos(c.id).is_some()).then_some(c.id)
            })
            .collect();
        for cid in due_sleepers {
            let _ = trigger_betrayal(camp, w, cid, now);
        }
    }

    // 4. Betrayed sleepers not stopped within 1 day or 160 blocks out become `Turned`.
    let hall = camp.hall.unwrap_or(camp.center);
    let hall_v = [f64::from(hall[0]) + 0.5, f64::from(hall[1]), f64::from(hall[2]) + 0.5];
    for idx in 0..camp.kidnapped.len() {
        let CaptiveState::Betrayed { entity } = camp.kidnapped[idx].state else { continue };
        if camp.raid_ai.fates.is_down(entity) {
            continue;
        }
        let rec = &mut camp.kidnapped[idx];
        let timed_out = rec.hours.saturating_sub(rec.state_hour) >= BETRAYAL_DURATION_HOURS;
        let too_far = w
            .raider_pos(entity)
            .is_some_and(|p| dist3(p, hall_v) >= BETRAYAL_FLEE_RADIUS);
        if timed_out || too_far {
            w.raider_remove(entity);
            rec.state = CaptiveState::Turned { raids: 0 };
            rec.state_hour = rec.hours;
        }
    }
}
