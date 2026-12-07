//! TS4 engine side, players: body parts rot in a player's inventory (4x), food rots at a quarter of a Sim's
//! rate, the parts that no container takes (menus, hoppers, droppers, composters, item frames), and the clearing
//! of an opened container.

use super::lang;
use super::part_item::{self, Spoil};
use super::state::State;
use crate::core::part_spoil::{self, Warn, Where};
use crate::core::perish;
use crate::line;
use mod_api::*;
use std::collections::HashMap;
use std::sync::Mutex;

/// The last pass that saw each player: a player first seen after a gap has been away, and what rotted while
/// they were away does not count (one pass of it does).
static SEEN: Mutex<Option<HashMap<u128, u64>>> = Mutex::new(None);

/// Inventory slots the pass reads: 0..35 main, 36..39 armour, 40 offhand.
const LAST_SLOT: u32 = 40;

fn first_pass(uuid: u128, now: u64) -> bool {
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    let seen = seen.get_or_insert_with(HashMap::new);
    let first = seen.get(&uuid).is_none_or(|t| now >= *t + 2 * part_spoil::PASS || now < *t);
    seen.insert(uuid, now);
    first
}

pub fn reset() {
    *SEEN.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

fn tell(host: &mut dyn ServerHost, p: PlayerRef, l: &crate::core::Line, bar: bool) {
    let text = lang::text(l);
    let _ = if bar { p.action_bar(host, text) } else { p.tell(host, text) };
}

/// Every [`part_spoil::PASS`] ticks: each online player's parts and food settle.
pub fn pass(host: &mut dyn ServerHost, level: LevelRef, state: &State, now: u64) {
    let rule_on = state.rules.held_spoilage;
    for p in host.players().server_players() {
        if p.level(&*host) != Some(level) {
            continue;
        }
        let Some(at) = p.entity().position(&*host) else { continue };
        let pos = [at[0].floor() as i32, at[1].floor() as i32, at[2].floor() as i32];
        let ctx = super::part_block::held_ctx(state, pos, Where::HeldPlayer);
        let part_rate = part_spoil::part_rate(&ctx);
        let temp = ctx.room_c.unwrap_or(20.0);
        let food_rate = part_spoil::food_rate_player(temp, ctx.in_freezer_room, rule_on);
        let first = first_pass(p.uuid(), now);
        let h: &dyn Host = &*host;
        // Only parts and foods are projected (copied out); every other stack stays untouched.
        let stacks: Vec<(u32, ItemStack, String)> = p
            .with_inventory(h, |view| {
                view.iter()
                    .filter(|(slot, _)| *slot <= LAST_SLOT)
                    .filter_map(|(slot, v)| {
                        let id = v.item().id(h)?;
                        let wanted = part_spoil::is_loose_part(id) || (rule_on && perish::is_food(id) && perish::rot_days(id).is_some());
                        wanted.then(|| v.project().map(|s| (slot, s, id.to_owned()))).flatten()
                    })
                    .collect()
            })
            .unwrap_or_default();
        let mut spoiled: Vec<(String, u32)> = Vec::new();
        for (slot, stack, item) in stacks {
            let res = ItemResource::of(&stack);
            if part_spoil::is_loose_part(&item) {
                let data = part_item::resource_part(&res).unwrap_or_default();
                let before = part_spoil::rot_of_age(data.age);
                let stamp = if data.stamp == 0 { now } else { data.stamp };
                let dt = if first { part_spoil::PASS.min(part_spoil::lazy_dt(now, stamp)) } else { part_spoil::lazy_dt(now, stamp) };
                let rot = part_spoil::settle_held(before, part_rate, dt);
                if let Some(new) = super::part_block::part_stack(&*host, &item, data.hp, rot, now, Some(part_rate)) {
                    let _ = p.set_inventory_slot(host, slot, Some(new));
                }
                for w in part_spoil::warnings(before, rot) {
                    match w {
                        Warn::Half => tell(host, p, &line!("message.foundry_settlements.part_warn_half", "A body part in your inventory is going stale."), true),
                        Warn::Late => tell(host, p, &line!("message.foundry_settlements.part_warn_late", "A body part in your inventory will rot soon: put it in a freezer."), false),
                        Warn::Spoiled => tell(host, p, &line!("message.foundry_settlements.part_spoiled", "A body part in your inventory has rotted."), false),
                    }
                }
                continue;
            }
            let Some(days) = perish::rot_days(&item) else { continue };
            let spoil = part_item::resource_spoil(&res).unwrap_or(Spoil { rot: 0.0, stamp: now, rate: None });
            let dt = part_spoil::lazy_dt_food(now, spoil.stamp, first);
            // The stretch since the stamp ran at the rate the stamp recorded, the new rate starts now.
            let ran = spoil.rate.unwrap_or(food_rate);
            let rot = part_spoil::food_advance(spoil.rot, days, ran, dt);
            if rot >= 1.0 {
                if p.set_inventory_slot(host, slot, None).is_ok() {
                    spoiled.push((item, stack.count()));
                }
                continue;
            }
            let changed = part_spoil::round_rot(rot) != part_spoil::round_rot(spoil.rot) || spoil.rate.is_none_or(|r| (r - food_rate).abs() > 1e-6);
            if changed || part_item::resource_spoil(&res).is_none() {
                if let Some(new) = part_item::with_spoil(&*host, &stack, Spoil { rot, stamp: now, rate: Some(food_rate) }) {
                    let _ = p.set_inventory_slot(host, slot, Some(new));
                }
            }
        }
        for (item, n) in spoiled {
            tell(host, p, &line!("message.foundry_settlements.food_spoiled", "%s %s spoiled in your inventory.", n, crate::core::modules::item_name(&item)), false);
        }
    }
}

// ----------------------------------------------------------------------- parts out of containers

/// Takes every loose part out of the container at `pos`: to the player's inventory (the rest dropped at their
/// feet) or, with no player, spawned above the container. The stacks keep their components: no rot is lost or
/// gained by the attempt. Returns how many parts came out.
pub fn strip_parts(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], to: Option<PlayerRef>) -> u32 {
    let Some(cap) = level.capability(host, &ITEMS, pos, None) else { return 0 };
    let mut taken: Vec<ItemStack> = Vec::new();
    for slot in 0..cap.size(host) {
        if cap.amount(host, slot) == 0 {
            continue;
        }
        let Some(res) = cap.resource(host, slot) else { continue };
        let Some(id) = res.item().id(&*host).map(str::to_owned) else { continue };
        if !part_spoil::is_loose_part(&id) {
            continue;
        }
        let n = cap.amount(host, slot);
        let got = host.transaction(|h, tx| cap.extract(h, tx, &res, n).map_err(|_| ())).unwrap_or(0);
        if got > 0 {
            if let Some(stack) = res.to_stack(got) {
                taken.push(stack);
            }
        }
    }
    let count: u32 = taken.iter().map(ItemStack::count).sum();
    for stack in taken {
        match to {
            Some(p) => {
                if let Ok(Some(rest)) = p.give_stack(host, stack) {
                    let _ = p.drop_stack(host, rest, false);
                }
            }
            None => {
                let _ = level.spawn_item(host, f64::from(pos[0]) + 0.5, f64::from(pos[1]) + 1.2, f64::from(pos[2]) + 0.5, stack, 10);
            }
        }
    }
    if count > 0 {
        if let Some(p) = to {
            tell(host, p, &line!("message.foundry_settlements.part_no_container", "Body parts do not go in containers: carry it, or place it in a freezer."), true);
        }
    }
    count
}

