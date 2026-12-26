//! KIDNAP K9: rescue and unknown-person quests (`specs/KIDNAP.md` §6.3).
//!
//! At most one `Rescue` quest and one `Stranger` (unknown-person) quest are active per camp.
//! All timers run on `Camp.captive_clock`. The name of a captive at an unknown-person outpost
//! stays hidden until a player comes within 16 blocks.

use super::camp::Camp;
use super::captivity::{self, HOUR_TICKS, HOURS_PER_DAY, PURPOSE_STRANGER};
use super::claims::Claim;
use super::kidnap::{
    CaptiveState, DeathCause, FLAG_OUTPOST_RESCUE, FLAG_RESCUE_QUEST_OFFERED, FLAG_RUMOUR_USED,
    News, NewsKind, Reveal,
};
use super::kinship::{self, Relation};
use super::markers;
use super::people::{self, EventKind, Standing};
use super::permissions::Action;
use super::prison_camp::{
    self, BUILD_RADIUS, ESCORT_LAG_RADIUS, OutpostSite, TRAVEL_BLOCKS_PER_HOUR,
};
use super::raid_run;
use super::traders::{self, SILVER};
use super::{BlockView, ColonistId, Line, Pos, Vec3, WORKS, Work, World};
use crate::line;
use serde::{Deserialize, Serialize};

/// Captive hours after capture before a tie may offer a rescue quest (`KIDNAP.md` §6.3).
pub const RESCUE_OFFER_AFTER_HOURS: u32 = 12;
/// Captive-clock hours before an unaccepted rescue quest lapses.
pub const RESCUE_OFFER_EXPIRY_HOURS: u64 = 48;
/// Captive-clock hours after accepting before scouts bring the outpost reveal.
pub const RESCUE_SCOUT_HOURS: u64 = 12;
/// Stockpile cost to send rescue scouts.
pub const RESCUE_SILVER: u32 = 80;
pub const RESCUE_BREAD: u32 = 8;
pub const BREAD: &str = "minecraft:bread";

/// Captive-clock hours an unknown-person outpost remains open.
pub const STRANGER_EXPIRY_HOURS: u64 = 48;
/// Distance within which the unknown captive's real name is revealed (`KIDNAP.md` §6.3).
pub const NAME_REVEAL_RADIUS: f64 = 16.0;
/// High-bit mask for synthetic `OutpostSite.record_id` values used by pure strangers.
pub const STRANGER_SITE_MASK: u32 = 0x8000_0000;
/// Placeholder entity name shown before a player comes within `NAME_REVEAL_RADIUS`.
pub const UNKNOWN_ENTITY_NAME: &str = "Unknown captive";
/// Walking speed of an escorted stranger following their rescuer.
const ESCORT_FOLLOW_SPEED: f64 = 1.15;
/// Permanent enemy raider factions eligible to hold a stranger.
const STRANGER_FACTIONS: [u8; 4] = [3, 6, 7, 8];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum QuestKind {
    Rescue,
    Stranger,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StrangerCaptive {
    pub seed: u64,
    pub faction: u8,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CaptiveQuest {
    pub kind: QuestKind,
    pub record: Option<u32>,
    pub stranger: Option<StrangerCaptive>,
    pub reveal: Option<Reveal>,
    pub until: u64,
}

fn is_false(b: &bool) -> bool {
    !*b
}

/// Persisted K9 quest metadata stored on `Camp` so `CaptiveQuest` stays frozen.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuestState {
    /// Colonist who offered the active rescue quest, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rescue_offerer: Option<ColonistId>,
    /// True once rescue scouts have been paid and sent out.
    #[serde(default, skip_serializing_if = "is_false")]
    pub rescue_accepted: bool,
    /// Last captive-clock day on which the daily unknown-person roll ran.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stranger_day: Option<u64>,
    /// Synthetic `OutpostSite.record_id` for a pure-stranger outpost (`record == None`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stranger_site_id: Option<u32>,
    /// Player currently escorting the rescued stranger home.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stranger_escort: Option<u128>,
    /// Captive-clock tick at which an unseen-travelling stranger reaches the colony.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stranger_arrives: Option<u64>,
}

impl QuestState {
    pub fn is_empty(&self) -> bool {
        self.rescue_offerer.is_none()
            && !self.rescue_accepted
            && self.stranger_day.is_none()
            && self.stranger_site_id.is_none()
            && self.stranger_escort.is_none()
            && self.stranger_arrives.is_none()
    }

    fn clear_rescue(&mut self) {
        self.rescue_offerer = None;
        self.rescue_accepted = false;
    }

    fn clear_stranger(&mut self) {
        self.stranger_site_id = None;
        self.stranger_escort = None;
        self.stranger_arrives = None;
    }
}

/// Deterministic wanderer-style name for `stranger`, skipping current colonist/captive names.
pub fn stranger_name(camp: &Camp, stranger: &StrangerCaptive) -> String {
    traders::pick_name(camp, stranger.seed)
}

/// Deterministic wanderer-style primary skill and level (2..=5), matching `Camp::visitor_arrived`.
pub fn stranger_skill(stranger: &StrangerCaptive) -> (Work, u32) {
    let skill = Work::ALL[(stranger.seed % WORKS as u64) as usize];
    let level = 2 + ((stranger.seed >> 8) % 4) as u32;
    (skill, level)
}

fn site_id_with(saved_stranger_id: Option<u32>, q: &CaptiveQuest) -> Option<u32> {
    if let Some(rid) = q.record {
        return Some(rid);
    }
    if let Some(sid) = saved_stranger_id {
        return Some(sid);
    }
    q.stranger.as_ref().map(|s| STRANGER_SITE_MASK | ((s.seed as u32) & 0x7FFF_FFFF).max(1))
}

fn site_id_of(camp: &Camp, q: &CaptiveQuest) -> Option<u32> {
    site_id_with(camp.quest_state.stranger_site_id, q)
}

fn closest_tie(camp: &Camp, captive_id: ColonistId) -> Option<(ColonistId, String)> {
    let mut best: Option<(u8, i32, ColonistId, String)> = None;
    for c in &camp.colonists {
        if c.prisoner.is_some() {
            continue;
        }
        let opinion = c.bonds.colonists.get(&captive_id.0).copied().unwrap_or(0);
        let tier = match kinship::relation(&camp.kin, c.id, captive_id) {
            Some(Relation::Lover) => 3,
            Some(Relation::Parent | Relation::Child | Relation::Sibling) => 2,
            None if matches!(people::standing(opinion), Standing::Friend | Standing::Friendly) => 1,
            None => 0,
        };
        if tier == 0 {
            continue;
        }
        let better = match &best {
            None => true,
            Some((bt, bo, bid, _)) => (tier, opinion, std::cmp::Reverse(c.id.0)) > (*bt, *bo, std::cmp::Reverse(bid.0)),
        };
        if better {
            best = Some((tier, opinion, c.id, c.name.clone()));
        }
    }
    best.map(|(_, _, id, name)| (id, name))
}

fn count_item(camp: &Camp, w: &dyn World, item: &str) -> u32 {
    camp.rt
        .stockpiles
        .iter()
        .filter_map(|&p| w.container(p))
        .map(|c| c.get(item).copied().unwrap_or(0))
        .sum()
}

fn take_item(camp: &Camp, w: &mut dyn World, item: &str, cost: u32) {
    let mut left = cost;
    for &p in &camp.rt.stockpiles {
        if left == 0 {
            break;
        }
        left -= w.stock_take(p, item, left).min(left);
    }
}

fn matches_name(actual: &str, query: &str) -> bool {
    let spaced = query.replace('_', " ");
    actual.eq_ignore_ascii_case(query) || actual.eq_ignore_ascii_case(&spaced)
}

fn find_rescue_quest<'a>(camp: &'a Camp, name: &str) -> Option<(usize, u32, String)> {
    for (qi, q) in camp.quests.iter().enumerate() {
        if q.kind != QuestKind::Rescue {
            continue;
        }
        let Some(rid) = q.record else { continue };
        let Some(rec) = camp.kidnapped.iter().find(|r| r.info.record_id == rid) else {
            continue;
        };
        if matches_name(&rec.info.name, name) {
            return Some((qi, rid, rec.info.name.clone()));
        }
    }
    None
}

