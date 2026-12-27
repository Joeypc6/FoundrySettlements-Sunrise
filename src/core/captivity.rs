use super::body::{self, Medicine, Rest, Rng, TendCtx};
use super::camp::Camp;
use super::downed_fate::{self, DAY, Kidnapped};
use super::kidnap::{
    self, CaptiveState, DeathCause, FLAG_DEATH_NEWS_ROLLED, FLAG_ESCAPED, FLAG_OUTPOST_RESCUE, KidnappedRecord, News, NewsKind,
};
use super::people::Trait;
use super::rules::Rules;
use super::traders;
use super::{BlockView, ColonistId, Line, World};
use crate::line;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

pub const HOUR_TICKS: u64 = 1000;
pub const HOURS_PER_DAY: u32 = 24;
pub const ALIVE_NEWS_HOURS: u32 = 72;
pub const PAST_CAP: usize = 16;

pub const PURPOSE_TEND: u64 = 1;
pub const PURPOSE_DAILY: u64 = 2;
pub const PURPOSE_MAX_DAYS: u64 = 3;
pub const PURPOSE_WALK_DEATH: u64 = 4;
pub const PURPOSE_DEATH_NEWS: u64 = 5;
pub const PURPOSE_DEMAND_HOUR: u64 = 6;
pub const PURPOSE_RUMOUR: u64 = 7;
pub const PURPOSE_SLEEPER: u64 = 8;
pub const PURPOSE_STRANGER: u64 = 9;
pub const PURPOSE_OUTPOST_BEARING: u64 = 10;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Past {
    pub id: u32,
    pub name: String,
    pub faction: u8,
    pub news: NewsKind,
    pub day: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AdvanceCtx {
    pub world_seed: u64,
    pub camp_seed: u64,
    pub has_tied_kin: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepEvent {
    LearnedDeath,
    ArrivedHome,
}

#[derive(Clone, Debug, Default)]
pub struct CaptiveRt {
    pub seen_at: Option<u64>,
    pub kin_day: Option<u64>,
    pub pay_queue: Vec<(u32, u128)>,
    pub spy_queue: Vec<(u32, u128, bool)>,
    pub spy_redraw: Vec<u32>,
    pub quest_queue: Vec<(String, u128)>,
    pub rumour_day: BTreeMap<u32, u32>,
}

fn splitmix(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

pub fn mix(world_seed: u64, camp_seed: u64, record_id: u32, since: u64, purpose: u64, step: u32) -> u64 {
    let mut h = splitmix(world_seed ^ 0x517C_C1B7_2722_0A95);
    h = splitmix(h ^ camp_seed);
    h = splitmix(h ^ ((u64::from(record_id) << 32) | u64::from(step)));
    h = splitmix(h ^ since);
    splitmix(h ^ purpose)
}

pub fn roll(world_seed: u64, camp_seed: u64, record_id: u32, since: u64, purpose: u64, step: u32) -> Rng {
    Rng::new(mix(world_seed, camp_seed, record_id, since, purpose, step))
}

fn d100(rng: &mut Rng) -> u32 {
    (rng.next_u64() % 100) as u32
}

pub fn is_permanent_enemy(faction: u8) -> bool {
    matches!(faction, 3 | 6 | 7 | 8)
}

pub fn paused_for_event(record: &KidnappedRecord) -> bool {
    record.demand.is_some() || record.rumour.is_some() || record.reveal.is_some()
}

pub fn known_status(record: &KidnappedRecord) -> NewsKind {
    match record.news.what {
        NewsKind::Alive if record.hours.saturating_sub(record.news.hour) < ALIVE_NEWS_HOURS => NewsKind::Alive,
        NewsKind::Alive => NewsKind::Unknown,
        other => other,
    }
}

pub fn known_status_line(camp: &Camp, faction: u8, status: NewsKind) -> Line {
    let who = kidnap::faction_title(camp, faction);
    match status {
        NewsKind::Alive => line!("status.foundry_settlements.captive_alive", "Kidnapped by %s (alive)", who),
        NewsKind::Unknown => line!("status.foundry_settlements.captive_unknown", "Kidnapped by %s (unknown)", who),
        NewsKind::Dead => line!("status.foundry_settlements.captive_dead", "Dead"),
        NewsKind::Joined => line!("status.foundry_settlements.captive_joined", "Fighting for %s", who),
    }
}

pub fn add_ticks(record: &mut KidnappedRecord, delta_ticks: u64) {
    let total = u64::from(record.rem).saturating_add(delta_ticks);
    let max_add = u64::from(u32::MAX.saturating_sub(record.hours));
    let add_h = (total / HOUR_TICKS).min(max_add) as u32;
    record.hours = record.hours.saturating_add(add_h);
    record.rem = (total % HOUR_TICKS) as u16;
}

fn next_step(done: u32, target: u32) -> Option<(u32, u32)> {
    if done >= target {
        return None;
    }
    if done < ALIVE_NEWS_HOURS {
        Some((1, done + 1))
    } else if target.saturating_sub(done) >= HOURS_PER_DAY {
        Some((HOURS_PER_DAY, done + HOURS_PER_DAY))
    } else {
        None
    }
}

fn turn_band(record: &KidnappedRecord, rules: &Rules, has_tied_kin: bool) -> u32 {
    let base = if is_permanent_enemy(record.info.faction) {
        rules.captive_turn_enemy_percent
    } else {
        rules.captive_turn_other_percent
    }
    .clamp(0, 100);
    let mut scale = 1.0_f64;
    if record.colonist.traits.iter().any(|t| matches!(t, Trait::IronWilled | Trait::Steadfast)) {
        scale *= f64::from(rules.captive_turn_loyal_scale.max(0)) / 100.0;
    }
    if record.colonist.traits.iter().any(|t| matches!(t, Trait::Nervous | Trait::Volatile | Trait::Psychopath)) {
        scale *= f64::from(rules.captive_turn_weak_scale.max(0)) / 100.0;
    }
    if has_tied_kin {
        scale *= f64::from(rules.captive_turn_tied_scale.max(0)) / 100.0;
    }
    ((f64::from(base) * scale).round() as u32).min(100)
}

fn resolve_escape_arrival(record: &mut KidnappedRecord, rules: &Rules, ctx: AdvanceCtx) -> Option<StepEvent> {
    let CaptiveState::Escaping { arrives, safe } = record.state else { return None };
    if record.hours < arrives {
        return None;
    }
    if !safe {
        let mut rng = roll(ctx.world_seed, ctx.camp_seed, record.info.record_id, record.info.since, PURPOSE_WALK_DEATH, arrives);
        if d100(&mut rng) < rules.captive_walk_death_percent.clamp(0, 100) as u32 {
            record.state = CaptiveState::Dead { cause: DeathCause::Walked };
            record.state_hour = arrives;
            return None;
        }
        // Mark walk survived so spawn retries never re-roll walk death.
        record.state = CaptiveState::Escaping { arrives, safe: true };
    }
    Some(StepEvent::ArrivedHome)
}

pub fn advance(record: &mut KidnappedRecord, rules: &Rules, ctx: AdvanceCtx) -> Vec<StepEvent> {
    let mut events = Vec::new();
    while let Some((step_hours, new_done)) = next_step(record.done, record.hours) {
        record.done = new_done;
        if matches!(record.state, CaptiveState::Held | CaptiveState::Escaping { .. } | CaptiveState::Turned { .. }) {
            record.colonist.body.tick(&mut record.colonist.body_rng, step_hours as f32, Rest::Ground);
            if new_done == 6 && record.state == CaptiveState::Held {
                let mut pct = rules.captive_tend_percent.clamp(0, 100) as u32;
                if matches!(record.info.faction, 2 | 5) {
                    pct = pct.saturating_add(rules.captive_tend_kind_bonus.clamp(0, 100) as u32).min(100);
                }
                let mut rng = roll(ctx.world_seed, ctx.camp_seed, record.info.record_id, record.info.since, PURPOSE_TEND, 6);
                if d100(&mut rng) < pct {
                    record.colonist.body.tend_all(&mut record.colonist.body_rng, 3, Medicine::None, TendCtx::default());
                }
            }
            if record.colonist.body.death().is_some() {
                record.state = CaptiveState::Dead { cause: DeathCause::Wounds };
                record.state_hour = new_done;
            }
        }
        if let CaptiveState::Escaping { arrives, .. } = record.state {
            if new_done >= arrives {
                if let Some(ev) = resolve_escape_arrival(record, rules, ctx) {
                    events.push(ev);
                }
            }
        }
        if record.state == CaptiveState::Held && new_done % HOURS_PER_DAY == 0 && !paused_for_event(record) {
            let day = new_done / HOURS_PER_DAY;
            if day >= 2 {
                let caps = record.colonist.body.capacities();
                let escape_band = if caps.moving >= 0.50 && caps.consciousness >= 0.30 {
                    rules.captive_escape_percent.clamp(0, 100) as u32
                } else {
                    0
                };
                let exec_band = if day >= 3 {
                    let raw = if is_permanent_enemy(record.info.faction) {
                        rules.captive_execute_enemy_percent
                    } else {
                        rules.captive_execute_other_percent
                    };
                    raw.clamp(0, 100) as u32
                } else {
                    0
                };
                let recruit_band = if day >= 4 { turn_band(record, rules, ctx.has_tied_kin) } else { 0 };
                let mut rng = roll(ctx.world_seed, ctx.camp_seed, record.info.record_id, record.info.since, PURPOSE_DAILY, new_done);
                let r = d100(&mut rng);
                if r < escape_band {
                    record.state = CaptiveState::Escaping { arrives: new_done + HOURS_PER_DAY, safe: false };
                    record.state_hour = new_done;
                    record.flags |= FLAG_ESCAPED;
                } else if r < escape_band.saturating_add(exec_band) {
                    record.state = CaptiveState::Dead { cause: DeathCause::Executed };
                    record.state_hour = new_done;
                } else if r < escape_band.saturating_add(exec_band).saturating_add(recruit_band) {
                    record.state = CaptiveState::Turned { raids: 0 };
                    record.state_hour = new_done;
                }
            }
            if record.state == CaptiveState::Held && day >= rules.captive_max_days.max(1) as u32 {
                let mut rng = roll(ctx.world_seed, ctx.camp_seed, record.info.record_id, record.info.since, PURPOSE_MAX_DAYS, new_done);
                if d100(&mut rng) < 50 {
                    record.state = CaptiveState::Turned { raids: 0 };
                } else {
                    record.state = CaptiveState::Dead { cause: DeathCause::Executed };
                }
                record.state_hour = new_done;
            }
        }
        if matches!(record.state, CaptiveState::Captured { .. }) && new_done >= (rules.captive_max_days.max(1) as u32).saturating_mul(HOURS_PER_DAY) {
            record.state = CaptiveState::Escaping { arrives: new_done + HOURS_PER_DAY, safe: true };
            record.state_hour = new_done;
        }
        if let CaptiveState::Dead { cause } = record.state {
            let captor_knows = matches!(cause, DeathCause::Wounds | DeathCause::Executed);
            let news_at = record.state_hour.saturating_add(HOURS_PER_DAY);
            if captor_knows && record.news.what != NewsKind::Dead && (record.flags & FLAG_DEATH_NEWS_ROLLED) == 0 && new_done >= news_at {
                record.flags |= FLAG_DEATH_NEWS_ROLLED;
                let mut rng = roll(ctx.world_seed, ctx.camp_seed, record.info.record_id, record.info.since, PURPOSE_DEATH_NEWS, news_at);
                if d100(&mut rng) < rules.captive_death_news_percent.clamp(0, 100) as u32 {
                    record.news = News { what: NewsKind::Dead, hour: new_done };
                    events.push(StepEvent::LearnedDeath);
                }
            }
        }
    }
    // Check arrival for escaping captives whose `arrives` falls between 24h day steps (e.g. ransom walk).
    if !events.contains(&StepEvent::ArrivedHome) {
        if let Some(ev) = resolve_escape_arrival(record, rules, ctx) {
            events.push(ev);
        }
    }
    events
}

pub fn close_record(camp: &mut Camp, idx: usize, news: NewsKind, now: u64) {
    if idx >= camp.kidnapped.len() {
        return;
    }
    let rec = camp.kidnapped.remove(idx);
    camp.past.push(Past {
        id: rec.info.record_id,
        name: rec.info.name,
        faction: rec.info.faction,
        news,
        day: (now / DAY) as u32,
    });
    prune(camp);
}

pub fn prune(camp: &mut Camp) {
    if camp.past.len() > PAST_CAP {
        let drop = camp.past.len() - PAST_CAP;
        camp.past.drain(0..drop);
    }
    let mut known: HashSet<u32> = HashSet::new();
    for c in &camp.colonists {
        known.insert(c.id.0);
    }
    for r in &camp.kidnapped {
        known.insert(r.info.record_id);
    }
    for p in &camp.past {
        known.insert(p.id);
    }
    camp.kin.retain(|t| known.contains(&t.a.0) && known.contains(&t.b.0));
    if camp.kin.len() > super::kinship::KIN_CAP {
        camp.kin.truncate(super::kinship::KIN_CAP);
    }
    for c in &mut camp.colonists {
        c.bonds.colonists.retain(|id, _| known.contains(id));
    }
    for r in &mut camp.kidnapped {
        r.colonist.bonds.colonists.retain(|id, _| known.contains(id));
    }
}

pub fn restore_home(camp: &mut Camp, w: &mut dyn World, idx: usize, now: u64) -> bool {
    if idx >= camp.kidnapped.len() {
        return false;
    }
    let record_id = camp.kidnapped[idx].info.record_id;
    let name = camp.kidnapped[idx].info.name.clone();
    let escaped = (camp.kidnapped[idx].flags & FLAG_ESCAPED) != 0;
    let from_outpost = (camp.kidnapped[idx].flags & FLAG_OUTPOST_RESCUE) != 0;
    let spot = camp.edge_spot(w, u64::from(record_id) ^ now).or_else(|| {
        let fallback = camp.hall.unwrap_or(camp.center);
        (w.block(fallback) != BlockView::Unloaded).then_some(fallback)
    });
    let Some(spot) = spot else { return false };
    let Ok(uuid) = w.guest_spawn(&name, traders::centre(spot)) else { return false };
    let rec = camp.kidnapped.remove(idx);
    let faction = rec.info.faction;
    let flags = rec.flags;
    let mut restored = rec.colonist;
    restored.uuid = uuid;
    restored.look_uuid = Some(rec.look);
    let jailed = super::rumour::apply_arrival(camp, w, &mut restored, faction, flags, now);
    let cid = restored.id;
    camp.next_id = camp.next_id.max(cid.0 + 1);
    camp.colonists.push(restored);
    camp.rt.downed_seen = false;
    super::captive_thoughts::on_home(camp, cid, now, from_outpost);
    let note = if jailed {
        line!("message.foundry_settlements.captive_arrived_jailed", "%s was brought home and placed in a cell.", name)
    } else if escaped {
        line!("message.foundry_settlements.captive_escaped_home", "%s escaped and walked home.", name)
    } else {
        line!("message.foundry_settlements.captive_came_home", "%s came home.", name)
    };
    camp.rt.jail.notes.push(note);
    true
}

pub fn social_pass(camp: &mut Camp, w: &mut dyn World, now: u64) {
    let online = w.managers_online(&camp.permissions, camp.owner);
    let speed = camp.rt.rules.debug_captive_speed.max(1) as u64;
    if let Some(prev) = camp.rt.captivity.seen_at {
        if online && now > prev {
            camp.captive_clock = camp.captive_clock.saturating_add(now.saturating_sub(prev).saturating_mul(speed));
        }
    }
    camp.rt.captivity.seen_at = Some(now);
    let world_seed = w.world_seed();
    let camp_seed = camp.seed();
    let rules = camp.rt.rules.clone();
    let max_hours = (rules.captive_max_days.max(1) as u32).saturating_mul(HOURS_PER_DAY);
    let mut i = 0;
    while i < camp.kidnapped.len() {
        let seen = camp.kidnapped[i].seen_at;
        if online && now > seen {
            let delta = now.saturating_sub(seen).saturating_mul(speed);
            add_ticks(&mut camp.kidnapped[i], delta);
        }
        camp.kidnapped[i].seen_at = now;
        let cid = ColonistId(camp.kidnapped[i].info.record_id);
        let ctx = AdvanceCtx { world_seed, camp_seed, has_tied_kin: super::kinship::has_live_tie(camp, cid) };
        let events = advance(&mut camp.kidnapped[i], &rules, ctx);
        if events.contains(&StepEvent::LearnedDeath) {
            let (id, name) = (camp.kidnapped[i].info.record_id, camp.kidnapped[i].info.name.clone());
            super::captive_thoughts::on_learned_death(camp, id, &name, now);
            camp.rt.jail.notes.push(line!("message.foundry_settlements.captive_died_news", "Word reached the camp: %s died in captivity.", name));
            close_record(camp, i, NewsKind::Dead, now);
            continue;
        }
        if events.contains(&StepEvent::ArrivedHome) && restore_home(camp, w, i, now) {
            continue;
        }
        let close_as = match camp.kidnapped[i].state {
            CaptiveState::Dead { .. } if camp.kidnapped[i].news.what != NewsKind::Dead && camp.kidnapped[i].hours >= max_hours => {
                Some(NewsKind::Unknown)
            }
            CaptiveState::Turned { raids }
                if raids >= super::turned::MAX_RAIDS
                    || camp.kidnapped[i].hours.saturating_sub(camp.kidnapped[i].state_hour) >= super::turned::MAX_DAYS * HOURS_PER_DAY =>
            {
                Some(known_status(&camp.kidnapped[i]))
            }
            _ => None,
        };
        if let Some(news) = close_as {
            close_record(camp, i, news, now);
            continue;
        }
        i += 1;
    }
    super::ransom::pass(camp, w, now);
    super::prison_camp::pass(camp, w, now);
    super::rumour::pass(camp, w, now);
    super::captive_quests::pass(camp, w, now);
    super::quests::pass(camp, w, now);
    super::quests::dread(camp, now);
    let today = now / DAY;
    if camp.rt.captivity.kin_day.is_none_or(|d| d != today) {
        let advance_day = camp.rt.captivity.kin_day.is_some_and(|d| today > d);
        camp.rt.captivity.kin_day = Some(today);
        if advance_day {
            super::kinship::daily_pass(camp, now, world_seed);
            super::kinship::settle_bonds(camp, now);
        }
    }
    super::births::pass(camp, w, now);
    super::social_days::pass(camp, now);
    prune(camp);
}

pub fn find_record(camp: &Camp, name: &str) -> Option<usize> {
    let spaced = name.replace('_', " ");
    camp.kidnapped
        .iter()
        .position(|r| r.info.name.eq_ignore_ascii_case(name) || r.info.name.eq_ignore_ascii_case(&spaced))
}

pub fn take_colonist(camp: &mut Camp, w: &mut dyn World, id: ColonistId, faction: u8, now: u64) -> Result<Line, Line> {
    let Some(i) = camp.index(id) else {
        return Err(line!("error.foundry_settlements.captive_no_colonist", "No such colonist."));
    };
    if camp.colonists[i].prisoner.is_some() || camp.colonists[i].is_child(now) {
        return Err(line!("error.foundry_settlements.captive_cannot_take", "Prisoners and children cannot be taken."));
    }
    if camp.colonist_away_on_caravan(i) {
        return Err(line!("message.foundry_settlements.colonist_on_caravan", "%s is with a caravan.", camp.colonists[i].name.clone()));
    }
    let at = w
        .colonist_pos(id)
        .map(|p| [p[0].floor() as i32, p[1].floor() as i32, p[2].floor() as i32])
        .unwrap_or_else(|| camp.hall.unwrap_or(camp.center));
    kidnap::drop_belongings(camp, w, id, at);
    let mut saved = camp.colonists[i].clone();
    let look = saved.look_id();
    let name = saved.name.clone();
    let level = saved.level();
    kidnap::slim(&mut saved);
    let info = Kidnapped {
        record_id: saved.id.0,
        name: name.clone(),
        faction,
        by_kind: "debug".to_owned(),
        since: now,
        ransom: downed_fate::ransom_cost(level),
        demanded: false,
    };
    camp.kidnapped.push(KidnappedRecord::new(info, saved, look, now));
    w.dismiss(id);
    camp.colonist_taken_at(id, now);
    let who = kidnap::faction_title(camp, faction);
    Ok(line!("message.foundry_settlements.captive_taken_debug", "%s was taken by %s.", name, who))
}

pub fn age_record(camp: &mut Camp, name: &str, hours: u32, world_seed: u64, now: u64) -> Result<Line, Line> {
    let Some(idx) = find_record(camp, name) else {
        return Err(line!("error.foundry_settlements.ransom_unknown", "No captive named %s.", name));
    };
    let rules = camp.rt.rules.clone();
    let cid = ColonistId(camp.kidnapped[idx].info.record_id);
    let ctx = AdvanceCtx { world_seed, camp_seed: camp.seed(), has_tied_kin: super::kinship::has_live_tie(camp, cid) };
    camp.kidnapped[idx].hours = camp.kidnapped[idx].hours.saturating_add(hours);
    camp.kidnapped[idx].seen_at = now;
    let events = advance(&mut camp.kidnapped[idx], &rules, ctx);
    let cname = camp.kidnapped[idx].info.name.clone();
    let total_h = camp.kidnapped[idx].hours;
    let state_label = state_tag(camp.kidnapped[idx].state);
    if events.contains(&StepEvent::LearnedDeath) {
        let id = camp.kidnapped[idx].info.record_id;
        super::captive_thoughts::on_learned_death(camp, id, &cname, now);
        camp.rt.jail.notes.push(line!("message.foundry_settlements.captive_died_news", "Word reached the camp: %s died in captivity.", cname.clone()));
        close_record(camp, idx, NewsKind::Dead, now);
    } else if events.contains(&StepEvent::ArrivedHome) {
        // Trigger the next tick's social pass immediately so spawning runs on the tick.
        camp.rt.last_social = None;
    }
    Ok(line!("message.foundry_settlements.captive_aged", "%s aged +%s h (now %s h, %s).", cname, hours, total_h, state_label))
}

pub fn set_fate(camp: &mut Camp, w: &mut dyn World, name: &str, what: &str, now: u64) -> Result<Line, Line> {
    let action = what.trim().to_ascii_lowercase();
    if action == "betray" {
        let spaced = name.replace('_', " ");
        let Some(c) = camp.colonists.iter().find(|c| c.name.eq_ignore_ascii_case(name) || c.name.eq_ignore_ascii_case(&spaced)) else {
            return Err(line!("error.foundry_settlements.captive_no_sleeper", "That colonist is not a returned sleeper."));
        };
        let id = c.id;
        return super::rumour::trigger_betrayal(camp, w, id, now);
    }
    let Some(idx) = find_record(camp, name) else {
        return Err(line!("error.foundry_settlements.ransom_unknown", "No captive named %s.", name));
    };
    let rec = &mut camp.kidnapped[idx];
    let h = rec.hours;
    match action.as_str() {
        "die" => {
            rec.state = CaptiveState::Dead { cause: DeathCause::Wounds };
            rec.state_hour = h;
        }
        "execute" => {
            rec.state = CaptiveState::Dead { cause: DeathCause::Executed };
            rec.state_hour = h;
        }
        "turn" => {
            rec.state = CaptiveState::Turned { raids: 0 };
            rec.state_hour = h;
        }
        "escape" => {
            rec.state = CaptiveState::Escaping { arrives: h.saturating_add(HOURS_PER_DAY), safe: false };
            rec.state_hour = h;
            rec.flags |= FLAG_ESCAPED;
        }
        _ => {
            return Err(line!("error.foundry_settlements.captive_fate_usage", "Fate must be die, execute, turn, escape or betray."));
        }
    }
    let cname = rec.info.name.clone();
    Ok(line!("message.foundry_settlements.captive_fate_set", "%s fate set to %s.", cname, action))
}

pub fn known_lines(camp: &Camp) -> Vec<Line> {
    let mut revealed = super::markers::markers(camp);
    revealed.retain(|m| !m.id.starts_with(super::markers::PVP_PREFIX));
    let quests = super::captive_quests::quest_lines(camp);
    if camp.kidnapped.is_empty() && camp.past.is_empty() && revealed.is_empty() && quests.is_empty() {
        return vec![line!("message.foundry_settlements.captives_none", "No captives.")];
    }
    let origin = camp.hall.unwrap_or(camp.center);
    let mut out = Vec::new();
    for r in &camp.kidnapped {
        let st = known_status_line(camp, r.info.faction, known_status(r));
        out.push(line!("message.foundry_settlements.captives_row", "%s: %s", r.info.name.clone(), st));
    }
    for m in &revealed {
        out.push(super::markers::location_line(origin, m));
    }
    out.extend(quests);
    for p in &camp.past {
        let st = known_status_line(camp, p.faction, p.news);
        out.push(line!("message.foundry_settlements.captives_past_row", "%s (day %s): %s", p.name.clone(), p.day, st));
    }
    out
}

fn state_tag(state: CaptiveState) -> &'static str {
    match state {
        CaptiveState::Held => "held",
        CaptiveState::Captured { .. } => "captured",
        CaptiveState::Escorted { .. } => "escorted",
        CaptiveState::Escaping { .. } => "escaping",
        CaptiveState::Turned { .. } => "turned",
        CaptiveState::Betrayed { .. } => "betrayed",
        CaptiveState::Dead { cause: DeathCause::Wounds } => "dead (wounds)",
        CaptiveState::Dead { cause: DeathCause::Executed } => "dead (executed)",
        CaptiveState::Dead { cause: DeathCause::Walked } => "dead (walked)",
        CaptiveState::Dead { cause: DeathCause::Outpost } => "dead (outpost)",
        CaptiveState::Dead { cause: DeathCause::Raid } => "dead (raid)",
    }
}

fn body_summary(b: &body::Body) -> String {
    let hp = (b.health_fraction() * 100.0).round() as i32;
    let blood = (b.blood * 100.0).round() as i32;
    let wounds: usize = b.parts.iter().map(|p| p.injuries.len()).sum();
    let missing: usize = b.parts.iter().filter(|p| matches!(p.state, body::State::Missing)).count();
    format!("hp {hp}%, blood {blood}%, wounds {wounds}, missing {missing}")
}

pub fn truth_lines(camp: &Camp) -> Vec<Line> {
    if camp.kidnapped.is_empty() {
        return vec![line!("message.foundry_settlements.captives_none", "No captives.")];
    }
    camp.kidnapped
        .iter()
        .map(|r| {
            let who = kidnap::faction_title(camp, r.info.faction);
            let news = known_status_line(camp, r.info.faction, known_status(r));
            line!(
                "message.foundry_settlements.captive_truth_row",
                "%s (#%s, %s): %s, %s h (sim %s h), news: %s, body: %s, kin: %s",
                r.info.name.clone(),
                r.info.record_id,
                who,
                state_tag(r.state),
                r.hours,
                r.done,
                news,
                body_summary(&r.colonist.body),
                super::kinship::summary(camp, ColonistId(r.info.record_id))
            )
        })
        .collect()
}

pub fn pick_recruit_name<'a>(camp: &Camp, names: &[&'a str]) -> &'a str {
    let used = |n: &str| camp.colonists.iter().any(|c| c.name == n) || camp.kidnapped.iter().any(|k| k.info.name == n) || camp.name_held_by_the_dead(n);
    let start = camp.colonists.len() % names.len().max(1);
    (0..names.len()).map(|k| names[(start + k) % names.len()]).find(|n| !used(n)).unwrap_or(names[start])
}
