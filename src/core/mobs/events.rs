use super::{ActiveEventMob, MobEventKind, Settings};
use crate::core::camp::Camp;
use crate::core::chronicle::What;
use crate::core::mobs::phantom::is_night_time;
pub use crate::core::thoughts::DAY;
use crate::core::{Line, Pos, World};
use crate::line;

pub const MIN_DAY: u64 = 6;
pub const MIN_DAY_TICKS: u64 = (MIN_DAY - 1) * DAY;
pub const MAD_DURATION: u64 = DAY;
pub const SNIFFER_DURATION: u64 = 2 * DAY;
pub const SNIFFER_LEAVE_GRACE: u64 = 6_000;
pub const MIGRATION_DURATION: u64 = 2 * DAY;
pub const INSANITY_SEARCH_RADIUS: f64 = 96.0;
pub const INSANITY_PACK_RADIUS: f64 = 32.0;
pub const INSANITY_PACK_PERCENT: u64 = 40;
pub const EVENT_SIZE_MIN: u32 = 3;
pub const EVENT_SIZE_MAX: u32 = 20;
pub const MIGRATION_MIN: u32 = 5;
pub const MIGRATION_MAX: u32 = 12;
pub const UNDEAD_WALK_EVERY: u64 = 100;
pub const SNIFFER_HEALTH: f32 = 100.0;
const RETRY_DELAY: u64 = 1_200;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventMobAction {
    Keep,
    Wander,
    Walk(Pos),
    Discard,
}

fn mix(seed: u64) -> u64 {
    let mut x = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

pub fn day_of(now: u64) -> u64 {
    now / DAY + 1
}

pub fn event_size(raid_amount: u32) -> u32 {
    (raid_amount / 2).clamp(EVENT_SIZE_MIN, EVENT_SIZE_MAX)
}

pub fn camp_raid_amount(camp: &Camp, w: &dyn World, seed: u64) -> u32 {
    let rules = camp.rt.raid_settings;
    let level = crate::core::raids::colony_level(camp, camp.raids.beds);
    let diff = crate::core::raids::diff_mod(camp.raids.difficulty, rules.difficulty, w.difficulty_id(), camp.raids.spawn_adjust);
    let receivers = camp.permissions.who_can(camp.owner, crate::core::permissions::Action::ReceiveMessages);
    let players = w.colony_players(&receivers, camp.hall.unwrap_or(camp.center), camp.claim_radius);
    let mods = crate::core::evolution::raid_mods(camp.rt.evolution);
    let rand = (mix(seed) % 1_000) as f64 / 1_000.0;
    crate::core::raids::amount(level, diff, players, rand, rules.max_raiders, mods.size_mult)
}

pub fn kind_enabled(settings: &Settings, kind: MobEventKind) -> bool {
    match kind {
        MobEventKind::Rampage => settings.event_rampage,
        MobEventKind::Insanity => settings.event_insanity,
        MobEventKind::Migration => settings.event_migration,
        MobEventKind::Sniffer => settings.event_sniffer,
        MobEventKind::Undead => settings.event_undead,
    }
}

pub fn allowed_in_peaceful(kind: MobEventKind) -> bool {
    matches!(kind, MobEventKind::Migration | MobEventKind::Sniffer)
}

pub fn weight_of(kind: MobEventKind) -> u32 {
    match kind {
        MobEventKind::Rampage => 3,
        MobEventKind::Insanity => 2,
        MobEventKind::Migration => 3,
        MobEventKind::Sniffer => 1,
        MobEventKind::Undead => 2,
    }
}

pub fn next_delay(mob_event_days: i32, seed: u64) -> u64 {
    let base = (mob_event_days.clamp(1, 60) as u64).saturating_mul(DAY);
    let half = base / 2;
    half.saturating_add(mix(seed) % base.saturating_add(1))
}

pub fn schedule_next(now: u64, mob_event_days: i32, seed: u64) -> u64 {
    now.saturating_add(next_delay(mob_event_days, seed)).max(MIN_DAY_TICKS)
}

pub fn pick_event(settings: &Settings, is_night: bool, seed: u64) -> Option<MobEventKind> {
    pick_event_filtered(settings, is_night, false, seed)
}

pub fn pick_event_filtered(settings: &Settings, is_night: bool, peaceful: bool, seed: u64) -> Option<MobEventKind> {
    if !settings.mob_events {
        return None;
    }
    let mut pool = Vec::with_capacity(MobEventKind::ALL.len());
    let mut total = 0u64;
    for kind in MobEventKind::ALL {
        if !kind_enabled(settings, kind) {
            continue;
        }
        if kind == MobEventKind::Undead && !is_night {
            continue;
        }
        if peaceful && !allowed_in_peaceful(kind) {
            continue;
        }
        let w = u64::from(weight_of(kind));
        total += w;
        pool.push((kind, total));
    }
    if total == 0 {
        return None;
    }
    let roll = mix(seed) % total;
    pool.into_iter().find(|&(_, upper)| roll < upper).map(|(kind, _)| kind)
}

pub fn rampage_candidates(cold: bool, forest: bool, overworld_hoglins: bool) -> Vec<&'static str> {
    let mut out = Vec::with_capacity(3);
    if cold {
        out.push("minecraft:polar_bear");
        out.push("minecraft:wolf");
    } else if forest {
        out.push("minecraft:wolf");
        if overworld_hoglins {
            out.push("minecraft:hoglin");
        }
    } else {
        out.push("minecraft:wolf");
        if overworld_hoglins {
            out.push("minecraft:hoglin");
        }
        out.push("minecraft:polar_bear");
    }
    out
}