/// Queues acceptance of the active rescue quest for `name` (`/foundry quest accept <name>`).
/// Requires `ManageHuts`; goods are checked and taken once on the next camp tick.
pub fn queue_accept(camp: &mut Camp, name: &str, player: u128) -> Result<Line, Line> {
    if !camp.can(player, Action::ManageHuts) {
        return Err(line!(
            "message.foundry_settlements.no_manage_huts",
            "Your rank may not manage huts."
        ));
    }
    let Some((qi, _, rec_name)) = find_rescue_quest(camp, name) else {
        return Err(line!(
            "error.foundry_settlements.quest_not_found",
            "No rescue quest is open for %s.",
            name.replace('_', " ")
        ));
    };
    if camp.quest_state.rescue_accepted {
        return Err(line!(
            "error.foundry_settlements.quest_already_accepted",
            "Scouts are already searching for %s.",
            rec_name
        ));
    }
    if camp.captive_clock >= camp.quests[qi].until {
        return Err(line!(
            "error.foundry_settlements.quest_expired",
            "The rescue quest for %s has lapsed.",
            rec_name
        ));
    }
    camp.rt.captivity.quest_queue.push((name.to_owned(), player));
    Ok(line!(
        "message.foundry_settlements.quest_accept_queued",
        "Rescue scouts for %s queued.",
        rec_name
    ))
}

pub fn queue_accept_record(camp: &mut Camp, record: u32, player: u128) -> Result<Line, Line> {
    if !camp.can(player, Action::ManageHuts) {
        return Err(line!(
            "message.foundry_settlements.no_manage_huts",
            "Your rank may not manage huts."
        ));
    }
    let Some(qi) = camp.quests.iter().position(|q| q.kind == QuestKind::Rescue && q.record == Some(record)) else {
        return Err(line!(
            "error.foundry_settlements.quest_not_found",
            "No rescue quest is open for %s.",
            record
        ));
    };
    let Some(rec_name) = camp.kidnapped.iter().find(|r| r.info.record_id == record).map(|r| r.info.name.clone()) else {
        return Err(line!(
            "error.foundry_settlements.quest_not_found",
            "No rescue quest is open for %s.",
            record
        ));
    };
    if camp.quest_state.rescue_accepted {
        return Err(line!(
            "error.foundry_settlements.quest_already_accepted",
            "Scouts are already searching for %s.",
            rec_name
        ));
    }
    if camp.captive_clock >= camp.quests[qi].until {
        return Err(line!(
            "error.foundry_settlements.quest_expired",
            "The rescue quest for %s has lapsed.",
            rec_name
        ));
    }
    camp.rt.captivity.quest_queue.push((rec_name.clone(), player));
    Ok(line!(
        "message.foundry_settlements.quest_accept_queued",
        "Rescue scouts for %s queued.",
        rec_name
    ))
}

pub fn rescue_quest_hours(camp: &Camp, record: u32) -> Option<(u32, bool)> {
    let q = camp.quests.iter().find(|q| q.kind == QuestKind::Rescue && q.record == Some(record))?;
    if camp.captive_clock >= q.until {
        return None;
    }
    let rec = camp.kidnapped.iter().find(|r| r.info.record_id == record)?;
    if rec.reveal.is_some() {
        return None;
    }
    let hours_left = (q.until.saturating_sub(camp.captive_clock) / HOUR_TICKS) as u32;
    Some((hours_left, camp.quest_state.rescue_accepted))
}