/// Test aid (`/foundry parts age`): the part or food in the main hand is set to `rot`; its name.
pub fn set_held_rot(host: &mut dyn ServerHost, p: PlayerRef, rot: f32) -> Option<String> {
    let living = host.living(p.entity())?;
    let stack = living.with_equipment(&*host, EquipmentSlot::MainHand, |v| v.project()).flatten()?;
    let item = stack.item().id(&*host)?.to_owned();
    let now = super::part_block::now();
    let new = if part_spoil::is_loose_part(&item) {
        let data = part_item::resource_part(&ItemResource::of(&stack)).unwrap_or_default();
        super::part_block::part_stack(&*host, &item, data.hp, rot, now, None)?
    } else if perish::rot_days(&item).is_some() && perish::is_food(&item) {
        part_item::with_spoil(&*host, &stack, Spoil { rot, stamp: now, rate: None })?
    } else {
        return None;
    };
    living.set_equipment(host, EquipmentSlot::MainHand, Some(new)).ok()?;
    Some(crate::core::modules::item_name(&item))
}

/// A player opened a container: a part that got in by a way no hook sees (an older save, a command, another
/// mod's pipe) comes out.
pub fn container_opened(host: &mut dyn ServerHost, event: &ContainerOpenedEvent<'_>) {
    let Some(pos) = event.pos else { return };
    let Some(level) = host.level(super::DIMENSION) else { return };
    let player = host.player(event.player);
    strip_parts(host, level, pos, player);
}