pub fn migration_candidates(mountain: bool, dry: bool, cold: bool) -> Vec<&'static str> {
    if mountain {
        vec!["minecraft:goat", "minecraft:llama", "minecraft:sheep"]
    } else if dry {
        vec!["minecraft:rabbit", "minecraft:llama", "minecraft:sheep"]
    } else if cold {
        vec!["minecraft:rabbit", "minecraft:goat", "minecraft:sheep"]
    } else {
        vec!["minecraft:cow", "minecraft:sheep", "minecraft:llama", "minecraft:rabbit", "minecraft:goat"]
    }
}

pub fn migration_count(seed: u64) -> u32 {
    MIGRATION_MIN + (mix(seed) % u64::from(MIGRATION_MAX - MIGRATION_MIN + 1)) as u32
}

pub fn undead_kind(cold: bool, swamp: bool) -> &'static str {
    if swamp {
        "minecraft:bogged"
    } else if cold {
        "minecraft:stray"
    } else {
        "minecraft:skeleton"
    }
}

pub fn insanity_pack_roll(seed: u64) -> bool {
    mix(seed) % 100 < INSANITY_PACK_PERCENT
}

pub fn far_edge(center: Pos, start: Pos, claim_radius_chunks: i32) -> Pos {
    let dx = f64::from(center[0] - start[0]);
    let dz = f64::from(center[2] - start[2]);
    let len = (dx * dx + dz * dz).sqrt();
    let dist = f64::from(claim_radius_chunks.max(2) * 16 + 16);
    if len < 1.0 {
        return [center[0] + dist as i32, center[1], center[2]];
    }
    [center[0] + (dx / len * dist).round() as i32, center[1], center[2] + (dz / len * dist).round() as i32]
}

fn horiz_dist_sq(a: Pos, b: Pos) -> i64 {
    let dx = i64::from(a[0]) - i64::from(b[0]);
    let dz = i64::from(a[2]) - i64::from(b[2]);
    dx * dx + dz * dz
}

pub fn should_calm_mad(now: u64, until: u64, downed: bool, tamed: bool, corpse: bool) -> bool {
    downed || tamed || corpse || now >= until
}

pub fn migrant_action(now: u64, until: u64, at: Pos, dest: Pos, tamed: bool, penned: bool) -> EventMobAction {
    if tamed || penned {
        EventMobAction::Keep
    } else if now >= until || horiz_dist_sq(at, dest) <= 64 {
        EventMobAction::Discard
    } else {
        EventMobAction::Walk(dest)
    }
}

pub fn sniffer_action(now: u64, until: u64, at: Pos, dest: Pos, tamed: bool) -> EventMobAction {
    if tamed {
        EventMobAction::Keep
    } else if now >= until.saturating_add(SNIFFER_LEAVE_GRACE) || (now >= until && horiz_dist_sq(at, dest) <= 64) {
        EventMobAction::Discard
    } else if now >= until {
        EventMobAction::Walk(dest)
    } else {
        EventMobAction::Wander
    }
}

pub fn should_discard_undead(day_time: u64, saw_night: bool, day_jumped_back: bool) -> bool {
    !is_night_time(day_time) && (saw_night || day_jumped_back)
}

pub fn entity_display_name(kind: &str) -> String {
    kind.rsplit_once(':').map_or(kind, |(_, name)| name).replace('_', " ")
}

pub fn camp_seed(camp: &Camp, now: u64) -> u64 {
    (camp.owner as u64)
        ^ ((camp.owner >> 64) as u64).rotate_left(13)
        ^ u64::from(camp.mob_events.count).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ now
}