pub fn stranger_quest_display(camp: &Camp) -> Option<(Option<String>, Pos, u32)> {
    let q = camp.quests.iter().find(|q| q.kind == QuestKind::Stranger)?;
    let rev = q.reveal.as_ref()?;
    if camp.captive_clock >= q.until && !rev.built {
        return None;
    }
    let hours_left = (q.until.saturating_sub(camp.captive_clock) / HOUR_TICKS) as u32;
    let name = if rev.named {
        q.record
            .and_then(|rid| camp.kidnapped.iter().find(|r| r.info.record_id == rid))
            .map(|r| r.info.name.clone())
            .or_else(|| q.stranger.as_ref().map(|s| stranger_name(camp, s)))
    } else {
        None
    };
    Some((name, rev.pos, hours_left))
}

fn process_one_accept(camp: &mut Camp, w: &mut dyn World, name: &str, player: u128) {
    if !camp.can(player, Action::ManageHuts) {
        return;
    }
    if camp.quest_state.rescue_accepted {
        return;
    }
    let Some((qi, rid, rec_name)) = find_rescue_quest(camp, name) else {
        return;
    };
    if camp.captive_clock >= camp.quests[qi].until {
        return;
    }
    let Some(rec) = camp.kidnapped.iter().find(|r| r.info.record_id == rid) else {
        return;
    };
    if rec.state != CaptiveState::Held || rec.reveal.is_some() {
        return;
    }
    let have_silver = count_item(camp, w, SILVER);
    let have_bread = count_item(camp, w, BREAD);
    if have_silver < RESCUE_SILVER || have_bread < RESCUE_BREAD {
        camp.rt.jail.notes.push(line!(
            "error.foundry_settlements.quest_short",
            "Not enough supplies in the stockpile: need %s silver and %s bread (have %s silver, %s bread).",
            RESCUE_SILVER,
            RESCUE_BREAD,
            have_silver,
            have_bread
        ));
        return;
    }
    take_item(camp, w, SILVER, RESCUE_SILVER);
    take_item(camp, w, BREAD, RESCUE_BREAD);
    camp.quest_state.rescue_accepted = true;
    camp.quests[qi].until = camp
        .captive_clock
        .saturating_add(RESCUE_SCOUT_HOURS.saturating_mul(HOUR_TICKS));
    camp.rt.jail.notes.push(line!(
        "message.foundry_settlements.quest_scouts_sent",
        "Scouts left with %s silver and %s bread to find %s (%s h).",
        RESCUE_SILVER,
        RESCUE_BREAD,
        rec_name,
        RESCUE_SCOUT_HOURS
    ));
}

/// Drains queued rescue-quest accepts in one step so duplicate presses only charge supplies once.
pub fn process_queue(camp: &mut Camp, w: &mut dyn World, _now: u64) {
    if camp.rt.captivity.quest_queue.is_empty() {
        return;
    }
    let queued = std::mem::take(&mut camp.rt.captivity.quest_queue);
    for (name, player) in queued {
        process_one_accept(camp, w, &name, player);
    }
}

fn try_offer_rescue(camp: &mut Camp) {
    if camp.quests.iter().any(|q| q.kind == QuestKind::Rescue) {
        return;
    }
    if !camp.has_room(super::scheduler::Cap::Quests, super::quests::under_way(camp)) {
        return;
    }
    for i in 0..camp.kidnapped.len() {
        let rec = &camp.kidnapped[i];
        if rec.state != CaptiveState::Held
            || rec.hours < RESCUE_OFFER_AFTER_HOURS
            || (rec.flags & (FLAG_RUMOUR_USED | FLAG_RESCUE_QUEST_OFFERED)) != 0
            || rec.rumour.is_some()
            || rec.reveal.is_some()
        {
            continue;
        }
        let cid = ColonistId(rec.info.record_id);
        let Some((offerer_id, offerer_name)) = closest_tie(camp, cid) else {
            continue;
        };
        let rid = rec.info.record_id;
        let rec_name = rec.info.name.clone();
        let cmd_name = rec_name.replace(' ', "_");
        camp.kidnapped[i].flags |= FLAG_RESCUE_QUEST_OFFERED;
        let until = camp
            .captive_clock
            .saturating_add(RESCUE_OFFER_EXPIRY_HOURS.saturating_mul(HOUR_TICKS));
        camp.quests.push(CaptiveQuest {
            kind: QuestKind::Rescue,
            record: Some(rid),
            stranger: None,
            reveal: None,
            until,
        });
        camp.quest_state.rescue_offerer = Some(offerer_id);
        camp.quest_state.rescue_accepted = false;
        camp.rt.jail.notes.push(line!(
            "message.foundry_settlements.quest_rescue_offered",
            "%s asks you to find %s (%s silver, %s bread; /foundry quest accept %s).",
            offerer_name,
            rec_name,
            RESCUE_SILVER,
            RESCUE_BREAD,
            cmd_name
        ));
        return;
    }
}

