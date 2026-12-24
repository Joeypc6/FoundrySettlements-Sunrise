//! FOOD1: player food rebalance hooks (`living_entity_use_item_start`, `living_entity_use_item_finish`),
//! server-to-client config flag sync, and client food tooltip lines (`item_tooltip`).
//!
//! Touches no camp `STATE` lock inside hooks: reads only its own short-lived snapshots published from
//! `level_tick`.

use super::lang;
use crate::core::food as core;
use crate::core::rules::Rules;
use mod_api::text::TextStyle;
use mod_api::*;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

const NET_FOOD_CFG: &str = "foundry_settlements:food_cfg";
const GREY: &str = "#AAAAAA";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Cfg {
    rebalance: bool,
    affects_player: bool,
}

impl Default for Cfg {
    fn default() -> Self {
        Self { rebalance: true, affects_player: true }
    }
}

static SERVER_CFG: Mutex<Cfg> = Mutex::new(Cfg { rebalance: true, affects_player: true });
static CLIENT_CFG: Mutex<Cfg> = Mutex::new(Cfg { rebalance: true, affects_player: true });
static PRE_EAT: OnceLock<Mutex<HashMap<i32, (i32, f32)>>> = OnceLock::new();
static NET_TX: OnceLock<ToClient<(bool, bool)>> = OnceLock::new();

fn pre_eat() -> &'static Mutex<HashMap<i32, (i32, f32)>> {
    PRE_EAT.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Registers the server->client payload that syncs `(food_rebalance, food_rebalance_affects_player)`
/// so client item tooltips match server-side player hunger restoration.
pub fn register(r: &mut dyn Registrar) {
    let token = r.payload_handlers().registrar("1").play_to_client_typed::<(bool, bool)>(
        PayloadId(NET_FOOD_CFG.into()),
        |pair, _cx| {
            let mut c = CLIENT_CFG.lock().unwrap_or_else(|e| e.into_inner());
            c.rebalance = pair.0;
            c.affects_player = pair.1;
            Ok(())
        },
    );
    let _ = NET_TX.set(token);
}

/// Publishes the current food rules snapshot from `level_tick`, syncing clients whenever it changes.
pub fn publish(host: &mut dyn ServerHost, rules: &Rules) {
    let next = Cfg { rebalance: rules.food_rebalance, affects_player: rules.food_rebalance_affects_player };
    let changed = {
        let mut cur = SERVER_CFG.lock().unwrap_or_else(|e| e.into_inner());
        if *cur == next {
            false
        } else {
            *cur = next;
            true
        }
    };
    if changed {
        if let Some(tx) = NET_TX.get() {
            let _ = tx.send_to_all(host, &(next.rebalance, next.affects_player));
        }
    }
}

/// Teaches the food table every registered item with a food component.
pub fn learn_foods(host: &mut dyn ServerHost) {
    let foods: Vec<(String, f32, f32)> = host
        .item_keys()
        .into_iter()
        .filter_map(|key| {
            let (nutrition, saturation) = food_points(&host.item_default_component(key, "minecraft:food")?)?;
            Some((key.id(&*host)?.to_owned(), nutrition, saturation))
        })
        .collect();
    core::learn_foods(foods);
}

/// Food points and saturation of a `minecraft:food` component value.
fn food_points(food: &Tag) -> Option<(f32, f32)> {
    let Tag::Compound(food) = food else { return None };
    let number = |key: &str| match food.get(&JavaString::from(key))? {
        Tag::Int(n) => Some(*n as f32),
        Tag::Float(bits) => Some(f32::from_bits(*bits)),
        Tag::Double(bits) => Some(f64::from_bits(*bits) as f32),
        _ => None,
    };
    Some((number("nutrition")?, number("saturation").unwrap_or(0.0)))
}