pub fn record_fired(camp: &mut Camp, kind: MobEventKind, now: u64, summary: impl Into<String>, settings: &Settings) {
    camp.mob_events.count = camp.mob_events.count.saturating_add(1);
    camp.mob_events.last.insert(kind.key().to_owned(), now);
    let seed = camp_seed(camp, now);
    camp.mob_events.next_at = schedule_next(now, settings.mob_event_days, seed);
    camp.chronicle_add(What::MobEvent(kind), summary, now);
}

pub fn track_mob(camp: &mut Camp, mob: ActiveEventMob) {
    if !camp.mob_events.active.iter().any(|m| m.uuid == mob.uuid) {
        camp.mob_events.active.push(mob);
    }
}

pub fn advance_timers(camp: &mut Camp, ticks: u64) {
    if camp.mob_events.next_at > 0 {
        camp.mob_events.next_at = camp.mob_events.next_at.saturating_sub(ticks).max(1);
    }
    for mob in &mut camp.mob_events.active {
        mob.until = mob.until.saturating_sub(ticks);
    }
}

pub fn threat_due_tonight(camp: &Camp, now: u64) -> bool {
    if camp.raids.active.is_some() {
        return false;
    }
    if matches!(camp.mob_events.forced.or(camp.mob_events.pending), Some(MobEventKind::Rampage | MobEventKind::Undead)) {
        return true;
    }
    let s = Settings::of(&camp.rt.rules);
    s.mob_events
        && (s.event_rampage || s.event_undead)
        && day_of(now) >= MIN_DAY
        && camp.mob_events.next_at > 0
        && camp.mob_events.next_at <= now.saturating_add(DAY / 2)
}

pub(crate) fn tick(camp: &mut Camp, w: &mut dyn World, now: u64) {
    if camp.raids.active.is_some() {
        return;
    }
    let settings = Settings::of(&camp.rt.rules);
    if let Some(kind) = camp.mob_events.forced.take() {
        if kind_enabled(&settings, kind) && (!w.peaceful() || allowed_in_peaceful(kind)) {
            camp.mob_events.pending = Some(kind);
        }
        return;
    }
    if !settings.mob_events || camp.mob_events.pending.is_some() {
        return;
    }
    let seed = camp_seed(camp, now);
    if camp.mob_events.next_at == 0 {
        camp.mob_events.next_at = schedule_next(now, settings.mob_event_days, seed);
        return;
    }
    if day_of(now) < MIN_DAY || now < camp.mob_events.next_at {
        return;
    }
    if let Some(kind) = pick_event_filtered(&settings, w.is_night(), w.peaceful(), seed) {
        camp.mob_events.pending = Some(kind);
        // Bump by a short retry window so a failed world spawn does not spin every tick.
        camp.mob_events.next_at = now.saturating_add(RETRY_DELAY);
    } else {
        camp.mob_events.next_at = schedule_next(now, settings.mob_event_days, seed ^ 0x5EED);
    }
}

pub fn status(camp: &Camp, now: u64) -> Vec<Line> {
    let settings = Settings::of(&camp.rt.rules);
    let mut lines = Vec::with_capacity(4);
    if !settings.mob_events {
        lines.push(line!("message.foundry_settlements.mobs_status_disabled", "Mob events: disabled."));
    } else if day_of(now) < MIN_DAY && camp.mob_events.next_at == 0 {
        lines.push(line!("message.foundry_settlements.mobs_status_unscheduled", "Next mob event: none before day 6."));
    } else if camp.mob_events.next_at > now {
        let hours = camp.mob_events.next_at.saturating_sub(now).div_ceil(1_000);
        lines.push(line!("message.foundry_settlements.mobs_status_next", "Next mob event: in ~%sh.", hours));
    } else {
        lines.push(line!("message.foundry_settlements.mobs_status_soon", "Next mob event: due soon."));
    }
    let rising = super::risen::candidates(camp, now, false).len();
    let risen = camp.risen.len();
    lines.push(line!("message.foundry_settlements.mobs_status_rising", "Rising candidates: %s unburied (%s risen).", rising, risen));
    let active_dangers = camp.dangers.iter().filter(|d| !d.cleared).count();
    let total_dangers = camp.dangers.len();
    lines.push(line!("message.foundry_settlements.mobs_status_dangers", "Known old dangers: %s active (%s total).", active_dangers, total_dangers));
    if !camp.mob_events.active.is_empty() {
        lines.push(line!("message.foundry_settlements.mobs_status_active", "Active mob event creatures: %s.", camp.mob_events.active.len()));
    }
    lines
}