fn advance_rescue_quest(camp: &mut Camp, w: &mut dyn World, now: u64) {
    let Some(qi) = camp.quests.iter().position(|q| q.kind == QuestKind::Rescue) else {
        return;
    };
    let Some(rid) = camp.quests[qi].record else {
        camp.quests.remove(qi);
        camp.quest_state.clear_rescue();
        return;
    };
    let rec_info = camp
        .kidnapped
        .iter()
        .find(|r| r.info.record_id == rid)
        .map(|r| (r.state, r.reveal.is_some(), r.info.name.clone()));
    let Some((state, has_reveal, rec_name)) = rec_info else {
        camp.quests.remove(qi);
        camp.quest_state.clear_rescue();
        return;
    };
    if state != CaptiveState::Held || has_reveal {
        camp.quests.remove(qi);
        camp.quest_state.clear_rescue();
        return;
    }
    if camp.captive_clock < camp.quests[qi].until {
        return;
    }
    if camp.quest_state.rescue_accepted {
        let _ = super::rumour::deliver(camp, w, rid, now, true);
        camp.quests.remove(qi);
        camp.quest_state.clear_rescue();
    } else {
        camp.quests.remove(qi);
        camp.quest_state.clear_rescue();
        camp.rt.jail.notes.push(line!(
            "message.foundry_settlements.quest_rescue_lapsed",
            "The offer to search for %s lapsed.",
            rec_name
        ));
    }
}

fn spawn_unknown_quest(camp: &mut Camp, w: &dyn World, salt: u64) -> Result<Line, Line> {
    if camp.quests.iter().any(|q| q.kind == QuestKind::Stranger) {
        return Err(line!(
            "error.foundry_settlements.quest_stranger_active",
            "An unknown-person quest is already active."
        ));
    }
    if !camp.has_room(super::scheduler::Cap::Quests, super::quests::under_way(camp)) {
        return Err(line!(
            "error.foundry_settlements.quest_stranger_active",
            "An unknown-person quest is already active."
        ));
    }
    let world_seed = w.world_seed();
    let camp_seed = camp.seed();
    let rules = camp.rt.rules.clone();
    let claim = Claim::of(camp);
    let center = camp.center;

    let unknown_held: Vec<usize> = camp
        .kidnapped
        .iter()
        .enumerate()
        .filter(|(_, r)| {
            r.state == CaptiveState::Held
                && captivity::known_status(r) == NewsKind::Unknown
                && r.reveal.is_none()
                && r.rumour.is_none()
        })
        .map(|(i, _)| i)
        .collect();

    let mut rng_known = captivity::roll(world_seed, camp_seed, 0, salt, PURPOSE_STRANGER, 1);
    let known_pct = rules.captive_stranger_known_percent.clamp(0, 100) as u64;
    let use_known = !unknown_held.is_empty() && (rng_known.next_u64() % 100) < known_pct;

    let clock_hours = (camp.captive_clock / HOUR_TICKS) as u32;
    let reveal_until = clock_hours.saturating_add(STRANGER_EXPIRY_HOURS as u32);
    let quest_until = camp
        .captive_clock
        .saturating_add(STRANGER_EXPIRY_HOURS.saturating_mul(HOUR_TICKS));

    let pos = if use_known {
        let pick_idx = unknown_held[(rng_known.next_u64() as usize) % unknown_held.len()];
        let rid = camp.kidnapped[pick_idx].info.record_id;
        let faction = camp.kidnapped[pick_idx].info.faction;
        let level = camp.kidnapped[pick_idx].colonist.level();
        let Some(pos) = prison_camp::pick_spot_for(camp, faction, rid, salt, world_seed, |p| {
            claim.holds(p) || w.foreign_claim(p, center)
        }) else {
            return Err(line!(
                "error.foundry_settlements.captive_no_spot",
                "Could not find an unclaimed spot for the outpost."
            ));
        };
        let guards = prison_camp::guard_count(&rules, level);
        camp.quest_state.clear_stranger();
        camp.quests.push(CaptiveQuest {
            kind: QuestKind::Stranger,
            record: Some(rid),
            stranger: None,
            reveal: Some(Reveal {
                pos,
                until: reveal_until,
                named: false,
                guards,
                built: false,
                sleeper: false,
                spied: false,
                read: false,
            }),
            until: quest_until,
        });
        pos
    } else {
        let seed = captivity::mix(world_seed, camp_seed, 0, salt, PURPOSE_STRANGER, 2);
        let faction = STRANGER_FACTIONS[(seed as usize) % STRANGER_FACTIONS.len()];
        let stranger = StrangerCaptive { seed, faction };
        let (_, level) = stranger_skill(&stranger);
        let site_id = STRANGER_SITE_MASK | ((seed as u32) & 0x7FFF_FFFF).max(1);
        let Some(pos) = prison_camp::pick_spot_for(camp, faction, site_id, salt, world_seed, |p| {
            claim.holds(p) || w.foreign_claim(p, center)
        }) else {
            return Err(line!(
                "error.foundry_settlements.captive_no_spot",
                "Could not find an unclaimed spot for the outpost."
            ));
        };
        let guards = prison_camp::guard_count(&rules, level);
        camp.quest_state.clear_stranger();
        camp.quest_state.stranger_site_id = Some(site_id);
        camp.quests.push(CaptiveQuest {
            kind: QuestKind::Stranger,
            record: None,
            stranger: Some(stranger),
            reveal: Some(Reveal {
                pos,
                until: reveal_until,
                named: false,
                guards,
                built: false,
                sleeper: false,
                spied: false,
                read: false,
            }),
            until: quest_until,
        });
        pos
    };

    let origin = camp.hall.unwrap_or(camp.center);
    let dist = markers::distance_blocks(origin, pos);
    let dir = raid_run::direction(origin, pos);
    let note = line!(
        "message.foundry_settlements.quest_stranger_spotted",
        "Someone is being held at %s %s (%s blocks %s, %s h left).",
        pos[0],
        pos[2],
        dist,
        dir,
        STRANGER_EXPIRY_HOURS
    );
    camp.rt.jail.notes.push(note.clone());
    Ok(note)
}

