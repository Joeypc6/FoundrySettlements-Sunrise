//! BURN2: engine side of player burn injuries (issue #87).
//!
//! - `damage_post`: queues player fire/lava hits into a bounded lock-free-of-state queue.
//! - `right_click_item`: self-tends active player burns/infections (or scars with advanced medicine)
//!   when right-clicking with a medicine item; uses `try_with_state` and fails closed when held.
//! - `tick`: drains hits, checks immediate water cooling, advances healing & infection, and syncs
//!   transient attribute modifiers (`movement_speed`, `block_break_speed`, `attack_speed`).

use super::state::{State, try_with_state};
use crate::core::Work;
use crate::core::body::Medicine;
use crate::core::medicine_pack::best_pack_medicine;
use crate::core::burns::{BurnDegree, BurnSource, PlayerBurnModifiers, PlayerBurnSummary, PlayerBurns, Settings, has_severe_fresh_burn};
use crate::{tr, trx};
use mod_api::*;
use std::collections::{HashMap, VecDeque};
use std::ops::ControlFlow;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock};

const QUEUE_CAP: usize = 256;
const COOL_EVERY: u64 = 5;
const TICK_EVERY: u64 = 20;
const HOURS_PER_STEP: f32 = (TICK_EVERY as f32) / 1000.0;
const DOCTOR_COOLDOWN_TICKS: u64 = 100;
const HOSPITAL_REACH: i32 = 3;
const SMOKE_RANGE: f64 = 32.0;
const MAX_SMOKING: usize = 12;

const NET_BURN_HUD: &str = "foundry_settlements:burn_hud";

const ATTR_MOVE: &str = "minecraft:movement_speed";
const ATTR_BREAK: &str = "minecraft:block_break_speed";
const ATTR_ATTACK: &str = "minecraft:attack_speed";

const MOD_MOVE: &str = "foundry_settlements:burn_move";
const MOD_BREAK: &str = "foundry_settlements:burn_break";
const MOD_ATTACK: &str = "foundry_settlements:burn_attack";

#[derive(Wire, Clone, Debug, Default, PartialEq, Eq)]
pub struct BurnHudPacket {
    pub worst_severity_x10: u16,
    pub worst_degree: u8,
    pub pain_pct: u8,
    pub untended: u8,
    pub tended: bool,
    pub infection_pct: u8,
    pub scar_pct: u8,
    pub smoking_colonists: Vec<u32>,
}

impl BurnHudPacket {
    fn from_summary(s: PlayerBurnSummary, smoking_colonists: Vec<u32>) -> Self {
        Self {
            worst_severity_x10: s.worst_severity_x10,
            worst_degree: s.worst_degree,
            pain_pct: s.pain_pct,
            untended: s.untended,
            tended: s.tended,
            infection_pct: s.infection_pct,
            scar_pct: s.scar_pct,
            smoking_colonists,
        }
    }

    fn summary(&self) -> PlayerBurnSummary {
        PlayerBurnSummary {
            worst_severity_x10: self.worst_severity_x10,
            worst_degree: self.worst_degree,
            pain_pct: self.pain_pct,
            untended: self.untended,
            tended: self.tended,
            infection_pct: self.infection_pct,
            scar_pct: self.scar_pct,
        }
    }
}

static PLAYER_HITS: Mutex<VecDeque<(u32, String, f32)>> = Mutex::new(VecDeque::new());
static NET_TX: OnceLock<ToClient<BurnHudPacket>> = OnceLock::new();
static PARTICLES: OnceLock<(ParticleKey, ParticleKey)> = OnceLock::new();
static CLIENT_HUD: OnceLock<Mutex<BurnHudPacket>> = OnceLock::new();
static LAST_SENT: OnceLock<Mutex<HashMap<u128, BurnHudPacket>>> = OnceLock::new();
static DOCTOR_COOLDOWN: OnceLock<Mutex<HashMap<u128, u64>>> = OnceLock::new();
static CLIENT_TICK: AtomicU32 = AtomicU32::new(0);

fn client_hud() -> &'static Mutex<BurnHudPacket> {
    CLIENT_HUD.get_or_init(|| Mutex::new(BurnHudPacket::default()))
}