/// Sends the current food rebalance flags to a newly logged-in player.
pub fn sync_player(host: &mut dyn ServerHost, player_uuid: u128) {
    let cfg = *SERVER_CFG.lock().unwrap_or_else(|e| e.into_inner());
    if let (Some(tx), Some(p)) = (NET_TX.get(), host.player(player_uuid)) {
        let _ = tx.send(host, p, &(cfg.rebalance, cfg.affects_player));
    }
}

/// Resets server-side snapshots on server stop.
pub fn reset() {
    *SERVER_CFG.lock().unwrap_or_else(|e| e.into_inner()) = Cfg::default();
    if let Ok(mut map) = pre_eat().lock() {
        map.clear();
    }
}

/// Captures the acting player's pre-eat `(food_level, saturation)` when they begin eating a known food.
pub fn use_item_start(host: HostSide<'_>, event: &LivingEntityUseItemStartEvent<'_>) {
    let HostSide::Server(host) = host else { return };
    let Some(entity_id) = event.entity else { return };
    let Some(item_id) = event.stack.item().id(&*host) else { return };
    if core::def(item_id).is_none() {
        return;
    }
    let Some(player) = host.players().acting_player() else { return };
    let Some(food) = player.food(&*host) else { return };
    if let Ok(mut map) = pre_eat().lock() {
        map.insert(entity_id, (food.level, food.saturation));
    }
}

/// Applies rebalanced nutrition & saturation after vanilla's `finish_consuming` runs for a player.
pub fn use_item_finish(host: HostSide<'_>, event: &LivingEntityUseItemFinishEvent<'_>) {
    let HostSide::Server(host) = host else { return };
    let before = event.entity.and_then(|eid| pre_eat().lock().ok().and_then(|mut m| m.remove(&eid)));
    let cfg = *SERVER_CFG.lock().unwrap_or_else(|e| e.into_inner());
    if !cfg.rebalance || !cfg.affects_player {
        return;
    }
    let Some(item_id) = event.stack.item().id(&*host).map(str::to_owned) else { return };
    let Some(player) = host.players().acting_player() else { return };
    let Some(after) = player.food(&*host) else { return };
    let Some((new_food, new_sat)) = core::adjust_player_eat(
        &item_id,
        before,
        (after.level, after.saturation),
        cfg.rebalance,
        cfg.affects_player,
    ) else {
        return;
    };
    let _ = player.set_food_level(host, new_food);
    let _ = player.set_saturation(host, new_sat);
}

/// Client `item_tooltip` hook: appends rebalanced food nutrition/saturation lines when active.
pub fn tooltip(host: &dyn ClientHost, event: &mut ItemTooltipEvent<'_>) {
    let cfg = *CLIENT_CFG.lock().unwrap_or_else(|e| e.into_inner());
    if !cfg.rebalance || !cfg.affects_player {
        return;
    }
    let Some(item) = event.stack.item().id(host) else { return };
    let lines = core::tooltip_lines(item, cfg.rebalance, cfg.affects_player);
    for line in lines {
        let mut style = TextStyle::default();
        style.color = Some(GREY.to_owned());
        let _ = event.lines.push(lang::text(&line).with_style(style), u32::MAX);
    }
}

/// Pure helper exposed for `reentry_tests`: reads the server snapshot without touching `STATE`.
#[cfg(test)]
pub(crate) fn snapshot_for_test() -> (bool, bool) {
    let c = *SERVER_CFG.lock().unwrap_or_else(|e| e.into_inner());
    (c.rebalance, c.affects_player)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_food_component_gives_its_points_and_saturation() {
        let food = Tag::Compound(Compound::from([
            (JavaString::from("nutrition"), Tag::Int(7)),
            (JavaString::from("saturation"), Tag::Float(4.5_f32.to_bits())),
        ]));
        assert_eq!(food_points(&food), Some((7.0, 4.5)));
        assert_eq!(food_points(&Tag::Compound(Compound::new())), None);
        assert_eq!(food_points(&Tag::Int(7)), None);
    }
}