/// Debug command helper (`/foundry captive stranger`, op 2): starts an unknown-person quest now.
pub fn force_stranger(camp: &mut Camp, w: &dyn World, now: u64) -> Result<Line, Line> {
    spawn_unknown_quest(camp, w, now ^ camp.captive_clock)
}

fn try_roll_stranger(camp: &mut Camp, w: &dyn World) {
    let day_ticks = u64::from(HOURS_PER_DAY) * HOUR_TICKS;
    let today = camp.captive_clock / day_ticks;
    let prev = camp.quest_state.stranger_day;
    if prev == Some(today) {
        return;
    }
    camp.quest_state.stranger_day = Some(today);
    let crossed_day = match prev {
        Some(p) => today > p,
        None => today > 0,
    };
    if !crossed_day || camp.quests.iter().any(|q| q.kind == QuestKind::Stranger) {
        return;
    }
    let pct = camp.rt.rules.captive_stranger_percent.clamp(0, 100) as u64;
    if pct == 0 {
        return;
    }
    let mut rng = captivity::roll(w.world_seed(), camp.seed(), 0, today, PURPOSE_STRANGER, 0);
    if (rng.next_u64() % 100) < pct {
        let _ = spawn_unknown_quest(camp, w, today);
    }
}

fn reveal_name_if_close(camp: &mut Camp, w: &mut dyn World) {
    let Some(qi) = camp.quests.iter().position(|q| q.kind == QuestKind::Stranger) else {
        return;
    };
    let Some(rev) = camp.quests[qi].reveal.clone() else {
        return;
    };
    if rev.named || !w.player_within(rev.pos, NAME_REVEAL_RADIUS) {
        return;
    }
    let real_name = if let Some(rid) = camp.quests[qi].record {
        let Some(rec) = camp.kidnapped.iter_mut().find(|r| r.info.record_id == rid) else {
            return;
        };
        rec.news = News { what: NewsKind::Alive, hour: rec.hours };
        rec.info.name.clone()
    } else if let Some(stranger) = camp.quests[qi].stranger.clone() {
        stranger_name(camp, &stranger)
    } else {
        return;
    };
    if let Some(r) = camp.quests[qi].reveal.as_mut() {
        r.named = true;
    }
    if let Some(sid) = site_id_of(camp, &camp.quests[qi]) {
        if let Some(uuid) = camp
            .outpost_sites
            .iter()
            .find(|s| s.record_id == sid)
            .and_then(|s| s.captive_entity)
        {
            w.guest_rename(uuid, &real_name);
        }
    }
    camp.rt.jail.notes.push(line!(
        "message.foundry_settlements.quest_stranger_identified",
        "The captive at the outpost is %s.",
        real_name
    ));
}

fn try_build_stranger_outpost(camp: &mut Camp, w: &mut dyn World, qi: usize, now: u64) -> bool {
    let Some(rev) = camp.quests[qi].reveal.clone() else {
        return false;
    };
    if rev.built || !w.player_within(rev.pos, BUILD_RADIUS) {
        return false;
    }
    // If this is a known captive who died before anyone reached the outpost, learn on arrival.
    if let Some(rid) = camp.quests[qi].record {
        if let Some(rec_idx) = camp.kidnapped.iter().position(|r| r.info.record_id == rid) {
            if matches!(camp.kidnapped[rec_idx].state, CaptiveState::Dead { .. }) {
                let name = camp.kidnapped[rec_idx].info.name.clone();
                let hour = camp.kidnapped[rec_idx].hours;
                camp.kidnapped[rec_idx].news = News { what: NewsKind::Dead, hour };
                super::captive_thoughts::on_learned_death(camp, rid, &name, now);
                camp.rt.jail.notes.push(line!(
                    "message.foundry_settlements.captive_found_dead",
                    "%s was found dead at the outpost.",
                    name
                ));
                captivity::close_record(camp, rec_idx, NewsKind::Dead, now);
                camp.quests.remove(qi);
                camp.quest_state.clear_stranger();
                return true;
            }
        }
    }
    let origin = match prison_camp::find_build_surface(camp, w, rev.pos) {
        Ok(surface) => surface,
        Err(Some(shifted)) => {
            if let Some(r) = camp.quests[qi].reveal.as_mut() {
                r.pos = shifted;
            }
            return false;
        }
        Err(None) => return false,
    };
    let Some(site_id) = site_id_of(camp, &camp.quests[qi]) else {
        return false;
    };
    let (faction, level, downed) = if let Some(rid) = camp.quests[qi].record {
        let Some(rec) = camp.kidnapped.iter().find(|r| r.info.record_id == rid) else {
            return false;
        };
        (
            rec.info.faction,
            rec.colonist.level(),
            rec.colonist.body.capacities().is_downed(),
        )
    } else if let Some(stranger) = camp.quests[qi].stranger.as_ref() {
        let (_, lvl) = stranger_skill(stranger);
        (stranger.faction, lvl, false)
    } else {
        return false;
    };
    // Keep the entity's name hidden until a player comes within `NAME_REVEAL_RADIUS` (16 blocks).
    let display_name = if rev.named {
        if let Some(rid) = camp.quests[qi].record {
            camp.kidnapped
                .iter()
                .find(|r| r.info.record_id == rid)
                .map_or_else(|| UNKNOWN_ENTITY_NAME.to_owned(), |r| r.info.name.clone())
        } else if let Some(stranger) = camp.quests[qi].stranger.as_ref() {
            stranger_name(camp, stranger)
        } else {
            UNKNOWN_ENTITY_NAME.to_owned()
        }
    } else {
        UNKNOWN_ENTITY_NAME.to_owned()
    };
    let site = prison_camp::build_site_blocks_and_guards(
        camp,
        w,
        site_id,
        faction,
        level,
        rev.guards,
        &display_name,
        downed,
        origin,
    );
    if let Some(r) = camp.quests[qi].reveal.as_mut() {
        r.pos = origin;
        r.built = true;
        r.guards = if w.peaceful() { 0 } else { site.guard_entities.len() as u8 };
    }
    camp.outpost_sites.retain(|s| s.record_id != site_id);
    camp.outpost_sites.push(site);
    false
}