fn last_sent() -> &'static Mutex<HashMap<u128, BurnHudPacket>> {
    LAST_SENT.get_or_init(|| Mutex::new(HashMap::new()))
}

fn doctor_cooldown() -> &'static Mutex<HashMap<u128, u64>> {
    DOCTOR_COOLDOWN.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn register(r: &mut dyn Registrar) {
    let token = r.payload_handlers().registrar("1").play_to_client_typed::<BurnHudPacket>(
        PayloadId(NET_BURN_HUD.into()),
        |pkt, _cx| {
            *client_hud().lock().unwrap_or_else(|e| e.into_inner()) = pkt;
            Ok(())
        },
    );
    let _ = NET_TX.set(token);
    let _ = PARTICLES.set((r.particle_key("minecraft:smoke"), r.particle_key("minecraft:flame")));
}

pub fn sync_player(host: &mut dyn ServerHost, player_uuid: u128) {
    let Some(summary) = try_with_state(|state: &mut State| {
        let enabled = state.rules.player_burns;
        state.player_burns.get(&player_uuid).map_or(PlayerBurnSummary::default(), |b| b.summary(enabled))
    }) else {
        return;
    };
    let pkt = BurnHudPacket::from_summary(summary, Vec::new());
    if let (Some(tx), Some(p)) = (NET_TX.get(), host.player(player_uuid)) {
        let _ = tx.send(host, p, &pkt);
        last_sent().lock().unwrap_or_else(|e| e.into_inner()).insert(player_uuid, pkt);
    }
}

pub fn forget(player_uuid: u128) {
    last_sent().lock().unwrap_or_else(|e| e.into_inner()).remove(&player_uuid);
    doctor_cooldown().lock().unwrap_or_else(|e| e.into_inner()).remove(&player_uuid);
}

/// Queues a player fire/lava damage hit without touching `STATE`.
pub fn note_player_hit(entity_id: u32, damage_type: &str, amount: f32) {
    if amount <= 0.0 || BurnSource::from_damage_type(damage_type).is_none() {
        return;
    }
    let mut q = PLAYER_HITS.lock().unwrap_or_else(|e| e.into_inner());
    if q.len() < QUEUE_CAP {
        q.push_back((entity_id, damage_type.to_owned(), amount));
    }
}

pub fn take_player_hits() -> Vec<(u32, String, f32)> {
    PLAYER_HITS.lock().unwrap_or_else(|e| e.into_inner()).drain(..).collect()
}

pub fn reset() {
    PLAYER_HITS.lock().unwrap_or_else(|e| e.into_inner()).clear();
    last_sent().lock().unwrap_or_else(|e| e.into_inner()).clear();
    doctor_cooldown().lock().unwrap_or_else(|e| e.into_inner()).clear();
    *client_hud().lock().unwrap_or_else(|e| e.into_inner()) = BurnHudPacket::default();
}

/// `living_damage_post` hook: captures player fire/lava contact hits without locking `STATE`.
pub fn damage_post(event: &LivingDamagePostEvent<'_>) {
    if event.kind == "minecraft:player" && event.entity > 0 {
        note_player_hit(event.entity as u32, event.source.damage_type, event.container.new_damage());
    }
}

/// Pure state half of medicine self-tending (called by `right_click_item` and `reentry_tests`).
/// Uses `try_with_state` and fails closed (`None`) when `STATE` is held.
pub(crate) fn try_self_tend(player: u128, medicine: Medicine) -> Option<f32> {
    if medicine == Medicine::None {
        return None;
    }
    try_with_state(|state: &mut State| {
        if !state.rules.player_burns {
            return None;
        }
        let burns = state.player_burns.get_mut(&player)?;
        let q = burns.self_tend(medicine)?;
        if burns.is_empty() {
            state.player_burns.remove(&player);
        }
        state.dirty = true;
        Some(q)
    })?
}