// ----------------------------------------------------------------------------- the menu guard

/// The Part on the vanilla container menus: a part is never accepted into the container's own slots.
pub struct PartGuard;

#[mod_api::sunrise_part]
impl MenuPart for PartGuard {
    fn menu_slot_rules(&self, host: &dyn Host, event: &mut MenuSlotRulesEvent<'_>) {
        if event.container == MenuContainer::Player {
            return;
        }
        if event.stack.item().id(host).is_some_and(part_spoil::is_loose_part) {
            event.may_place = false;
        }
    }
}

/// A loose body part `item` is refused: a hopper's or a dropper's move and a composter's insert are cancelled.
pub fn refuse(item: &str) -> Flow {
    if part_spoil::is_loose_part(item) { Flow::Cancel } else { Flow::Continue }
}

/// An item frame takes no part: only the `put` is refused, so a framed item still turns and comes out while a
/// part is in hand.
fn frame_refuses(action: &str, item: &str) -> bool {
    action == "put" && part_spoil::is_loose_part(item)
}

/// `Hooks::player_item_frame_change`: the part stays in the hand and the player is told why.
pub fn frame_change(host: &mut dyn ServerHost, event: &PlayerItemFrameChangeEvent<'_>) -> Flow {
    if !frame_refuses(event.action, event.item) {
        return Flow::Continue;
    }
    if let Some(p) = host.player(event.player) {
        tell(host, p, &line!("message.foundry_settlements.part_no_container", "Body parts do not go in containers: carry it, or place it in a freezer."), true);
    }
    Flow::Cancel
}

/// A part is not put on an armor stand or handed to an allay.
pub fn entity_interact(host: HostSide<'_>, event: &EntityInteractEvent<'_>) -> Option<InteractionResult> {
    const HOLDERS: [&str; 2] = ["minecraft:armor_stand", "minecraft:allay"];
    if !HOLDERS.contains(&event.kind) {
        return None;
    }
    let stack = event.stack?;
    let part = match host {
        HostSide::Server(h) => stack.item().id(&*h).is_some_and(part_spoil::is_loose_part),
        HostSide::Client(h) => stack.item().id(&*h).is_some_and(part_spoil::is_loose_part),
    };
    part.then_some(InteractionResult::Fail)
}

/// A hopper above a part item entity does not take it.
pub fn hopper_pickup(event: &mut HopperPickupItemEvent<'_>) -> Flow {
    refuse(event.item)
}

/// The vanilla menus whose own slots refuse parts.
const MENUS: [&str; 16] = [
    "minecraft:generic_9x1",
    "minecraft:generic_9x2",
    "minecraft:generic_9x3",
    "minecraft:generic_9x4",
    "minecraft:generic_9x5",
    "minecraft:generic_9x6",
    "minecraft:generic_3x3",
    "minecraft:hopper",
    "minecraft:shulker_box",
    "minecraft:furnace",
    "minecraft:blast_furnace",
    "minecraft:smoker",
    "minecraft:crafter_3x3",
    "minecraft:brewing_stand",
    "minecraft:lectern",
    "minecraft:merchant",
];

pub fn register(r: &mut dyn Registrar) {
    for menu in MENUS {
        r.menu_part(menu, PartGuard);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PART: &str = "foundry_settlements:part_heart";

    #[test]
    fn hoppers_droppers_and_composters_refuse_only_body_parts() {
        assert!(matches!(refuse(PART), Flow::Cancel));
        assert!(matches!(refuse("minecraft:wheat_seeds"), Flow::Continue));
        assert!(matches!(refuse("foundry_settlements:prosthetic_arm"), Flow::Continue));
    }

    #[test]
    fn an_item_frame_refuses_only_putting_a_body_part_in() {
        assert!(frame_refuses("put", PART));
        assert!(!frame_refuses("put", "minecraft:map"));
        for action in ["rotate", "remove_item", "break"] {
            assert!(!frame_refuses(action, PART), "{action}: a framed part from an old save still comes out");
        }
    }
}