/// Player right-clicked a quest outpost captive entity (delegated from `prison_camp::try_free_captive`).
pub fn try_free_quest_captive(
    camp: &mut Camp,
    player: u128,
    is_spectator: bool,
    captive_uuid: u128,
) -> Result<(u32, Line), Line> {
    let Some(site_idx) = camp
        .outpost_sites
        .iter()
        .position(|s| s.captive_entity == Some(captive_uuid))
    else {
        return Err(line!(
            "error.foundry_settlements.captive_not_found",
            "No captive is held here."
        ));
    };
    let site_id = camp.outpost_sites[site_idx].record_id;
    let Some(qi) = camp
        .quests
        .iter()
        .position(|q| q.kind == QuestKind::Stranger && site_id_of(camp, q) == Some(site_id))
    else {
        return Err(line!(
            "error.foundry_settlements.captive_not_found",
            "No captive is held here."
        ));
    };
    if is_spectator {
        return Err(line!(
            "error.foundry_settlements.captive_spectator",
            "Spectators cannot free captives."
        ));
    }
    if !camp.can(player, Action::AccessHuts) {
        return Err(line!(
            "error.foundry_settlements.captive_members_only",
            "Only colony members may free %s.",
            UNKNOWN_ENTITY_NAME
        ));
    }
    if camp.quest_state.stranger_escort.is_some() {
        return Err(line!(
            "error.foundry_settlements.captive_already_freed",
            "%s is already being escorted.",
            UNKNOWN_ENTITY_NAME
        ));
    }
    let guards = camp.quests[qi].reveal.as_ref().map_or(0, |r| r.guards);
    if guards > 0 {
        return Err(line!(
            "error.foundry_settlements.captive_guarded",
            "Defeat the %s remaining guards before freeing %s.",
            guards,
            UNKNOWN_ENTITY_NAME
        ));
    }

    // Move outpost blocks into `Camp.ruins`, keeping `captive_entity` in `outpost_sites` for escort.
    let origin = camp.outpost_sites[site_idx].origin;
    let blocks = std::mem::take(&mut camp.outpost_sites[site_idx].blocks);
    camp.outpost_sites[site_idx].guard_entities.clear();
    prison_camp::move_blocks_to_ruins(camp, origin, blocks);

    // Case 1: Known captive discovered through the unknown-person quest -> hand off to K7a escort.
    if let Some(rid) = camp.quests[qi].record {
        if let Some(rec_idx) = camp.kidnapped.iter().position(|r| r.info.record_id == rid) {
            let rec = &mut camp.kidnapped[rec_idx];
            rec.state = CaptiveState::Escorted { player };
            rec.state_hour = rec.hours;
            rec.news = News { what: NewsKind::Alive, hour: rec.hours };
            rec.flags |= FLAG_OUTPOST_RESCUE;
            let name = rec.info.name.clone();
            camp.quests.remove(qi);
            camp.quest_state.clear_stranger();
            camp.quests.retain(|q| !(q.kind == QuestKind::Rescue && q.record == Some(rid)));
            if !camp.quests.iter().any(|q| q.kind == QuestKind::Rescue) {
                camp.quest_state.clear_rescue();
            }
            let msg = line!(
                "message.foundry_settlements.captive_freed_escort",
                "%s has been freed and is following you home.",
                name
            );
            camp.rt.jail.notes.push(msg.clone());
            return Ok((rid, msg));
        }
    }

    // Case 2: Pure stranger -> escort home to join (if room) or leave with thanks.
    let name = camp.quests[qi]
        .stranger
        .as_ref()
        .map_or_else(|| UNKNOWN_ENTITY_NAME.to_owned(), |s| stranger_name(camp, s));
    camp.quests[qi].reveal = None;
    camp.quest_state.stranger_escort = Some(player);
    camp.quest_state.stranger_arrives = None;
    let msg = line!(
        "message.foundry_settlements.captive_freed_escort",
        "%s has been freed and is following you home.",
        name
    );
    camp.rt.jail.notes.push(msg.clone());
    Ok((site_id, msg))
}