/// `right_click_item` hook (server): self-tend active burns with a medicine item.
pub fn right_click_item(host: &mut dyn ServerHost, event: &mut RightClickItemEvent<'_>) -> Flow {
    let Some(item_id) = event.click.stack.item().id(&*host) else {
        return Flow::Continue;
    };
    let medicine = Medicine::of_item(item_id);
    if medicine == Medicine::None {
        return Flow::Continue;
    }
    let Some(q) = try_self_tend(event.click.player, medicine) else {
        return Flow::Continue;
    };
    if let Some(player) = host.player(event.click.player) {
        if player.game_mode(&*host) != Some(GameMode::Creative) {
            if let Some(living) = player.body(&*host).and_then(|b| host.living(b.entity())) {
                let _ = living.set_hand_item(host, event.click.hand, event.click.stack.clone().shrink(1));
            }
        }
        let pct = (q * 100.0).round() as i32;
        let _ = player.tell(host, tr!("message.foundry_settlements.burn_self_tended", "Tended your burns (quality %s%%).", pct.to_string()));
    }
    *event.cancellation_result = InteractionResult::SuccessServer;
    Flow::Cancel
}

fn set_modifier(host: &mut dyn ServerHost, entity: EntityRef, attr: &str, mod_id: &str, want: f64) {
    let Some(living) = host.living(entity) else { return };
    let mut has = 0.0;
    let _ = living.visit_attribute_modifiers(&*host, attr, &mut |m| {
        if m.id == mod_id {
            has = m.amount;
            ControlFlow::Break(())
        } else {
            ControlFlow::Continue(())
        }
    });
    if (has - want).abs() < 1e-9 {
        return;
    }
    let Ok(id) = Identifier::parse(mod_id) else { return };
    if want == 0.0 {
        living.remove_attribute_modifier(host, attr, &id);
    } else {
        living.replace_attribute_modifier(host, attr, AttributeModifier::new(id, want, AttributeOperation::AddMultipliedTotal), ModifierLifetime::Transient);
    }
}

fn apply_modifiers(host: &mut dyn ServerHost, entity: EntityRef, mods: PlayerBurnModifiers) {
    set_modifier(host, entity, ATTR_MOVE, MOD_MOVE, mods.move_speed);
    set_modifier(host, entity, ATTR_BREAK, MOD_BREAK, mods.break_speed);
    set_modifier(host, entity, ATTR_ATTACK, MOD_ATTACK, mods.attack_speed);
}

