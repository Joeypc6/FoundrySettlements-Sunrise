//! BURN2: engine side of player burn injuries (issue #87).
//!
//! - `damage_post`: queues player fire/lava hits into a bounded lock-free-of-state queue.
//! - `right_click_item`: self-tends active player burns/infections (or scars with advanced medicine)
//!   when right-clicking with a medicine item; uses `try_with_state` and fails closed when held.
//! - `tick`: drains hits, checks immediate water cooling, advances healing & infection, and syncs
//!   transient attribute modifiers (`movement_speed`, `block_break_speed`, `attack_speed`).

use super::state::{State, try_with_state};
use crate::core::body::Medicine;
use crate::core::burns::{BurnSource, PlayerBurnModifiers, PlayerBurns, Settings};
use crate::tr;
use mod_api::*;
use std::collections::VecDeque;
use std::ops::ControlFlow;
use std::sync::Mutex;

const QUEUE_CAP: usize = 256;
const COOL_EVERY: u64 = 5;
const TICK_EVERY: u64 = 20;
const HOURS_PER_STEP: f32 = (TICK_EVERY as f32) / 1000.0;

const ATTR_MOVE: &str = "minecraft:movement_speed";
const ATTR_BREAK: &str = "minecraft:block_break_speed";
const ATTR_ATTACK: &str = "minecraft:attack_speed";

const MOD_MOVE: &str = "foundry_settlements:burn_move";
const MOD_BREAK: &str = "foundry_settlements:burn_break";
const MOD_ATTACK: &str = "foundry_settlements:burn_attack";

static PLAYER_HITS: Mutex<VecDeque<(u32, String, f32)>> = Mutex::new(VecDeque::new());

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
            if let Some(living) = host.living(player.entity()) {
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

    // Collect online players and whether each stands in water (no state lock held across host reads).
    let mut players: Vec<(PlayerRef, u128, bool)> = Vec::new();
    for p in host.players().server_players() {
        let Some(uuid) = p.entity().uuid(host) else { continue };
        let in_water = if do_cool && p.level(&*host) == Some(level) {
            p.entity().position(&*host).is_some_and(|at| {
                let feet = [at[0].floor() as i32, (at[1] + 0.1).floor() as i32, at[2].floor() as i32];
                let body = [feet[0], feet[1] + 1, feet[2]];
                super::fire::is_water(&*host, level, feet) || super::fire::is_water(&*host, level, body)
            })
        } else {
            false
        };
        players.push((p, uuid, in_water));
    }

    let mut cooled_players: Vec<u128> = Vec::new();
    let mut started_inf: Vec<u128> = Vec::new();
    let mut cured_inf: Vec<u128> = Vec::new();
    let mut mod_updates: Vec<(PlayerRef, PlayerBurnModifiers)> = Vec::new();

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
            for &(_, uuid, in_water) in &players {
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
                if burns.is_empty() {
                    empty.push(uuid);
                }
            }
            for uuid in empty {
                state.player_burns.remove(&uuid);
            }
            for &(p, uuid, _) in &players {
                let mods = state.player_burns.get(&uuid).map_or(PlayerBurnModifiers::default(), |b| b.modifiers(settings.player_burns));
                mod_updates.push((p, mods));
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
    for (p, mods) in mod_updates {
        apply_modifiers(host, p.entity(), mods);
    }
}