/// Resolves a rescued stranger arriving at the colony: joins with wanderer skill if there is room
/// under `camp.cap()`, otherwise leaves with thanks.
pub fn finish_stranger_arrival(
    camp: &mut Camp,
    w: &mut dyn World,
    captive_uuid: Option<u128>,
    now: u64,
) -> bool {
    let Some(qi) = camp
        .quests
        .iter()
        .position(|q| q.kind == QuestKind::Stranger && q.stranger.is_some())
    else {
        camp.quest_state.clear_stranger();
        return false;
    };
    let Some(stranger) = camp.quests[qi].stranger.clone() else {
        return false;
    };
    let site_id = site_id_of(camp, &camp.quests[qi]);
    let name = stranger_name(camp, &stranger);
    let (skill, level) = stranger_skill(&stranger);
    let has_room = camp.colonists.iter().filter(|c| c.prisoner.is_none()).count() < camp.cap();

    if !has_room {
        if let Some(u) = captive_uuid {
            w.guest_remove(u);
        }
        if let Some(sid) = site_id {
            camp.outpost_sites.retain(|s| s.record_id != sid);
        }
        camp.quests.remove(qi);
        camp.quest_state.clear_stranger();
        camp.rt.jail.notes.push(line!(
            "message.foundry_settlements.quest_stranger_full",
            "%s thanked you for the rescue and moved on.",
            name
        ));
        return true;
    }

    let uuid = if let Some(u) = captive_uuid.filter(|&u| w.guest_pos(u).is_some()) {
        w.outpost_clear_tags(u);
        w.outpost_set_captive_free(u, true);
        w.guest_rename(u, &name);
        u
    } else {
        let spot = camp.edge_spot(w, stranger.seed ^ now).or_else(|| {
            let fallback = camp.hall.unwrap_or(camp.center);
            (w.block(fallback) != BlockView::Unloaded).then_some(fallback)
        });
        let Some(spot) = spot else { return false };
        let Ok(u) = w.guest_spawn(&name, traders::centre(spot)) else {
            return false;
        };
        u
    };

    if let Some(sid) = site_id {
        camp.outpost_sites.retain(|s| s.record_id != sid);
    }
    camp.quests.remove(qi);
    camp.quest_state.clear_stranger();

    if let Some(cid) = camp.recruit(uuid, &name, now) {
        if let Some(i) = camp.index(cid) {
            let c = &mut camp.colonists[i];
            c.begin_offering(skill, level);
            c.memory.record(now, EventKind::Welcomed);
            camp.bring_conditions(i);
        }
        let cname = camp.name.clone();
        camp.rt.jail.notes.push(line!(
            "message.foundry_settlements.quest_stranger_joined",
            "%s, the rescued stranger, joined %s.",
            name,
            cname
        ));
        true
    } else {
        w.guest_remove(uuid);
        camp.rt.jail.notes.push(line!(
            "message.foundry_settlements.quest_stranger_full",
            "%s thanked you for the rescue and moved on.",
            name
        ));
        true
    }
}

fn block_of(p: Vec3) -> Pos {
    [p[0].floor() as i32, p[1].floor() as i32, p[2].floor() as i32]
}

fn dist3(a: Vec3, b: Vec3) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

/// Runs every 20 ticks (`kidnap::tick`): reveals an unknown captive's name within 16 blocks and
/// guides an escorted stranger home (falling back to unseen travel if they lag or unload).
pub fn tick(camp: &mut Camp, w: &mut dyn World, now: u64) {
    reveal_name_if_close(camp, w);

    let Some(player) = camp.quest_state.stranger_escort else {
        return;
    };
    let Some(qi) = camp
        .quests
        .iter()
        .position(|q| q.kind == QuestKind::Stranger && q.stranger.is_some())
    else {
        camp.quest_state.stranger_escort = None;
        return;
    };
    let Some(site_id) = site_id_of(camp, &camp.quests[qi]) else {
        camp.quest_state.stranger_escort = None;
        return;
    };
    let site_info = camp
        .outpost_sites
        .iter()
        .find(|s| s.record_id == site_id)
        .map(|s| (s.origin, s.captive_entity));
    let captive_uuid = site_info.and_then(|(_, u)| u);
    let cpos = captive_uuid.and_then(|u| w.guest_pos(u));
    let claim = Claim::of(camp);
    if let Some(cp) = cpos {
        if claim.holds(block_of(cp)) {
            let _ = finish_stranger_arrival(camp, w, captive_uuid, now);
            return;
        }
    }
    let ppos = w.player_pos(player);
    let close = match (cpos, ppos) {
        (Some(cp), Some(pp)) => dist3(cp, pp) <= ESCORT_LAG_RADIUS,
        _ => false,
    };
    if close {
        if let (Some(u), Some(pp)) = (captive_uuid, ppos) {
            w.guest_walk(u, block_of(pp), ESCORT_FOLLOW_SPEED);
        }
    } else {
        let home = camp.hall.unwrap_or(camp.center);
        let from = cpos.map(block_of).or_else(|| site_info.map(|(o, _)| o)).unwrap_or(home);
        let dist_blocks = f64::from(markers::distance_blocks(from, home));
        let travel_hours = ((dist_blocks / TRAVEL_BLOCKS_PER_HOUR).ceil() as u64).max(1);
        camp.quest_state.stranger_escort = None;
        camp.quest_state.stranger_arrives = Some(camp.captive_clock.saturating_add(travel_hours * HOUR_TICKS));
        if let Some(u) = captive_uuid {
            w.guest_remove(u);
        }
        camp.outpost_sites.retain(|s| s.record_id != site_id);
        let name = camp.quests[qi]
            .stranger
            .as_ref()
            .map_or_else(|| UNKNOWN_ENTITY_NAME.to_owned(), |s| stranger_name(camp, s));
        camp.rt.jail.notes.push(line!(
            "message.foundry_settlements.captive_travel_unseen",
            "%s fell behind and is making their own way home.",
            name
        ));
    }
}

/// Runs on the 200-tick social pass (`captivity::social_pass`).
pub fn pass(camp: &mut Camp, w: &mut dyn World, now: u64) {
    process_queue(camp, w, now);
    advance_rescue_quest(camp, w, now);
    try_offer_rescue(camp);

    // Handle unseen-travelling stranger arrival.
    if let Some(arrives) = camp.quest_state.stranger_arrives {
        if camp.captive_clock >= arrives {
            let _ = finish_stranger_arrival(camp, w, None, now);
        }
    }

    // Advance active unknown-person outpost quest (expiry, name reveal, lazy build).
    if let Some(qi) = camp.quests.iter().position(|q| q.kind == QuestKind::Stranger) {
        if camp.quest_state.stranger_escort.is_none() && camp.quest_state.stranger_arrives.is_none() {
            if let Some(rev) = camp.quests[qi].reveal.clone() {
                if camp.captive_clock >= camp.quests[qi].until
                    && !(rev.built && w.player_within(rev.pos, BUILD_RADIUS))
                {
                    if let Some(sid) = site_id_of(camp, &camp.quests[qi]) {
                        if let Some(site) = prison_camp::detach_site_to_ruins(camp, sid) {
                            for g in site.guard_entities {
                                w.raider_remove(g);
                            }
                            if let Some(c) = site.captive_entity {
                                w.guest_remove(c);
                            }
                        }
                    }
                    camp.quests.remove(qi);
                    camp.quest_state.clear_stranger();
                    camp.rt.jail.notes.push(line!(
                        "message.foundry_settlements.quest_stranger_expired",
                        "The unknown captive camp moved on."
                    ));
                } else if !rev.built {
                    let _ = try_build_stranger_outpost(camp, w, qi, now);
                }
            }
        }
    }
    reveal_name_if_close(camp, w);

    // Daily unknown-person roll (after expiry so a new day can roll once the old one ends).
    try_roll_stranger(camp, w);
}