/// Server tick for player burns (called after `with_state` releases `STATE`).
pub fn tick(host: &mut dyn ServerHost, level: LevelRef, time: u64) {
    let raw_hits = take_player_hits();
    let mut resolved_hits: Vec<(u128, BurnSource, f32)> = Vec::new();
    for (eid, dmg_type, amount) in raw_hits {
        let Some(src) = BurnSource::from_damage_type(&dmg_type) else { continue };
        if let Some(uuid) = host.entity(eid).and_then(|e| e.uuid(host)) {
            resolved_hits.push((uuid, src, amount));
        }
    }

    let do_cool = time % COOL_EVERY == 0;
    let do_step = time % TICK_EVERY == 0;
    if resolved_hits.is_empty() && !do_cool && !do_step {
        return;
    }

    // Collect online players, block position, and water contact without holding STATE.
    let mut players: Vec<(PlayerRef, u128, Option<[i32; 3]>, bool)> = Vec::new();
    for p in host.players().server_players() {
        let Some(pb) = p.body(host) else { continue };
        let Some(uuid) = pb.entity().uuid(host) else { continue };
        let same_level = p.level(&*host) == Some(level);
        let pos = if same_level {
            pb.entity().position(&*host).map(|at| [at[0].floor() as i32, (at[1] + 0.1).floor() as i32, at[2].floor() as i32])
        } else {
            None
        };
        let in_water = if do_cool {
            pos.is_some_and(|feet| {
                let body = [feet[0], feet[1] + 1, feet[2]];
                super::fire::is_water(&*host, level, feet) || super::fire::is_water(&*host, level, body)
            })
        } else {
            false
        };
        players.push((p, uuid, pos, in_water));
    }

    let mut cooled_players: Vec<u128> = Vec::new();
    let mut doctor_tended: Vec<(u128, f32)> = Vec::new();
    let mut started_inf: Vec<u128> = Vec::new();
    let mut cured_inf: Vec<u128> = Vec::new();
    let mut inf_damage: Vec<(u128, f32)> = Vec::new();
    let mut mod_updates: Vec<(PlayerRef, PlayerBurnModifiers)> = Vec::new();
    let mut hud_updates: Vec<(PlayerRef, u128, PlayerBurnSummary)> = Vec::new();
    let mut smoking_uuids: Vec<u128> = Vec::new();

    let Some(()) = try_with_state(|state: &mut State| {
        let settings = Settings::of(&state.rules);
        for (uuid, src, amount) in resolved_hits {
            if !settings.player_burns {
                continue;
            }
            let entry = state.player_burns.entry(uuid).or_insert_with(|| PlayerBurns::with_seed((uuid as u64) ^ time));
            if entry.record_contact(src, amount, time, settings).is_some() {
                state.dirty = true;
            }
        }
        if do_cool && settings.player_burns {
            for &(_, uuid, _, in_water) in &players {
                if !in_water {
                    continue;
                }
                if let Some(burns) = state.player_burns.get_mut(&uuid) {
                    if burns.has_coolable_burn() && burns.cool_with_water() > 0.0 {
                        cooled_players.push(uuid);
                        state.dirty = true;
                    }
                }
            }
        }
        if do_step {
            let mut empty = Vec::new();
            for (&uuid, burns) in &mut state.player_burns {
                let res = burns.tick(TICK_EVERY as u32, HOURS_PER_STEP);
                if res.infection_started {
                    started_inf.push(uuid);
                }
                if res.infection_cured {
                    cured_inf.push(uuid);
                }
                if res.infection_damage > 0.0 && settings.player_burns {
                    inf_damage.push((uuid, res.infection_damage));
                }
                if burns.is_empty() {
                    empty.push(uuid);
                }
            }
            for uuid in empty {
                state.player_burns.remove(&uuid);
            }
            // Colony Doctor tends burned players resting near a colony hospital bed they have access to.
            if settings.player_burns {
                let mut cd = doctor_cooldown().lock().unwrap_or_else(|e| e.into_inner());
                for &(_, uuid, pos, _) in &players {
                    let Some(at) = pos else { continue };
                    if cd.get(&uuid).is_some_and(|&until| time < until) {
                        continue;
                    }
                    let Some(burns) = state.player_burns.get_mut(&uuid) else { continue };
                    if !burns.needs_tend(Medicine::Herbal) {
                        continue;
                    }
                    let doctor = state.camps.iter().find_map(|camp| {
                        if !camp.permissions.is_member(uuid, camp.owner) || !camp.has_doctor() {
                            return None;
                        }
                        let near_bed = camp
                            .hospital_beds()
                            .into_iter()
                            .any(|b| (b[0] - at[0]).abs() <= HOSPITAL_REACH && (b[1] - at[1]).abs() <= 2 && (b[2] - at[2]).abs() <= HOSPITAL_REACH);
                        if !near_bed {
                            return None;
                        }
                        camp.colonists
                            .iter()
                            .filter(|c| c.prisoner.is_none() && !c.sick && (c.hired == Some(Work::Doctor) || c.priorities.get(Work::Doctor).is_some()))
                            // A doctor who carries medicine goes before a better one with bare hands.
                            .max_by_key(|c| (state.cargo.get(&c.uuid).is_some_and(|pack| best_pack_medicine(&pack.counts(&*host)).is_some()), c.skill(Work::Doctor)))
                            .map(|c| (c.uuid, c.skill(Work::Doctor)))
                    });
                    if let Some((doctor, skill)) = doctor {
                        // #345: only what this doctor carries, else bare hands.
                        let item = state.cargo.get(&doctor).and_then(|pack| best_pack_medicine(&pack.counts(&*host)));
                        if let Some(q) = burns.doctor_tend(skill, item.map_or(Medicine::None, Medicine::of_item), true) {
                            if let Some((item, pack)) = item.zip(state.cargo.get_mut(&doctor)) {
                                let _ = pack.take_one(&*host, item);
                            }
                            cd.insert(uuid, time + DOCTOR_COOLDOWN_TICKS);
                            doctor_tended.push((uuid, q));
                            state.dirty = true;
                        }
                    }
                }
            }
            for camp in &state.camps {
                for c in &camp.colonists {
                    if smoking_uuids.len() >= MAX_SMOKING {
                        break;
                    }
                    if has_severe_fresh_burn(&c.body) {
                        smoking_uuids.push(c.uuid);
                    }
                }
            }
            for &(p, uuid, _, _) in &players {
                let mods = state.player_burns.get(&uuid).map_or(PlayerBurnModifiers::default(), |b| b.modifiers(settings.player_burns));
                mod_updates.push((p, mods));
                let summary = state.player_burns.get(&uuid).map_or(PlayerBurnSummary::default(), |b| b.summary(settings.player_burns));
                hud_updates.push((p, uuid, summary));
            }
        }
    }) else {
        return;
    };

    for uuid in cooled_players {
        if let Some(p) = host.player(uuid) {
            let _ = p.tell(host, tr!("message.foundry_settlements.burn_cooled", "The water cools your fresh burns."));
        }
    }
    for (uuid, q) in doctor_tended {
        if let Some(p) = host.player(uuid) {
            let pct = (q * 100.0).round() as i32;
            let _ = p.tell(host, tr!("message.foundry_settlements.burn_doctor_tended", "A colony doctor tended your burns (quality %s%%).", pct.to_string()));
        }
    }
    for uuid in started_inf {
        if let Some(p) = host.player(uuid) {
            let _ = p.tell(host, tr!("message.foundry_settlements.burn_infected", "One of your burns has become infected!"));
        }
    }
    for uuid in cured_inf {
        if let Some(p) = host.player(uuid) {
            let _ = p.tell(host, tr!("message.foundry_settlements.burn_infection_cured", "Your burn infection has cleared."));
        }
    }
    for (uuid, dmg) in inf_damage {
        if let Some(p) = host.player(uuid) {
            if !matches!(p.game_mode(&*host), Some(GameMode::Creative | GameMode::Spectator)) {
                if let Some(living) = p.body(&*host).and_then(|b| host.living(b.entity())) {
                    if let Some(cur) = living.health(&*host) {
                        let _ = living.set_health(host, (cur - dmg).max(1.0));
                    }
                }
            }
        }
    }
    for (p, mods) in mod_updates {
        if let Some(body) = p.body(&*host) {
            apply_modifiers(host, body.entity(), mods);
        }
    }
    if !hud_updates.is_empty() {
        let mut smoking_ids = Vec::with_capacity(smoking_uuids.len());
        for cu in smoking_uuids {
            if let Some(e) = level.entity_by_uuid(&*host, EntityUuid(cu)) {
                smoking_ids.push(e.id().get());
            }
        }
        if let Some(tx) = NET_TX.get() {
            let mut sent = last_sent().lock().unwrap_or_else(|e| e.into_inner());
            for (p, uuid, summary) in hud_updates {
                let pkt = BurnHudPacket::from_summary(summary, smoking_ids.clone());
                if sent.get(&uuid) != Some(&pkt) {
                    let _ = tx.send(host, p, &pkt);
                    sent.insert(uuid, pkt);
                }
            }
        }
    }
}

/// Client `render_gui_post`: subtle heat-pain edge tint and compact burn status badge.
pub fn render_hud(host: &dyn ClientHost, draw: &mut dyn DrawContext) {
    let summary = client_hud().lock().unwrap_or_else(|e| e.into_inner()).summary();
    if !summary.is_active() {
        return;
    }
    let [w, h] = draw.size();
    let alpha = summary.tint_alpha();
    if alpha > 0 {
        let edge = 6.0;
        let argb = (u32::from(alpha) << 24) | 0x00D8_4A18;
        draw.fill([0.0, 0.0, w, edge], argb);
        draw.fill([0.0, h - edge, w, edge], argb);
        draw.fill([0.0, edge, edge, (h - edge * 2.0).max(0.0)], argb);
        draw.fill([w - edge, edge, edge, (h - edge * 2.0).max(0.0)], argb);
    }
    let tr_or = |key: &str, fallback: &str| host.translate(key).unwrap_or_else(|| fallback.to_owned());
    let head = match summary.degree() {
        Some(BurnDegree::Minor) => tr_or("hud.foundry_settlements.burn_minor", "Minor burn"),
        Some(BurnDegree::Moderate) => tr_or("hud.foundry_settlements.burn_moderate", "Moderate burn"),
        Some(BurnDegree::Severe) => tr_or("hud.foundry_settlements.burn_severe", "Severe burn"),
        None => tr_or("hud.foundry_settlements.burn_scarred", "Burn scar"),
    };
    let mut parts = vec![head];
    if summary.pain_pct > 0 {
        let p = tr_or("hud.foundry_settlements.burn_pain", "Pain %s%%").replace("%s", &summary.pain_pct.to_string()).replace("%%", "%");
        parts.push(p);
    }
    if summary.infection_pct > 0 {
        let inf = tr_or("hud.foundry_settlements.burn_infected", "Infected %s%%").replace("%s", &summary.infection_pct.to_string()).replace("%%", "%");
        parts.push(inf);
    } else if summary.tended {
        parts.push(tr_or("hud.foundry_settlements.burn_tended", "Tended"));
    }
    let label = parts.join(" | ");
    let tw = draw.text_width(&label);
    let pad_x = 6.0;
    let bw = tw + pad_x * 2.0 + 3.0;
    let bh = 16.0;
    let x = (w - bw - 8.0).max(8.0);
    let y = 8.0;
    let accent = if summary.infection_pct > 0 {
        0xFFCC_2222
    } else if summary.tended {
        0xFF7A_8A68
    } else {
        0xFFD8_5020
    };
    draw.fill([x, y, bw, bh], 0xA81A_0E0A);
    draw.fill([x, y, 3.0, bh], accent);
    draw.text(&label, [x + 3.0 + pad_x, y + 4.0], 0xFFF5_E6D8, true);
}