/// Updates `Reveal.guards` when a guard dies at a quest outpost.
pub fn on_guard_died(camp: &mut Camp, site_id: u32, remaining: u8) {
    let saved_sid = camp.quest_state.stranger_site_id;
    for q in &mut camp.quests {
        if q.kind == QuestKind::Stranger && site_id_with(saved_sid, q) == Some(site_id) {
            if let Some(rev) = q.reveal.as_mut() {
                rev.guards = remaining;
            }
            return;
        }
    }
}

/// Handles a quest outpost captive entity dying. Returns `true` if `site_id` belonged to a quest.
pub fn on_captive_died(camp: &mut Camp, site_id: u32, now: u64) -> bool {
    let Some(qi) = camp
        .quests
        .iter()
        .position(|q| q.kind == QuestKind::Stranger && site_id_of(camp, q) == Some(site_id))
    else {
        return false;
    };
    let _ = prison_camp::detach_site_to_ruins(camp, site_id);
    if let Some(rid) = camp.quests[qi].record {
        if let Some(rec_idx) = camp.kidnapped.iter().position(|r| r.info.record_id == rid) {
            let name = camp.kidnapped[rec_idx].info.name.clone();
            let hour = camp.kidnapped[rec_idx].hours;
            camp.kidnapped[rec_idx].state = CaptiveState::Dead { cause: DeathCause::Outpost };
            camp.kidnapped[rec_idx].state_hour = hour;
            camp.kidnapped[rec_idx].reveal = None;
            camp.kidnapped[rec_idx].news = News { what: NewsKind::Dead, hour };
            super::captive_thoughts::on_learned_death(camp, rid, &name, now);
            camp.rt.jail.notes.push(line!(
                "message.foundry_settlements.captive_died_outpost",
                "%s died at the outpost.",
                name
            ));
            captivity::close_record(camp, rec_idx, NewsKind::Dead, now);
        }
    } else {
        camp.rt.jail.notes.push(line!(
            "message.foundry_settlements.quest_stranger_died",
            "The captive at the outpost died."
        ));
    }
    camp.quests.remove(qi);
    camp.quest_state.clear_stranger();
    true
}

/// Whether `site` belongs to an active quest outpost or escorted stranger (for stale-entity checks).
pub fn is_known_entity(
    camp: &Camp,
    site: &OutpostSite,
    matches_captive: bool,
    matches_guard: bool,
) -> bool {
    for q in &camp.quests {
        if q.kind != QuestKind::Stranger || site_id_of(camp, q) != Some(site.record_id) {
            continue;
        }
        if matches_guard && q.reveal.is_some() {
            return true;
        }
        if matches_captive && (q.reveal.is_some() || camp.quest_state.stranger_escort.is_some()) {
            return true;
        }
    }
    false
}

/// Player-visible lines for active quests shown in `/foundry captives` (never leaks unnamed stranger).
pub fn quest_lines(camp: &Camp) -> Vec<Line> {
    let mut out = Vec::new();
    for q in &camp.quests {
        let hours_left = (q.until.saturating_sub(camp.captive_clock) / HOUR_TICKS) as u32;
        match q.kind {
            QuestKind::Rescue => {
                let Some(rid) = q.record else { continue };
                let Some(rec) = camp.kidnapped.iter().find(|r| r.info.record_id == rid) else {
                    continue;
                };
                if camp.quest_state.rescue_accepted {
                    out.push(line!(
                        "message.foundry_settlements.quest_rescue_scouts_row",
                        "Quest: Scouts searching for %s (%s h left)",
                        rec.info.name.clone(),
                        hours_left
                    ));
                } else {
                    let cmd_name = rec.info.name.replace(' ', "_");
                    out.push(line!(
                        "message.foundry_settlements.quest_rescue_row",
                        "Quest: Find %s (%s h left; /foundry quest accept %s)",
                        rec.info.name.clone(),
                        hours_left,
                        cmd_name
                    ));
                }
            }
            QuestKind::Stranger => {
                if let Some(rev) = &q.reveal {
                    if rev.named {
                        let name = q
                            .record
                            .and_then(|rid| camp.kidnapped.iter().find(|r| r.info.record_id == rid))
                            .map(|r| r.info.name.clone())
                            .or_else(|| q.stranger.as_ref().map(|s| stranger_name(camp, s)))
                            .unwrap_or_else(|| UNKNOWN_ENTITY_NAME.to_owned());
                        out.push(line!(
                            "message.foundry_settlements.quest_stranger_named_row",
                            "Quest: %s held at %s %s (%s h left)",
                            name,
                            rev.pos[0],
                            rev.pos[2],
                            hours_left
                        ));
                    } else {
                        out.push(line!(
                            "message.foundry_settlements.quest_stranger_row",
                            "Quest: Someone is being held at %s %s (%s h left)",
                            rev.pos[0],
                            rev.pos[2],
                            hours_left
                        ));
                    }
                }
            }
        }
    }
    out
}