/// Client `client_tick_post`: subtle smoke/ember particles on severely burned colonists.
pub fn client_tick(host: &mut dyn ClientHost) {
    let tick = CLIENT_TICK.fetch_add(1, Ordering::Relaxed);
    if tick % 10 != 0 {
        return;
    }
    let ids = client_hud().lock().unwrap_or_else(|e| e.into_inner()).smoking_colonists.clone();
    if ids.is_empty() {
        return;
    }
    let Some(&(smoke_key, flame_key)) = PARTICLES.get() else { return };
    let Some(player) = host.local_player() else { return };
    let Some(level) = player.level(&*host) else { return };
    let Some(here) = player.body(&*host).and_then(|b| b.entity().position(&*host)) else { return };
    let (min, max) = ([here[0] - SMOKE_RANGE, here[1] - SMOKE_RANGE, here[2] - SMOKE_RANGE], [here[0] + SMOKE_RANGE, here[1] + SMOKE_RANGE, here[2] + SMOKE_RANGE]);
    let mut positions: Vec<[f64; 3]> = Vec::new();
    let _ = level.visit_entities_in(&*host, min, max, &mut |e: EntityRef| {
        if ids.contains(&e.id().get()) {
            if let Some(p) = e.position(&*host) {
                positions.push(p);
            }
        }
        if positions.len() >= MAX_SMOKING { ControlFlow::Break(()) } else { ControlFlow::Continue(()) }
    });
    let smoke = ParticleOptions::simple(smoke_key);
    let flame = ParticleOptions::simple(flame_key);
    for p in positions {
        let _ = host.add_particle(&smoke, [p[0], p[1] + 1.2, p[2]], [0.0, 0.03, 0.0]);
        if tick % 30 == 0 {
            let _ = host.add_particle(&flame, [p[0], p[1] + 1.0, p[2]], [0.0, 0.02, 0.0]);
        }
    }
}

/// `/foundry burns`: reports the player's current burn wounds, pain, infection, and scars.
pub fn cmd_status(host: &mut dyn ServerHost, player: PlayerRef) -> Vec<Text> {
    let uuid = player.uuid();
    let Some((enabled, burns)) = try_with_state(|state: &mut State| (state.rules.player_burns, state.player_burns.get(&uuid).cloned())) else {
        return vec![tr!("message.foundry_settlements.burn_status_none", "You have no active burns or burn scars.")];
    };
    let Some(burns) = burns.filter(|b| !b.is_empty()) else {
        return vec![tr!("message.foundry_settlements.burn_status_none", "You have no active burns or burn scars.")];
    };
    let s = burns.summary(enabled);
    let mut out = vec![trx!(
        "message.foundry_settlements.burn_status_header",
        "Burns: %s wound(s), pain %s%%, infection %s%%, worst scar %s%%.",
        Text::literal(burns.wounds.len().to_string()),
        Text::literal(s.pain_pct.to_string()),
        Text::literal(s.infection_pct.to_string()),
        Text::literal(s.scar_pct.to_string())
    )];
    for w in &burns.wounds {
        let deg = match BurnDegree::of_severity(w.severity) {
            BurnDegree::Minor => tr!("screen.foundry_settlements.wound_burn_minor", "minor burn"),
            BurnDegree::Moderate => tr!("screen.foundry_settlements.wound_burn_moderate", "moderate burn"),
            BurnDegree::Severe => tr!("screen.foundry_settlements.wound_burn_severe", "severe burn"),
        };
        let state_txt = if let Some(q) = w.tended {
            tr!("message.foundry_settlements.burn_wound_tended", "tended %s%%", ((q * 100.0).round() as i32).to_string())
        } else {
            tr!("message.foundry_settlements.burn_wound_untended", "untended")
        };
        out.push(trx!(
            "message.foundry_settlements.burn_wound_row",
            "- %s: %s (%s) [%s]",
            Text::literal(w.zone.name()),
            deg,
            Text::literal(format!("{:.1}", w.severity)),
            state_txt
        ));
    }
    let _ = host;
    out
}

/// `/foundry burns add <source> [damage]`: applies a test burn to the calling player.
pub fn cmd_add(host: &mut dyn ServerHost, player: PlayerRef, source_name: &str, damage: f32, time: u64) -> Result<Text, Text> {
    let Some(src) = BurnSource::from_damage_type(source_name) else {
        return Err(tr!(
            "message.foundry_settlements.burn_unknown_source",
            "Unknown burn source '%s'. Use campfire, hot_floor, in_fire, on_fire, lava, fireball, or lightning_bolt.",
            source_name
        ));
    };
    let uuid = player.uuid();
    let res = try_with_state(|state: &mut State| {
        let settings = Settings::of(&state.rules);
        if !settings.player_burns {
            return Err(tr!("message.foundry_settlements.burn_player_disabled", "Player burns are disabled in /foundry config."));
        }
        let entry = state.player_burns.entry(uuid).or_insert_with(|| PlayerBurns::with_seed((uuid as u64) ^ time));
        let Some(zone) = entry.record_contact(src, damage.max(0.5), time, settings) else {
            return Err(tr!("message.foundry_settlements.burn_player_disabled", "Player burns are disabled in /foundry config."));
        };
        state.dirty = true;
        Ok((zone, entry.modifiers(true), entry.summary(true)))
    });
    match res {
        Some(Ok((zone, mods, summary))) => {
            if let Some(body) = player.body(&*host) {
                apply_modifiers(host, body.entity(), mods);
            }
            if let Some(tx) = NET_TX.get() {
                let pkt = BurnHudPacket::from_summary(summary, Vec::new());
                let _ = tx.send(host, player, &pkt);
                last_sent().lock().unwrap_or_else(|e| e.into_inner()).insert(uuid, pkt);
            }
            Ok(tr!("message.foundry_settlements.burn_added", "Applied %s burn to %s.", source_name, zone.name()))
        }
        Some(Err(e)) => Err(e),
        None => Err(tr!("message.foundry_settlements.burn_player_disabled", "Player burns are disabled in /foundry config.")),
    }
}

/// `/foundry burns cool`: cools fresh burns on the calling player.
pub fn cmd_cool(host: &mut dyn ServerHost, player: PlayerRef) -> Text {
    let uuid = player.uuid();
    let Some((trimmed, mods, summary)) = try_with_state(|state: &mut State| {
        let enabled = state.rules.player_burns;
        let Some(burns) = state.player_burns.get_mut(&uuid) else {
            return (0.0, PlayerBurnModifiers::default(), PlayerBurnSummary::default());
        };
        let t = burns.cool_with_water();
        if t > 0.0 {
            state.dirty = true;
        }
        (t, burns.modifiers(enabled), burns.summary(enabled))
    }) else {
        return tr!("message.foundry_settlements.burn_cool_none", "No fresh burns to cool.");
    };
    if let Some(body) = player.body(&*host) {
        apply_modifiers(host, body.entity(), mods);
    }
    if let Some(tx) = NET_TX.get() {
        let pkt = BurnHudPacket::from_summary(summary, Vec::new());
        let _ = tx.send(host, player, &pkt);
        last_sent().lock().unwrap_or_else(|e| e.into_inner()).insert(uuid, pkt);
    }
    if trimmed > 0.0 {
        tr!("message.foundry_settlements.burn_cooled", "The water cools your fresh burns.")
    } else {
        tr!("message.foundry_settlements.burn_cool_none", "No fresh burns to cool.")
    }
}

/// `/foundry burns tend [medicine]`: tends the calling player's burns.
pub fn cmd_tend(host: &mut dyn ServerHost, player: PlayerRef, med_name: Option<&str>) -> Result<Text, Text> {
    let med = match med_name.unwrap_or("medicine") {
        "herbal" | "herbal_medicine" => Medicine::Herbal,
        "medicine" => Medicine::Medicine,
        "advanced" | "advanced_medicine" => Medicine::Advanced,
        other => {
            return Err(tr!(
                "message.foundry_settlements.burn_unknown_medicine",
                "Unknown medicine '%s'. Use herbal, medicine, or advanced.",
                other
            ));
        }
    };
    let uuid = player.uuid();
    let Some((q, mods, summary)) = try_with_state(|state: &mut State| {
        let enabled = state.rules.player_burns;
        let Some(burns) = state.player_burns.get_mut(&uuid) else {
            return (None, PlayerBurnModifiers::default(), PlayerBurnSummary::default());
        };
        let q = burns.self_tend(med);
        if q.is_some() {
            state.dirty = true;
        }
        let mods = burns.modifiers(enabled);
        let summary = burns.summary(enabled);
        if burns.is_empty() {
            state.player_burns.remove(&uuid);
        }
        (q, mods, summary)
    }) else {
        return Ok(tr!("message.foundry_settlements.burn_tend_none", "No burns needed tending."));
    };
    if let Some(body) = player.body(&*host) {
        apply_modifiers(host, body.entity(), mods);
    }
    if let Some(tx) = NET_TX.get() {
        let pkt = BurnHudPacket::from_summary(summary, Vec::new());
        let _ = tx.send(host, player, &pkt);
        last_sent().lock().unwrap_or_else(|e| e.into_inner()).insert(uuid, pkt);
    }
    match q {
        Some(q) => Ok(tr!("message.foundry_settlements.burn_self_tended", "Tended your burns (quality %s%%).", ((q * 100.0).round() as i32).to_string())),
        None => Ok(tr!("message.foundry_settlements.burn_tend_none", "No burns needed tending.")),
    }
}

/// `/foundry burns clear`: clears all burns and scars on the calling player.
pub fn cmd_clear(host: &mut dyn ServerHost, player: PlayerRef) -> Text {
    let uuid = player.uuid();
    let _ = try_with_state(|state: &mut State| {
        if let Some(b) = state.player_burns.get_mut(&uuid) {
            b.clear();
            state.player_burns.remove(&uuid);
            state.dirty = true;
        }
    });
    if let Some(body) = player.body(&*host) {
        apply_modifiers(host, body.entity(), PlayerBurnModifiers::default());
    }
    if let Some(tx) = NET_TX.get() {
        let pkt = BurnHudPacket::default();
        let _ = tx.send(host, player, &pkt);
        last_sent().lock().unwrap_or_else(|e| e.into_inner()).insert(uuid, pkt);
    }
    tr!("message.foundry_settlements.burn_cleared", "Cleared all your burns and burn scars.")
}
