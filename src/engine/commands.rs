//! `/foundry`: the first camp's control surface. Every command checks that the player owns the camp
//! it changes; the server decides everything.

use super::lang::{lit, text};
use crate::{tr, trx};
use super::state::{State, with_state};
use super::{area_commands, bill_commands};
use super::tonic_commands;
use super::defence_commands;
use super::quest_commands;
use super::endgame as ark;
use super::{COLONIST, DIMENSION, camp_of, named, world};
use crate::core::blueprint::Blueprint;
use crate::core::permissions::{Action, Rank};
use crate::core::endgame::Ask;
use crate::core::camp::{Camp, DirectOrder, ZoneKind, describe};
use crate::core::schedule::{Change, HourKind, Preset};
use crate::core::Line;
use crate::line;
use crate::core::claims::{self, Claim, Founding};
use crate::core::people;
use crate::core::screens::Screen;
use crate::core::ui::{body, social};
use crate::core::sites;
use crate::core::utility_gear::{GearChoice, GearRefusal};
use crate::core::Face;
use crate::core::sculpture::Size;
use crate::core::{ColonistId, Work, short};
use mod_api::*;
use std::cell::RefCell;
use std::collections::HashMap;

pub(super) type Answer = Result<i32, Box<Text>>;

pub(super) fn fail(text: Text) -> Answer {
    Err(Box::new(text))
}

#[cfg(test)]
mod corpse_command_permission_tests {
    use super::{cancel_corpse_cut, order_corpse_cut, party_answer, Camp};
    use crate::core::{body::Body, legacy_bodies, part_items};

    fn camp_with_body() -> (Camp, u32) {
        let mut camp = Camp::new(1, "test", [0, 64, 0]);
        let body = part_items::body_data(&Body::new(), "Ada", 0.0);
        legacy_bodies::create(&mut camp, "t".into(), body, [1, 64, 1], 1, true);
        let corpse = camp.corpses[0].id;
        (camp, corpse)
    }

    #[test]
    fn corpse_cut_is_refused_without_manage_huts() {
        let (mut camp, corpse) = camp_with_body();
        assert!(order_corpse_cut(&mut camp, 2, corpse, "kidney", 1).is_err());
        assert!(camp.corpses[0].ops.is_empty());
    }

    #[test]
    fn a_party_is_refused_without_manage_huts() {
        let mut camp = Camp::new(1, "test", [0, 64, 0]);
        assert_eq!(party_answer(&mut camp, 2, |_| panic!("a stranger calls no party")).len(), 1);
        let mut called = false;
        assert!(party_answer(&mut camp, 1, |_| { called = true; Ok(()) }).is_empty());
        assert!(called);
    }

    #[test]
    fn corpse_uncut_is_refused_without_manage_huts() {
        let (mut camp, corpse) = camp_with_body();
        let Ok(bill) = order_corpse_cut(&mut camp, 1, corpse, "kidney", 1) else { panic!("the owner may order a cut") };
        assert!(cancel_corpse_cut(&mut camp, 2, corpse, bill).is_err());
        assert_eq!(camp.corpses[0].ops.len(), 1);
        assert!(cancel_corpse_cut(&mut camp, 1, corpse, bill).is_ok());
        assert!(camp.corpses[0].ops.is_empty());
    }
}

/// A refusal whose reason comes from `core` (shown as is).
fn fail_s(line: Line) -> Answer {
    fail(text(&line))
}

/// `foundry corpse stripping on|off`: the colony's strip-before-burial rule.
fn stripping_rule(host: &mut dyn ServerHost, source: &CommandSource, on: bool) -> Answer {
    let uuid = player_of(source)?.uuid();
    with_camp(host, source, |host, camp| {
        check_manage_rights(camp, uuid)?;
        camp.strip_before_bury = on;
        say(host, if on { tr!("message.foundry_settlements.stripping_on", "Colonists now strip bodies before burial.") } else { tr!("message.foundry_settlements.stripping_off", "Colonists no longer strip bodies.") });
        Ok(1)
    })
}

/// `foundry corpse dontstrip <corpse> on|off`: one body's "Don't strip" mark.
fn dont_strip(host: &mut dyn ServerHost, source: &CommandSource, corpse: u32, on: bool) -> Answer {
    let uuid = player_of(source)?.uuid();
    with_camp(host, source, |host, camp| {
        check_manage_rights(camp, uuid)?;
        if !camp.set_corpse_dont_strip(corpse, on) {
            return Err(Box::new(tr!("message.foundry_settlements.dont_strip_none", "No such body.")));
        }
        say(host, if on { tr!("message.foundry_settlements.dont_strip_on", "Body %s will not be stripped.", corpse) } else { tr!("message.foundry_settlements.dont_strip_off", "Body %s may be stripped.", corpse) });
        Ok(1)
    })
}

fn check_manage_rights(camp: &Camp, player: u128) -> Result<(), Box<Text>> {
    if camp.can(player, Action::ManageHuts) { return Ok(()); }
    Err(Box::new(tr!("message.foundry_settlements.no_manage_huts", "Your rank may not manage huts.")))
}

fn order_corpse_cut(camp: &mut Camp, player: u128, corpse: u32, part: &str, now: u64) -> Result<u32, Box<Text>> {
    check_manage_rights(camp, player)?;
    let Some(p) = crate::core::corpse_ops::part_named(part) else { return Err(Box::new(tr!("message.foundry_settlements.corpse_cut_part", "Unknown part %s. Try kidney, heart or eye_left.", part.to_owned()))) };
    camp.add_corpse_bill(corpse, p, now).map_err(|e| Box::new(tr!("message.foundry_settlements.corpse_cut_refused", "That cut cannot be ordered: %s.", format!("{e:?}"))))
}

fn cancel_corpse_cut(camp: &mut Camp, player: u128, corpse: u32, bill: u32) -> Result<(), Box<Text>> {
    check_manage_rights(camp, player)?;
    if camp.remove_corpse_bill(corpse, bill) { return Ok(()); }
    Err(Box::new(tr!("message.foundry_settlements.corpse_cut_none", "No such bill.")))
}

/// Blocks (taxicab) a player reaches a corpse from with `/foundry corpse strip`.
const STRIP_REACH: u32 = 8;

fn mortar_fire(host: &mut dyn ServerHost, source: &CommandSource, cmd: &CommandInvocation) -> Answer {
    let order = defence_commands::Order::Fire { at: pos(cmd, "at").unwrap_or_default(), rounds: number(cmd, "rounds"), shell: word(cmd, "shell") };
    defence_commands::run(host, source, order)
}

pub(super) fn say(host: &mut dyn ServerHost, line: Text) {
    let _ = host.commands().feedback(line, false);
}

pub(super) fn player_of(source: &CommandSource) -> Result<PlayerRef, Box<Text>> {
    match source {
        CommandSource::Player { player, .. } => Ok(*player),
        _ => Err(Box::new(tr!("message.foundry_settlements.only_player", "Only a player can run this."))),
    }
}

pub(super) fn word<'a>(cmd: &'a CommandInvocation, name: &str) -> Option<&'a str> {
    match cmd.argument(name)? {
        CommandArgumentValue::String(s) => Some(s.as_str()),
        _ => None,
    }
}

/// An `<name:id>` argument: the game delivers it as text, with `minecraft:` put before a bare name.
pub(super) fn id<'a>(cmd: &'a CommandInvocation, name: &str) -> Option<&'a str> {
    match cmd.argument(name)? {
        CommandArgumentValue::String(s) => Some(s.as_str()),
        CommandArgumentValue::Id(id) => Some(id.as_str()),
        _ => None,
    }
}

pub(super) fn int(cmd: &CommandInvocation, name: &str) -> Option<i32> {
    match cmd.argument(name)? {
        CommandArgumentValue::Integer(i) => Some(*i),
        _ => None,
    }
}

/// A whole number the command's own bounds keep from being negative.
fn number(cmd: &CommandInvocation, name: &str) -> u32 {
    int(cmd, name).unwrap_or(0).max(0) as u32
}

fn parse_uuid(value: &str) -> Option<u128> {
    let bytes = value.as_bytes();
    if bytes.len() != 36 || [8, 13, 18, 23].iter().any(|&i| bytes[i] != b'-') {
        return None;
    }
    let mut hex = String::with_capacity(32);
    for (i, byte) in bytes.iter().copied().enumerate() {
        if [8, 13, 18, 23].contains(&i) {
            continue;
        }
        if !byte.is_ascii_hexdigit() {
            return None;
        }
        hex.push(byte as char);
    }
    u128::from_str_radix(&hex, 16).ok()
}

fn potion_command(host: &mut dyn ServerHost, source: &CommandSource, cmd: &CommandInvocation) -> Answer {
    let player = player_of(source)?;
    let actor = word(cmd, "actor_uuid").and_then(parse_uuid)
        .ok_or_else(|| Box::new(tr!("message.foundry_settlements.potion_actor_uuid", "Invalid actor UUID.")))?;
    let target = word(cmd, "target_uuid").and_then(parse_uuid)
        .ok_or_else(|| Box::new(tr!("message.foundry_settlements.potion_target_uuid", "Invalid target UUID.")))?;
    let slot = int(cmd, "slot").filter(|slot| *slot >= 0)
        .ok_or_else(|| Box::new(tr!("message.foundry_settlements.potion_cargo_slot", "Cargo slot must be between 0 and 14.")))? as usize;
    if super::potion_execution::request(host, player, actor, target, slot) {
        say(host, tr!("message.foundry_settlements.potion_queued", "Potion throw queued."));
        Ok(1)
    } else {
        fail(tr!("message.foundry_settlements.potion_refused", "Potion throw refused."))
    }
}

fn pos(cmd: &CommandInvocation, name: &str) -> Option<[i32; 3]> {
    match cmd.argument(name)? {
        CommandArgumentValue::BlockPos(p) => Some(*p),
        _ => None,
    }
}

/// Runs `f` on the player's camp.
pub(super) fn with_camp(host: &mut dyn ServerHost, source: &CommandSource, f: impl FnOnce(&mut dyn ServerHost, &mut Camp) -> Answer) -> Answer {
    let player = player_of(source)?;
    let owner = player.uuid();
    let at = player.body(&*host).and_then(|b| b.entity().position(&*host));
    with_state(|state| {
        let Some(i) = camp_of(state, owner, at) else { return fail(tr!("message.foundry_settlements.no_camp_found", "You have no camp. Found one with /foundry found <name>.")) };
        let answer = f(host, &mut state.camps[i]);
        state.dirty = true;
        answer
    })
}

fn with_camp_claims(host: &mut dyn ServerHost, source: &CommandSource, f: impl FnOnce(&mut dyn ServerHost, &mut Camp) -> Answer) -> Answer {
    let player = player_of(source)?;
    let owner = player.uuid();
    let at = player.body(&*host).and_then(|b| b.entity().position(&*host));
    with_state(|state| {
        let Some(i) = camp_of(state, owner, at) else { return fail(tr!("message.foundry_settlements.no_camp_found", "You have no camp. Found one with /foundry found <name>.")) };
        let answer = f(host, &mut state.camps[i]);
        super::townhall::refresh(&state.camps);
        state.dirty = true;
        answer
    })
}

fn debug_press(host: &mut dyn ServerHost, source: &CommandSource, button: &str, nth: usize) -> Answer {
    let uuid = player_of(source)?.uuid();
    let pressed = super::screens::debug_press(host, uuid, |clicks| super::screens::named_row(clicks, button, nth));
    debug_pressed(host, pressed, button.to_owned())
}

/// The reply to a debug press: no such button, refused by the window's gates, or passed them (the action is not checked).
fn debug_pressed(host: &mut dyn ServerHost, pressed: Option<bool>, what: String) -> Answer {
    match pressed {
        None => fail(tr!("message.foundry_settlements.debug_no_button", "The open window has no %s button.", what)),
        Some(false) => fail(tr!("message.foundry_settlements.debug_refused", "Sent %s; the server refused it.", what)),
        Some(true) => {
            say(host, tr!("message.foundry_settlements.debug_pressed", "Pressed %s. The action may still refuse; check the result.", what));
            Ok(1)
        }
    }
}

fn debug_pick(host: &mut dyn ServerHost, source: &CommandSource, entry: String) -> Answer {
    let uuid = player_of(source)?.uuid();
    let row = |clicks: &[crate::core::screens::Click]| {
        let at = crate::core::ui::paper::placed(clicks).position(|(_, _, click)| matches!(click, crate::core::screens::Click::BuildSelect { entry_id } if *entry_id == entry))?;
        u16::try_from(at).ok()
    };
    let pressed = super::screens::debug_press(host, uuid, row);
    debug_pressed(host, pressed, entry.clone())
}

/// The block the player looks at within reach and the face it is seen from, as a cell offset.
fn aimed_block(host: &dyn ServerHost, source: &CommandSource) -> Option<([i32; 3], [i32; 3])> {
    let player = player_of(source).ok()?;
    let entity = player.body(host)?.entity();
    let eye = entity.eye_position(host)?;
    let [yaw, pitch] = entity.rotation(host)?;
    let (yaw, pitch) = ((yaw as f64).to_radians(), (pitch as f64).to_radians());
    let dir = [-yaw.sin() * pitch.cos(), -pitch.sin(), yaw.cos() * pitch.cos()];
    let reach = host.living(entity)?.attribute_value(host, "minecraft:block_interaction_range").filter(|r| r.is_finite() && *r > 0.0).unwrap_or(4.5);
    let end = std::array::from_fn(|i| eye[i] + dir[i] * reach);
    match player.level(host)?.clip(host, eye, end, ClipBlock::Outline, ClipFluid::None, CollisionContext::Entity(entity)).ok()? {
        ClipOutcome::Hit(hit) if !hit.miss => {
            let normal = match hit.face {
                BlockFace::Down => [0, -1, 0],
                BlockFace::Up => [0, 1, 0],
                BlockFace::North => [0, 0, -1],
                BlockFace::South => [0, 0, 1],
                BlockFace::West => [-1, 0, 0],
                BlockFace::East => [1, 0, 0],
                _ => [0, 0, 0],
            };
            Some((hit.block, normal))
        }
        _ => None,
    }
}

/// The cells a block-order command names: a corner pair, one cell, or the block looked at.
fn order_cells(host: &dyn ServerHost, source: &CommandSource, cmd: &CommandInvocation, place: bool) -> Result<Vec<[i32; 3]>, Box<Text>> {
    let from = pos(cmd, "from");
    match (from, pos(cmd, "to")) {
        (Some(a), Some(b)) => crate::core::work::order_area(a, b).map_err(|volume| {
            Box::new(tr!("message.foundry_settlements.order_area_big", "That area holds %s blocks; the limit is %s.", volume, crate::core::work::MAX_BLOCK_ORDERS as i64))
        }),
        (Some(a), None) => Ok(vec![a]),
        _ => match aimed_block(host, source) {
            Some((at, normal)) if place => Ok(vec![[at[0] + normal[0], at[1] + normal[1], at[2] + normal[2]]]),
            Some((at, _)) => Ok(vec![at]),
            None => Err(Box::new(tr!("message.foundry_settlements.order_look", "Look at a block within reach, or give a position."))),
        },
    }
}

/// Orders the live blocks at `cells` broken (`place` None) or `place`d into the empty cells.
fn block_order(host: &mut dyn ServerHost, source: &CommandSource, cells: Vec<[i32; 3]>, place: Option<String>) -> Answer {
    use crate::core::{BlockView, World as _};
    use crate::core::jobs::BlockOrderKind;
    let player = player_of(source)?;
    let me = player.uuid();
    if player.level(&*host) != host.level(DIMENSION) {
        return fail(tr!("message.foundry_settlements.order_overworld", "Block orders work in the overworld only."));
    }
    let many = cells.len() > 1;
    with_view(host, source, |camp, w| {
        let (mut added, mut skipped) = (0, 0);
        let mut last = Vec::new();
        for at in cells {
            let kind = match (&place, w.block(at)) {
                (_, BlockView::Unloaded) => Err(tr!("message.foundry_settlements.order_unloaded", "That block is not loaded.")),
                (None, BlockView::Air) => Err(tr!("message.foundry_settlements.order_nothing", "There is nothing to break there.")),
                (None, BlockView::Block { id, .. }) => {
                    Ok(BlockOrderKind::Break { expect: id })
                }
                (Some(_), BlockView::Block { .. }) => Err(tr!("message.foundry_settlements.order_occupied", "That cell is not empty.")),
                (Some(item), BlockView::Air) => Ok(BlockOrderKind::Place { item: item.clone(), block: String::new() }),
            };
            let kind = match kind {
                Ok(kind) => kind,
                Err(line) => {
                    skipped += 1;
                    last = vec![line];
                    continue;
                }
            };
            let ordered = kind.clone();
            match camp.add_block_order(&*w, me, at, kind) {
                Ok(id) => {
                    added += 1;
                    last = vec![text(&order_added(id, &ordered, at))];
                }
                Err(e) => {
                    skipped += 1;
                    last = vec![text(&e.line())];
                }
            }
        }
        if many {
            vec![tr!("message.foundry_settlements.order_area_done", "Block orders: %s added, %s skipped.", added, skipped)]
        } else {
            last
        }
    })
}

/// The reply to a taken order, in the player's language with the item's name.
fn order_added(id: u32, kind: &crate::core::jobs::BlockOrderKind, at: [i32; 3]) -> Line {
    use crate::core::jobs::BlockOrderKind;
    use crate::core::line::Arg;
    match kind {
        BlockOrderKind::Break { expect } => line!("message.foundry_settlements.order_added_break", "Block order #%s: break %s at %s %s %s.", id, Arg::item(expect.clone()), at[0], at[1], at[2]),
        BlockOrderKind::Place { item, .. } => line!("message.foundry_settlements.order_added_place", "Block order #%s: place %s at %s %s %s.", id, Arg::item(item.clone()), at[0], at[1], at[2]),
    }
}

/// The namespaced item a `foundry order place` names.
fn order_item(cmd: &CommandInvocation) -> String {
    id(cmd, "item").unwrap_or_default().to_owned()
}

/// `/foundry order place`: the item must be a block item; the cells come from the command.
fn place_order(host: &mut dyn ServerHost, source: &CommandSource, cmd: &CommandInvocation) -> Answer {
    let item = order_item(cmd);
    if !Identifier::parse(&item).ok().is_some_and(|id| host.item_key(&id).is_some()) {
        return fail(tr!("message.foundry_settlements.order_unknown_item", "%s is not an item.", item));
    }
    if !is_block_item(host, &item) {
        return fail(tr!("message.foundry_settlements.order_not_block", "%s is not a block and cannot be placed.", item));
    }
    let cells = order_cells(host, source, cmd, true)?;
    block_order(host, source, cells, Some(item))
}

/// Whether `item` has a block of its own to set down.
fn is_block_item(host: &dyn ServerHost, item: &str) -> bool {
    host.block_states().metadata().is_some_and(|meta| meta.key(item).is_some())
}

pub(super) fn overworld_time(host: &mut dyn ServerHost) -> u64 {
    host.level(DIMENSION).and_then(|l| l.game_time(&*host)).unwrap_or(0).max(0) as u64
}

fn queue_snapshot_enabled(value: Option<&str>) -> bool { value == Some("1") }

fn snapshot_in_session(snapshot: &str, session: &str) -> Option<serde_json::Value> {
    let value = serde_json::from_str::<serde_json::Value>(snapshot).ok()?;
    (value["session"].as_str() == Some(session)).then_some(value)
}

fn queue_snapshot_request(host: &mut dyn ServerHost, source: &CommandSource, id: u32, session: &str) -> Answer {
    if !queue_snapshot_enabled(std::env::var("FOUNDRY_QUEUE_SNAPSHOT").ok().as_deref()) {
        return fail(lit("Queue snapshots are disabled."));
    }
    let player = player_of(source)?;
    let at = player.body(&*host).and_then(|b| b.entity().position(&*host));
    let request = with_state(|state| {
        let i = camp_of(state, player.uuid(), at)?;
        state.camps[i].request_queue_snapshot(id, session)
    });
    let Some((request_id, after_tick)) = request else { return fail(lit("Snapshot request refused.")) };
    say(host, lit(::serde_json::json!({"session": session, "request_id": request_id, "after_tick": after_tick, "order": id}).to_string()));
    Ok(1)
}

fn queue_snapshot(host: &mut dyn ServerHost, source: &CommandSource, request_id: u32, session: &str) -> Answer {
    if !queue_snapshot_enabled(std::env::var("FOUNDRY_QUEUE_SNAPSHOT").ok().as_deref()) { return fail(lit("Queue snapshots are disabled.")); }
    let player = player_of(source)?;
    let Some(level) = host.level(DIMENSION) else { return fail(lit("The overworld is not loaded.")) };
    let Some(time) = level.game_time(&*host).filter(|&t| t >= 0) else { return fail(lit("World time is unavailable.")) };
    let at = player.body(&*host).and_then(|b| b.entity().position(&*host));
    let snapshot = with_state(|state| {
        let i = camp_of(state, player.uuid(), at)?;
        let (id, value) = state.camps[i].rt.queue_snapshot_ready.as_ref()?;
        (*id == request_id).then(|| value.clone())
    });
    let Some(snapshot) = snapshot else { return fail(lit("Snapshot is not ready.")) };
    let Some(mut value) = snapshot_in_session(&snapshot, session) else { return fail(lit("Snapshot session differs or is invalid.")) };
    value["observed_world_tick"] = time.into();
    say(host, lit(value.to_string()));
    Ok(1)
}

fn mutate_camp_view<R>(state: &mut State, i: usize, f: impl FnOnce(&mut Camp, &mut State) -> R) -> R {
    let mut camp = std::mem::replace(&mut state.camps[i], Camp::new(0, "", [0, 0, 0]));
    let out = f(&mut camp, state);
    state.camps[i] = camp;
    state.dirty = true;
    out
}

/// Runs `f` with the camp and a world view of it, marking state dirty for save.
/// Fills `name`'s free pack slots with cobblestone; with `part`, one of them holds that item short of a full stack.
fn fill_pack(host: &mut dyn ServerHost, source: &CommandSource, name: String, part: Option<(String, u32)>) -> Answer {
    with_view(host, source, move |camp, w| {
        let Some(uuid) = camp.by_name(&name).and_then(|id| camp.index(id)).map(|i| camp.colonists[i].uuid) else {
            return vec![tr!("message.foundry_settlements.no_colonist_in", "No colonist named %s in %s.", name, camp.name)];
        };
        let Some(mut stack) = super::raiders::stack(&**w.host.borrow(), "minecraft:cobblestone") else {
            return vec![lit("No cobblestone item.".to_owned())];
        };
        let _ = stack.set_count(64);
        let part = match part {
            Some((item, room)) => {
                let Some(mut short) = super::raiders::stack(&**w.host.borrow(), &item) else {
                    return vec![lit(format!("No item {item}."))];
                };
                let _ = short.set_count(64u32.saturating_sub(room));
                Some(short)
            }
            None => None,
        };
        let cargo = w.cargo.entry(uuid).or_default();
        let free = super::state::Cargo::SLOTS.saturating_sub(cargo.stacks.len());
        cargo.stacks.extend(part.into_iter().chain(std::iter::repeat_n(stack, free)).take(free));
        vec![lit(format!("{name}: {free} pack slot(s) filled."))]
    })
}

pub(super) fn with_view(host: &mut dyn ServerHost, source: &CommandSource, f: impl FnOnce(&mut Camp, &mut world::SunriseWorld<'_, '_>) -> Vec<Text>) -> Answer {
    let player = player_of(source)?;
    let owner = player.uuid();
    let at = player.body(&*host).and_then(|b| b.entity().position(&*host));
    let Some(level) = host.level(DIMENSION) else { return fail(tr!("message.foundry_settlements.no_overworld", "The overworld isn't loaded.")) };
    let lines = with_state(|state: &mut State| {
        let i = camp_of(state, owner, at)?;
        let time = level.game_time(&*host).unwrap_or(0).max(0) as u64;
        let lines = mutate_camp_view(state, i, |camp, state| {
            let mut uuids = HashMap::new();
            let mut entities = HashMap::new();
            for c in &camp.colonists {
                uuids.insert(c.id, c.uuid);
                if let Some(e) = level.entity_by_uuid(&*host, EntityUuid(c.uuid)) {
                    entities.insert(c.id, e);
                }
            }
            camp.rt.rules = state.rules.clone();
            let mut w = world::SunriseWorld { traversal: camp.colonists.iter().map(|c| (c.id, c.body.traversal())).collect(),
                host: RefCell::new(&mut *host),
                level,
                entities,
                cargo: &mut state.cargo,
                known: RefCell::new(&mut state.creatures),
                uuids,
                hands: None,
                time,
                night: false,
                power: None,
            };
            f(camp, &mut w)
        });
        let rt = &mut state.camps[i].rt;
        if std::mem::take(&mut rt.totem_spent) | std::mem::take(&mut rt.gear.changed) {
            super::state::persist(host, state);
        }
        Some(lines)
    });
    let Some(lines) = lines else { return fail(tr!("message.foundry_settlements.no_camp_found", "You have no camp. Found one with /foundry found <name>.")) };
    for line in lines {
        say(host, line);
    }
    Ok(1)
}

/// Whether a pasted block counts as placed: written, or already standing in the wanted state.
/// `wrote` is `None` where the state could not be resolved.
fn counts_as_placed(already: bool, wrote: Option<bool>) -> bool {
    wrote.is_some() && (already || wrote == Some(true))
}

#[cfg(test)]
mod paste_count_tests {
    use super::counts_as_placed;

    #[test]
    fn a_block_that_already_stands_is_not_a_failed_paste() {
        // Upgrade 105: level 2 repeats level 1's blocks; set_block answers false for them.
        assert!(counts_as_placed(true, Some(false)));
        assert!(counts_as_placed(false, Some(true)));
        assert!(!counts_as_placed(false, Some(false)), "a refused write still fails");
        assert!(!counts_as_placed(false, None), "an unresolvable state still fails");
    }
}

/// Places every block of `bp` at once in its exact states (`foundry debug paste`, and the build
/// order completion). Returns (placed, failed).
fn paste_blueprint(host: &mut dyn ServerHost, bp: &Blueprint, origin: [i32; 3], rot: u8) -> Result<(i32, i32), Box<Text>> {
    let level = host.level(DIMENSION).ok_or_else(|| Box::new(lit("no overworld")))?;
    let (mut placed, mut failed) = (0, 0);
    for part in &bp.parts {
        let r = crate::core::blueprint::rotate(part.at, rot);
        let at = [origin[0] + r[0], origin[1] + r[1], origin[2] + r[2]];
        // A big bed's cells go in without shape updates: a half-written bed would take itself down.
        let big = crate::core::animals::big_beds::is_big(&part.block);
        let flags = if big { BlockUpdateFlags::CLIENTS | BlockUpdateFlags::KNOWN_SHAPE } else { BlockUpdateFlags::CLIENTS };
        let state = {
            let states = host.block_states();
            states.metadata().and_then(|meta| {
                let mut st = meta.default_state(meta.key(&part.block)?).ok()?;
                for (k, v) in crate::core::blueprint::rotate_props(&part.props, rot) {
                    if let Ok(next) = meta.with(st, &k, &v) {
                        st = next;
                    }
                }
                // A two-part block keeps no props in its blueprint: its turn is the builder's.
                if let (Some(f), true) = (part.facing, big || part.block.ends_with("_door") || crate::core::blueprint::is_two_part_bed(&part.block)) {
                    if let Ok(next) = meta.with(st, "facing", ["south", "west", "north", "east"][((f + rot) % 4) as usize]) {
                        st = next;
                    }
                }
                Some(st)
            })
        };
        // `set_block` answers false for an unchanged state: an upgrade's level 2 repeats many level 1
        // blocks, and those already stand, so they are not failures.
        let already = state.is_some_and(|st| level.block_state(&*host, at) == Some(st));
        let wrote = state.map(|st| level.set_block(host, at, st, flags));
        if counts_as_placed(already, wrote.map(|r| matches!(r, Ok(true)))) {
            placed += 1;
        } else {
            failed += 1;
        }
        // A door, bed or tall plant is one blueprint part but two blocks (a builder's item places both):
        // without its other half a pasted door is open above and the room around it leaks.
        for (second_at, prop, value) in crate::core::blueprint::companions(&part.block, at, part.facing.map(|f| (f + rot) % 4)) {
            let dir = part.facing.map(|f| ["south", "west", "north", "east"][((f + rot) % 4) as usize]);
            let second = {
                let states = host.block_states();
                states.metadata().and_then(|meta| {
                    let mut st = meta.default_state(meta.key(&part.block)?).ok()?;
                    if let (Some(d), true) = (dir, big || part.block.ends_with("_door") || crate::core::blueprint::is_two_part_bed(&part.block)) {
                        if let Ok(next) = meta.with(st, "facing", d) {
                            st = next;
                        }
                    }
                    if let Ok(next) = meta.with(st, prop, &value) {
                        st = next;
                    }
                    Some(st)
                })
            };
            if let Some(st) = second {
                let _ = level.set_block(host, second_at, st, flags);
            }
        }
    }
    Ok((placed, failed))
}

/// `foundry debug complete [order]` (test aid): digs, fills and pastes the nearest open build order (or order
/// `id`) and runs the completion a builder triggers on its last block.
fn complete_order(host: &mut dyn ServerHost, source: &CommandSource, id: Option<u32>) -> Answer {
    let player = player_of(source)?;
    let at = player.body(&*host).and_then(|b| b.entity().position(&*host)).ok_or_else(|| Box::new(tr!("message.foundry_settlements.where_are_you", "Where are you?")))?;
    let level = host.level(DIMENSION).ok_or_else(|| Box::new(tr!("message.foundry_settlements.no_overworld", "The overworld isn't loaded.")))?;
    let now = level.game_time(&*host).unwrap_or(0).max(0) as u64;
    let mut job = None;
    with_camp(host, source, |_, camp| {
        let Some(id) = id.or_else(|| camp.nearest_open_order(at)) else {
            return fail(tr!("message.foundry_settlements.no_open_order", "No open build order."));
        };
        let Some(o) = camp.orders.iter().find(|o| o.id == id && !o.done) else {
            return fail(tr!("message.foundry_settlements.no_such_order", "No open build order #%s.", id));
        };
        job = Some((id, o.blueprint.clone(), o.origin, o.rot));
        Ok(1)
    })?;
    let Some((id, bp, origin, rot)) = job else { return Ok(0) };
    // What a builder digs and fills besides its blocks, or a mine's rooms stay solid ground.
    let mut site = crate::core::site::Survey::default();
    let mut parts = Vec::new();
    with_view(host, source, |camp, w| {
        if let Some(o) = camp.orders.iter().find(|o| o.id == id) {
            site = camp.survey(o, w);
            parts = (0..o.blueprint.parts.len()).map(|i| o.part_pos(i)).collect();
        }
        Vec::new()
    })?;
    // These writes are the building's own: the next tick's damage notes must not count them.
    site.dig.iter().chain(&site.fill).chain(&parts).for_each(|&at| super::damage::excuse(at));
    for (cells, block) in [(&site.dig, "minecraft:air"), (&site.fill, crate::core::site::FILL_BLOCK)] {
        let state = {
            let states = host.block_states();
            states.metadata().and_then(|meta| meta.default_state(meta.key(block)?).ok())
        };
        let Some(state) = state else { return fail(lit("no block state")) };
        for &at in cells {
            let _ = level.set_block(host, at, state, BlockUpdateFlags::CLIENTS);
        }
    }
    let (placed, failed) = paste_blueprint(host, &bp, origin, rot)?;
    with_camp(host, source, |host, camp| {
        camp.finish_order(id, now);
        let workplaces = camp.workplaces.len();
        say(host, tr!("message.foundry_settlements.order_completed", "Completed order #%s (%s): %s blocks, %s failed; %s workplaces.", id, bp.name.clone(), placed, failed, workplaces));
        Ok(placed)
    })
}

/// `foundry debug captive [name]`: see `Camp::debug_captive`.
fn debug_captive(host: &mut dyn ServerHost, source: &CommandSource, name: Option<String>) -> Answer {
    with_view(host, source, move |camp, w| {
        use crate::core::World;
        let now = w.time();
        match camp.debug_captive(w, name.as_deref(), now) {
            Ok(id) => {
                let who = camp.index(id).map(|i| camp.colonists[i].name.clone()).unwrap_or_default();
                vec![tr!("message.foundry_settlements.debug_captive", "%s was put in a cell as a prisoner.", who)]
            }
            Err(why) => vec![text(&why)],
        }
    })
}

// ---- RAIDS (R0; R7 adds the rest of `/foundry raid(s)`)

/// Runs `f` with the camp and a world view via `try_with_state` (never re-enters the lock).
fn with_raid_view(host: &mut dyn ServerHost, source: &CommandSource, dirty: bool, f: impl FnOnce(&mut Camp, &mut world::SunriseWorld<'_, '_>) -> Vec<Text>) -> Answer {
    let player = player_of(source)?;
    let owner = player.uuid();
    let at = player.body(&*host).and_then(|b| b.entity().position(&*host));
    let Some(level) = host.level(DIMENSION) else { return fail(tr!("message.foundry_settlements.no_overworld", "The overworld isn't loaded.")) };
    let Some(lines) = super::state::try_with_state(|state: &mut State| {
        let i = camp_of(state, owner, at)?;
        let mut camp = std::mem::replace(&mut state.camps[i], Camp::new(0, "", [0, 0, 0]));
        let mut uuids = HashMap::new();
        let mut entities = HashMap::new();
        for c in &camp.colonists {
            uuids.insert(c.id, c.uuid);
            if let Some(e) = level.entity_by_uuid(&*host, EntityUuid(c.uuid)) {
                entities.insert(c.id, e);
            }
        }
        let time = level.game_time(&*host).unwrap_or(0).max(0) as u64;
        let mut w = world::SunriseWorld { traversal: camp.colonists.iter().map(|c| (c.id, c.body.traversal())).collect(),
            host: RefCell::new(&mut *host),
            level,
            entities,
            cargo: &mut state.cargo,
            known: RefCell::new(&mut state.creatures),
            uuids,
            hands: None,
            time,
            night: false,
            power: None,
        };
        let lines = f(&mut camp, &mut w);
        state.camps[i] = camp;
        if dirty {
            state.dirty = true;
        }
        Some(lines)
    }) else {
        return fail(tr!("message.foundry_settlements.no_camp_found", "You have no camp. Found one with /foundry found <name>."));
    };
    let Some(lines) = lines else { return fail(tr!("message.foundry_settlements.no_camp_found", "You have no camp. Found one with /foundry found <name>.")) };
    for line in lines {
        say(host, line);
    }
    Ok(1)
}

/// `foundry raids status`: the raid level, the difficulty and when the next raid may come.
fn raids_status(host: &mut dyn ServerHost, source: &CommandSource) -> Answer {
    with_raid_view(host, source, false, |camp, w| {
        use crate::core::raids;
        let s = raids::status(camp, w);
        let told = camp.rt.rules.storyteller;
        let row = if told {
            text(&camp.story_line(crate::core::World::time(w)))
        } else {
            trx!(
                "message.foundry_settlements.raids_status",
                "Raid level %s (raids need %s), %s home beds, difficulty %s of 14, %s nights since the last raid, %s extra nights.",
                lit(s.level.to_string()),
                lit(raids::MIN_RAID_LEVEL.to_string()),
                lit(s.beds.to_string()),
                lit(s.difficulty.to_string()),
                lit(s.nights_since.to_string()),
                lit(s.extra_days.to_string())
            )
        };
        let next = if s.active {
            tr!("message.foundry_settlements.raids_active", "A raid is under way.")
        } else if !camp.rt.raid_settings.enabled {
            tr!("message.foundry_settlements.raids_world_off", "Raids are off in the world rules.")
        } else if !camp.raids.enabled {
            tr!("message.foundry_settlements.raids_camp_off", "Raids are off for this colony.")
        } else if s.waiting {
            tr!("message.foundry_settlements.raids_waiting", "A raid is waiting for the next nightfall.")
        } else if told {
            tr!("message.foundry_settlements.raids_told", "The storyteller decides when the next big threat comes.")
        } else {
            tr!("message.foundry_settlements.raids_chance", "Chance that the next nightfall sets a raid for the one after: %s", format!("{:.0}%", s.chance * 100.0))
        };
        vec![row, next]
    })
}

/// `foundry raids on|off`: per-camp raid toggle.
fn raids_toggle(host: &mut dyn ServerHost, source: &CommandSource, on: bool) -> Answer {
    let player = player_of(source)?;
    let owner = player.uuid();
    let at = player.body(&*host).and_then(|b| b.entity().position(&*host));
    let name = super::state::try_with_state(|state| {
        let i = camp_of(state, owner, at)?;
        state.camps[i].raids.enabled = on;
        state.dirty = true;
        Some(state.camps[i].name.clone())
    })
    .flatten();
    let Some(name) = name else { return fail(tr!("message.foundry_settlements.no_camp_found", "You have no camp. Found one with /foundry found <name>.")) };
    say(
        host,
        if on {
            tr!("message.foundry_settlements.raids_on", "Raids are now on for %s.", name)
        } else {
            tr!("message.foundry_settlements.raids_off", "Raids are now off for %s.", name)
        },
    );
    Ok(1)
}

/// `foundry raid tactic <archetype> [amount]`: forces a raid that comes this way.
fn raid_tactic(host: &mut dyn ServerHost, source: &CommandSource, tactic: Option<&str>, amount: Option<i32>) -> Answer {
    match tactic.and_then(crate::core::raid_tactics::Tactic::from_key) {
        Some(tactic) => raid_start(host, source, None, amount, Some(tactic)),
        None => fail(tr!("message.foundry_settlements.raid_tactics", "Raid archetypes: assault, sappers, siege, skyfall, split.")),
    }
}

/// `foundry raid [culture] [amount]`: forces a raid now, skipping schedule and level (refuses on peaceful).
fn raid_start(host: &mut dyn ServerHost, source: &CommandSource, culture: Option<&str>, amount: Option<i32>, tactic: Option<crate::core::raid_tactics::Tactic>) -> Answer {
    use crate::core::raids::{self, Culture, Start};
    let culture = match culture {
        None => None,
        Some(key) => match Culture::from_key(key) {
            Some(c) => Some(c),
            None => return fail(tr!("message.foundry_settlements.raider_culture", "Cultures: barbarian, pirate, egyptian, norsemen, amazon, illager, construct.")),
        },
    };
    let count = amount.map(|n| n.max(1) as u32);
    with_raid_view(host, source, true, move |camp, w| {
        let started = raids::start_as(camp, w, true, culture, count, tactic);
        // The ground may not allow the way that was asked for.
        let way = camp.raids.active.as_ref().filter(|_| tactic.is_some() && started == Start::Started).map(|a| trx!("message.foundry_settlements.raid_comes_as", "It comes as: %s.", text(&a.tactic.title())));
        let answer = match started {
            Start::Started => {
                let came = camp.raids.active.as_ref().map_or(0, |a| a.initial);
                tr!("message.foundry_settlements.raid_started", "The raid started with %s raiders.", came)
            }
            Start::NoSiegeRoom => tr!("message.foundry_settlements.raid_no_siege", "No raid: this settlement may not be besieged (again) now; see its cap on sieges."),
            Start::NoSpawnPoint => tr!("message.foundry_settlements.raid_no_spawn", "No raid: there is no loaded place for the raiders to start from."),
            Start::CannotRaid | Start::TooSmall => {
                if crate::core::World::peaceful(w) {
                    tr!("message.foundry_settlements.raids_peaceful", "There are no raids on peaceful.")
                } else {
                    tr!("message.foundry_settlements.raid_cannot", "No raid: one is already under way, or the world is on peaceful.")
                }
            }
        };
        std::iter::once(answer).chain(way).collect()
    })
}

/// `foundry raid end`: stops the running raid.
fn raid_end(host: &mut dyn ServerHost, source: &CommandSource) -> Answer {
    with_raid_view(host, source, true, |camp, w| {
        if camp.raids.active.is_none() {
            return vec![tr!("message.foundry_settlements.raid_none_active", "No raid is under way.")];
        }
        crate::core::raid_run::end(camp, w, crate::core::raid_run::Ending::Defeated);
        vec![tr!("message.foundry_settlements.raid_ended", "The raid has been ended.")]
    })
}

/// `foundry rally`: sends the colony's guards to the caller for `RALLY_TICKS`.
fn raid_rally(host: &mut dyn ServerHost, source: &CommandSource) -> Answer {
    let player = player_of(source)?;
    let owner = player.uuid();
    let at = player.body(&*host).and_then(|b| b.entity().position(&*host)).ok_or_else(|| Box::new(tr!("message.foundry_settlements.where_are_you", "Where are you?")))?;
    let Some(level) = host.level(DIMENSION) else { return fail(tr!("message.foundry_settlements.no_overworld", "The overworld isn't loaded.")) };
    let time = level.game_time(&*host).unwrap_or(0).max(0) as u64;
    let pos = [at[0].floor() as i32, at[1].floor() as i32, at[2].floor() as i32];
    let result = super::state::try_with_state(|state| {
        let i = camp_of(state, owner, Some(at))?;
        Some(crate::core::defence::rally(&mut state.camps[i], owner, pos, time))
    })
    .flatten();
    match result {
        None => fail(tr!("message.foundry_settlements.no_camp_found", "You have no camp. Found one with /foundry found <name>.")),
        Some(None) => fail(tr!("message.foundry_settlements.rally_denied", "You do not have permission to rally the guards.")),
        Some(Some(0)) => {
            say(host, tr!("message.foundry_settlements.rally_none", "No guards answered the rally."));
            Ok(0)
        }
        Some(Some(n)) => {
            say(host, tr!("message.foundry_settlements.rally_called", "Rallied %s guards to your position.", n));
            Ok(n as i32)
        }
    }
}

/// `foundry ransom pay <name>`: queues payment; processed on the next camp tick.
fn ransom_pay(host: &mut dyn ServerHost, source: &CommandSource, name: Option<&str>) -> Answer {
    let uuid = player_of(source)?.uuid();
    let name = name.unwrap_or_default().to_string();
    with_camp(host, source, |host, camp| {
        match crate::core::ransom::queue_pay_by_name(camp, &name, uuid) {
            Ok(()) => {
                say(host, tr!("message.foundry_settlements.ransom_queued", "Ransom payment for %s queued.", name.replace('_', " ")));
                Ok(1)
            }
            Err(line) => fail(text(&line)),
        }
    })
}

/// `foundry ransom demand <name> <silver>`: a captor colony's price, checked by the world tick.
fn ransom_demand(host: &mut dyn ServerHost, source: &CommandSource, name: Option<&str>, silver: Option<&str>) -> Answer {
    let uuid = player_of(source)?.uuid();
    let captive = name.unwrap_or_default().to_string();
    let silver = silver.and_then(|n| n.parse().ok()).unwrap_or(0);
    with_camp(host, source, |host, camp| {
        if !camp.can(uuid, Action::ManageHuts) {
            return fail(tr!("message.foundry_settlements.no_manage_huts", "Your rank may not manage huts."));
        }
        camp.rt.pvp.asks.push(crate::core::pvp::Ask::Demand { captive, silver });
        say(host, tr!("message.foundry_settlements.pvp_demand_queued", "Ransom demand received."));
        Ok(1)
    })
}

/// `foundry pvpraid`: queues the ask; the world tick checks it and answers.
fn pvp_cmd(host: &mut dyn ServerHost, source: &CommandSource, what: &str, name: Option<&str>) -> Answer {
    use crate::core::pvp::Ask;
    let player = player_of(source)?;
    let uuid = player.uuid();
    let at = player.body(&*host).and_then(|b| b.entity().position(&*host));
    let answer = with_state(|state| -> Result<Text, Box<Text>> {
        let Some(i) = camp_of(state, uuid, at) else { return Err(Box::new(tr!("message.foundry_settlements.no_camp_found", "You have no camp. Found one with /foundry found <name>."))) };
        if !state.camps[i].can(uuid, Action::ManageHuts) {
            return Err(Box::new(tr!("message.foundry_settlements.no_manage_huts", "Your rank may not manage huts.")));
        }
        let wanted = name.unwrap_or_default().replace('_', " ");
        let own = state.camps[i].owner;
        let target = state.camps.iter().find(|c| c.owner != own && c.name.eq_ignore_ascii_case(&wanted)).map(|c| (c.owner, c.name.clone()));
        let camp = &mut state.camps[i];
        match what {
            "optin" => camp.rt.pvp.asks.push(Ask::OptIn(true)),
            "optout" => camp.rt.pvp.asks.push(Ask::OptIn(false)),
            "recall" => camp.rt.pvp.asks.push(Ask::Recall),
            "pick" => {
                let id = named(camp, name.unwrap_or_default()).filter(|&id| camp.index(id).is_some_and(|i| camp.pvp_candidate(i)) || camp.rt.pvp.party.contains(&id));
                let Some(id) = id else { return Err(Box::new(text(&crate::core::pvp::Refusal::MemberUnavailable.line()))) };
                camp.pvp_toggle_member(id);
                return Ok(tr!("message.foundry_settlements.pvp_party_size", "Raid party: %s colonists.", camp.rt.pvp.party.len()));
            }
            _ => {
                let Some((owner, name)) = target else { return Err(Box::new(text(&crate::core::pvp::Refusal::TargetGone.line()))) };
                camp.rt.pvp.asks.push(Ask::Launch { owner, name });
            }
        }
        Ok(tr!("message.foundry_settlements.pvp_asked", "PvP raid order received."))
    })?;
    say(host, answer);
    Ok(1)
}

/// `foundry wood [inside|outside] [allow|later|never|ask]` (#333): the colony's answers about cutting wild trees.
fn wood_cmd(host: &mut dyn ServerHost, source: &CommandSource, scope: Option<&str>, answer: Option<&str>) -> Answer {
    let player = player_of(source)?;
    let now = player.body(&*host).and_then(|b| b.entity().level(&*host)).and_then(|l| l.game_time(&*host)).unwrap_or(0).max(0) as u64;
    with_camp(host, source, |host, camp| match super::wood_ask::run(host, camp, scope, answer, now) {
        Ok(()) => Ok(1),
        Err(t) => fail(t),
    })
}

/// `foundry craft [allow|deny|revoke <item>]`, `foundry craft keep <item> <count>` (#678): what the colony may craft.
fn craft_cmd(host: &mut dyn ServerHost, source: &CommandSource, what: Option<&str>, item: Option<&str>, keep: Option<u32>) -> Answer {
    let player = player_of(source)?;
    let who = player.uuid();
    if let (Some("make"), Some(item), Some(count)) = (what, item, keep) {
        return with_view(host, source, |camp, w| vec![craft_make(camp, w, who, item, count)]);
    }
    with_camp(host, source, |host, camp| match super::craft_ask::run(host, camp, who, what, item, keep) {
        Ok(()) => Ok(1),
        Err(t) => fail(t),
    })
}

pub(super) fn craft_make(camp: &mut Camp, w: &mut dyn crate::core::World, who: u128, item: &str, count: u32) -> Text {
    use crate::core::recipes::gather::amounts_line;
    use crate::core::recipes::jobs::{CraftError, Requester};
    if !camp.admits(who) || !camp.can(who, crate::core::permissions::Action::ManageBills) {
        return tr!("message.foundry_settlements.craft_denied", "You cannot change what the colony may craft.");
    }
    match camp.request_craft_job(&*w, item, count, Requester::Player(who)) {
        Ok(id) => match camp.craft_jobs.iter().find(|j| j.id == id && (j.waiting() || j.working)) {
            Some(job) if job.working => crate::trx!("message.foundry_settlements.craft_job_working", "The colony is working out how to make %s.", Text::literal(item)),
            Some(job) => crate::trx!("message.foundry_settlements.craft_job_gathering", "The colony will craft %s %s. First it gathers: %s.", Text::literal(count.to_string()), Text::literal(item), super::lang::text(&amounts_line(&job.wants))),
            None => tr!("message.foundry_settlements.craft_job_started", "The colony will craft %s %s.", count, item),
        },
        Err(CraftError::Missing(list)) => crate::trx!("message.foundry_settlements.craft_job_missing", "The colony cannot craft that: it lacks %s, and nobody can get it.", super::lang::text(&amounts_line(list.iter().map(|(item, n)| (item, n))))),
        Err(CraftError::NoRecipes) => tr!("message.foundry_settlements.recipes_stats_unavailable", "Recipe snapshot unavailable; wait for the server recipe capture to finish."),
        Err(CraftError::Open) => tr!("message.foundry_settlements.craft_job_open", "That item is already being crafted."),
        Err(CraftError::TooMany) => tr!("message.foundry_settlements.craft_job_many", "Too many crafting orders are open."),
        Err(CraftError::NeedsPermission(_) | CraftError::Refused(_) | CraftError::NoPlan | CraftError::Unsupported) => {
            tr!("message.foundry_settlements.craft_job_impossible", "The colony cannot craft that from its stores and stations.")
        }
    }
}

/// `foundry smelt [<item> <count>]` (#524): orders `count` of an item through a furnace, smoker or blast furnace; 0 withdraws it.
fn smelt_cmd(host: &mut dyn ServerHost, source: &CommandSource, item: Option<&str>, count: Option<u32>) -> Answer {
    let player = player_of(source)?;
    let who = player.uuid();
    with_view(host, source, |camp, w| smelt_lines(camp, w, who, item, count))
}

fn smelt_lines(camp: &mut Camp, w: &mut dyn crate::core::World, who: u128, item: Option<&str>, count: Option<u32>) -> Vec<Text> {
    use crate::core::furnace_orders::Refusal;
    if let (Some(item), Some(count)) = (item, count) {
        if !camp.admits(who) || !camp.can(who, crate::core::permissions::Action::ManageBills) {
            return vec![tr!("message.foundry_settlements.smelt_denied", "You cannot give furnace orders.")];
        }
        if !item.contains(':') {
            return vec![tr!("message.foundry_settlements.smelt_usage", "Use /foundry smelt <item> <count>; a count of 0 withdraws the order.")];
        }
        return vec![match camp.order_smelt(&*w, item, count) {
            Ok(()) if count == 0 => crate::trx!("message.foundry_settlements.smelt_withdrawn", "Furnace order withdrawn: %s", Text::literal(item)),
            Ok(()) => crate::trx!("message.foundry_settlements.smelt_ordered", "Furnace order: %s x%s", Text::literal(item), Text::literal(count.to_string())),
            Err(Refusal::NoStation) => tr!("message.foundry_settlements.smelt_no_station", "The colony has no furnace, smoker or blast furnace."),
            Err(Refusal::NoRecipe) => tr!("message.foundry_settlements.smelt_no_recipe", "None of the colony's furnaces can cook that item."),
            Err(Refusal::TooMany) => tr!("message.foundry_settlements.smelt_too_many", "Too many furnace orders are open."),
        }];
    }
    if camp.furnace_orders.is_empty() {
        return vec![tr!("message.foundry_settlements.smelt_none", "No furnace orders are open.")];
    }
    camp.furnace_orders.iter().map(|o| match camp.order_blocker(&*w, &o.item) {
        None => crate::trx!("message.foundry_settlements.smelt_state", "Furnace order: %s x%s", Text::literal(&o.item), Text::literal(o.count.to_string())),
        Some(crate::core::furnace_orders::Blocker::NoStation) => crate::trx!("message.foundry_settlements.smelt_state_no_station", "Furnace order: %s x%s (no station takes it)", Text::literal(&o.item), Text::literal(o.count.to_string())),
        Some(crate::core::furnace_orders::Blocker::NoStock) => crate::trx!("message.foundry_settlements.smelt_state_no_stock", "Furnace order: %s x%s (none in stock)", Text::literal(&o.item), Text::literal(o.count.to_string())),
    }).collect()
}

/// `foundry machine run <recipe> <runs>` (#709): queues a server recipe on a camp machine.
fn machine_run_cmd(host: &mut dyn ServerHost, source: &CommandSource, recipe: &str, runs: u64) -> Answer {
    use crate::core::recipes::run::BatchError;
    let Some(registry) = super::recipes::registry() else {
        return fail(tr!("message.foundry_settlements.recipes_stats_unavailable", "Recipe snapshot unavailable; wait for the server recipe capture to finish."));
    };
    with_view(host, source, |camp, w| {
        vec![match camp.start_recipe_run(&*w, &registry, recipe, runs) {
            Ok(run) => tr!("message.foundry_settlements.machine_started", "Machine batch %s queued.", run),
            Err(BatchError::Missing) => tr!("message.foundry_settlements.machine_missing", "The stores lack an ingredient."),
            Err(BatchError::NoMachine) => tr!("message.foundry_settlements.machine_none", "The colony has no machine for that recipe."),
            Err(BatchError::TooMany) => tr!("message.foundry_settlements.machine_too_many", "Too many machine batches are open."),
            Err(BatchError::TooLarge) => tr!("message.foundry_settlements.machine_too_large", "The machine's slots cannot hold that many."),
            Err(BatchError::UnknownRecipe | BatchError::NotAMachine | BatchError::Unsupported) => tr!("message.foundry_settlements.machine_recipe", "That recipe cannot be run in a machine."),
        }]
    })
}

/// `foundry machine cancel <run>` (#709).
fn machine_cancel_cmd(host: &mut dyn ServerHost, source: &CommandSource, run: u32) -> Answer {
    with_camp(host, source, |host, camp| {
        if !camp.cancel_machine_run(run) {
            return fail(tr!("message.foundry_settlements.machine_unknown", "No such machine batch."));
        }
        say(host, tr!("message.foundry_settlements.machine_cancelled", "Machine batch %s cancelled.", run));
        Ok(1)
    })
}

/// `foundry mine [ask|later|never]` (#511): the colony's answer to starting a mine.
fn mine_cmd(host: &mut dyn ServerHost, source: &CommandSource, answer: Option<&str>) -> Answer {
    let player = player_of(source)?;
    let now = player.body(&*host).and_then(|b| b.entity().level(&*host)).and_then(|l| l.game_time(&*host)).unwrap_or(0).max(0) as u64;
    with_camp(host, source, |host, camp| match super::mine_ask::run(host, camp, answer, now) {
        Ok(()) => Ok(1),
        Err(t) => fail(t),
    })
}

/// `foundry debug trade buy|sell <item> <target>` (#337 proof): one trade limit for a `minecraft:` item.
fn debug_trade(host: &mut dyn ServerHost, source: &CommandSource, cmd: &CommandInvocation, buy: bool) -> Answer {
    let item = format!("minecraft:{}", word(cmd, "item").unwrap_or_default());
    let target = int(cmd, "target").unwrap_or(0).max(0) as u32;
    with_view(host, source, move |camp, _| {
        let limit = camp.set_trade_limit(&item, buy, target);
        vec![lit(format!("{item}: buy up to {:?}, sell down to {:?}", limit.buy_to, limit.sell_to))]
    })
}

/// `foundry debug hitboxes [on|off]` (#93): the part-box overlay for the op who asks.
fn debug_hitboxes(host: &mut dyn ServerHost, source: &CommandSource, on: Option<bool>) -> Answer {
    let player = player_of(source)?;
    let enabled = super::hitscan::debug::switch(&*host, player, on)
        .ok_or_else(|| Box::new(tr!("message.foundry_settlements.hitboxes_denied", "Only operators can use hitbox debug.")))?;
    say(host, if enabled {
        tr!("message.foundry_settlements.hitboxes_on", "Hitbox debug enabled.")
    } else {
        tr!("message.foundry_settlements.hitboxes_off", "Hitbox debug disabled.")
    });
    Ok(1)
}

/// `foundry debug ai [on|off]` (#680): the behaviour counters' table, or turns them on (from zero) or off.
/// `foundry debug ai breaches` lists who broke a limit and what they were doing.
fn debug_ai(host: &mut dyn ServerHost, source: &CommandSource, on: Option<bool>) -> Answer {
    with_view(host, source, move |camp, _| match on {
        Some(true) => {
            camp.set_ai_counters(true);
            vec![tr!("message.foundry_settlements.ai_on", "AI counters are on, starting from zero.")]
        }
        Some(false) => {
            camp.set_ai_counters(false);
            vec![tr!("message.foundry_settlements.ai_stopped", "AI counters are off.")]
        }
        None => camp.ai_report().iter().map(text).collect(),
    })
}

/// `foundry debug light` (#153 test aid): what each colonist carries and the gameplay light there.
fn debug_light(host: &mut dyn ServerHost, source: &CommandSource) -> Answer {
    with_view(host, source, |camp, w| camp.light_report(w).iter().map(text).collect())
}

fn animal_json(data: &crate::core::animals::AnimalData) -> Option<String> {
    ::serde_json::to_string(data).ok()
}

/// `foundry debug animal <tag>` (#362 test aid): the whole saved data of the tagged animal near the player, as JSON;
/// `data get` prints only its first 128 bytes.
fn debug_animal(host: &mut dyn ServerHost, source: &CommandSource, tag: &str) -> Answer {
    let player = player_of(source)?;
    let Some(animal) = super::animals::tagged_near(&*host, player, tag) else { return fail(lit(format!("no animal tagged {tag}"))) };
    let Some(data) = super::animals::read(host, animal) else { return fail(lit(format!("{tag} has no animal data"))) };
    // Written directly: a `Value` cannot hold a player's UUID.
    let Some(json) = animal_json(&data) else { return fail(lit(format!("{tag} has data that cannot be shown"))) };
    say(host, lit(json));
    Ok(1)
}

/// `foundry debug power` (#155 test aid): the RF converters' readouts.
fn debug_power(host: &mut dyn ServerHost) -> Answer {
    let lines: Vec<Text> = with_state(|state| state.power.converter_readouts(&state.rules).iter().map(text).collect());
    let count = lines.len() as i32;
    for line in lines {
        say(host, line);
    }
    Ok(count)
}

/// `foundry debug days <n>` (test aid): runs the daily social pass for the next `n` days at once.
fn debug_days(host: &mut dyn ServerHost, source: &CommandSource, days: i32) -> Answer {
    with_view(host, source, move |camp, w| {
        let now = crate::core::World::time(w);
        for day in 1..=days.max(1) as u64 {
            crate::core::social_days::pass(camp, now + day * crate::core::thoughts::DAY);
        }
        vec![tr!("message.foundry_settlements.debug_days", "Ran %s social days.", days)]
    })
}

fn party_answer(camp: &mut Camp, player: u128, call: impl FnOnce(&mut Camp) -> Result<(), Line>) -> Vec<Text> {
    match check_manage_rights(camp, player) {
        Err(refusal) => vec![*refusal],
        Ok(()) => call(camp).err().iter().map(text).collect(),
    }
}

/// `foundry party`: the settlement's people throw a party now, when enough of them have time.
fn party(host: &mut dyn ServerHost, source: &CommandSource) -> Answer {
    let player = player_of(source)?.uuid();
    let answer = with_view(host, source, |camp, w| {
        let now = crate::core::World::time(w);
        party_answer(camp, player, |camp| camp.call_party(w, now))
    });
    with_state(|state| state.dirty = true);
    answer
}

/// `foundry debug party due` (test aid): the wait for the next party is over.
fn party_due(host: &mut dyn ServerHost, source: &CommandSource) -> Answer {
    let answer = with_view(host, source, |camp, w| {
        camp.social.next_party = crate::core::World::time(w);
        vec![tr!("message.foundry_settlements.debug_party_due", "The next party is due.")]
    });
    with_state(|state| state.dirty = true);
    answer
}

/// `foundry debug reactor due` (test aid): the running startup ends in an hour.
fn reactor_due(host: &mut dyn ServerHost, source: &CommandSource) -> Answer {
    let answer = with_view(host, source, |camp, w| {
        let now = crate::core::World::time(w);
        vec![if crate::core::endgame::nearly_ready(camp, now) {
            tr!("message.foundry_settlements.debug_reactor_due", "The reactor is stable in an hour.")
        } else {
            tr!("message.foundry_settlements.debug_reactor_off", "No reactor is starting up.")
        }]
    });
    with_state(|state| state.dirty = true);
    answer
}

/// `foundry wed <a> <b>` and `foundry brawl <a> <b>` (test aids): it happens now, not when its time comes.
fn social_pair(host: &mut dyn ServerHost, source: &CommandSource, cmd: &CommandInvocation, fight: bool) -> Answer {
    let (a, b) = (word(cmd, "a").unwrap_or_default().to_owned(), word(cmd, "b").unwrap_or_default().to_owned());
    let answer = with_view(host, source, move |camp, w| {
        let (a, b) = match (colonist(camp, &a), colonist(camp, &b)) {
            (Ok(a), Ok(b)) => (a, b),
            (Err(unknown), _) | (_, Err(unknown)) => return vec![*unknown],
        };
        let now = crate::core::World::time(w);
        let done = if fight { camp.brawl_now(a, b, w, now) } else { camp.wed_now(a, b, w, now) };
        done.err().iter().map(text).collect()
    });
    with_state(|state| state.dirty = true);
    answer
}

/// `foundry debug event due` (test aid): the scheduled event is due at once, so its wait can be read after.
fn event_due(host: &mut dyn ServerHost, source: &CommandSource) -> Answer {
    let now = overworld_time(host);
    let reg = super::events::get(&*host);
    with_camp(host, source, |host, camp| {
        if !camp.event_settings().enabled {
            say(host, tr!("message.foundry_settlements.event_next_disabled", "Random events are disabled."));
            return Ok(1);
        }
        camp.rt.trade.event_registry = Some(std::sync::Arc::clone(&reg));
        camp.event_due_now(now);
        match camp.next_planned_event(now) {
            Some((id, cat, at)) => say(host, tr!("message.foundry_settlements.event_next", "Next planned event: %s [%s] in ~%sh.", id, cat.key(), at.saturating_sub(now).div_ceil(1_000))),
            None => say(host, tr!("message.foundry_settlements.event_next_none", "No eligible random event is planned.")),
        }
        Ok(1)
    })
}

/// `foundry debug raid tonight` (test aid): a raid waits for the next nightfall.
fn raid_tonight(host: &mut dyn ServerHost, source: &CommandSource) -> Answer {
    with_view(host, source, |camp, w| {
        vec![if crate::core::raids::book(camp, w) {
            tr!("message.foundry_settlements.raids_booked", "A raid is set for the next nightfall.")
        } else {
            tr!("message.foundry_settlements.raids_peaceful", "There are no raids on peaceful.")
        }]
    })
}

/// `foundry debug raid now <amount>` (test aid): a raid of that size starts at once.
fn raid_now(host: &mut dyn ServerHost, source: &CommandSource, amount: Option<i32>) -> Answer {
    let amount = amount.unwrap_or(1).max(1) as u32;
    with_view(host, source, move |camp, w| {
        use crate::core::raids::{self, Start};
        vec![match raids::start(camp, w, true, None, Some(amount)) {
            Start::Started => {
                let came = camp.raids.active.as_ref().map_or(0, |a| a.initial);
                tr!("message.foundry_settlements.raid_started", "The raid started with %s raiders.", came)
            }
            Start::NoSpawnPoint => tr!("message.foundry_settlements.raid_no_spawn", "No raid: there is no loaded place for the raiders to start from."),
            Start::CannotRaid | Start::TooSmall | Start::NoSiegeRoom => tr!("message.foundry_settlements.raid_cannot", "No raid: one is already under way, or the world is on peaceful."),
        }]
    })
}

/// `foundry debug raid state` (test aid): the running raid's roster, phase and nights.
fn raid_state(host: &mut dyn ServerHost, source: &CommandSource) -> Answer {
    with_view(host, source, |camp, w| {
        use crate::core::raid_run;
        use crate::core::raids::Phase;
        let Some(a) = camp.raids.active.as_ref() else {
            return vec![tr!("message.foundry_settlements.raid_none", "No raid is under way. Blocks still to restore: %s", camp.raids.restore.len())];
        };
        let phase = match a.phase {
            Phase::Preparing => tr!("message.foundry_settlements.raid_preparing", "at the camp fires"),
            Phase::Raiding => tr!("message.foundry_settlements.raid_raiding", "raiding"),
        };
        let at = crate::core::Line::joined(a.points.iter().map(|p| crate::core::line::coords(p.spawn)).collect(), "; ");
        vec![trx!(
            "message.foundry_settlements.raid_state",
            "%s: %s of %s raiders, %s, %s camp fires, %s nights left, started from %s.",
            text(&a.culture.title()),
            lit(raid_run::alive(a).to_string()),
            lit(a.initial.to_string()),
            phase,
            lit(a.points.iter().map(|p| p.campfires.len()).sum::<usize>().to_string()),
            lit(a.nights_left.to_string()),
            text(&at)
        ), text(&crate::core::raid_tactics::status(a, crate::core::World::time(w)))]
    })
}

/// `foundry debug raider <culture> [role] [tier]` (test aid, RAIDS R1): one raider beside the player,
/// as a raid of level 200 at normal difficulty makes it. Its drops are the PC probe's emerald.
fn debug_raider(host: &mut dyn ServerHost, source: &CommandSource, culture: Option<&str>, role: Option<&str>, tier: Option<i32>) -> Answer {
    use crate::core::raids::{Culture, Role, Spawn};
    let player = player_of(source)?;
    let Some(culture) = culture.and_then(Culture::from_key) else {
        return fail(tr!("message.foundry_settlements.raider_culture", "Cultures: barbarian, pirate, egyptian, norsemen, amazon, illager, construct."));
    };
    let role = match role.unwrap_or("melee") {
        "melee" => Role::Melee,
        "archer" => Role::Archer,
        "chief" => Role::Chief,
        _ => return fail(tr!("message.foundry_settlements.raider_role", "Roles: melee, archer, chief.")),
    };
    let at = player.body(&*host).and_then(|b| b.entity().position(&*host)).ok_or_else(|| Box::new(tr!("message.foundry_settlements.where_are_you", "Where are you?")))?;
    let level = player.level(&*host).ok_or_else(|| Box::new(tr!("message.foundry_settlements.where_are_you", "Where are you?")))?;
    let kind = crate::core::raiders::kind_of(culture, role);
    let tier = tier.unwrap_or(0).clamp(0, 5) as u8;
    let spawn = Spawn { kind, at: [at[0] + 2.0, at[1], at[2]], level: 200, diff_mod: 1.0, tier, elite: false, rider: None };
    let uuid = super::raiders::spawn(host, level, &spawn).first().copied();
    let entity = uuid.and_then(|uuid| level.entity_by_uuid(host, EntityUuid(uuid)));
    let Some(entity) = entity else {
        return fail(tr!("message.foundry_settlements.raider_refused", "No raider appeared (there are none on peaceful)."));
    };
    let _ = entity.add_tag(host, super::raiders::PROBE_TAG);
    let health = host.living(entity).and_then(|l| l.health(&*host)).unwrap_or(0.0);
    let hunts = host.mob(entity).and_then(|m| m.target_goals(&*host)).map(|g| g.iter().map(|g| format!("{} {}", g.priority, g.id)).collect::<Vec<_>>().join(", ")).unwrap_or_default();
    say(host, trx!("message.foundry_settlements.raider_spawned", "Spawned %s at tier %s with %s health. Target goals: %s", lit(kind.to_owned()), lit(tier.to_string()), lit(format!("{health:.1}")), lit(hunts)));
    Ok(1)
}

// ---- end RAIDS

/// `foundry debug temp ...`: see `Camp::set_temp_override`. `area`: the target is a block position, else a colonist.
fn debug_temp(host: &mut dyn ServerHost, source: &CommandSource, cmd: &CommandInvocation, seconds: Option<u32>, area: bool) -> Answer {
    use crate::core::temperature::TempWho;
    let c = int(cmd, "celsius").unwrap_or(0) as f32;
    let name = word(cmd, "colonist").unwrap_or_default().to_owned();
    let at = pos(cmd, "where").unwrap_or_default();
    with_view(host, source, move |camp, w| {
        use crate::core::World;
        let now = w.time();
        let who = if area {
            TempWho::Area(at)
        } else {
            match camp.by_name(&name) {
                Some(id) => TempWho::Colonist(id),
                None => return vec![tr!("message.foundry_settlements.no_colonist_in", "No colonist named %s in %s.", name, camp.name)],
            }
        };
        camp.set_temp_override(who, c, seconds, now);
        let target = if area { text(&crate::core::line::coords(at)) } else { lit(name.clone()) };
        let span = seconds.map_or_else(|| "until cleared".to_owned(), |s| format!("for {s} s"));
        vec![trx!("message.foundry_settlements.debug_temp_set", "Temperature at %s now reads %s C %s.", target, text(&crate::core::line::signed(&(c as i32).to_string())), lit(span))]
    })
}

fn colonist(camp: &Camp, name: &str) -> Result<ColonistId, Box<Text>> {
    named(camp, name).ok_or_else(|| Box::new(tr!("message.foundry_settlements.no_colonist_in", "No colonist named %s in %s.", name, camp.name)))
}

/// Original names the camp's recruits take, in order.
pub(crate) const NAMES: [&str; 24] = [
    "Ada", "Bram", "Cora", "Dov", "Esme", "Finn", "Greta", "Hale", "Iris", "Jory", "Kit", "Lena", "Milo", "Nell", "Otto",
    "Pia", "Quill", "Rhea", "Sol", "Tess", "Ulf", "Vera", "Wren", "Yara",
];

fn schedule_help() -> Text {
    tr!("message.foundry_settlements.schedule_help", "Use day, owl, guard, biphasic or clear, or: hour 0-23 with anything, work, sleep or recreation.")
}

fn schedule_command(host: &mut dyn ServerHost, source: &CommandSource, name: String, edit: impl FnOnce(&mut Camp, ColonistId, &str) -> Text) -> Answer {
    let who = player_of(source)?.uuid();
    with_camp(host, source, move |host, camp| {
        if !camp.can(who, Action::ManageSchedules) {
            return fail(tr!("message.foundry_settlements.no_manage_schedules", "Your rank may not change day plans."));
        }
        let id = colonist(camp, &name)?;
        if camp.index(id).is_some_and(|i| camp.colonists[i].prisoner.is_some()) {
            return fail(tr!("message.foundry_settlements.schedule_prisoner", "%s is a prisoner and has no day plan.", name));
        }
        let said = edit(camp, id, &name);
        say(host, said);
        Ok(1)
    })
}

fn work_help() -> Text {
    tr!("message.foundry_settlements.work_help", "Work is one of build, farm, mine, haul, smith, cook, guard, doctor, lumber, research, ranch, operate.")
}

fn face(s: &str) -> Option<Face> {
    match s {
        "up" | "top" => Some(Face::Up),
        "down" | "bottom" => Some(Face::Down),
        "side" => Some(Face::Side),
        _ => None,
    }
}

/// One colonist's sheet: level, skills, traits, perks, mood, health, gear, bonds and recent memories.
fn sheet(camp: &Camp, w: &world::SunriseWorld<'_, '_>, id: ColonistId) -> Vec<Text> {
    use crate::core::World;
    let Some(i) = camp.index(id) else { return vec![] };
    let c = &camp.colonists[i];
    let job = c.hired.map_or_else(|| line!("message.foundry_settlements.colonist_word", "colonist"), |w| w.title_line());
    let mut lines = vec![text(&people::sheet_head(c, job))];
    // What it is doing now (a break reads "Mental break: sad wander", a doctor "Treat a patient").
    lines.push(text(&crate::core::screens::doing(c)));
    let skills: Vec<Line> = Work::ALL
        .iter()
        .filter(|w| c.xp.0[w.index()] > 0)
        .map(|w| crate::line!("message.foundry_settlements.sheet_skill_row", "%s %s (%s xp)", w.title_line(), c.skill(*w), c.xp.0[w.index()]))
        .collect();
    lines.push(if skills.is_empty() {
        tr!("message.foundry_settlements.sheet_skills_none", "Skills: none yet")
    } else {
        trx!("message.foundry_settlements.sheet_skills", "Skills: %s", text(&Line::joined(skills, ", ")))
    });
    lines.extend(c.backstory.line().iter().chain(&c.backstory.incapable_line()).map(text));
    if !c.perks.is_empty() {
        lines.push(trx!("message.foundry_settlements.sheet_perks", "Perks: %s", text(&Line::joined(c.perks.iter().map(|k| people::perk_line(k)).collect(), ", "))));
    }
    let health = w.health(id).map_or("?".to_owned(), |(h, m)| format!("{h:.0}/{m:.0}"));
    lines.push(tr!("message.foundry_settlements.sheet_vitals", "Health %s, food %s, rest %s", health, format!("{:.0}", c.hunger), format!("{:.0}", c.rest)));
    lines.push(text(&crate::core::recreation::need_line(c)));
    for l in crate::core::body_sheet::lines(camp, c) {
        lines.push(text(&l));
    }
    // The temperature met against the comfort range, and any hypothermia or heatstroke (as the colonist's screen).
    for l in crate::core::exposure::lines(c) {
        lines.push(text(&l));
    }
    let policy = &c.recreation.reading;
    if !policy.allowed.is_empty() || !policy.denied.is_empty() {
        let list = |v: &Vec<String>| if v.is_empty() { "-".to_owned() } else { v.iter().map(|b| short(b).to_owned()).collect::<Vec<_>>().join(", ") };
        lines.push(tr!("message.foundry_settlements.sheet_reading", "Reads: %s; never: %s", list(&policy.allowed), list(&policy.denied)));
    }
    let gear = w.equipment(id);
    if !gear.is_empty() {
        let worn: Vec<String> = gear.iter().map(|(s, item)| format!("{s:?} {}", short(item))).collect();
        lines.push(tr!("message.foundry_settlements.sheet_gear", "Gear: %s", worn.join(", ")));
    }
    if c.drafted && crate::core::ranged::weapon(w, id).is_some() {
        let draw = camp.bow_draw_cue(id, w.time());
        let target = camp.bow_draw_target(id).map_or_else(|| "none".to_owned(), |u| format!("{u:032x}"));
        let ticks = draw.map_or_else(|| "inactive".to_owned(), |d| format!("{}/{}", w.time().saturating_sub(d.started_at), d.duration_ticks));
        let ammo = w.ranged_ammo(id).unwrap_or_else(|| "none".to_owned());
        lines.push(tr!("message.foundry_settlements.sheet_archer", "Archer: draw target %s, ticks %s, live ammo %s", target, ticks, ammo));
        if let Some(outcome) = camp.bow_last_release(id) { lines.push(tr!("message.foundry_settlements.sheet_archer_release", "Archer last release: %s", outcome)); }
    }
    let mut bonds: Vec<Line> = c
        .bonds
        .colonists
        .iter()
        .filter_map(|(o, v)| camp.colonists.iter().find(|x| x.id.0 == *o).map(|x| crate::line!("message.foundry_settlements.sheet_bond_row", "%s %s (%s)", &x.name, people::standing(*v).line(), *v)))
        .collect();
    if let Some(v) = c.bonds.players.get(&camp.owner) {
        bonds.push(crate::line!("message.foundry_settlements.sheet_bond_you", "you %s (%s)", people::standing(*v).line(), *v));
    }
    if !bonds.is_empty() {
        lines.push(trx!("message.foundry_settlements.sheet_bonds", "Bonds: %s", text(&Line::joined(bonds, ", "))));
    }
    for e in c.memory.recent.iter().rev().take(5) {
        lines.push(trx!("message.foundry_settlements.sheet_memory", "  - %s", text(&e.kind.describe())));
    }
    lines
}

/// Spawns a new colonist for `owner`'s camp nearest `at`, beside `at`; its name.
pub(super) fn recruit_one(host: &mut dyn ServerHost, level: LevelRef, owner: u128, at: [f64; 3]) -> Result<&'static str, Text> {
    let (count, cap, name) = with_state(|state| {
        camp_of(state, owner, Some(at)).map(|i| {
            let camp = &state.camps[i];
            (camp.colonists.len(), camp.cap(), crate::core::captivity::pick_recruit_name(camp, &NAMES))
        })
    })
    .ok_or_else(|| tr!("message.foundry_settlements.no_camp", "You have no camp."))?;
    if count >= cap {
        return Err(tr!("message.foundry_settlements.recruit_full", "The camp has room for %s colonists; research Outpost and Hamlet for more.", cap));
    }
    let entity = level
        .spawn_mob(host, COLONIST, [at[0] + 1.0, at[1], at[2]], SpawnReason::Command)
        .ok_or_else(|| tr!("message.foundry_settlements.recruit_spawn_failed", "The colonist couldn't be spawned here."))?;
    let uuid = entity.uuid(host).ok_or_else(|| tr!("message.foundry_settlements.recruit_vanished", "The colonist vanished."))?;
    super::colonist_joined(host, entity);
    let _ = entity.set_custom_name(host, Some(Text::literal(name.to_owned())));
    with_state(|state| {
        if let Some(i) = camp_of(state, owner, Some(at)) {
            let now = level.game_time(&*host).unwrap_or(0).max(0) as u64;
            state.camps[i].recruit(uuid, name, now);
            state.dirty = true;
        }
    });
    Ok(name)
}

/// The lang key of a mod item.
fn item_key(item: &str) -> String {
    format!("item.foundry_settlements.{}", crate::core::short(item))
}

/// `/foundry tailor [item] [count]`: the sewing orders; with an item (`<material>_<kind>`, e.g. `wool_shirt`)
/// orders `count` of it (default 1, 0 withdraws it). Three usages, not one with two optional arguments: the
/// SDK refused `foundry tailor [item:word] [count:integer(0,16)]` on the PC (tailor-1660/1661).
fn tailor(host: &mut dyn ServerHost, source: &CommandSource, item: Option<String>, count: u32) -> Answer {
    with_camp(host, source, |host, camp| {
        if let Some(item) = &item {
            let Some((kind, material)) = crate::core::garments::parse_item_id(&format!("foundry_settlements:{item}")) else {
                return fail(tr!("message.foundry_settlements.sew_bad", "Garment is <material>_<kind>, e.g. wool_shirt (cloth, wool, leather; thermals, shirt, trousers, jacket, duster, parka, hat, cap)."));
            };
            let left = if count == 0 { camp.cancel_garment(kind, material, u32::MAX) } else { camp.order_garment(kind, material, count) };
            say(host, tr!("message.foundry_settlements.sew_set", "Sewing order: %s x%s.", item.clone(), left));
            return Ok(left as i32);
        }
        if camp.sewing.orders.is_empty() {
            say(host, tr!("message.foundry_settlements.sew_none", "No sewing orders."));
        }
        for o in &camp.sewing.orders {
            say(host, tr!("message.foundry_settlements.sew_set", "Sewing order: %s x%s.", short(&o.item).to_owned(), o.left));
        }
        Ok(camp.sewing.orders.len() as i32)
    })
}

/// `/foundry loom layer <pattern> <color>`: one more layer on top of the newest banner order.
fn loom_layer(host: &mut dyn ServerHost, source: &CommandSource, pattern: String, color: String) -> Answer {
    with_camp(host, source, |host, camp| {
        let pattern = if pattern.contains(':') { pattern } else { format!("minecraft:{pattern}") };
        if !crate::core::loom_orders::COLORS.contains(&color.as_str()) {
            return fail(tr!("message.foundry_settlements.loom_bad_color", "Colour is one of: %s", crate::core::loom_orders::COLORS.join(", ")));
        }
        if super::loom::pattern_item(&*host, &pattern).is_none() {
            let names: Vec<String> = super::loom::pattern_ids(&*host).iter().map(|id| short(id).to_owned()).collect();
            return fail(tr!("message.foundry_settlements.loom_bad_pattern", "Patterns: %s", names.join(", ")));
        }
        let Some(layers) = camp.add_banner_layer(&pattern, &color) else {
            return fail(tr!("message.foundry_settlements.loom_no_layer", "Order a banner first; a banner holds at most %s layers.", crate::core::loom_orders::MAX_LAYERS.to_string()));
        };
        say(host, tr!("message.foundry_settlements.loom_layer_added", "Added %s %s; the newest banner order now has %s layers.", short(&pattern).to_owned(), color, layers.to_string()));
        Ok(layers as i32)
    })
}

/// `/foundry loom cancel <pattern color ...>`: withdraws the orders with exactly these layers.
fn loom_cancel(host: &mut dyn ServerHost, source: &CommandSource, text: String) -> Answer {
    with_camp(host, source, |host, camp| {
        let Some(layers) = crate::core::loom_orders::parse_layers(&text) else {
            return fail(tr!("message.foundry_settlements.loom_cancel_usage", "Name every layer of the order, bottom first: pattern colour pattern colour."));
        };
        let layers: Vec<(&str, &str)> = layers.iter().map(|(p, c)| (p.as_str(), c.as_str())).collect();
        if camp.cancel_banner(&layers, u32::MAX).is_none() {
            return fail(tr!("message.foundry_settlements.loom_no_match", "No banner order has exactly these layers."));
        }
        say(host, tr!("message.foundry_settlements.loom_cancelled", "Banner order withdrawn."));
        Ok(1)
    })
}

/// `/foundry loom [pattern color [count]]`: the banner orders; with a pattern and a colour orders `count` banners
/// with that layer (default 1, 0 withdraws them). Three usages, as `tailor` has.
fn loom(host: &mut dyn ServerHost, source: &CommandSource, pattern: Option<(String, String)>, count: u32) -> Answer {
    with_camp(host, source, |host, camp| {
        if let Some((pattern, color)) = pattern {
            let pattern = if pattern.contains(':') { pattern } else { format!("minecraft:{pattern}") };
            if !crate::core::loom_orders::COLORS.contains(&color.as_str()) {
                return fail(tr!("message.foundry_settlements.loom_bad_color", "Colour is one of: %s", crate::core::loom_orders::COLORS.join(", ")));
            }
            if super::loom::pattern_item(&*host, &pattern).is_none() {
                let names: Vec<String> = super::loom::pattern_ids(&*host).iter().map(|id| short(id).to_owned()).collect();
                return fail(tr!("message.foundry_settlements.loom_bad_pattern", "Patterns: %s", names.join(", ")));
            }
            let left = if count == 0 {
                let Some(left) = camp.cancel_banner(&[(pattern.as_str(), color.as_str())], u32::MAX) else {
                    return fail(tr!("message.foundry_settlements.loom_no_match", "No banner order has exactly these layers."));
                };
                left
            } else {
                camp.order_banner(&pattern, &color, count)
            };
            say(host, tr!("message.foundry_settlements.loom_set", "Loom order: %s %s x%s.", short(&pattern).to_owned(), color, left));
            return Ok(left as i32);
        }
        if camp.looming.orders.is_empty() {
            say(host, tr!("message.foundry_settlements.loom_none", "No loom orders."));
        }
        for o in &camp.looming.orders {
            say(host, tr!("message.foundry_settlements.loom_set", "Loom order: %s %s x%s.", short(&o.pattern).to_owned(), o.color.clone(), o.left));
            for (pattern, color) in &o.more {
                say(host, tr!("message.foundry_settlements.loom_more", "  + %s %s", short(pattern).to_owned(), color.clone()));
            }
        }
        Ok(camp.looming.orders.len() as i32)
    })
}

/// Why potion orders wait for bottles or powder.
fn brew_supply_lines(camp: &Camp) -> Vec<Text> {
    use crate::core::recipes::gather::amounts_line;
    use crate::core::recipes::jobs::CraftError;
    let coming = camp
        .craft_jobs
        .iter()
        .filter(|j| j.requester == crate::core::arcana_orders::SUPPLY)
        .map(|j| crate::trx!("message.foundry_settlements.brew_waits_craft", "First the colony crafts %s.", Text::literal(j.item.clone())));
    let lacking = camp.rt.brew_short.iter().map(|(item, why)| match why {
        CraftError::Missing(list) => crate::trx!("message.foundry_settlements.brew_lacks", "Cannot make %s: nobody can get %s.", Text::literal(item.clone()), super::lang::text(&amounts_line(list.iter().map(|(item, n)| (item, n))))),
        _ => crate::trx!("message.foundry_settlements.brew_cannot", "Cannot make %s here: it needs a recipe and its workplace.", Text::literal(item.clone())),
    });
    coming.chain(lacking).collect()
}

/// `/foundry brew [potion [count]]`: the potion orders; a count of 0 withdraws one.
fn brew(host: &mut dyn ServerHost, source: &CommandSource, potion: Option<String>, count: u32) -> Answer {
    use crate::core::arcana_orders::{POTIONS, reagent};
    with_camp(host, source, |host, camp| {
        if let Some(potion) = potion {
            if reagent(&potion).is_none() {
                let names: Vec<&str> = POTIONS.iter().map(|(p, _)| *p).collect();
                return fail(tr!("message.foundry_settlements.brew_bad_potion", "Potions: %s", names.join(", ")));
            }
            let left = if count == 0 { camp.cancel_brew(&potion, u32::MAX) } else { camp.order_brew(&potion, count) };
            say(host, tr!("message.foundry_settlements.brew_set", "Brewing order: %s x%s.", short(&potion).to_owned(), left));
            return Ok(left as i32);
        }
        if camp.arcana.brews.is_empty() {
            say(host, tr!("message.foundry_settlements.brew_none", "No brewing orders."));
        }
        for o in &camp.arcana.brews {
            say(host, tr!("message.foundry_settlements.brew_set", "Brewing order: %s x%s.", short(&o.potion).to_owned(), o.left));
        }
        for line in brew_supply_lines(camp) {
            say(host, line);
        }
        Ok(camp.arcana.brews.len() as i32)
    })
}

/// `/foundry enchant [item tier [count]]`: the enchanting orders; a count of 0 withdraws one.
fn enchant(host: &mut dyn ServerHost, source: &CommandSource, order: Option<(String, u8)>, count: u32) -> Answer {
    with_camp(host, source, |host, camp| {
        if let Some((item, tier)) = order {
            let item = if item.contains(':') { item } else { format!("minecraft:{item}") };
            if crate::core::arcana_orders::enchants_for(&item, tier).is_empty() {
                return fail(tr!("message.foundry_settlements.enchant_bad_item", "The table cannot enchant that."));
            }
            let left = if count == 0 { camp.cancel_enchant(&item, tier, u32::MAX) } else { camp.order_enchant(&item, tier, count) };
            say(host, tr!("message.foundry_settlements.enchant_set", "Enchanting order: %s tier %s x%s.", short(&item).to_owned(), u32::from(tier), left));
            return Ok(left as i32);
        }
        if camp.arcana.enchants.is_empty() {
            say(host, tr!("message.foundry_settlements.enchant_none", "No enchanting orders."));
        }
        for o in &camp.arcana.enchants {
            say(host, tr!("message.foundry_settlements.enchant_set", "Enchanting order: %s tier %s x%s.", short(&o.item).to_owned(), u32::from(o.tier), o.left));
        }
        Ok(camp.arcana.enchants.len() as i32)
    })
}

/// `/foundry smith [repair|upgrade item [count]]`: the smith orders; a count of 0 withdraws one.
fn smith(host: &mut dyn ServerHost, source: &CommandSource, order: Option<(String, bool)>, count: u32) -> Answer {
    let who = player_of(source)?.uuid();
    with_camp(host, source, |host, camp| {
        if !camp.may_order_smithy(who) {
            return fail(tr!("message.foundry_settlements.craft_denied", "You cannot change what the colony may craft."));
        }
        if let Some((item, upgrade)) = order {
            let own = format!("foundry_settlements:{item}");
            let item = if item.contains(':') {
                item
            } else if crate::core::smith_orders::repair_material(&own).is_some() {
                own
            } else {
                format!("minecraft:{item}")
            };
            let workable = if upgrade {
                crate::core::smith_orders::upgraded(&item).is_some()
            } else {
                crate::core::smith_orders::repair_material(&item).is_some()
            };
            if !workable {
                return fail(tr!("message.foundry_settlements.smith_bad_item", "The smith cannot work on that."));
            }
            let left = if count == 0 { camp.cancel_smith(&item, upgrade, u32::MAX) } else { camp.order_smith(&item, upgrade, count) };
            say(host, if upgrade {
                tr!("message.foundry_settlements.smith_upgrade_set", "Upgrade order: %s x%s.", short(&item).to_owned(), left)
            } else {
                tr!("message.foundry_settlements.smith_repair_set", "Repair order: %s x%s.", short(&item).to_owned(), left)
            });
            return Ok(left as i32);
        }
        if camp.smithy.orders.is_empty() && camp.armour_orders.is_empty() {
            say(host, tr!("message.foundry_settlements.smith_none", "No smith orders."));
        }
        for o in &camp.smithy.orders {
            say(host, if o.upgrade {
                tr!("message.foundry_settlements.smith_upgrade_set", "Upgrade order: %s x%s.", short(&o.item).to_owned(), o.left)
            } else {
                tr!("message.foundry_settlements.smith_repair_set", "Repair order: %s x%s.", short(&o.item).to_owned(), o.left)
            });
        }
        for o in &camp.armour_orders.orders {
            say(host, tr!("message.foundry_settlements.smith_make_set", "Armour order: %s x%s.", short(&o.item).to_owned(), o.left));
        }
        Ok((camp.smithy.orders.len() + camp.armour_orders.orders.len()) as i32)
    })
}

/// `/foundry smith make <item> [count]` (#236): orders new armour from the smithy; a count of 0 withdraws it.
fn smith_make(host: &mut dyn ServerHost, source: &CommandSource, item: &str, count: u32) -> Answer {
    let who = player_of(source)?.uuid();
    with_view(host, source, |camp, w| {
        if !camp.may_order_smithy(who) {
            return vec![tr!("message.foundry_settlements.craft_denied", "You cannot change what the colony may craft.")];
        }
        let item = if item.contains(':') {
            item.to_owned()
        } else {
            let own = format!("foundry_settlements:{item}");
            if crate::core::Slot::of_armour(&own).is_some() && !crate::core::World::recipes_making(&*w, &own).is_empty() { own } else { format!("minecraft:{item}") }
        };
        let left = if count == 0 { camp.cancel_make(&item, u32::MAX) } else { camp.order_make(&*w, &item, count) };
        vec![if left == 0 && count > 0 {
            tr!("message.foundry_settlements.smith_bad_item", "The smith cannot work on that.")
        } else {
            tr!("message.foundry_settlements.smith_make_set", "Armour order: %s x%s.", short(&item).to_owned(), left)
        }]
    })
}

/// `/foundry fabricate <item> [count]`: puts pieces on the fabrication order (research gated), or takes them off.
fn fabricate(host: &mut dyn ServerHost, source: &CommandSource, item: String, count: i32) -> Answer {
    with_camp(host, source, |host, camp| {
        let Some(def) = crate::core::fabrication::find(&item) else {
            let names: Vec<&str> = crate::core::fabrication::products().filter(|d| d.craftable).map(|d| crate::core::short(d.id)).collect();
            return fail(tr!("message.foundry_settlements.fabricate_unknown", "The bench makes: %s", names.join(", ")));
        };
        let left = if count < 0 {
            camp.unorder_part(def.id, count.unsigned_abs())
        } else {
            camp.order_part(def.id, count.max(1) as u32).map_err(|e| Box::new(text(&e.line())))?
        };
        say(host, trx!("message.foundry_settlements.fabricate_ordered", "%s on order: %s", Text::translate(item_key(def.item()), vec![]), lit(left.to_string())));
        Ok(left as i32)
    })
}

/// FIRE-F2: `/foundry blaze ignite [size]`.
/// The owner `/foundry debug colony` founds for: no player has this uuid.
const FOREIGN_OWNER: u128 = u128::MAX - 0xF0;
/// Blocks `/foundry debug sites` looks around the player.
const SITES_REACH: i32 = 5000;

fn found_camp(state: &mut State, owner: u128, leader: &str, name: &str, center: [i32; 3]) -> Answer {
    if super::state::paused() {
        return fail(super::townhall::paused_message());
    }
    // Another colony's land, or room for this one's claim (as a town hall would found it).
    let list: Vec<Claim> = state.camps.iter().map(Claim::of).collect();
    match claims::founding(&list, owner, center, &state.rules) {
        Err(e) => return fail_s(e),
        Ok(Founding::Hall(i)) => return fail(tr!("message.foundry_settlements.found_have_here", "%s already holds this land.", state.camps[i].name.clone())),
        Ok(Founding::New) => {}
    }
    if state.camps.iter().any(|c| c.owner == owner && c.name.eq_ignore_ascii_case(name)) {
        return fail(tr!("message.foundry_settlements.found_name_taken", "You already have a site by that name."));
    }
    let mut camp = Camp::new(owner, name, center);
    camp.owner_name = leader.to_owned();
    camp.claim_radius = state.rules.initial_colony_size;
    state.camps.push(camp);
    super::townhall::refresh(&state.camps);
    state.dirty = true;
    Ok(1)
}

fn debug_colony(host: &mut dyn ServerHost, source: &CommandSource, name: &str) -> Answer {
    let player = player_of(source)?;
    if player.level(&*host) != host.level(DIMENSION) {
        return fail(tr!("message.foundry_settlements.found_overworld_only", "Camps can only be founded in the overworld for now."));
    }
    let at = player.body(&*host).and_then(|b| b.entity().position(&*host)).ok_or_else(|| Box::new(tr!("message.foundry_settlements.where_are_you", "Where are you?")))?;
    let center = at.map(|v| v.floor() as i32);
    with_state(|state| found_camp(state, FOREIGN_OWNER, "", name, center))?;
    say(host, tr!("message.foundry_settlements.debug_colony", "Founded %s at %s %s %s for another owner; you are not a member.", name.to_owned(), center[0], center[1], center[2]));
    Ok(1)
}

/// `/foundry debug pvpraid`: the other-owner colony `rival` recruits guards and raids the caller's colony.
fn debug_pvpraid(host: &mut dyn ServerHost, source: &CommandSource, rival: &str, guards: i32) -> Answer {
    let player = player_of(source)?;
    let uuid = player.uuid();
    let at = player.body(&*host).and_then(|b| b.entity().position(&*host));
    let Some(level) = host.level(DIMENSION) else { return fail(tr!("message.foundry_settlements.no_overworld", "The overworld isn't loaded.")) };
    let found = with_state(|state| {
        let a = state.camps.iter().position(|c| c.owner == FOREIGN_OWNER && c.name.eq_ignore_ascii_case(rival));
        a.zip(camp_of(state, uuid, at)).map(|(a, d)| (a, d, state.camps[a].center))
    });
    let Some((a, d, home)) = found else { return fail(tr!("message.foundry_settlements.no_camp", "You have no camp.")) };
    let home = [f64::from(home[0]), f64::from(home[1]), f64::from(home[2])];
    for _ in 0..guards {
        recruit_one(host, level, FOREIGN_OWNER, home).map_err(Box::new)?;
    }
    with_state(|state| {
        crate::core::pvp::debug_raid(&mut state.camps, a, d);
        state.dirty = true;
    });
    say(host, tr!("message.foundry_settlements.pvp_asked", "PvP raid order received."));
    Ok(1)
}

fn debug_sites(host: &mut dyn ServerHost, source: &CommandSource) -> Answer {
    let player = player_of(source)?;
    let Some(level) = host.level(DIMENSION) else { return fail(tr!("message.foundry_settlements.no_overworld", "The overworld isn't loaded.")) };
    let at = player.body(&*host).and_then(|b| b.entity().position(&*host)).ok_or_else(|| Box::new(tr!("message.foundry_settlements.where_are_you", "Where are you?")))?;
    let at = at.map(|v| v.floor() as i32);
    let Some(seed) = level.seed(&*host) else { return fail(tr!("message.foundry_settlements.no_overworld", "The overworld isn't loaded.")) };
    let (roster, inhabited) = with_state(|s| (s.roster.clone().unwrap_or_default(), s.rules.faction_inhabited_percent));
    let mut found = 0;
    for (i, set) in sites::SETS.iter().enumerate() {
        let held = sites::nearest_held(seed, i as u8, at, SITES_REACH, inhabited, |set, chunk| super::map::probe(&*host, level, set, chunk));
        let line = match held {
            Some((pos, kind)) => {
                found += 1;
                let holder = roster.get(kind.slot()).map_or_else(|| format!("{kind:?}"), |r| r.name.clone());
                let away = f64::from(pos[0] - at[0]).hypot(f64::from(pos[1] - at[2])) as i32;
                tr!("message.foundry_settlements.debug_site", "%s: %s at %s ~ %s (%s blocks)", set.name.to_owned(), holder, pos[0], pos[1], away)
            }
            None => tr!("message.foundry_settlements.debug_site_none", "%s: no held site within %s blocks", set.name.to_owned(), SITES_REACH),
        };
        say(host, line);
    }
    Ok(found)
}

fn recipes_stats(host: &mut dyn ServerHost, _source: &CommandSource) -> Answer {
    let Some(graph) = super::recipes::snapshot() else {
        say(host, tr!("message.foundry_settlements.recipes_stats_unavailable", "Recipe snapshot unavailable; wait for the server recipe capture to finish."));
        return Ok(1);
    };
    let mut by_type = std::collections::BTreeMap::<String, usize>::new();
    let mut by_station = std::collections::BTreeMap::<String, usize>::new();
    for recipe in &graph.recipes {
        *by_type.entry(recipe.kind.clone()).or_default() += 1;
        *by_station.entry(recipe.station.as_ref().map_or_else(|| "unspecified".to_owned(), |s| s.0.clone())).or_default() += 1;
    }
    say(host, tr!("message.foundry_settlements.recipes_stats_total", "Recipe snapshot generation %s: %s recipes.", graph.generation, graph.recipes.len()));
    for (kind, count) in by_type {
        say(host, tr!("message.foundry_settlements.recipes_stats_type", "Type %s: %s", kind, count));
    }
    for (station, count) in by_station {
        say(host, tr!("message.foundry_settlements.recipes_stats_station", "Station %s: %s", station, count));
    }
    let affected = graph.diagnostics.iter().filter(|d| d.recipe_id.is_some()).count();
    let global = graph.diagnostics.len() - affected;
    let unspecified = graph.recipes.iter().filter(|r| r.station.is_none()).count();
    say(host, tr!("message.foundry_settlements.recipes_stats_incomplete", "Incomplete: %s recipe diagnostics and %s snapshot limitations; station is unspecified for %s recipes.", affected, global, unspecified));
    Ok(1)
}

fn blaze_ignite(host: &mut dyn ServerHost, source: &CommandSource, size: f32) -> Answer {
    match super::fire::ignite_command(host, player_of(source)?, size) {
        Ok(line) => {
            say(host, line);
            Ok(1)
        }
        Err(why) => fail(why),
    }
}

fn cap_command(host: &mut dyn ServerHost, _source: &CommandSource, cmd: &CommandInvocation) -> Answer {
    let change = word(cmd, "cap").zip(word(cmd, "value"));
    match super::scheduler::cap_command(word(cmd, "settlement").unwrap_or_default(), change) {
        Ok(lines) => {
            lines.into_iter().for_each(|line| say(host, line));
            Ok(1)
        }
        Err(why) => fail(why),
    }
}

pub fn all() -> Vec<CommandRegistration> {
    vec![
        Command::new("foundry potion <actor_uuid:word> <target_uuid:word> <slot:integer(0,14)>")
            .executes(potion_command),
        // SCALE2 (#865)
        Command::op("foundry perf", 2).executes(|host, _source, _| {
            super::scheduler::perf_lines().into_iter().for_each(|line| say(host, line));
            Ok(1)
        }),
        Command::op("foundry cap <settlement:word>", 2).executes(cap_command),
        Command::op("foundry cap <settlement:word> <cap:word> <value:word>", 2).executes(cap_command),
        // FACTIONS-EVO (begin): the factor and its breakdown; `set` is for tests and may lower it.
        Command::op("foundry evolution", 2).executes(|host, _source, _| {
            let (line, permille, today, clock) = with_state(|state| {
                let e = &state.evolution;
                (e.evolution.describe(), (e.evolution.factor() * 1000.0).round() as i32, (e.today.industry, e.today.kills), state.faction_clock)
            });
            say(host, text(&line));
            say(host, tr!("message.foundry_settlements.evolution_today", "Today: industry %s, kills %s. Faction clock: %s.", today.0, today.1, clock.to_string()));
            Ok(permille)
        }),
        Command::op("foundry evolution day", 2).executes(|host, _source, _| {
            with_state(|state| state.end_day_now = true);
            say(host, tr!("message.foundry_settlements.evolution_day", "The evolution day closes now."));
            Ok(1)
        }),
        Command::op("foundry evolution set <permille:integer(0,999)>", 2).executes(|host, _source, cmd| {
            let permille = int(cmd, "permille").unwrap_or(0).max(0) as u32;
            let line = with_state(|state| {
                state.evolution.evolution.set_permille(permille);
                state.dirty = true;
                state.evolution.evolution.describe()
            });
            say(host, text(&line));
            Ok(permille as i32)
        }),
        // FACTIONS-EVO (end)
        // FIRE-F2 (begin): `/foundry blaze ...` (`/foundry fire <colonist>` dismisses a colonist). Each usage on its own.
        Command::op("foundry fires", 2).executes(|host, _source, _| {
            let (count, lines) = super::fire::list_command(host);
            for line in lines {
                say(host, line);
            }
            Ok(count)
        }),
        Command::op("foundry blaze ignite", 2).executes(|host, source, _| blaze_ignite(host, source, crate::core::fire::MIN_SIZE)),
        Command::op("foundry blaze ignite <size:number>", 2).executes(|host, source, cmd| {
            let size = match cmd.argument("size") {
                Some(CommandArgumentValue::Number(n)) => *n as f32,
                _ => crate::core::fire::MIN_SIZE,
            };
            blaze_ignite(host, source, size)
        }),
        Command::op("foundry blaze out", 2).executes(|host, _source, _| match super::fire::out_command(host) {
            Ok((fires, line)) => {
                say(host, line);
                Ok(fires)
            }
            Err(why) => fail(why),
        }),
        Command::op("foundry blaze burn <name:word>", 2).executes(|host, _source, cmd| {
            match super::fire::burn_command(host, word(cmd, "name").unwrap_or_default()) {
                Ok(line) => {
                    say(host, line);
                    Ok(1)
                }
                Err(why) => fail(why),
            }
        }),
        // FIRE-F2 (end)
        Command::new("foundry burns").executes(|host, source, _| {
            let player = player_of(source)?;
            let lines = super::burns::cmd_status(host, player);
            for line in &lines {
                say(host, line.clone());
            }
            Ok(lines.len() as i32)
        }),
        Command::op("foundry burns add <source:word>", 2).executes(|host, source, cmd| {
            let player = player_of(source)?;
            let src = word(cmd, "source").unwrap_or_default().to_owned();
            let time = overworld_time(host);
            match super::burns::cmd_add(host, player, &src, 4.0, time) {
                Ok(line) => {
                    say(host, line);
                    Ok(1)
                }
                Err(why) => fail(why),
            }
        }),
        Command::op("foundry burns add <source:word> <damage:number>", 2).executes(|host, source, cmd| {
            let player = player_of(source)?;
            let src = word(cmd, "source").unwrap_or_default().to_owned();
            let dmg = match cmd.argument("damage") {
                Some(CommandArgumentValue::Number(n)) => *n as f32,
                _ => 4.0,
            };
            let time = overworld_time(host);
            match super::burns::cmd_add(host, player, &src, dmg, time) {
                Ok(line) => {
                    say(host, line);
                    Ok(1)
                }
                Err(why) => fail(why),
            }
        }),
        Command::op("foundry burns cool", 2).executes(|host, source, _| {
            let player = player_of(source)?;
            let line = super::burns::cmd_cool(host, player);
            say(host, line);
            Ok(1)
        }),
        Command::op("foundry burns tend", 2).executes(|host, source, _| {
            let player = player_of(source)?;
            match super::burns::cmd_tend(host, player, None) {
                Ok(line) => {
                    say(host, line);
                    Ok(1)
                }
                Err(why) => fail(why),
            }
        }),
        Command::op("foundry burns tend <medicine:word>", 2).executes(|host, source, cmd| {
            let player = player_of(source)?;
            let med = word(cmd, "medicine").map(str::to_owned);
            match super::burns::cmd_tend(host, player, med.as_deref()) {
                Ok(line) => {
                    say(host, line);
                    Ok(1)
                }
                Err(why) => fail(why),
            }
        }),
        Command::op("foundry burns clear", 2).executes(|host, source, _| {
            let player = player_of(source)?;
            let line = super::burns::cmd_clear(host, player);
            say(host, line);
            Ok(1)
        }),
        // CFG-rules
        Command::op("foundry config", 2).executes(|host, _source, _| {
            let rows = with_state(|state| state.rules.list());
            for (k, v, d) in &rows {
                say(host, trx!("message.foundry_settlements.config_row", "%s = %s (default %s)", lit(k.clone()), lit(v.clone()), lit(d.clone())));
            }
            Ok(rows.len() as i32)
        }),
        Command::op("foundry config <key:word> [value:word]", 2).executes(|host, _source, cmd| {
            let key = word(cmd, "key").unwrap_or_default().to_owned();
            let answer = with_state(|state| match word(cmd, "value") {
                None => state.rules.describe(&key),
                Some(v) => state.rules.set(&key, v).inspect(|_| {
                    state.dirty = true;
                    if key == "old_dangers" {
                        for camp in &mut state.camps { camp.rt.rules.old_dangers = state.rules.old_dangers; }
                    }
                }),
            });
            match answer {
                Ok(l) => {
                    if key == "ore_worldgen" && word(cmd, "value").is_some() {
                        let enabled = with_state(|state| state.rules.ore_worldgen);
                        super::ores::write_worldgen_config(host.config_dir(), enabled);
                    }
                    say(host, text(&l));
                    Ok(1)
                }
                Err(l) => fail_s(l),
            }
        }),
        Command::new("foundry found <name:word>").executes(|host, source, cmd| {
            let player = player_of(source)?;
            let owner = player.uuid();
            let leader = host.players().profile_by_uuid(owner).map(|p| p.name.to_owned()).unwrap_or_default();
            let name = word(cmd, "name").unwrap_or("Camp").to_owned();
            let level = player.level(&*host);
            if level != host.level(DIMENSION) {
                return fail(tr!("message.foundry_settlements.found_overworld_only", "Camps can only be founded in the overworld for now."));
            }
            let at = player.body(&*host).and_then(|b| b.entity().position(&*host)).ok_or_else(|| Box::new(tr!("message.foundry_settlements.where_are_you", "Where are you?")))?;
            let center = [at[0].floor() as i32, at[1].floor() as i32, at[2].floor() as i32];
            let answer = with_state(|state| found_camp(state, owner, &leader, &name, center))?;
            say(host, tr!("message.foundry_settlements.founded", "Founded %s at %s %s %s. Recruit colonists with /foundry recruit.", name, center[0], center[1], center[2]));
            Ok(answer)
        }),
        // W1-abandoned: explicit owner abandonment (confirm twice within 30 s).
        Command::new("foundry abandon").executes(|host, source, _| {
            let player = player_of(source)?;
            let owner = player.uuid();
            let at = player.body(&*host).and_then(|b| b.entity().position(&*host));
            let now = host.level(DIMENSION).and_then(|l| l.game_time(&*host)).unwrap_or(0).max(0) as u64;
            enum Outcome {
                NoOwned,
                Confirm(String),
                Abandoned(crate::core::Line),
            }
            let outcome = with_state(|state| {
                let idx = state
                    .camps
                    .iter()
                    .enumerate()
                    .filter(|(_, c)| c.owner == owner)
                    .min_by(|(_, a), (_, b)| {
                        let da = at.map_or(0.0, |p| {
                            let h = a.hall.unwrap_or(a.center);
                            (f64::from(h[0]) - p[0]).powi(2) + (f64::from(h[2]) - p[2]).powi(2)
                        });
                        let db = at.map_or(0.0, |p| {
                            let h = b.hall.unwrap_or(b.center);
                            (f64::from(h[0]) - p[0]).powi(2) + (f64::from(h[2]) - p[2]).powi(2)
                        });
                        da.total_cmp(&db)
                    })
                    .map(|(i, _)| i);
                let Some(idx) = idx else { return Outcome::NoOwned };
                let key = (state.camps[idx].owner, state.camps[idx].name.clone());
                let confirmed = state
                    .abandon_confirm
                    .get(&owner)
                    .is_some_and(|(k, t)| *k == key && now.saturating_sub(*t) <= 600);
                if !confirmed {
                    state.abandon_confirm.insert(owner, (key.clone(), now));
                    return Outcome::Confirm(key.1);
                }
                state.abandon_confirm.remove(&owner);
                let clear_officers = state.rules.abandon_clear_officers;
                let note = crate::core::abandon::abandon(&mut state.camps[idx], clear_officers);
                super::townhall::refresh(&state.camps);
                state.dirty = true;
                Outcome::Abandoned(note)
            });
            match outcome {
                Outcome::NoOwned => fail(tr!("message.foundry_settlements.abandon_none", "You don't own a colony to abandon.")),
                Outcome::Confirm(name) => {
                    let _ = player.tell(
                        host,
                        tr!(
                            "message.foundry_settlements.abandon_confirm",
                            "Run /foundry abandon again within 30 seconds to abandon %s. You will lose ownership.",
                            name
                        ),
                    );
                    Ok(1)
                }
                Outcome::Abandoned(note) => {
                    let msg = super::lang::text(&note);
                    for p in host.players().server_players() {
                        let _ = p.tell(host, msg.clone());
                    }
                    Ok(1)
                }
            }
        }),
        Command::new("foundry recruit").executes(|host, source, _| {
            let player = player_of(source)?;
            let owner = player.uuid();
            let Some(level) = host.level(DIMENSION) else { return fail(tr!("message.foundry_settlements.no_overworld", "The overworld isn't loaded.")) };
            let at = player.body(&*host).and_then(|b| b.entity().position(&*host)).ok_or_else(|| Box::new(tr!("message.foundry_settlements.where_are_you", "Where are you?")))?;
            let name = recruit_one(host, level, owner, at).map_err(Box::new)?;
            say(host, tr!("message.foundry_settlements.joined", "%s joined the camp.", name));
            Ok(1)
        }),
        Command::new("foundry welcome").executes(|host, source, _| {
            let player = player_of(source)?;
            let Some(level) = host.level(DIMENSION) else { return fail(tr!("message.foundry_settlements.no_overworld", "The overworld isn't loaded.")) };
            let pb = player.body(&*host);
            let now = level.game_time(&*host).unwrap_or(0).max(0) as u64;
            let living = pb.and_then(|b| host.living(b.entity())).ok_or_else(|| Box::new(tr!("message.foundry_settlements.cant_give", "You can't give anything.")))?;
            let held = living.with_hand_item(&*host, Hand::Main, |v| v.project()).flatten();
            let held_id = held.as_ref().and_then(|s| s.item().id(&*host).map(str::to_owned));
            let held_n = held.as_ref().map_or(0, |s| s.count());
            let owner = player.uuid();
            let at = pb.and_then(|b| b.entity().position(&*host));
            let check = with_state(|s| {
                let i = camp_of(s, owner, at)?;
                Some(s.camps[i].visitor.clone().map(|v| (v.wants, v.count, v.name)))
            });
            let Some(visitor) = check else { return fail(tr!("message.foundry_settlements.no_camp", "You have no camp.")) };
            let Some((wants, count, name)) = visitor else { return fail(tr!("message.foundry_settlements.no_traveller", "No traveller is visiting.")) };
            if held_id.as_deref() != Some(wants.as_str()) || held_n < count {
                return fail(tr!("message.foundry_settlements.welcome_asks", "%s asks for %s %s: hold them in your main hand.", name, count, short(&wants).replace('_', " ")));
            }
            if let Some(stack) = held {
                let _ = living.set_hand_item(host, Hand::Main, stack.shrink(count));
            }
            let joined = with_state(|s| {
                let i = camp_of(s, owner, at)?;
                s.dirty = true;
                s.camps[i].welcome(now)
            });
            if joined.is_none() {
                return fail(tr!("message.foundry_settlements.camp_full", "The camp is full."));
            }
            if let Some(e) = level.entity_by_uuid(&*host, EntityUuid(
                with_state(|s| camp_of(s, owner, at).and_then(|i| s.camps[i].colonists.iter().find(|c| c.name == name).map(|c| c.uuid))).unwrap_or(0),
            )) {
                let _ = e.set_custom_name(host, Some(Text::literal(name.clone())));
            }
            say(host, tr!("message.foundry_settlements.joined", "%s joined the camp.", name));
            Ok(1)
        }),
        Command::new("foundry hall").executes(|host, source, _| {
            let player = player_of(source)?;
            super::screens::open(host, player, Screen::Camp).map_err(Box::new)?;
            Ok(1)
        }),
        Command::new("foundry menu").executes(|host, source, _| {
            let player = player_of(source)?;
            super::screens::open(host, player, Screen::Camp).map_err(Box::new)?;
            Ok(1)
        }),
        Command::new("foundry menu <what:word>").executes(|host, source, cmd| {
            let player = player_of(source)?;
            let what = word(cmd, "what").unwrap_or_default().to_owned();
            let screen = match what.to_ascii_lowercase().as_str() {
                "roster" | "camp" => Screen::Camp,
                "citizens" => Screen::Citizens,
                "work" | "priorities" => Screen::Work,
                "schedule" => Screen::SCHEDULE,
                "permissions" | "ranks" => Screen::Permissions(0),
                "stock" => Screen::Stock,
                "activity" => Screen::Activity,
                "research" => Screen::Research,
                "orders" | "workorders" | "work_orders" => Screen::WorkOrders(0),
                "zones" => Screen::Orders,
                "prison" | "prisoners" => Screen::Prison,
                "requests" | "request" => Screen::Requests,
                "asks" | "wishes" => Screen::Asks,
                "caravans" | "caravan" | "expeditions" | "expedition" => Screen::Caravans,
                "rooms" => Screen::Rooms,
                "herd" | "animals" => Screen::Animals(0),
                "pens" => Screen::Animals(2),
                "golems" => Screen::Golems,
                other if other.starts_with("build_") && other[6..].parse::<u8>().is_ok() => Screen::Build(other[6..].parse::<u8>().unwrap()),
                "bench" | "fabrication" => Screen::Bench,
                other if other.starts_with("hut_") && other[4..].parse::<u32>().is_ok() => {
                    Screen::HutTab(other[4..].parse::<u32>().unwrap(), crate::core::ui::registry::slot(&crate::core::ui::hut::WORKERS))
                }
                _ => {
                    let owner = player.uuid();
                    let at = player.body(&*host).and_then(|b| b.entity().position(&*host));
                    let id = with_state(|s| camp_of(s, owner, at).and_then(|i| named(&s.camps[i], &what)));
                    Screen::Colonist(id.ok_or_else(|| Box::new(tr!("message.foundry_settlements.menu_unknown", "Open roster, stock, research or a colonist's screen; no colonist named %s.", what)))?)
                }
            };
            super::screens::open(host, player, screen).map_err(Box::new)?;
            Ok(1)
        }),
        Command::new("foundry menu <who:word> <tab:word>").executes(|host, source, cmd| {
            let player = player_of(source)?;
            let who = word(cmd, "who").unwrap_or_default().to_owned();
            let tab = match word(cmd, "tab").unwrap_or_default().to_ascii_lowercase().as_str() {
                "overview" => &body::OVERVIEW,
                "body" | "health" => &body::BODY,
                "operations" => &body::OPERATIONS,
                "mood" => &body::MOOD,
                "skills" => &body::SKILLS,
                "gear" => &body::GEAR,
                "social" => &social::TAB,
                _ => return fail(tr!("message.foundry_settlements.menu_tabs", "Tabs: overview, body, operations, mood, skills, gear, social.")),
            };
            let owner = player.uuid();
            let at = player.body(&*host).and_then(|b| b.entity().position(&*host));
            let id = with_state(|s| camp_of(s, owner, at).and_then(|i| named(&s.camps[i], &who)));
            let id = id.ok_or_else(|| Box::new(tr!("message.foundry_settlements.menu_unknown", "Open roster, stock, research or a colonist's screen; no colonist named %s.", who)))?;
            super::screens::open(host, player, body::open(id, tab)).map_err(Box::new)?;
            Ok(1)
        }),
        Command::new("foundry roster").executes(|host, source, _| {
            let mut lines = Vec::new();
            with_camp(host, source, |_, camp| {
                let letters: Vec<&str> = Work::ALL.iter().map(|w| w.letter()).collect();
                lines.push(tr!("message.foundry_settlements.roster_head", "%s (%s/%s colonists)   %s", camp.name, camp.colonists.len(), camp.cap(), letters.join(" ")));
                for c in &camp.colonists {
                    let grid: Vec<String> =
                        Work::ALL.iter().map(|w| c.priorities.get(*w).map_or("-".to_owned(), |p| p.to_string())).collect();
                    let job = c.hired.map_or_else(|| tr!("message.foundry_settlements.colonist_cap", "Colonist"), |w| trx!("message.foundry_settlements.roster_job", "%s %s", text(&w.title_line()), lit(c.skill(w).to_string())));
                    lines.push(trx!(
                        "message.foundry_settlements.roster_row",
                        "%s (lv %s, %s): %s | food %s rest %s | %s",
                        super::lang::txt(&camp.shown_name(c)),
                        lit(c.level().to_string()),
                        job,
                        text(&c.status),
                        lit(format!("{:.0}", c.hunger)),
                        lit(format!("{:.0}", c.rest)),
                        lit(grid.join(" "))
                    ));
                }
                Ok(1)
            })?;
            for l in lines {
                say(host, l);
            }
            Ok(1)
        }),
        Command::new("foundry priority <colonist:word> <work:word> <level:integer(0,4)>").executes(|host, source, cmd| {
            let name = word(cmd, "colonist").unwrap_or_default().to_owned();
            let work = word(cmd, "work").and_then(Work::parse).ok_or_else(|| {
                Box::new(work_help())
            })?;
            let level = int(cmd, "level").unwrap_or(0) as u8;
            with_camp(host, source, |host, camp| {
                let id = colonist(camp, &name)?;
                let i = camp.index(id).expect("named colonist");
                if let Some(why) = camp.colonists[i].refusal(work).filter(|_| level > 0) {
                    return fail_s(why);
                }
                camp.colonists[i].priorities.set(work, level);
                let now = camp.rt.last_tick.unwrap_or(0);
                camp.note_order(id, now);
                say(host, trx!("message.foundry_settlements.priority_set", "%s: %s %s", lit(name.clone()), lit(work.name()), if level == 0 { tr!("message.foundry_settlements.off", "off") } else { lit(level.to_string()) }));
                Ok(1)
            })
        }),
        Command::new("foundry schedule <colonist:word> <preset:word>").executes(|host, source, cmd| {
            let name = word(cmd, "colonist").unwrap_or_default().to_owned();
            let preset = word(cmd, "preset").and_then(|w| Preset::parse(&w.to_ascii_lowercase())).ok_or_else(|| Box::new(schedule_help()))?;
            schedule_command(host, source, name, |camp, id, name| {
                camp.change_schedule(Change::Preset { id, preset }, false);
                trx!("message.foundry_settlements.schedule_set", "%s: %s", lit(name), text(&preset.line()))
            })
        }),
        Command::new("foundry schedule <colonist:word> hour <hour:integer(0,23)> <kind:word>").executes(|host, source, cmd| {
            let name = word(cmd, "colonist").unwrap_or_default().to_owned();
            let kind = word(cmd, "kind").and_then(|w| HourKind::parse(&w.to_ascii_lowercase())).ok_or_else(|| Box::new(schedule_help()))?;
            let hour = int(cmd, "hour").unwrap_or(0) as u8;
            schedule_command(host, source, name, |camp, id, name| {
                camp.change_schedule(Change::Fill { id, from: hour, to: hour, kind }, false);
                trx!("message.foundry_settlements.schedule_hour_set", "%s at %s: %s", lit(name), lit(format!("{hour:02}:00")), text(&kind.line()))
            })
        }),
        Command::new("foundry mentor <apprentice:word> <mentor:word>").executes(|host, source, cmd| {
            let who = player_of(source)?.uuid();
            let apprentice = word(cmd, "apprentice").unwrap_or_default().to_owned();
            let mentor = word(cmd, "mentor").unwrap_or_default().to_owned();
            with_camp(host, source, move |host, camp| {
                let (a, m) = (colonist(camp, &apprentice)?, colonist(camp, &mentor)?);
                let now = camp.rt.last_tick.unwrap_or(0);
                if let Err(e) = camp.pair_mentor(who, a, m, now) {
                    return fail_s(e);
                }
                say(host, tr!("message.foundry_settlements.mentor_paired", "%s now teaches %s mining.", mentor.clone(), apprentice.clone()));
                Ok(1)
            })
        }),
        Command::new("foundry unmentor <apprentice:word>").executes(|host, source, cmd| {
            let who = player_of(source)?.uuid();
            let name = word(cmd, "apprentice").unwrap_or_default().to_owned();
            with_camp(host, source, move |host, camp| {
                let id = colonist(camp, &name)?;
                let ended = camp.end_mentorship(who, id).map_err(|e| Box::new(text(&e)))?;
                if !ended {
                    return fail(tr!("message.foundry_settlements.mentor_none", "%s has no mentor.", name));
                }
                say(host, tr!("message.foundry_settlements.mentor_ended", "%s no longer has a mentor.", name));
                Ok(1)
            })
        }),
        Command::new("foundry outfit <colonist:word> <policy:word>").executes(|host, source, cmd| {
            let name = word(cmd, "colonist").unwrap_or_default().to_owned();
            let policy = word(cmd, "policy").unwrap_or_default().to_owned();
            with_camp(host, source, |host, camp| {
                let id = colonist(camp, &name)?;
                if !camp.set_outfit(id, &policy) {
                    return fail(tr!("message.foundry_settlements.outfit_help", "Outfits: anything, worker or soldier."));
                }
                say(host, tr!("message.foundry_settlements.outfit_set", "%s wears %s clothes now.", name, policy.to_ascii_lowercase()));
                Ok(1)
            })
        }),
        Command::new("foundry gear <colonist:word> <device:word>").executes(|host, source, cmd| {
            // The combat device a colonist should wear; `use` has them use the one they wear.
            let name = word(cmd, "colonist").unwrap_or_default().to_owned();
            let what = word(cmd, "device").unwrap_or_default().to_owned();
            let player = player_of(source)?.uuid();
            if what.eq_ignore_ascii_case("use") {
                let bypass = super::townhall::op_bypass(host, player);
                let mut refused = None;
                with_view(host, source, |camp, w| {
                    let now = crate::core::World::time(w);
                    let used = colonist(camp, &name).and_then(|id| camp.use_gear(w, player, id, bypass, now).map_err(|why| Box::new(text(&why.line()))));
                    match used {
                        Ok(()) => vec![tr!("message.foundry_settlements.gear_used", "%s uses their device.", name)],
                        Err(why) => {
                            refused = Some(why);
                            Vec::new()
                        }
                    }
                })?;
                return refused.map_or(Ok(1), Err);
            }
            with_camp(host, source, |host, camp| {
                let id = colonist(camp, &name)?;
                let Some(choice) = GearChoice::parse(&what) else {
                    let words: Vec<&str> = GearChoice::ALL.into_iter().map(GearChoice::word).collect();
                    return fail(tr!("message.foundry_settlements.gear_help", "Devices: %s, or use.", words.join(", ")));
                };
                if !camp.can(player, Action::ManageHuts) {
                    return Err(Box::new(text(&GearRefusal::NotAllowed.line())));
                }
                camp.choose_gear(id, choice).map_err(|why| Box::new(text(&why.line())))?;
                say(host, trx!("message.foundry_settlements.gear_set", "%s should wear: %s.", lit(name.clone()), text(&choice.name())));
                Ok(1)
            })
        }),
        Command::new("foundry medicine <colonist:word> <policy:word>").executes(|host, source, cmd| {
            let name = word(cmd, "colonist").unwrap_or_default().to_owned();
            let raw = word(cmd, "policy").unwrap_or_default().to_owned();
            with_camp(host, source, |host, camp| {
                let id = colonist(camp, &name)?;
                if raw.eq_ignore_ascii_case("default") {
                    camp.follow_medicine_default(id);
                    say(host, tr!("message.foundry_settlements.medicine_policy_follows", "%s follows the colony medicine default now.", name));
                    return Ok(1);
                }
                let Some(policy) = crate::core::medical_policy::MedicinePolicy::parse(&raw) else {
                    return fail(tr!("message.foundry_settlements.medicine_policy_help", "Medicine policies: no_care, no_medicine, herbal, medicine, advanced, smart."));
                };
                camp.set_medicine_policy(id, policy);
                say(host, trx!("message.foundry_settlements.medicine_policy_set", "%s medicine policy set to %s.", lit(name), text(&policy.label())));
                Ok(1)
            })
        }),
        Command::new("foundry medicine default <group:word> <policy:word>").executes(|host, source, cmd| {
            let group = word(cmd, "group").unwrap_or_default().to_owned();
            let raw = word(cmd, "policy").unwrap_or_default().to_owned();
            with_camp(host, source, |host, camp| {
                let Some(policy) = crate::core::medical_policy::MedicinePolicy::parse(&raw) else {
                    return fail(tr!("message.foundry_settlements.medicine_policy_help", "Medicine policies: no_care, no_medicine, herbal, medicine, advanced, smart."));
                };
                if !camp.set_default_medicine_policy(&group, policy) {
                    return fail(tr!("message.foundry_settlements.medicine_default_help", "Groups: colonist, prisoner, guest or animal."));
                }
                say(host, trx!("message.foundry_settlements.medicine_default_set", "Default %s medicine policy set to %s.", lit(group.to_ascii_lowercase()), text(&policy.label())));
                Ok(1)
            })
        }),
        Command::op("foundry thoughts <colonist:word>", 2).executes(|host, source, cmd| {
            let name = word(cmd, "colonist").unwrap_or_default().to_owned();
            with_camp(host, source, |host, camp| {
                let id = colonist(camp, &name)?;
                let i = camp.index(id).expect("named colonist");
                let now = camp.rt.last_tick.unwrap_or(0);
                let rows = camp.colonists[i].mood_lines(now);
                if rows.is_empty() {
                    say(host, tr!("message.foundry_settlements.thoughts_none", "%s has no thoughts right now.", name));
                }
                for (what, v) in &rows {
                    say(host, trx!("message.foundry_settlements.thought_row", "%s: %s", text(what), text(&crate::core::line::signed(&format!("{v:+}")))));
                }
                Ok(rows.len() as i32)
            })
        }),
        Command::op("foundry thought <colonist:word> <key:word> [raw:integer(-100,100)]", 2).executes(|host, source, cmd| {
            let name = word(cmd, "colonist").unwrap_or_default().to_owned();
            let key = word(cmd, "key").unwrap_or_default().to_owned();
            let raw = int(cmd, "raw");
            with_camp(host, source, |host, camp| {
                let id = colonist(camp, &name)?;
                let Some(def) = crate::core::thoughts::find(&key) else {
                    return fail(tr!("message.foundry_settlements.thought_unknown", "No thought named %s.", key));
                };
                let i = camp.index(id).expect("named colonist");
                let now = camp.rt.last_tick.unwrap_or(0);
                let traits = camp.colonists[i].traits.clone();
                if !camp.colonists[i].thoughts.add_def(def, raw.unwrap_or(def.raw), now, &traits, None) {
                    return fail(tr!("message.foundry_settlements.thought_refused", "%s's traits nullify that thought.", name));
                }
                say(host, tr!("message.foundry_settlements.thought_added", "%s now has the thought %s.", name, key));
                Ok(1)
            })
        }),
        // FACTIONS-EVO U1 (begin): `/foundry factions` opens the window; `list` keeps the text output.
        Command::new("foundry factions").executes(|host, source, _| {
            let player = player_of(source)?;
            super::screens::open(host, player, Screen::Factions { faction: 0, pane: 0 }).map_err(Box::new)?;
            Ok(1)
        }),
        Command::new("foundry factions list").executes(|host, source, _| {
            with_camp(host, source, |host, camp| {
                for f in &camp.factions.list {
                    say(host, text(&f.list_line()));
                }
                Ok(camp.factions.list.len() as i32)
            })
        }),
        // FACTIONS-EVO U1 (end)
        Command::op("foundry goodwill <faction:word> <value:integer(-100,100)>", 2).executes(|host, source, cmd| {
            let name = word(cmd, "faction").unwrap_or_default().to_owned();
            let value = int(cmd, "value").unwrap_or(0);
            with_camp(host, source, |host, camp| {
                use crate::core::factions::Status;
                let Some(f) = camp.factions.find(&name) else {
                    return fail(tr!("message.foundry_settlements.faction_unknown", "No faction named %s.", name));
                };
                let (id, fname, before) = (f.id, f.name.clone(), f.status);
                let Some(after) = camp.factions.set(id, value as f32) else {
                    return fail(tr!("message.foundry_settlements.faction_locked", "%s never changes its mind.", fname));
                };
                if after != before {
                    match after {
                        Status::Hostile => say(host, tr!("message.foundry_settlements.faction_hostile", "%s is now hostile.", fname)),
                        Status::Ally => say(host, tr!("message.foundry_settlements.faction_ally", "%s is now allied.", fname)),
                        Status::Neutral => say(host, tr!("message.foundry_settlements.faction_neutral", "%s is now neutral.", fname)),
                    }
                }
                Ok(value)
            })
        }),
        Command::new("foundry prisoners").executes(|host, source, _| {
            with_camp(host, source, |host, camp| {
                let n = camp.prisoners().len() as i32;
                say(host, tr!("message.foundry_settlements.prisoners_head", "%s prisoners, %s free cells.", n, camp.jail_cells().len().saturating_sub(n as usize)));
                for c in camp.colonists.iter().filter(|c| c.prisoner.is_some()) {
                    let Some(p) = c.prisoner.as_ref() else { continue };
                    say(host, text(&crate::core::jail::prisoner_line(&c.name, c.mood, p)));
                }
                Ok(n)
            })
        }),
        // The name is one word: Pillager_7 (underscore for the space) or 7; one-word names work as before.
        Command::new("foundry prisoner <name:word> <order:word>").executes(|host, source, cmd| {
            let name = word(cmd, "name").unwrap_or_default().to_owned();
            let order = match word(cmd, "order").unwrap_or_default().to_ascii_lowercase().as_str() {
                "recruit" => crate::core::prison::Order::Recruit,
                "reduce" | "talk" => crate::core::prison::Order::ReduceResistance,
                "release" => crate::core::prison::Order::Release,
                "execute" => crate::core::prison::Order::Execute,
                _ => return fail(tr!("message.foundry_settlements.prisoner_orders", "Orders: recruit, reduce, release or execute.")),
            };
            with_camp(host, source, |host, camp| {
                // A captive's name has a space ("Pillager 7"): type Pillager_7 or just 7.
                let id = match camp.find_prisoner(&name) {
                    Some(id) => id,
                    None => colonist(camp, &name)?,
                };
                if camp.set_prisoner_order(id, order) {
                    say(host, trx!("message.foundry_settlements.prisoner_ordered", "%s: %s", lit(name.clone()), lit(order.name())));
                    Ok(1)
                } else {
                    fail(tr!("message.foundry_settlements.not_a_prisoner", "%s is not a prisoner.", name))
                }
            })
        }),
        // B-3 O3: arrest a visiting guest or one of your own (one word; underscore for a space). The prison tick does it.
        Command::new("foundry arrest <name:word>").executes(|host, source, cmd| {
            let name = word(cmd, "name").unwrap_or_default().to_owned();
            with_camp(host, source, |host, camp| {
                camp.request_arrest(&name);
                say(host, tr!("message.foundry_settlements.arrest_ordered", "Arrest of %s ordered.", name));
                Ok(1)
            })
        }),
        Command::new("foundry zone <kind:word> <from:block_pos> <to:block_pos>").executes(|host, source, cmd| {
            let kind = word(cmd, "kind")
                .and_then(ZoneKind::parse)
                .ok_or_else(|| Box::new(tr!("message.foundry_settlements.zone_kinds", "A zone is a stockpile, farm, restricted, forest, mine or pasture.")))?;
            let (a, b) = (pos(cmd, "from").unwrap_or_default(), pos(cmd, "to").unwrap_or_default());
            with_camp(host, source, |host, camp| match camp.add_zone(kind, a, b) {
                Ok(id) => {
                    say(host, tr!("message.foundry_settlements.zone_marked", "Zone #%s (%s) marked.", id, format!("{kind:?}")));
                    Ok(id as i32)
                }
                Err(e) => fail_s(e),
            })
        }),
        Command::new("foundry unzone <id:integer(1,1000000)>").executes(|host, source, cmd| {
            let id = int(cmd, "id").unwrap_or(0) as u32;
            with_camp(host, source, |host, camp| {
                if camp.remove_zone(id) {
                    say(host, tr!("message.foundry_settlements.zone_removed", "Zone #%s removed.", id));
                    Ok(1)
                } else {
                    fail(tr!("message.foundry_settlements.no_zone", "No zone #%s.", id))
                }
            })
        }),
        Command::new("foundry zones").executes(|host, source, _| {
            let mut lines = Vec::new();
            with_camp(host, source, |_, camp| {
                for z in &camp.zones {
                    lines.push(trx!("message.foundry_settlements.zone_row", "#%s %s: %s to %s", lit(z.id.to_string()), lit(z.name.as_ref().map_or_else(|| format!("{:?}", z.kind), |name| format!("{:?} ({name})", z.kind))), text(&crate::core::line::coords_list(z.min)), text(&crate::core::line::coords_list(z.max))));
                }
                if lines.is_empty() {
                    lines.push(tr!("message.foundry_settlements.no_zones", "No zones yet: /foundry zone stockpile|farm|restricted|forest|mine|pasture <from> <to>"));
                }
                Ok(1)
            })?;
            for l in lines {
                say(host, l);
            }
            Ok(1)
        }),
        Command::new("foundry order break").executes(|host, source, cmd| {
            let cells = order_cells(host, source, cmd, false)?;
            block_order(host, source, cells, None)
        }),
        Command::new("foundry order break <from:block_pos>").executes(|host, source, cmd| {
            let cells = order_cells(host, source, cmd, false)?;
            block_order(host, source, cells, None)
        }),
        Command::new("foundry order break <from:block_pos> <to:block_pos>").executes(|host, source, cmd| {
            let cells = order_cells(host, source, cmd, false)?;
            block_order(host, source, cells, None)
        }),
        Command::new("foundry order place <item:id>").executes(|host, source, cmd| place_order(host, source, cmd)),
        Command::new("foundry order place <item:id> <from:block_pos>").executes(|host, source, cmd| place_order(host, source, cmd)),
        Command::new("foundry order place <item:id> <from:block_pos> <to:block_pos>").executes(|host, source, cmd| place_order(host, source, cmd)),
        Command::new("foundry order cancel <id:integer(1,1000000)>").executes(|host, source, cmd| {
            let id = int(cmd, "id").unwrap_or(0) as u32;
            let me = player_of(source)?.uuid();
            with_camp(host, source, |host, camp| {
                let Some(order) = camp.block_orders.iter().find(|o| o.id == id) else {
                    return fail(tr!("message.foundry_settlements.no_block_order", "No block order #%s.", id));
                };
                if order.issuer != me && !camp.can(me, Action::ManageHuts) {
                    return fail(tr!("message.foundry_settlements.order_not_yours", "Only the one who gave order #%s or a rank that manages huts may cancel it.", id));
                }
                camp.cancel_block_order(id);
                say(host, tr!("message.foundry_settlements.block_order_cancelled", "Block order #%s cancelled.", id));
                Ok(1)
            })
        }),
        Command::new("foundry build <blueprint:word> <origin:block_pos> <rotation:integer(0,3)> [staging:block_pos]").executes(
            |host, source, cmd| {
                let name = word(cmd, "blueprint").unwrap_or_default().to_owned();
                let bp = Blueprint::named(&name)
                    .or_else(|| super::buildings::named(&*host, &name))
                    .ok_or_else(|| Box::new(tr!("message.foundry_settlements.blueprints", "Blueprints: workshop, <work>_hut, <work>_hut_<tier 1-5> (e.g. farm_hut, smith_hut_2), or a style's building: <style>.<work|townhall|residence><level 1-5> (e.g. medievaloak.build1)")))?;
                let origin = pos(cmd, "origin").unwrap_or_default();
                let rot = int(cmd, "rotation").unwrap_or(0) as u8;
                let staging = pos(cmd, "staging");
                with_camp(host, source, |host, camp| {
                    // A camp with a style builds its huts in that style (Foundry's own hut where none).
                    let bp = match (&camp.style, bp.workplace(), bp.building_id()) {
                        (Some(style), Some((_, tier)), Some(id)) if bp.style.is_none() => super::buildings::styled(&*host, style, &id, tier).unwrap_or(bp),
                        _ => bp,
                    };
                    // The plot keeps room for the building's later levels (upgrades never break a neighbour).
                    let levels = super::buildings::levels(&*host, &bp);
                    match camp.place_order(bp, origin, rot, staging, &levels, None) {
                    Ok(id) => {
                        // The order's own bill: mod blocks replace vanilla ones where their mod is installed.
                        let bill = camp.orders.iter().find(|o| o.id == id).map(|o| o.blueprint.bill()).unwrap_or_default();
                        let parts: Vec<String> = bill.iter().map(|(i, n)| format!("{n} {}", short(i))).collect();
                        say(host, tr!("message.foundry_settlements.order_placed", "Order #%s: %s. Bill: %s", id, name, parts.join(", ")));
                        Ok(id as i32)
                    }
                    Err(e) => fail_s(e),
                    }
                })
            },
        ),
        Command::new("foundry style [style:word]").executes(|host, source, cmd| {
            // The camp's building style (MineColonies' themes); without one, the list.
            let want = word(cmd, "style").map(str::to_owned);
            let styles = super::buildings::styles(&*host);
            let names: Vec<String> = styles.iter().map(|(s, _)| s.clone()).collect();
            with_camp(host, source, |host, camp| match want {
                Some(s) if s == "none" => {
                    camp.style = None;
                    say(host, tr!("message.foundry_settlements.style_none", "%s builds Foundry's own huts.", camp.name.clone()));
                    Ok(1)
                }
                Some(s) if names.contains(&s) => {
                    say(host, tr!("message.foundry_settlements.style_set", "%s now builds in the %s style.", camp.name.clone(), s.clone()));
                    camp.style = Some(s);
                    Ok(1)
                }
                Some(s) => fail(tr!("message.foundry_settlements.no_style", "No style %s. Styles: %s", s, names.join(", "))),
                None => {
                    let now = camp.style.clone().unwrap_or_else(|| "none".to_owned());
                    say(host, tr!("message.foundry_settlements.styles", "Style: %s. Styles: %s (or none)", now, names.join(", ")));
                    Ok(1)
                }
            })
        }),
        Command::op("foundry debug queue_snapshot_request <id:integer(1,1000000)> <session:word>", 2).executes(|host, source, cmd| queue_snapshot_request(host, source, int(cmd, "id").unwrap_or(0) as u32, word(cmd, "session").unwrap_or_default())),
        Command::op("foundry debug queue_snapshot <request:integer(1,2147483647)> <session:word>", 2).executes(|host, source, cmd| queue_snapshot(host, source, int(cmd, "request").unwrap_or(0) as u32, word(cmd, "session").unwrap_or_default())),
        Command::new("foundry order <id:integer(1,1000000)>").executes(|host, source, cmd| {
            let id = int(cmd, "id").unwrap_or(0) as u32;
            with_view(host, source, |camp, w| {
                let lines = camp.order_report(id, w);
                if lines.is_empty() { vec![tr!("message.foundry_settlements.no_order", "No order #%s.", id)] } else { lines.iter().map(text).collect() }
            })
        }),
        // RC4 debug: wounds a colonist (`cut`, `stab`, `blunt`, `burn`, `bite`) and lists a body's wounds.
        Command::new("foundry body hit <colonist:word> <type:word> <amount:integer(1,100)>").executes(|host, source, cmd| {
            let name = word(cmd, "colonist").unwrap_or_default().to_owned();
            let kind = word(cmd, "type").unwrap_or_default().to_owned();
            let amount = int(cmd, "amount").unwrap_or(1) as f32;
            let (src, weapon, attacker) = match kind.as_str() {
                "cut" => ("minecraft:mob_attack", Some("minecraft:iron_sword"), None),
                "stab" => ("minecraft:mob_attack", Some("minecraft:iron_pickaxe"), None),
                "blunt" => ("minecraft:fall", None, None),
                "burn" => ("minecraft:on_fire", None, None),
                "bite" => ("minecraft:mob_attack", None, Some("minecraft:wolf")),
                _ => return fail(tr!("message.foundry_settlements.body_hit_bad", "Unknown damage type %s. Use cut, stab, blunt, burn or bite.", kind)),
            };
            with_view(host, source, move |camp, w| {
                use crate::core::World;
                let Some(i) = camp.by_name(&name).and_then(|id| camp.index(id)) else {
                    return vec![tr!("message.foundry_settlements.no_colonist_in", "No colonist named %s in %s.", name, camp.name)];
                };
                let hit = crate::core::Hit { raw: amount, fin: amount, source: src.to_owned(), weapon: weapon.map(str::to_owned), attacker: attacker.map(str::to_owned), part: None, ray: None, height: None, aim: None, from: None, struck_as: None };
                let now = w.time();
                camp.apply_hits(i, w, vec![hit], now);
                vec![tr!("message.foundry_settlements.body_hit", "%s took a %s hit of %s.", name, kind, amount as i32)]
            })
        }),
        // Debug (op): a hit aimed at a part (`right_arm`, `left_leg`, `torso`...), where the plain hit picks one by
        // coverage (a head hit of 25 or more can kill, as in the colony sim). Use legs or arms for a hit that cannot kill.
        Command::op("foundry body hit <colonist:word> <type:word> <amount:integer(1,100)> <part:word>", 2).executes(|host, source, cmd| {
            let name = word(cmd, "colonist").unwrap_or_default().to_owned();
            let kind = word(cmd, "type").unwrap_or_default().to_owned();
            let part = word(cmd, "part").unwrap_or_default().to_owned();
            let amount = int(cmd, "amount").unwrap_or(1) as f32;
            let damage = match kind.as_str() {
                "cut" => crate::core::body::Damage::Cut,
                "stab" => crate::core::body::Damage::Stab,
                "blunt" => crate::core::body::Damage::Blunt,
                "burn" => crate::core::body::Damage::Burn,
                "bite" => crate::core::body::Damage::Bite,
                "scratch" => crate::core::body::Damage::Scratch,
                "frostbite" => crate::core::body::Damage::Frostbite,
                "bomb" => crate::core::body::Damage::Bomb,
                "electric" => crate::core::body::Damage::Electric,
                _ => return fail(tr!("message.foundry_settlements.body_hit_part_bad", "Unknown damage type %s. Use cut, stab, blunt, burn, bite, scratch, frostbite, bomb or electric.", kind)),
            };
            let Some((part_kind, side)) = crate::core::body_debug::parse_part(&part) else {
                return fail(tr!("message.foundry_settlements.body_part_bad", "Unknown part %s. Use e.g. right_arm, left_leg, torso, head, heart.", part));
            };
            with_view(host, source, move |camp, w| {
                use crate::core::World;
                let Some(i) = camp.by_name(&name).and_then(|id| camp.index(id)) else {
                    return vec![tr!("message.foundry_settlements.no_colonist_in", "No colonist named %s in %s.", name, camp.name)];
                };
                let now = w.time();
                match camp.debug_hit_part(i, w, damage, amount, part_kind, side, now) {
                    Ok(_) => vec![tr!("message.foundry_settlements.body_hit_part", "%s took a %s hit of %s on the %s.", name, kind, amount as i32, part)],
                    Err(_) => vec![tr!("message.foundry_settlements.body_part_none", "%s has no %s to hit.", name, part)],
                }
            })
        }),
        // Debug (op): resolves which body part the caller's current aim ray hits on a colonist.
        Command::op("foundry body hitscan <colonist:word>", 2).executes(|host, source, cmd| {
            let name = word(cmd, "colonist").unwrap_or_default().to_owned();
            let player = player_of(source)?;
            let Some(pb) = player.body(&*host) else {
                return fail(tr!("error.foundry_settlements.hitscan_no_ray", "Could not read your aim ray."));
            };
            let entity = pb.entity();
            let Some(eye) = entity.eye_position(&*host) else {
                return fail(tr!("error.foundry_settlements.hitscan_no_ray", "Could not read your aim ray."));
            };
            let Some([yaw, pitch]) = entity.rotation(&*host) else {
                return fail(tr!("error.foundry_settlements.hitscan_no_ray", "Could not read your aim ray."));
            };
            let Some(level) = host.level(DIMENSION) else {
                return fail(tr!("message.foundry_settlements.no_overworld", "The overworld isn't loaded."));
            };
            let uuid = super::state::try_with_state(|s| {
                s.camps.iter().find_map(|c| c.by_name(&name).and_then(|id| c.index(id)).map(|i| c.colonists[i].uuid))
            }).flatten();
            let Some(uuid) = uuid else {
                return fail(tr!("error.foundry_settlements.hitscan_no_colonist", "No colonist named %s found.", name));
            };
            let Some(target) = level.entity_by_uuid(&*host, EntityUuid(uuid)) else {
                return fail(tr!("error.foundry_settlements.hitscan_unloaded", "%s is not currently loaded.", name));
            };
            let tf = super::hitscan::target_transform(&*host, target, [0.0, 0.0, 0.0]);
            let part = crate::core::hitboxes::resolve_ray(
                eye,
                crate::core::hitboxes::look_dir(yaw, pitch),
                crate::core::hitboxes::MELEE_MAX_REACH,
                tf,
            );
            say(host, tr!("message.foundry_settlements.hitscan_preview", "Aim ray on %s resolves to %s.", name, part.label()));
            Ok(1)
        }),
        // Debug (op): a non-lethal downing: cuts the legs (then arms, feet, hands, torso) to one hit point short of
        // destroyed until the colonist is down. They bleed and need a doctor; never the head, brain or heart.
        Command::op("foundry body down <colonist:word>", 2).executes(|host, source, cmd| {
            let name = word(cmd, "colonist").unwrap_or_default().to_owned();
            with_view(host, source, move |camp, w| {
                use crate::core::World;
                let Some(i) = camp.by_name(&name).and_then(|id| camp.index(id)) else {
                    return vec![tr!("message.foundry_settlements.no_colonist_in", "No colonist named %s in %s.", name, camp.name)];
                };
                let now = w.time();
                if camp.debug_down(i, w, now) {
                    vec![tr!("message.foundry_settlements.body_downed", "%s is down (bleeding, alive).", name)]
                } else {
                    vec![tr!("message.foundry_settlements.body_down_failed", "%s could not be put down.", name)]
                }
            })
        }),
        // Debug (op): puts a part in a state the way a loss or surgery would (`missing`, `natural`, `peg`, `simple`,
        // `bionic`, `advanced`); the strip and the look follow on the next tick.
        Command::op("foundry body set <colonist:word> <part:word> <state:word>", 2).executes(|host, source, cmd| {
            let name = word(cmd, "colonist").unwrap_or_default().to_owned();
            let part = word(cmd, "part").unwrap_or_default().to_owned();
            let state = word(cmd, "state").unwrap_or_default().to_owned();
            let Some((kind, side)) = crate::core::body_debug::parse_part(&part) else {
                return fail(lit(format!("Unknown part {part}. Use e.g. right_arm, left_leg, left_eye, jaw, nose, heart.")));
            };
            let want = match crate::core::body_debug::parse_state(&state) {
                Ok(w) => w,
                Err(why) => return fail(lit(format!("{state}: {why}. States: missing, natural, peg, simple, bionic, advanced, relic."))),
            };
            with_view(host, source, move |camp, w| {
                let Some(i) = camp.by_name(&name).and_then(|id| camp.index(id)) else {
                    return vec![tr!("message.foundry_settlements.no_colonist_in", "No colonist named %s in %s.", name, camp.name)];
                };
                let now = crate::core::World::time(w);
                match camp.debug_set_part(i, w, kind, side, want, now) {
                    Ok(n) => vec![lit(format!("{name}: {part} -> {state} ({n} part(s)). The look follows."))],
                    Err(why) => vec![lit(format!("{name}: {part} -> {state}: {why}."))],
                }
            })
        }),
        // Debug (op): sets a colonist's skill (a work name such as doctor, build, farm; level clamped to 1-10).
        Command::op("foundry skill set <colonist:word> <skill:word> <level:integer(-1000,1000)>", 2).executes(|host, source, cmd| {
            let name = word(cmd, "colonist").unwrap_or_default().to_owned();
            let skill = word(cmd, "skill").unwrap_or_default().to_owned();
            let level = int(cmd, "level").unwrap_or(1) as i64;
            let Some(work) = crate::core::Work::parse(&skill) else {
                let all: Vec<&str> = crate::core::Work::ALL.iter().map(|w| w.name()).collect();
                return fail(lit(format!("Unknown skill {skill}. Use {}.", all.join(", "))));
            };
            with_view(host, source, move |camp, _| {
                let Some(i) = camp.by_name(&name).and_then(|id| camp.index(id)) else {
                    return vec![tr!("message.foundry_settlements.no_colonist_in", "No colonist named %s in %s.", name, camp.name)];
                };
                let now = camp.colonists[i].set_skill(work, level);
                vec![lit(format!("{name}: {} skill is now {now}.", work.name()))]
            })
        }),
        Command::op("foundry titles <colonist:word>", 2).executes(|host, source, cmd| {
            let name = word(cmd, "colonist").unwrap_or_default().to_owned();
            with_view(host, source, move |camp, w| {
                let Some(i) = camp.by_name(&name).and_then(|id| camp.index(id)) else {
                    return vec![tr!("message.foundry_settlements.no_colonist_in", "No colonist named %s in %s.", name, camp.name)];
                };
                let c = &camp.colonists[i];
                let titles = crate::core::titles::data();
                let earned = crate::core::titles::earned_titles(&titles, &c.title_progress, crate::core::World::time(w) / 24_000);
                let mut lines = vec![tr!("message.foundry_settlements.titles_header", "Titles for %s:", c.name)];
                for title in earned {
                    lines.push(Text::translate_with_fallback(&title.lang_key, title.id.clone(), vec![]));
                }
                lines.push(tr!("message.foundry_settlements.title_counters", "Action counters:"));
                lines.extend(c.title_progress.counters.iter().map(|(counter, value)| lit(format!("{counter}: {value}"))));
                lines
            })
        }),
        // Op: banishes a colonist from the camp (B-4: the others get "Colonist banished").
        Command::op("foundry banish <colonist:word>", 2).executes(|host, source, cmd| {
            let name = word(cmd, "colonist").unwrap_or_default().to_owned();
            with_view(host, source, move |camp, _| {
                let Some(id) = camp.by_name(&name) else {
                    return vec![tr!("message.foundry_settlements.no_colonist_in", "No colonist named %s in %s.", name, camp.name)];
                };
                if camp.banish(id) {
                    vec![tr!("message.foundry_settlements.banish_ordered", "%s will be banished.", name)]
                } else {
                    vec![tr!("message.foundry_settlements.banish_refused", "%s can't be banished (a prisoner, away with a caravan, or already leaving).", name)]
                }
            })
        }),
        Command::op("foundry body heal <colonist:word>", 2).executes(|host, source, cmd| {
            let name = word(cmd, "colonist").unwrap_or_default().to_owned();
            with_view(host, source, move |camp, w| {
                let Some(i) = camp.by_name(&name).and_then(|id| camp.index(id)) else {
                    return vec![tr!("message.foundry_settlements.no_colonist_in", "No colonist named %s in %s.", name, camp.name)];
                };
                let now = crate::core::World::time(w);
                camp.debug_heal_body(i, w, now);
                vec![lit(format!("{name}: natural parts restored."))]
            })
        }),
        // Debug (op): a colonist's hands and pack, so a scripted proof can count items (#582).
        Command::op("foundry debug pack <colonist:word>", 2).executes(|host, source, cmd| {
            let name = word(cmd, "colonist").unwrap_or_default().to_owned();
            with_view(host, source, move |camp, w| {
                use crate::core::{Slot, World};
                let Some(id) = camp.by_name(&name) else {
                    return vec![tr!("message.foundry_settlements.no_colonist_in", "No colonist named %s in %s.", name, camp.name)];
                };
                let worn = w.equipment(id);
                let held = |slot: Slot| worn.get(&slot).map_or("-", String::as_str);
                let pack: Vec<String> = w.cargo(id).iter().map(|(item, n)| format!("{item}={n}")).collect();
                vec![lit(format!("{name}: main {} off {} pack [{}]", held(Slot::MainHand), held(Slot::OffHand), pack.join(" ")))]
            })
        }),
        // Debug (op): fills every free pack slot with cobblestone, for the full-inventory case (#582).
        Command::op("foundry debug fillpack <colonist:word>", 2).executes(|host, source, cmd| {
            fill_pack(host, source, word(cmd, "colonist").unwrap_or_default().to_owned(), None)
        }),
        // Debug (op): the same, but one slot holds `item` that many short of a full stack: the nearly-full case (#573).
        Command::op("foundry debug fillpack <colonist:word> <item:word> <room:integer(1,63)>", 2).executes(|host, source, cmd| {
            let part = word(cmd, "item").map(|item| (format!("minecraft:{item}"), int(cmd, "room").unwrap_or(1) as u32));
            fill_pack(host, source, word(cmd, "colonist").unwrap_or_default().to_owned(), part)
        }),
        // Debug (op): lets a colonist's wounds bleed, clot and heal for so many game hours at once.
        Command::op("foundry body age <colonist:word> <hours:integer(1,240)>", 2).executes(|host, source, cmd| {
            let name = word(cmd, "colonist").unwrap_or_default().to_owned();
            let hours = int(cmd, "hours").unwrap_or(1) as u32;
            with_view(host, source, move |camp, w| {
                use crate::core::World;
                let Some(i) = camp.by_name(&name).and_then(|id| camp.index(id)) else {
                    return vec![tr!("message.foundry_settlements.no_colonist_in", "No colonist named %s in %s.", name, camp.name)];
                };
                let now = w.time();
                camp.debug_age_body(i, w, hours, now);
                let b = &camp.colonists[i].body;
                vec![lit(format!("{name}: {hours} h passed. Blood {:.0}%, bleeding {:.1}%/day.", b.blood * 100.0, b.bleed_rate() * 2400.0))]
            })
        }),
        Command::new("foundry body list <colonist:word>").executes(|host, source, cmd| {
            let name = word(cmd, "colonist").unwrap_or_default().to_owned();
            with_view(host, source, move |camp, _| {
                let Some(i) = camp.by_name(&name).and_then(|id| camp.index(id)) else {
                    return vec![tr!("message.foundry_settlements.no_colonist_in", "No colonist named %s in %s.", name, camp.name)];
                };
                let b = &camp.colonists[i].body;
                let stage = b.blood_loss().map_or("none".to_owned(), |s| format!("{s:?}").to_lowercase());
                let mut lines = vec![lit(format!("{name}: blood {:.0}%, health {:.0}%, bleeding {:.1}%/day, blood loss {stage}", b.blood * 100.0, b.health_fraction() * 100.0, b.bleed_rate() * 2400.0))];
                let able = b.capacities();
                lines.push(lit(format!("moving {:.0}%, manipulation {:.0}%", able.moving * 100.0, able.manipulation * 100.0)));
                for p in &b.parts {
                    for inj in &p.injuries {
                        let tended = inj.tended.map_or("untended".to_owned(), |q| format!("tended {q:.2}"));
                        let flow = format!("{:?}", inj.flow()).to_lowercase();
                        let stump = if inj.stump_of.is_some() { " stump" } else { "" };
                        lines.push(lit(format!("{:?} {:?}: {:?}{stump} {:.1} hp, {tended}, {flow}, {:.0} h old", p.kind, p.side, inj.kind, inj.hp, inj.age)));
                    }
                }
                lines
            })
        }),
        Command::new("foundry jobs").executes(|host, source, _| {
            with_view(host, source, |camp, _| {
                let mut lines: Vec<Text> = camp
                    .rt
                    .board
                    .iter()
                    .take(12)
                    .map(|j| {
                        let state = match (camp.rt.claims.get(&j.key), camp.blocked(&j.key)) {
                            (Some(c), _) => lit(camp.index(*c).map(|i| camp.colonists[i].name.clone()).unwrap_or_default()),
                            (None, Some(r)) => text(&r.line()),
                            (None, None) => tr!("message.foundry_settlements.job_open", "open"),
                        };
                        trx!("message.foundry_settlements.job_row", "[%s] %s - %s", lit(j.key.work().name()), text(&describe(j)), state)
                    })
                    .collect();
                if lines.is_empty() {
                    lines.push(tr!("message.foundry_settlements.jobs_empty", "The job board is empty."));
                }
                lines
            })
        }),
        Command::new("foundry rooms").executes(|host, source, _| {
            // RM1: the rooms near the player with role and stats (every building is rescanned first).
            let at = player_of(source)?.body(&*host).and_then(|b| b.entity().position(&*host)).map_or([0, 64, 0], |p| [p[0].floor() as i32, p[1].floor() as i32, p[2].floor() as i32]);
            with_view(host, source, move |camp, w| {
                camp.rescan_rooms(w);
                super::rooms::report(camp, at, 64).into_iter().map(lit).collect()
            })
        }),
        Command::new("foundry temp").executes(|host, source, _| {
            // TS1: outdoor and room temperature where the player stands, heaters and coolers there.
            let at = player_of(source)?.body(&*host).and_then(|b| b.entity().position(&*host)).map_or([0, 64, 0], |p| [p[0].floor() as i32, p[1].floor() as i32, p[2].floor() as i32]);
            with_view(host, source, move |camp, w| super::climate::report(camp, w, at).into_iter().map(lit).collect())
        }),
        Command::new("foundry icebox").executes(|host, source, _| {
            // TS3: the camp's ice boxes, what burns in them and what they hold.
            with_view(host, source, |camp, w| super::freezer::report(camp, w).into_iter().map(lit).collect())
        }),
        Command::new("foundry rot").executes(|host, source, _| {
            // TS2: every container's lots (item, count, rot %, condition %).
            with_view(host, source, |camp, _w| super::perish::report(camp).into_iter().map(lit).collect())
        }),
        Command::new("foundry corpses").executes(|host, source, _| {
            // B-corpses: every body lying about (name, stage, where).
            with_view(host, source, |camp, _w| {
                if camp.corpses.is_empty() {
                    return vec![tr!("message.foundry_settlements.corpses_none", "No corpses in the camp.")];
                }
                camp.corpses
                    .iter()
                    .map(|c| lit(format!("{} ({:?}{}) at {} {} {}", c.name, c.stage(), if c.placed { "" } else { ", carried" }, c.pos[0], c.pos[1], c.pos[2])))
                    .collect()
            })
        }),
        Command::new("foundry corpse strip").executes(|host, source, _| {
            // The Strip action: what the nearest body wears and holds comes off onto the ground.
            let at = player_of(source)?.body(&*host).and_then(|b| b.entity().position(&*host)).map_or([0, 64, 0], |p| [p[0].floor() as i32, p[1].floor() as i32, p[2].floor() as i32]);
            let uuid = player_of(source)?.uuid();
            let answer = with_view(host, source, move |camp, w| {
                if !camp.can(uuid, crate::core::permissions::Action::ManageHuts) {
                    return vec![tr!("message.foundry_settlements.no_manage_huts", "Your rank may not manage huts.")];
                }
                let Some(body) = camp.strippable_near(at, STRIP_REACH) else {
                    return vec![tr!("message.foundry_settlements.strip_none", "No corpse with gear on it is near you.")];
                };
                let name = camp.corpses.iter().find(|c| c.id == body).map(|c| c.name.clone()).unwrap_or_default();
                match camp.strip_body(body, w) {
                    Ok(n) => vec![tr!("message.foundry_settlements.stripped", "Stripped %s: %s items.", name, n)],
                    Err(_) => vec![tr!("message.foundry_settlements.strip_failed", "%s can't be stripped now.", name)],
                }
            });
            with_state(|state| state.dirty = true);
            answer
        }),
        Command::op("foundry corpse spawn <name:word>", 2).executes(|host, source, cmd| {
            // B-corpses test aid: a human corpse (a fallen raider) where the player stands; pair with /foundry rot set.
            let name = word(cmd, "name").unwrap_or_default().to_owned();
            let at = player_of(source)?.body(&*host).and_then(|b| b.entity().position(&*host)).map_or([0, 64, 0], |p| [p[0].floor() as i32, p[1].floor() as i32, p[2].floor() as i32]);
            with_camp(host, source, |host, camp| {
                let now = camp.rt.last_tick.unwrap_or(0);
                camp.raider_died(&name, None, at, now);
                say(host, tr!("message.foundry_settlements.corpse_spawned", "%s lies dead at your feet.", name));
                Ok(1)
            })
        }),
        Command::new("foundry corpse list").executes(|host, source, _| {
            with_camp(host, source, |host, camp| {
                for c in camp.corpses.iter().filter(|c| c.human) {
                    say(host, tr!("message.foundry_settlements.corpse_listed", "Body %s: %s, %s bill(s) open.", c.id, c.name.clone(), c.ops.len()));
                }
                Ok(1)
            })
        }),
        Command::new("foundry corpse cut <corpse:integer(1,2147483647)> <part:word>").executes(|host, source, cmd| {
            // #329: order a doctor to take a part (`kidney`, `eye_left`) out of a body that lies in the camp.
            let (corpse, part) = (int(cmd, "corpse").unwrap_or(0) as u32, word(cmd, "part").unwrap_or_default().to_owned());
            let now = overworld_time(host);
            let uuid = player_of(source)?.uuid();
            with_camp(host, source, |host, camp| {
                let bill = order_corpse_cut(camp, uuid, corpse, &part, now)?;
                say(host, tr!("message.foundry_settlements.corpse_cut_ordered", "Cut %s ordered on body %s (bill %s).", part, corpse, bill));
                Ok(1)
            })
        }),
        Command::new("foundry corpse uncut <corpse:integer(1,2147483647)> <bill:integer(1,100)>").executes(|host, source, cmd| {
            let (corpse, bill) = (int(cmd, "corpse").unwrap_or(0) as u32, int(cmd, "bill").unwrap_or(0) as u32);
            let uuid = player_of(source)?.uuid();
            with_camp(host, source, |host, camp| {
                cancel_corpse_cut(camp, uuid, corpse, bill)?;
                say(host, tr!("message.foundry_settlements.corpse_cut_cancelled", "Bill %s on body %s cancelled.", bill, corpse));
                Ok(1)
            })
        }),
        Command::new("foundry corpse stripping on").executes(|host, source, _| stripping_rule(host, source, true)),
        Command::new("foundry corpse stripping off").executes(|host, source, _| stripping_rule(host, source, false)),
        Command::new("foundry corpse dontstrip <corpse:integer(1,2147483647)> on").executes(|host, source, cmd| dont_strip(host, source, int(cmd, "corpse").unwrap_or(0) as u32, true)),
        Command::new("foundry corpse dontstrip <corpse:integer(1,2147483647)> off").executes(|host, source, cmd| dont_strip(host, source, int(cmd, "corpse").unwrap_or(0) as u32, false)),
        Command::op("foundry rot set <rate:integer(1,100000)>", 2).executes(|host, source, cmd| {
            // TS2 test aid: multiplies the rot and deterioration clock (flagged in the log).
            let n = int(cmd, "rate").unwrap_or(1);
            with_camp(host, source, |host, camp| {
                camp.rt.rot_scale = n as f32;
                say(host, tr!("message.foundry_settlements.rot_set", "Rot and deterioration now run x%s (test setting).", n));
                Ok(1)
            })
        }),
        Command::op("foundry parts age <percent:integer(0,200)>", 2).executes(|host, source, cmd| {
            // TS4 test aid: the part or food in the main hand is set to this much rot (percent of its life).
            let pct = int(cmd, "percent").unwrap_or(0);
            let player = player_of(source)?;
            match super::part_player::set_held_rot(host, player, pct as f32 / 100.0) {
                Some(name) => say(host, tr!("message.foundry_settlements.parts_aged", "The %s in your hand is now at %s%% rot.", name, pct)),
                None => say(host, tr!("message.foundry_settlements.parts_aged_none", "Hold a body part or food that spoils.")),
            }
            Ok(1)
        }),
        Command::op("foundry rot poison <colonist:word>", 2).executes(|host, source, cmd| {
            // TS2 test aid: the colonist is food-poisoned at the next pass.
            let name = word(cmd, "colonist").unwrap_or_default().to_owned();
            with_camp(host, source, |host, camp| {
                let id = colonist(camp, &name)?;
                camp.rt.force_poison.push(id);
                say(host, tr!("message.foundry_settlements.rot_poison", "%s will fall sick from food poisoning.", name));
                Ok(1)
            })
        }),
        Command::new("foundry rooms open").executes(|host, source, _| {
            let player = player_of(source)?;
            super::screens::open(host, player, Screen::Rooms).map_err(Box::new)?;
            Ok(1)
        }),
        Command::new("foundry room").executes(|host, source, _| {
            let player = player_of(source)?;
            super::screens::open(host, player, Screen::Rooms).map_err(Box::new)?;
            Ok(1)
        }),
        Command::new("foundry room here").executes(|host, source, _| {
            // RM3: the room around the player's feet, as a screen.
            let player = player_of(source)?;
            let owner = player.uuid();
            let at = player.body(&*host).and_then(|b| b.entity().position(&*host));
            let feet = at.map(|p| [p[0].floor() as i32, p[1].floor() as i32, p[2].floor() as i32]);
            let key = with_state(|s| {
                let i = camp_of(s, owner, at)?;
                let feet = feet?;
                s.camps[i].rt.rooms.room_at(feet).map(crate::core::room_info::key_of)
            });
            let Some(key) = key else { return fail(tr!("message.foundry_settlements.not_in_room", "You are not in a room.")) };
            super::screens::open(host, player, Screen::Room(key)).map_err(Box::new)?;
            Ok(1)
        }),
        Command::new("foundry stock").executes(|host, source, _| {
            with_view(host, source, |camp, w| {
                let mut total = crate::core::Counts::new();
                camp.plan(w);
                for p in camp.rt.stockpiles.clone() {
                    use crate::core::World;
                    for (k, v) in w.container(p).unwrap_or_default() {
                        *total.entry(k).or_default() += v;
                    }
                }
                let mut lines: Vec<Text> = if total.is_empty() {
                    vec![tr!("message.foundry_settlements.stock_empty", "The stockpile is empty (or has no containers in a stockpile zone).")]
                } else {
                    total.iter().map(|(k, v)| lit(format!("{v} {}", short(k)))).collect()
                };
                for c in camp.colonists.clone() {
                    use crate::core::World;
                    let carried = w.cargo(c.id);
                    if !carried.is_empty() {
                        let items: Vec<String> = carried.iter().map(|(k, v)| format!("{v} {}", short(k))).collect();
                        lines.push(tr!("message.foundry_settlements.carries", "%s carries %s", c.name, items.join(", ")));
                    }
                    // A tool or weapon in hand is the camp's too.
                    if let Some(held) = w.equipment(c.id).get(&crate::core::Slot::MainHand) {
                        lines.push(tr!("message.foundry_settlements.holds", "%s holds %s", c.name, short(held)));
                    }
                }
                lines
            })
        }),
        Command::new("foundry move <colonist:word> <pos:block_pos>").executes(|host, source, cmd| {
            let name = word(cmd, "colonist").unwrap_or_default().to_owned();
            let to = pos(cmd, "pos").unwrap_or_default();
            let who = player_of(source)?.uuid();
            with_camp(host, source, |host, camp| {
                let id = colonist(camp, &name)?;
                if !camp.obeys(id, who) {
                    return fail(tr!("message.foundry_settlements.no_orders", "%s won't take orders from you.", name));
                }
                camp.command(id, Some(DirectOrder::MoveTo(to)));
                say(host, tr!("message.foundry_settlements.heading_to", "%s is heading to %s %s %s.", name, to[0], to[1], to[2]));
                Ok(1)
            })
        }),
        // MB2 debug: shows a break's visuals on a colonist (no rules run), for tests before MB1.
        Command::new("foundry breakvis <colonist:word> <type:word>").executes(|host, source, cmd| {
            let name = word(cmd, "colonist").unwrap_or_default().to_owned();
            let kind = word(cmd, "type").unwrap_or_default().to_owned();
            let Some(b) = crate::core::break_visual::BreakVisual::parse(&kind) else {
                let all = crate::core::break_visual::BreakVisual::ALL.iter().map(|b| b.id()).collect::<Vec<_>>().join(", ");
                return fail(tr!("message.foundry_settlements.breakvis_bad", "Unknown break %s. Use one of: %s.", kind, all));
            };
            with_camp(host, source, |host, camp| {
                let id = colonist(camp, &name)?;
                let Some(uuid) = camp.colonists.iter().find(|c| c.id == id).map(|c| c.uuid) else { return fail(tr!("message.foundry_settlements.no_colonist_in", "No colonist named %s in %s.", name, camp.name)) };
                super::citizens::force_visual(uuid, b);
                say(host, tr!("message.foundry_settlements.breakvis_set", "%s now shows: %s (visual only).", name, b.label().to_english()));
                Ok(1)
            })
        }),
        // AP debug: the sewing orders; with an item (`<material>_<kind>`, e.g. `wool_shirt`) orders `count`
        // of it (default 1, 0 withdraws it).
        Command::op("foundry brew", 2).executes(|host, source, _| brew(host, source, None, 1)),
        Command::op("foundry brew <potion:word>", 2).executes(|host, source, cmd| brew(host, source, word(cmd, "potion").map(str::to_owned), 1)),
        Command::op("foundry brew <potion:word> <count:integer(0,16)>", 2)
            .executes(|host, source, cmd| brew(host, source, word(cmd, "potion").map(str::to_owned), int(cmd, "count").unwrap_or(1).max(0) as u32)),
        Command::new("foundry smith").executes(|host, source, _| smith(host, source, None, 1)),
        Command::new("foundry smith repair <item:word>").executes(|host, source, cmd| smith(host, source, word(cmd, "item").map(|i| (i.to_owned(), false)), 1)),
        Command::new("foundry smith repair <item:word> <count:integer(0,16)>")
            .executes(|host, source, cmd| smith(host, source, word(cmd, "item").map(|i| (i.to_owned(), false)), int(cmd, "count").unwrap_or(1).max(0) as u32)),
        Command::new("foundry smith make <item:word>").executes(|host, source, cmd| smith_make(host, source, word(cmd, "item").unwrap_or_default(), 1)),
        Command::new("foundry smith make <item:word> <count:integer(0,16)>")
            .executes(|host, source, cmd| smith_make(host, source, word(cmd, "item").unwrap_or_default(), int(cmd, "count").unwrap_or(1).max(0) as u32)),
        Command::op("foundry smith upgrade <item:word>", 2).executes(|host, source, cmd| smith(host, source, word(cmd, "item").map(|i| (i.to_owned(), true)), 1)),
        Command::op("foundry smith upgrade <item:word> <count:integer(0,16)>", 2)
            .executes(|host, source, cmd| smith(host, source, word(cmd, "item").map(|i| (i.to_owned(), true)), int(cmd, "count").unwrap_or(1).max(0) as u32)),
        Command::op("foundry enchant", 2).executes(|host, source, _| enchant(host, source, None, 1)),
        Command::op("foundry enchant <item:word> <tier:integer(1,3)>", 2).executes(|host, source, cmd| {
            enchant(host, source, word(cmd, "item").map(|i| (i.to_owned(), int(cmd, "tier").unwrap_or(1) as u8)), 1)
        }),
        Command::op("foundry enchant <item:word> <tier:integer(1,3)> <count:integer(0,16)>", 2).executes(|host, source, cmd| {
            enchant(host, source, word(cmd, "item").map(|i| (i.to_owned(), int(cmd, "tier").unwrap_or(1) as u8)), int(cmd, "count").unwrap_or(1).max(0) as u32)
        }),
        Command::op("foundry loom", 2).executes(|host, source, _| loom(host, source, None, 1)),
        Command::op("foundry loom layer <pattern:word> <color:word>", 2).executes(|host, source, cmd| {
            let text = |name| word(cmd, name).map(str::to_owned).unwrap_or_default();
            loom_layer(host, source, text("pattern"), text("color"))
        }),
        Command::op("foundry loom cancel <layers:text>", 2)
            .executes(|host, source, cmd| loom_cancel(host, source, word(cmd, "layers").unwrap_or_default().to_owned())),
        Command::op("foundry loom <pattern:word> <color:word>", 2)
            .executes(|host, source, cmd| loom(host, source, word(cmd, "pattern").zip(word(cmd, "color")).map(|(p, c)| (p.to_owned(), c.to_owned())), 1)),
        Command::op("foundry loom <pattern:word> <color:word> <count:integer(0,16)>", 2).executes(|host, source, cmd| {
            loom(host, source, word(cmd, "pattern").zip(word(cmd, "color")).map(|(p, c)| (p.to_owned(), c.to_owned())), int(cmd, "count").unwrap_or(1).max(0) as u32)
        }),
        Command::op("foundry tailor", 2).executes(|host, source, _| tailor(host, source, None, 1)),
        Command::op("foundry tailor <item:word>", 2).executes(|host, source, cmd| tailor(host, source, word(cmd, "item").map(str::to_owned), 1)),
        Command::op("foundry tailor <item:word> <count:integer(0,16)>", 2)
            .executes(|host, source, cmd| tailor(host, source, word(cmd, "item").map(str::to_owned), int(cmd, "count").unwrap_or(1).max(0) as u32)),
        // AP debug: dresses a colonist in a garment (`<material>_<kind>[_<quality>][_tainted]`, e.g.
        // `wool_shirt`, `leather_duster_good_tainted`) or with `clear` takes everything off.
        Command::new("foundry dress <colonist:word> <item:word>").executes(|host, source, cmd| {
            let name = word(cmd, "colonist").unwrap_or_default().to_owned();
            let item = word(cmd, "item").unwrap_or_default().to_owned();
            with_camp(host, source, |host, camp| {
                let id = colonist(camp, &name)?;
                let i = camp.index(id).expect("named colonist");
                if item == "clear" {
                    camp.colonists[i].apparel.strip();
                    say(host, tr!("message.foundry_settlements.undressed", "%s is down to their underwear.", name));
                    return Ok(1);
                }
                let Some((kind, material, quality, tainted)) = super::citizens::parse_dress(&item) else {
                    return fail(tr!("message.foundry_settlements.dress_bad", "Garment is <material>_<kind>, e.g. wool_shirt (cloth, wool, leather; thermals, shirt, trousers, jacket, duster, parka, hat, cap), or clear."));
                };
                camp.next_garment += 1;
                let mut g = crate::core::garments::Garment::new(camp.next_garment, kind, material, quality);
                g.tainted = tainted;
                let clashing: Vec<u32> = camp.colonists[i].apparel.worn().iter().filter(|w| w.clashes(&g)).map(|w| w.id).collect();
                for gid in clashing {
                    camp.colonists[i].apparel.undress(gid);
                }
                let label = g.name();
                camp.colonists[i].apparel.dress(g);
                say(host, tr!("message.foundry_settlements.dressed", "%s now wears %s.", name, label));
                Ok(1)
            })
        }),
        Command::new("foundry release <colonist:word>").executes(|host, source, cmd| {
            let name = word(cmd, "colonist").unwrap_or_default().to_owned();
            with_camp(host, source, |host, camp| {
                let id = colonist(camp, &name)?;
                camp.command(id, None);
                say(host, tr!("message.foundry_settlements.released", "%s is back on the job board.", name));
                Ok(1)
            })
        }),
        Command::new("foundry hire <colonist:word> <work:word>").executes(|host, source, cmd| {
            let name = word(cmd, "colonist").unwrap_or_default().to_owned();
            let work = word(cmd, "work").and_then(Work::parse).ok_or_else(|| Box::new(work_help()))?;
            with_camp(host, source, |host, camp| {
                let id = colonist(camp, &name)?;
                match camp.hire(id, work) {
                    Ok(wp) => {
                        say(host, trx!("message.foundry_settlements.hired", "%s is now the camp's %s (workplace #%s).", lit(name.clone()), text(&work.title_line()), lit(wp.to_string())));
                        Ok(1)
                    }
                    Err(e) => fail_s(e),
                }
            })
        }),
        Command::new("foundry fire <colonist:word>").executes(|host, source, cmd| {
            let name = word(cmd, "colonist").unwrap_or_default().to_owned();
            with_camp(host, source, |host, camp| {
                let id = colonist(camp, &name)?;
                camp.fire(id);
                say(host, tr!("message.foundry_settlements.fired", "%s left their post.", name));
                Ok(1)
            })
        }),
        Command::new("foundry workplaces").executes(|host, source, _| {
            let mut lines = Vec::new();
            with_camp(host, source, |_, camp| {
                for wp in &camp.workplaces {
                    let staff: Vec<&str> = camp.colonists.iter().filter(|c| c.workplace == Some(wp.id)).map(|c| c.name.as_str()).collect();
                    let upgrading = wp.upgrading.map_or_else(|| lit(""), |o| tr!("message.foundry_settlements.workplace_upgrading", ", upgrading (order #%s)", o));
                    lines.push(trx!(
                        "message.foundry_settlements.workplace_row",
                        "#%s %s hut, tier %s (%s/%s workers: %s)%s",
                        lit(wp.id.to_string()),
                        text(&wp.work.title_line()),
                        lit(wp.tier.to_string()),
                        lit(staff.len().to_string()),
                        lit(crate::core::blueprint::workers(wp.tier).to_string()),
                        lit(staff.join(", ")),
                        upgrading
                    ));
                }
                if lines.is_empty() {
                    lines.push(tr!("message.foundry_settlements.no_workplaces", "No workplaces yet: build a hut, e.g. /foundry build farm_hut <origin> 0 [staging]"));
                }
                Ok(1)
            })?;
            for l in lines {
                say(host, l);
            }
            Ok(1)
        }),
        Command::new("foundry upgrade <workplace:integer(1,1000000)> [staging:block_pos]").executes(|host, source, cmd| {
            let id = int(cmd, "workplace").unwrap_or(0) as u32;
            let staging = pos(cmd, "staging");
            with_camp(host, source, |host, camp| match camp.upgrade(id, staging, |s, w, l| super::buildings::styled(&*host, s, w, l)) {
                Ok(order) => {
                    say(host, tr!("message.foundry_settlements.upgrade_order", "Order #%s: upgrading workplace #%s.", order, id));
                    Ok(order as i32)
                }
                Err(e) => fail_s(e),
            })
        }),
        // REPAIR-RP2 (begin)
        Command::op("foundry repair", 2).executes(|host, source, _| super::damage::report_command(host, source)),
        Command::op("foundry repair damage <radius:integer(1,4)>", 2).executes(|host, source, cmd| super::damage::damage_command(host, source, int(cmd, "radius").unwrap_or(1))),
        Command::op("foundry repair clear", 2).executes(|host, source, _| super::damage::clear_command(host, source, None)),
        Command::op("foundry repair clear <at:block_pos>", 2).executes(|host, source, cmd| super::damage::clear_command(host, source, pos(cmd, "at"))),
        // REPAIR-RP2 (end)
        // REPAIR-RP4
        Command::op("foundry repair now", 2).executes(|host, source, _| super::damage::now_command(host, source)),
        // B3-construction: repair and remove orders (MANAGE_HUTS, like upgrade).
        Command::new("foundry repair <workplace:integer(1,1000000)> [staging:block_pos]").executes(|host, source, cmd| {
            let id = int(cmd, "workplace").unwrap_or(0) as u32;
            let staging = pos(cmd, "staging");
            let uuid = player_of(source)?.uuid();
            with_camp(host, source, |host, camp| {
                if !camp.can(uuid, crate::core::permissions::Action::ManageHuts) {
                    return fail(tr!("message.foundry_settlements.no_manage_huts", "Your rank may not manage huts."));
                }
                match camp.repair(id, staging, |s, w, l| super::buildings::styled(&*host, s, w, l)) {
                    Ok(order) => {
                        say(host, tr!("message.foundry_settlements.repair_order", "Order #%s: repairing workplace #%s.", order, id));
                        Ok(order as i32)
                    }
                    Err(e) => fail_s(e),
                }
            })
        }),
        Command::new("foundry remove <workplace:integer(1,1000000)>").executes(|host, source, cmd| {
            let id = int(cmd, "workplace").unwrap_or(0) as u32;
            let uuid = player_of(source)?.uuid();
            with_camp(host, source, |host, camp| {
                if !camp.can(uuid, crate::core::permissions::Action::ManageHuts) {
                    return fail(tr!("message.foundry_settlements.no_manage_huts", "Your rank may not manage huts."));
                }
                match camp.remove_building(id, None, |s, w, l| super::buildings::styled(&*host, s, w, l)) {
                    Ok(order) => {
                        say(host, tr!("message.foundry_settlements.remove_order", "Order #%s: removing workplace #%s (half its materials come back).", order, id));
                        Ok(order as i32)
                    }
                    Err(e) => fail_s(e),
                }
            })
        }),
        Command::new("foundry research [topic:word]").executes(|host, source, cmd| {
            let topic = word(cmd, "topic").map(str::to_owned);
            let player = player_of(source)?.uuid();
            let mut refused = None;
            with_view(host, source, |camp, w| {
                use crate::core::research_tree as rt;
                let mut lines = Vec::new();
                if let Some(t) = topic {
                    let now = crate::core::World::time(w);
                    match rt::ask(camp, w, player, &rt::Request::Start(t.clone()), now) {
                        Ok(()) => lines.push(tr!("message.foundry_settlements.research_started", "Research started: %s.", rt::find(&t).map_or(t.clone(), |n| n.name.clone()))),
                        Err(e) => {
                            refused = Some(text(&e));
                            return lines;
                        }
                    }
                }
                let tree = rt::tree();
                for a in &camp.research.active {
                    let name = tree.node(&a.id).map_or(a.id.as_str(), |n| n.name.as_str());
                    lines.push(tr!("message.foundry_settlements.research_active", "Researching %s: %s units left", name, a.units_left));
                }
                for id in &camp.research.queue {
                    let name = tree.node(id).map_or(id.as_str(), |n| n.name.as_str());
                    lines.push(tr!("message.foundry_settlements.research_in_queue", "In the queue: %s", name));
                }
                for n in rt::FOUNDRY_NODES {
                    if tree.node(n.id).is_some_and(|node| rt::hidden(camp, node)) {
                        continue;
                    }
                    let state = if camp.research.done.contains(n.id) {
                        tr!("message.foundry_settlements.research_done", "done")
                    } else if let Some(why) = tree.node(n.id).and_then(|node| rt::blocked(camp, node)) {
                        text(&why)
                    } else {
                        tr!("message.foundry_settlements.research_available", "available")
                    };
                    lines.push(trx!("message.foundry_settlements.research_row", "%s: %s - %s", lit(n.name), lit(n.blurb), state));
                }
                for b in rt::visible_branches(camp) {
                    let total = tree.in_branch(&b.id).filter(|n| !rt::hidden(camp, n)).count();
                    let done = tree.in_branch(&b.id).filter(|n| !rt::hidden(camp, n) && camp.research.done.contains(&n.id)).count();
                    lines.push(tr!("message.foundry_settlements.research_branch", "%s: %s of %s researched", b.name.as_str(), done, total));
                }
                lines
            })?;
            refused.map_or(Ok(1), fail)
        }),
        Command::new("foundry machine <at:block_pos> <input:word> <input_face:word> <output:word> <output_face:word>").executes(|host, source, cmd| {
            let at = pos(cmd, "at").unwrap_or_default();
            let input = word(cmd, "input").unwrap_or_default().replace("__", ":");
            let output = word(cmd, "output").unwrap_or_default().replace("__", ":");
            let (Some(fi), Some(fo)) = (word(cmd, "input_face").and_then(face), word(cmd, "output_face").and_then(face)) else {
                return fail(tr!("message.foundry_settlements.faces", "Faces are up, down or side."));
            };
            let input = if input.contains(':') { input } else { format!("minecraft:{input}") };
            let output = if output.contains(':') { output } else { format!("minecraft:{output}") };
            with_camp(host, source, |host, camp| {
                let id = camp.add_machine(at, &input, fi, &output, fo, None);
                say(host, tr!("message.foundry_settlements.machine_registered", "Machine #%s registered: %s in, %s out. Authorize it with /foundry authorize %s.", id, short(&input), short(&output), id));
                Ok(id as i32)
            })
        }),
        Command::new("foundry authorize <machine:integer(1,1000000)>").executes(|host, source, cmd| {
            let id = int(cmd, "machine").unwrap_or(0) as u32;
            with_camp(host, source, |host, camp| {
                let Some(m) = camp.machines.iter_mut().find(|m| m.id == id) else { return fail(tr!("message.foundry_settlements.no_machine", "No machine #%s.", id)) };
                m.authorized = !m.authorized;
                say(host, if m.authorized { tr!("message.foundry_settlements.machine_authorized", "Machine #%s authorized: operators will run it.", id) } else { tr!("message.foundry_settlements.machine_unavailable", "Machine #%s unavailable to operators.", id) });
                Ok(1)
            })
        }),
        // H2-permissions: ranks and per-rank actions.
        Command::new("foundry invite <who:player>").executes(|host, source, cmd| {
            let me = player_of(source)?.uuid();
            let Some(CommandArgumentValue::Player(guest)) = cmd.argument("who") else { return fail(tr!("message.foundry_settlements.name_player", "Name a player.")) };
            let guest = guest.uuid();
            with_camp_claims(host, source, |host, camp| {
                if !camp.can(me, Action::EditPermissions) {
                    return fail(tr!("message.foundry_settlements.invite_leader_only", "Only the camp's leader can invite."));
                }
                // MineColonies' invite level is Friend; /foundry rank raises them further.
                if guest != me && matches!(camp.permissions.rank_of(guest, camp.owner), Rank::Neutral | Rank::Visitor) {
                    camp.permissions.set_rank(guest, Rank::Friend);
                }
                say(host, tr!("message.foundry_settlements.invited", "They are an ally of %s now: they can see it. /foundry rank raises them.", camp.name));
                Ok(1)
            })
        }),
        Command::new("foundry uninvite <who:player>").executes(|host, source, cmd| {
            let me = player_of(source)?.uuid();
            let Some(CommandArgumentValue::Player(guest)) = cmd.argument("who") else { return fail(tr!("message.foundry_settlements.name_player", "Name a player.")) };
            let guest = guest.uuid();
            with_camp_claims(host, source, |host, camp| {
                if !camp.can(me, Action::EditPermissions) {
                    return fail(tr!("message.foundry_settlements.leader_only", "Only the camp's leader can do that."));
                }
                camp.permissions.set_rank(guest, Rank::Neutral);
                camp.fully_abandoned = crate::core::abandon::is_fully(camp);
                say(host, tr!("message.foundry_settlements.uninvited", "Removed from %s.", camp.name));
                Ok(1)
            })
        }),
        Command::new("foundry rank <who:player> <rank:word>").executes(|host, source, cmd| {
            let me = player_of(source)?.uuid();
            let Some(CommandArgumentValue::Player(guest)) = cmd.argument("who") else { return fail(tr!("message.foundry_settlements.name_player", "Name a player.")) };
            let guest = guest.uuid();
            let Some(rank) = word(cmd, "rank").and_then(Rank::parse) else {
                return fail(tr!("message.foundry_settlements.perm_bad_rank", "Ranks: officer, member, ally, visitor, neutral, hostile."));
            };
            with_camp_claims(host, source, |host, camp| {
                if !camp.can(me, Action::EditPermissions) {
                    return fail(tr!("message.foundry_settlements.perm_owner_only", "Only the colony's owner can change ranks."));
                }
                if guest == camp.owner || !camp.permissions.set_rank(guest, rank) {
                    return fail(tr!("message.foundry_settlements.perm_owner_fixed", "The owner's rank can't change, and nobody else can be made owner."));
                }
                camp.fully_abandoned = crate::core::abandon::is_fully(camp);
                say(host, tr!("message.foundry_settlements.perm_rank_set", "They are %s of %s now.", word(cmd, "rank").unwrap_or_default(), camp.name));
                Ok(1)
            })
        }),
        Command::new("foundry perm <rank:word> <action:word> <state:word>").executes(|host, source, cmd| {
            let me = player_of(source)?.uuid();
            let (Some(rank), Some(action)) = (word(cmd, "rank").and_then(Rank::parse), word(cmd, "action").and_then(Action::parse)) else {
                return fail(tr!("message.foundry_settlements.perm_bad_args", "Use /foundry perm <owner|officer|member|ally|visitor|neutral|hostile> <action, e.g. place_blocks> <on|off>."));
            };
            let on = match word(cmd, "state").map(str::to_ascii_lowercase).as_deref() {
                Some("on" | "true" | "yes" | "allow") => true,
                Some("off" | "false" | "no" | "deny") => false,
                _ => return fail(tr!("message.foundry_settlements.perm_bad_state", "The last word is on or off.")),
            };
            with_camp_claims(host, source, |host, camp| {
                if !camp.can(me, Action::EditPermissions) {
                    return fail(tr!("message.foundry_settlements.perm_owner_only", "Only the colony's owner can change ranks."));
                }
                if let Err(e) = camp.permissions.set(rank, action, on) {
                    return fail_s(e);
                }
                say(host, tr!("message.foundry_settlements.perm_set", "%s: %s is now %s for every %s.", camp.name, action.key(), if on { "allowed" } else { "refused" }, rank.key()));
                Ok(1)
            })
        }),
        Command::new("foundry want <item:word> <count:integer(0,10000)>").executes(|host, source, cmd| {
            let raw = word(cmd, "item").unwrap_or_default().replace("__", ":");
            let item = if raw.contains(':') { raw } else { format!("minecraft:{raw}") };
            let n = int(cmd, "count").unwrap_or(0) as u32;
            with_camp(host, source, |host, camp| {
                if n == 0 {
                    camp.wants.remove(&item);
                } else {
                    camp.wants.insert(item.clone(), n);
                }
                say(host, tr!("message.foundry_settlements.want_set", "%s keeps %s %s in stock; couriers bring it from your other sites.", camp.name, n, short(&item)));
                Ok(1)
            })
        }),
        Command::new("foundry sites").executes(|host, source, _| {
            let me = player_of(source)?.uuid();
            let lines = with_state(|state| {
                state
                    .camps
                    .iter()
                    .filter(|c| c.admits(me))
                    .map(|c| {
                        let guest = if c.owner == me { lit("") } else { tr!("message.foundry_settlements.site_guest", " (guest)") };
                        trx!("message.foundry_settlements.site_row", "%s at %s %s %s: %s colonists%s", lit(c.name.clone()), lit(c.center[0].to_string()), lit(c.center[1].to_string()), lit(c.center[2].to_string()), lit(c.colonists.len().to_string()), guest)
                    })
                    .collect::<Vec<_>>()
            });
            if lines.is_empty() {
                return fail(tr!("message.foundry_settlements.no_sites", "No sites yet."));
            }
            for l in lines {
                say(host, l);
            }
            Ok(1)
        }),
        // FACTIONS-EVO S2 (begin)
        Command::op("foundry sites near", 2).executes(|host, source, _| debug_sites(host, source)),
        Command::op("foundry sites known", 2).executes(|host, source, _| {
            let me = player_of(source)?;
            let at = me.body(&*host).and_then(|b| b.entity().position(&*host));
            let lines = with_state(|state| {
                let Some(i) = super::camp_of(state, me.uuid(), at) else { return Vec::new() };
                let camp = &state.camps[i];
                let origin = camp.hall.unwrap_or(camp.center);
                let roster = state.roster.clone().unwrap_or_default();
                camp.known
                    .iter()
                    .map(|k| {
                        let holder = roster.get(k.faction).map_or_else(|| format!("#{}", k.faction), |r| r.name.clone());
                        let away = f64::from(k.pos[0] - origin[0]).hypot(f64::from(k.pos[1] - origin[2])) as i32;
                        tr!(
                            "message.foundry_settlements.sites_known_row",
                            "%s (%s) at %s ~ %s (%s blocks, %s)",
                            k.name.clone(),
                            holder,
                            k.pos[0],
                            k.pos[1],
                            away,
                            k.state.as_str().to_owned()
                        )
                    })
                    .collect::<Vec<_>>()
            });
            if lines.is_empty() {
                say(host, tr!("message.foundry_settlements.sites_known_none", "No faction sites known yet."));
                return Ok(0);
            }
            let n = lines.len() as i32;
            for l in lines {
                say(host, l);
            }
            Ok(n)
        }),
        // FACTIONS-EVO S2 (end)
        // FACTIONS-EVO S4 (begin)
        Command::op("foundry sites founded", 2).executes(|host, _source, _| {
            let roster = with_state(|state| state.roster.clone().unwrap_or_default());
            let mut sites = super::discovery::founded_sites();
            sites.sort_by_key(|(coord, s)| (*coord, s.key));
            if sites.is_empty() {
                say(host, tr!("message.foundry_settlements.sites_founded_none", "No founded faction sites in loaded regions."));
                return Ok(0);
            }
            let n = sites.len() as i32;
            for (_coord, site) in sites {
                let holder = roster.get(site.faction).map_or_else(|| format!("#{}", site.faction), |r| r.name.clone());
                say(
                    host,
                    tr!(
                        "message.foundry_settlements.sites_founded_row",
                        "%s (%s) at %s ~ %s [%s, %s pieces]",
                        site.name,
                        holder,
                        site.pos[0],
                        site.pos[1],
                        site.state.as_str().to_owned(),
                        site.built
                    ),
                );
            }
            Ok(n)
        }),
        // FACTIONS-EVO S4 (end)
        Command::new("foundry tutorial").executes(|host, source, _| {
            super::tutorial::command(host, player_of(source)?, "show").map_err(Box::new)?;
            Ok(1)
        }),
        Command::new("foundry tutorial <what:word>").executes(|host, source, cmd| {
            super::tutorial::command(host, player_of(source)?, word(cmd, "what").unwrap_or_default()).map_err(Box::new)?;
            Ok(1)
        }),
        Command::new("foundry guide [page:word]").executes(|host, source, cmd| {
            let known = word(cmd, "page").filter(|page| super::guide_pages::PAGES.iter().any(|p| p.0 == *page));
            if let (Ok(player), Some(page)) = (player_of(source), known) {
                super::tutorial::note(player.uuid(), crate::core::tutorial::Deed::Guide(page));
            }
            let lines = match word(cmd, "page") {
                Some(p) => super::guide_pages::page(p),
                None => super::guide_pages::contents(),
            };
            for line in lines {
                let _ = host.commands().feedback(line, false);
            }
            Ok(1)
        }),
        // Admin: finish a research topic at once (tests, server events).
        Command::op("foundry grant <topic:word>", 2).executes(|host, source, cmd| {
            let t = word(cmd, "topic").unwrap_or_default().to_owned();
            with_camp(host, source, |host, camp| {
                let Some(found) = crate::core::research_tree::find(&t) else { return fail(tr!("message.foundry_settlements.no_topic", "No such topic.")) };
                camp.research.grant(&found.id);
                say(host, tr!("message.foundry_settlements.researched", "%s researched.", found.name.as_str()));
                Ok(1)
            })
        }),
        Command::op("foundry needs <colonist:word> <food:integer(0,100)> <rest:integer(0,100)>", 2).executes(|host, source, cmd| {
            let name = word(cmd, "colonist").unwrap_or_default().to_owned();
            let (food, rest) = (int(cmd, "food").unwrap_or(100) as f32, int(cmd, "rest").unwrap_or(100) as f32);
            with_camp(host, source, |host, camp| {
                let id = colonist(camp, &name)?;
                let i = camp.index(id).expect("named colonist");
                camp.colonists[i].hunger = food;
                camp.colonists[i].rest = rest;
                say(host, tr!("message.foundry_settlements.needs_set", "%s: food %s, rest %s", name, format!("{food:.0}"), format!("{rest:.0}")));
                Ok(1)
            })
        }),
        Command::op("foundry recreation <colonist:word> <level:integer(0,100)>", 2).executes(|host, source, cmd| {
            // Tests and admins: set a colonist's recreation meter.
            let name = word(cmd, "colonist").unwrap_or_default().to_owned();
            let level = int(cmd, "level").unwrap_or(100) as f32;
            with_camp(host, source, |host, camp| {
                let id = colonist(camp, &name)?;
                let i = camp.index(id).expect("named colonist");
                camp.colonists[i].recreation.level = level;
                say(host, tr!("message.foundry_settlements.recreation_set", "%s: recreation %s", name, format!("{level:.0}")));
                Ok(1)
            })
        }),
        Command::op("foundry play <colonist:word> <activity:word>", 2).executes(|host, source, cmd| {
            // Tests and admins: a colonist plays this activity now, where the camp has a place for it.
            let name = word(cmd, "colonist").unwrap_or_default().to_owned();
            let what = word(cmd, "activity").unwrap_or_default().to_owned();
            let Some(activity) = crate::core::recreation::Activity::parse(&what) else {
                return fail(tr!("message.foundry_settlements.no_activity", "No activity %s.", what));
            };
            with_camp(host, source, |host, camp| {
                let id = colonist(camp, &name)?;
                camp.rt.force_play.retain(|(c, _)| *c != id);
                camp.rt.force_play.push((id, activity));
                let now = camp.rt.last_tick.unwrap_or(0);
                camp.note_order(id, now);
                say(host, tr!("message.foundry_settlements.play_set", "%s will play %s.", name, what));
                Ok(1)
            })
        }),
        Command::op("foundry break <colonist:word> <kind:word>", 2).executes(|host, source, cmd| {
            // Tests and admins: the colonist (or prisoner) has this mental break now. `rage_leader` is a
            // murderous rage against the leader; the kinds are in `mind::BreakKind::word`.
            let name = word(cmd, "colonist").unwrap_or_default().to_owned();
            let what = word(cmd, "kind").unwrap_or_default().to_ascii_lowercase();
            let (kind, target) = if what == "rage_leader" {
                (Some(crate::core::mind::BreakKind::MurderousRage), Some(crate::core::mind::Target::Leader))
            } else {
                (crate::core::mind::BreakKind::parse(&what), None)
            };
            let Some(kind) = kind else {
                return fail(tr!("message.foundry_settlements.no_break_kind", "No break %s (try sad_wander, food_binge, hide, insult, tantrum, daze, bender, berserk, run_wild, fire, give_up, rage, rage_leader, catatonic).", what));
            };
            with_camp(host, source, |host, camp| {
                let id = colonist(camp, &name)?;
                camp.rt.force_break.retain(|(c, _, _)| *c != id);
                camp.rt.force_break.push((id, kind, target));
                say(host, tr!("message.foundry_settlements.break_set", "%s will have a %s break.", name, what));
                Ok(1)
            })
        }),
        Command::op("foundry inspire <colonist:word> <kind:word>", 2).executes(|host, source, cmd| {
            // Tests and admins: the colonist is inspired now; the kinds are in `inspirations::Kind::word`.
            let name = word(cmd, "colonist").unwrap_or_default().to_owned();
            let what = word(cmd, "kind").unwrap_or_default().to_owned();
            let Some(kind) = crate::core::inspirations::Kind::parse(&what) else {
                return fail(tr!("message.foundry_settlements.no_inspiration", "No inspiration %s (try creativity, trade, taming, recruitment, work, go, shoot).", what));
            };
            with_camp(host, source, |host, camp| {
                let id = colonist(camp, &name)?;
                let i = camp.index(id).expect("named colonist");
                let now = camp.rt.last_tick.unwrap_or(0);
                if !camp.inspire(i, kind, now) {
                    return fail(tr!("message.foundry_settlements.inspiration_unfit", "%s can't make use of that inspiration.", name));
                }
                say(host, trx!("message.foundry_settlements.inspiration_set", "%s is inspired (%s).", Text::literal(name.clone()), text(&kind.line())));
                Ok(1)
            })
        }),
        Command::op("foundry mind <threshold:integer(0,100)>", 2).executes(|host, source, cmd| {
            // The resentment above which a murderous rage goes for the leader (default 60).
            let n = int(cmd, "threshold").unwrap_or(60);
            with_camp(host, source, |host, camp| {
                camp.mind_rules.resentment_threshold = n as f32;
                say(host, tr!("message.foundry_settlements.mind_set", "A rage goes for you above resentment %s.", n));
                Ok(1)
            })
        }),
        Command::new("foundry reading <colonist:word> <mode:word> <book:word>").executes(|host, source, cmd| {
            // A colonist's reading policy: allow, deny or clear a book (an item id; bare names are vanilla).
            let name = word(cmd, "colonist").unwrap_or_default().to_owned();
            let mode = word(cmd, "mode").unwrap_or_default().to_ascii_lowercase();
            let raw = word(cmd, "book").unwrap_or_default().to_owned();
            let book = if raw.contains(':') { raw } else { format!("minecraft:{raw}") };
            with_camp(host, source, |host, camp| {
                let id = colonist(camp, &name)?;
                let i = camp.index(id).expect("named colonist");
                let policy = &mut camp.colonists[i].recreation.reading;
                match mode.as_str() {
                    "allow" => policy.allow(&book),
                    "deny" => policy.deny(&book),
                    "clear" => policy.clear(&book),
                    _ => return fail(tr!("message.foundry_settlements.reading_modes", "Use allow, deny or clear.")),
                }
                say(host, tr!("message.foundry_settlements.reading_set", "%s: %s %s", name, mode, short(&book)));
                Ok(1)
            })
        }),
        Command::op("foundry learn <topic:word>", 2).executes(|host, source, cmd| {
            // Tests and admins: finish a research node now (by id, last segment or old topic), or unlock a hut by its name.
            let topic = word(cmd, "topic").unwrap_or_default().to_owned();
            let node = crate::core::research_tree::find(&topic);
            let hut = crate::core::building::canonical(&topic).filter(|b| !crate::core::research_tree::tree().unlockers(b).is_empty());
            if node.is_none() && hut.is_none() {
                return fail(tr!("message.foundry_settlements.no_topic", "No such topic."));
            }
            with_camp(host, source, |host, camp| {
                let name = match (node, &hut) {
                    (Some(t), _) => {
                        camp.research.grant(&t.id);
                        t.name.clone()
                    }
                    (None, Some(b)) => {
                        camp.research.grant_huts(b);
                        crate::core::building::title(b)
                    }
                    (None, None) => String::new(),
                };
                say(host, tr!("message.foundry_settlements.learned", "%s learned %s.", camp.name.clone(), name));
                Ok(1)
            })
        }),
        Command::op("foundry debug paste <blueprint:word> <origin:block_pos> <rotation:integer(0,3)>", 2).executes(|host, source, cmd| {
            // Test aid (op only): a building placed at once in its exact states, to look at a
            // converted style without waiting for builders (MineColonies' creative paste).
            let name = word(cmd, "blueprint").unwrap_or_default().to_owned();
            let origin = pos(cmd, "origin").unwrap_or_default();
            let rot = int(cmd, "rotation").unwrap_or(0) as u8;
            let bp = Blueprint::named(&name).or_else(|| super::buildings::named(&*host, &name)).ok_or_else(|| Box::new(lit(format!("no building {name}"))))?;
            let (placed, failed) = paste_blueprint(host, &bp, origin, rot)?;
            // A paste has no build order and raises no block-change event, so the rooms would never
            // scan it: hand its box to the camp (best effort: no camp, no rooms).
            let level = host.level(DIMENSION);
            let now = level.and_then(|l| l.game_time(&*host)).unwrap_or(0).max(0) as u64;
            let bounds = crate::core::rooms::pasted_bounds(&bp.parts.iter().map(|p| p.at).collect::<Vec<_>>(), origin, rot);
            let _ = with_camp(host, source, |_, camp| {
                camp.note_pasted(bounds, now);
                Ok(0)
            });
            say(host, lit(format!("pasted {name}: {placed} blocks, {failed} failed")));
            Ok(placed)
        }),
        // Debug (op): a captive pillager put into a free cell of a finished prison (no raid or Hard difficulty needed).
        Command::op("foundry debug captive", 2).executes(|host, source, _| debug_captive(host, source, None)),
        Command::op("foundry debug captive <name:word>", 2).executes(|host, source, cmd| debug_captive(host, source, word(cmd, "name").map(str::to_owned))),
        // Debug (op): forces the temperature a colonist (or everyone within 6 blocks of a position) reads, for some
        // seconds (none given: until `clear`), so the cold and heat paths can be tested anywhere.
        // RAIDS
        Command::op("foundry recipes stats", 2).executes(|host, source, _| recipes_stats(host, source)),
        Command::op("foundry raids status", 2).executes(|host, source, _| raids_status(host, source)),
        Command::op("foundry raids on", 2).executes(|host, source, _| raids_toggle(host, source, true)),
        Command::op("foundry raids off", 2).executes(|host, source, _| raids_toggle(host, source, false)),
        Command::op("foundry raid", 2).executes(|host, source, _| raid_start(host, source, None, None, None)),
        Command::op("foundry raid tactic <tactic:word>", 2).executes(|host, source, cmd| raid_tactic(host, source, word(cmd, "tactic"), None)),
        Command::op("foundry raid tactic <tactic:word> <amount:integer(1,80)>", 2).executes(|host, source, cmd| raid_tactic(host, source, word(cmd, "tactic"), int(cmd, "amount"))),
        Command::op("foundry raid end", 2).executes(|host, source, _| raid_end(host, source)),
        Command::op("foundry raid <culture:word>", 2).executes(|host, source, cmd| raid_start(host, source, word(cmd, "culture"), None, None)),
        Command::op("foundry raid <culture:word> <amount:integer(1,80)>", 2).executes(|host, source, cmd| raid_start(host, source, word(cmd, "culture"), int(cmd, "amount"), None)),
        Command::op("foundry rally", 2).executes(|host, source, _| raid_rally(host, source)),
        // R6 / K6: player command, checks ManageHuts and queues payment.
        Command::new("foundry wood").executes(|host, source, _| wood_cmd(host, source, None, None)),
        Command::new("foundry wood <scope:word> <answer:word>").executes(|host, source, cmd| wood_cmd(host, source, word(cmd, "scope"), word(cmd, "answer"))),
        Command::new("foundry craft").executes(|host, source, _| craft_cmd(host, source, None, None, None)),
        Command::new("foundry craft <answer:word> <item:id>").executes(|host, source, cmd| craft_cmd(host, source, word(cmd, "answer"), id(cmd, "item"), None)),
        Command::new("foundry craft keep <item:id> <count:integer(0,100000)>").executes(|host, source, cmd| craft_cmd(host, source, Some("keep"), id(cmd, "item"), int(cmd, "count").map(|n| n as u32))),
        Command::new("foundry craft make <item:id> <count:integer(1,64)>").executes(|host, source, cmd| craft_cmd(host, source, Some("make"), id(cmd, "item"), int(cmd, "count").map(|n| n as u32))),
        Command::new("foundry area").executes(|host, source, _| area_commands::run(host, source, area_commands::Order::List)),
        Command::new("foundry area add <name:word>").executes(|host, source, cmd| area_commands::run(host, source, area_commands::Order::Add { name: word(cmd, "name").unwrap_or_default() })),
        Command::new("foundry area paint <area:word> <from:block_pos> <to:block_pos>").executes(|host, source, cmd| {
            area_commands::run(host, source, area_commands::Order::Paint { area: word(cmd, "area").unwrap_or_default(), from: pos(cmd, "from").unwrap_or_default(), to: pos(cmd, "to").unwrap_or_default(), erase: false })
        }),
        Command::new("foundry area erase <area:word> <from:block_pos> <to:block_pos>").executes(|host, source, cmd| {
            area_commands::run(host, source, area_commands::Order::Paint { area: word(cmd, "area").unwrap_or_default(), from: pos(cmd, "from").unwrap_or_default(), to: pos(cmd, "to").unwrap_or_default(), erase: true })
        }),
        Command::new("foundry area invert <area:word>").executes(|host, source, cmd| area_commands::run(host, source, area_commands::Order::Invert { area: word(cmd, "area").unwrap_or_default() })),
        Command::new("foundry area copy <area:word>").executes(|host, source, cmd| area_commands::run(host, source, area_commands::Order::Copy { area: word(cmd, "area").unwrap_or_default() })),
        Command::new("foundry area rename <area:word> <name:word>").executes(|host, source, cmd| area_commands::run(host, source, area_commands::Order::Rename { area: word(cmd, "area").unwrap_or_default(), name: word(cmd, "name").unwrap_or_default() })),
        Command::new("foundry area delete <area:word>").executes(|host, source, cmd| area_commands::run(host, source, area_commands::Order::Delete { area: word(cmd, "area").unwrap_or_default() })),
        Command::new("foundry area colonist <colonist:word> <area:word>").executes(|host, source, cmd| area_commands::run(host, source, area_commands::Order::Colonist { who: word(cmd, "colonist").unwrap_or_default(), area: word(cmd, "area").unwrap_or_default() })),
        Command::new("foundry area animal <animal:word> <area:word>").executes(|host, source, cmd| area_commands::run(host, source, area_commands::Order::Animal { who: word(cmd, "animal").unwrap_or_default(), area: word(cmd, "area").unwrap_or_default() })),
        Command::new("foundry area safe <area:word>").executes(|host, source, cmd| area_commands::run(host, source, area_commands::Order::Safe { area: word(cmd, "area").unwrap_or_default() })),
        Command::new("foundry area panic <on:word>").executes(|host, source, cmd| area_commands::run(host, source, area_commands::Order::Panic { on: word(cmd, "on").unwrap_or_default() })),
        Command::new("foundry area home auto <on:word>").executes(|host, source, cmd| area_commands::run(host, source, area_commands::Order::HomeAuto { on: word(cmd, "on").unwrap_or_default() })),
        Command::new("foundry bill").executes(|host, source, _| bill_commands::run(host, source, bill_commands::Order::List)),
        Command::new("foundry bill add <bench:word> <item:id> <count:integer(1,9999)>").executes(|host, source, cmd| {
            bill_commands::run(host, source, bill_commands::Order::Add { bench: word(cmd, "bench").unwrap_or_default(), item: id(cmd, "item").unwrap_or_default(), count: number(cmd, "count") })
        }),
        Command::new("foundry bill until <bill:integer(1,1000000)> <target:integer(1,9999)>").executes(|host, source, cmd| {
            bill_commands::run(host, source, bill_commands::Order::Until { id: number(cmd, "bill"), target: number(cmd, "target"), resume: None })
        }),
        Command::new("foundry bill until <bill:integer(1,1000000)> <target:integer(1,9999)> <resume:integer(0,9998)>").executes(|host, source, cmd| {
            bill_commands::run(host, source, bill_commands::Order::Until { id: number(cmd, "bill"), target: number(cmd, "target"), resume: Some(number(cmd, "resume")) })
        }),
        Command::new("foundry bill ingredient <bill:integer(1,1000000)> <rule:word> <what:id>").executes(|host, source, cmd| {
            bill_commands::run(host, source, bill_commands::Order::Ingredient { id: number(cmd, "bill"), rule: word(cmd, "rule").unwrap_or_default(), what: id(cmd, "what").unwrap_or_default() })
        }),
        Command::new("foundry bill remove <bill:integer(1,1000000)>").executes(|host, source, cmd| bill_commands::run(host, source, bill_commands::Order::Remove { id: number(cmd, "bill") })),
        Command::new("foundry tonic").executes(|host, source, _| tonic_commands::run(host, source, tonic_commands::Order::List)),
        Command::new("foundry tonic policy <colonist:word> <policy:word>").executes(|host, source, cmd| {
            tonic_commands::run(host, source, tonic_commands::Order::Policy { colonist: word(cmd, "colonist").unwrap_or_default(), policy: word(cmd, "policy").unwrap_or_default() })
        }),
        Command::new("foundry tonic default <policy:word>").executes(|host, source, cmd| tonic_commands::run(host, source, tonic_commands::Order::Default { policy: word(cmd, "policy").unwrap_or_default() })),
        Command::new("foundry tonic add <name:word>").executes(|host, source, cmd| tonic_commands::run(host, source, tonic_commands::Order::Add { name: word(cmd, "name").unwrap_or_default() })),
        Command::new("foundry tonic remove <name:word>").executes(|host, source, cmd| tonic_commands::run(host, source, tonic_commands::Order::Remove { name: word(cmd, "name").unwrap_or_default() })),
        Command::new("foundry tonic take <colonist:word> <item:word>").executes(|host, source, cmd| {
            tonic_commands::run(host, source, tonic_commands::Order::Take { colonist: word(cmd, "colonist").unwrap_or_default(), item: word(cmd, "item").unwrap_or_default() })
        }),
        Command::new("foundry defence").executes(|host, source, _| defence_commands::run(host, source, defence_commands::Order::List)),
        Command::new("foundry mortar auto").executes(|host, source, _| defence_commands::run(host, source, defence_commands::Order::Auto)),
        Command::new("foundry mortar hold").executes(|host, source, _| defence_commands::run(host, source, defence_commands::Order::Hold)),
        Command::new("foundry mortar fire <at:block_pos> <rounds:integer(1,64)>").executes(mortar_fire),
        Command::new("foundry mortar fire <at:block_pos> <rounds:integer(1,64)> <shell:word>").executes(mortar_fire),
        Command::new("foundry ark").executes(|host, source, _| ark::run(host, source, ark::Order::Status)),
        Command::new("foundry ark start").executes(|host, source, _| ark::run(host, source, ark::Order::Do(Ask::Start))),
        Command::new("foundry ark stop").executes(|host, source, _| ark::run(host, source, ark::Order::Do(Ask::Stop))),
        Command::new("foundry ark launch").executes(|host, source, _| ark::run(host, source, ark::Order::Do(Ask::Launch))),
        Command::new("foundry ark board <colonist:word>").executes(|host, source, cmd| ark::run(host, source, ark::Order::Board(word(cmd, "colonist").unwrap_or_default()))),
        Command::new("foundry ark chronicle").executes(|host, source, _| ark::run(host, source, ark::Order::Chronicle)),
        Command::new("foundry smelt").executes(|host, source, _| smelt_cmd(host, source, None, None)),
        Command::new("foundry smelt <item:id> <count:integer(0,4096)>").executes(|host, source, cmd| smelt_cmd(host, source, id(cmd, "item"), int(cmd, "count").map(|n| n as u32))),
        Command::op("foundry machine run <recipe:id> <runs:integer(1,64)>", 2).executes(|host, source, cmd| {
            machine_run_cmd(host, source, id(cmd, "recipe").unwrap_or_default(), int(cmd, "runs").unwrap_or(1).max(1) as u64)
        }),
        Command::op("foundry machine cancel <run:integer(1,2147483647)>", 2).executes(|host, source, cmd| {
            machine_cancel_cmd(host, source, int(cmd, "run").unwrap_or(0).max(0) as u32)
        }),
        Command::new("foundry mine").executes(|host, source, _| mine_cmd(host, source, None)),
        Command::new("foundry mine <answer:word>").executes(|host, source, cmd| mine_cmd(host, source, word(cmd, "answer"))),
        Command::new("foundry mine spot <camp:word>").executes(|host, source, cmd| {
            let player = player_of(source)?;
            match super::mine_ask::pick_spot(host, player, word(cmd, "camp").unwrap_or_default()) {
                Ok(()) => Ok(1),
                Err(message) => fail(message),
            }
        }),
        Command::new("foundry pvpraid optin").executes(|host, source, _| pvp_cmd(host, source, "optin", None)),
        Command::new("foundry pvpraid optout").executes(|host, source, _| pvp_cmd(host, source, "optout", None)),
        Command::new("foundry pvpraid pick <name:word>").executes(|host, source, cmd| pvp_cmd(host, source, "pick", word(cmd, "name"))),
        Command::new("foundry pvpraid launch <target:word>").executes(|host, source, cmd| pvp_cmd(host, source, "launch", word(cmd, "target"))),
        Command::new("foundry pvpraid recall").executes(|host, source, _| pvp_cmd(host, source, "recall", None)),
        Command::new("foundry ransom pay <name:word>").executes(|host, source, cmd| ransom_pay(host, source, word(cmd, "name"))),
        Command::new("foundry ransom demand <name:word> <silver:word>").executes(|host, source, cmd| ransom_demand(host, source, word(cmd, "name"), word(cmd, "silver"))),
        Command::op("foundry debug wound mob <kind:word> <part:word>", 2).executes(|host, source, cmd| super::wound_debug::mob(host, source, cmd)),
        Command::op("foundry debug wound show", 2).executes(|host, source, _| super::wound_debug::show(host, source)),
        Command::op("foundry debug wound show <colonist:word>", 2).executes(|host, source, cmd| super::wound_debug::show_colonist(host, source, cmd)),
        Command::op("foundry debug wound infect <colonist:word> <percent:integer(0,100)>", 2).executes(|host, source, cmd| super::wound_debug::colonist(host, source, cmd, "infect")),
        Command::op("foundry debug wound tend <colonist:word>", 2).executes(|host, source, cmd| super::wound_debug::colonist(host, source, cmd, "tend")),
        Command::op("foundry debug wound scar <colonist:word>", 2).executes(|host, source, cmd| super::wound_debug::colonist(host, source, cmd, "scar")),
        Command::op("foundry debug illness <colonist:word> <kind:word>", 2).executes(|host, source, cmd| super::wound_debug::illness(host, source, cmd)),
        Command::op("foundry debug hitboxes", 2).executes(|host, source, _| debug_hitboxes(host, source, None)),
        Command::op("foundry debug hitboxes on", 2).executes(|host, source, _| debug_hitboxes(host, source, Some(true))),
        Command::op("foundry debug hitboxes off", 2).executes(|host, source, _| debug_hitboxes(host, source, Some(false))),
        Command::op("foundry debug ai", 2).executes(|host, source, _| debug_ai(host, source, None)),
        Command::op("foundry debug ai on", 2).executes(|host, source, _| debug_ai(host, source, Some(true))),
        Command::op("foundry debug ai off", 2).executes(|host, source, _| debug_ai(host, source, Some(false))),
        Command::op("foundry debug ai breaches", 2).executes(|host, source, _| with_view(host, source, |camp, _| camp.ai_breaches().iter().map(text).collect())),
        Command::op("foundry debug power", 2).executes(|host, _source, _| debug_power(host)),
        Command::op("foundry debug light", 2).executes(|host, source, _| debug_light(host, source)),
        Command::op("foundry debug party due", 2).executes(|host, source, _| party_due(host, source)),
        Command::op("foundry debug reactor due", 2).executes(|host, source, _| reactor_due(host, source)),
        Command::op("foundry debug event due", 2).executes(|host, source, _| event_due(host, source)),
        Command::op("foundry debug days <days:integer(1,80)>", 2).executes(|host, source, cmd| debug_days(host, source, int(cmd, "days").unwrap_or(1))),
        Command::op("foundry debug animal <tag:word>", 2).executes(|host, source, cmd| debug_animal(host, source, word(cmd, "tag").unwrap_or_default())),
        Command::op("foundry debug raid tonight", 2).executes(|host, source, _| raid_tonight(host, source)),
        Command::op("foundry debug raid now <amount:integer(1,80)>", 2).executes(|host, source, cmd| raid_now(host, source, int(cmd, "amount"))),
        Command::op("foundry debug raid state", 2).executes(|host, source, _| raid_state(host, source)),
        Command::op("foundry debug trade buy <item:word> <target:integer(0,9999)>", 2).executes(|host, source, cmd| debug_trade(host, source, cmd, true)),
        Command::op("foundry debug trade sell <item:word> <target:integer(0,9999)>", 2).executes(|host, source, cmd| debug_trade(host, source, cmd, false)),
        Command::op("foundry debug raider <culture:word>", 2).executes(|host, source, cmd| debug_raider(host, source, word(cmd, "culture"), None, None)),
        Command::op("foundry debug raider <culture:word> <role:word>", 2).executes(|host, source, cmd| debug_raider(host, source, word(cmd, "culture"), word(cmd, "role"), None)),
        Command::op("foundry debug raider <culture:word> <role:word> <tier:integer(0,5)>", 2).executes(|host, source, cmd| debug_raider(host, source, word(cmd, "culture"), word(cmd, "role"), int(cmd, "tier"))),
        Command::op("foundry debug temp clear", 2).executes(|host, source, _| {
            with_view(host, source, |camp, _| {
                camp.clear_temp_override();
                vec![tr!("message.foundry_settlements.debug_temp_cleared", "Forced temperatures cleared.")]
            })
        }),
        Command::op("foundry debug temp <colonist:word> <celsius:integer(-300,300)>", 2).executes(|host, source, cmd| debug_temp(host, source, cmd, None, false)),
        Command::op("foundry debug temp <colonist:word> <celsius:integer(-300,300)> <seconds:integer(1,86400)>", 2).executes(|host, source, cmd| debug_temp(host, source, cmd, int(cmd, "seconds").map(|s| s as u32), false)),
        Command::op("foundry debug temp at <where:block_pos> <celsius:integer(-300,300)>", 2).executes(|host, source, cmd| debug_temp(host, source, cmd, None, true)),
        Command::op("foundry debug temp at <where:block_pos> <celsius:integer(-300,300)> <seconds:integer(1,86400)>", 2).executes(|host, source, cmd| debug_temp(host, source, cmd, int(cmd, "seconds").map(|s| s as u32), true)),
        Command::op("foundry debug complete", 2).executes(|host, source, _| complete_order(host, source, None)),
        Command::op("foundry debug complete <order:integer(1,2147483647)>", 2).executes(|host, source, cmd| complete_order(host, source, int(cmd, "order").map(|i| i as u32))),
        Command::op("foundry debug colony <name:word>", 2).executes(|host, source, cmd| debug_colony(host, source, word(cmd, "name").unwrap_or("Other"))),
        Command::op("foundry debug pvpraid <rival:word> <guards:integer(1,8)>", 2).executes(|host, source, cmd| debug_pvpraid(host, source, word(cmd, "rival").unwrap_or("Other"), int(cmd, "guards").unwrap_or(1))),
        Command::op("foundry debug sites", 2).executes(|host, source, _| debug_sites(host, source)),
        Command::op("foundry debug press <button:word>", 2).executes(|host, source, cmd| debug_press(host, source, word(cmd, "button").unwrap_or_default(), 0)),
        Command::op("foundry debug press <button:word> <nth:integer(0,99)>", 2).executes(|host, source, cmd| {
            debug_press(host, source, word(cmd, "button").unwrap_or_default(), int(cmd, "nth").unwrap_or(0).max(0) as usize)
        }),
        // Ids keep `__` for `:`, as in `foundry machine`.
        Command::op("foundry debug pick <entry:word>", 2).executes(|host, source, cmd| {
            debug_pick(host, source, word(cmd, "entry").unwrap_or_default().replace("__", ":"))
        }),
        Command::op("foundry debug queue <topic:word>", 2).executes(|host, source, cmd| {
            let topic = word(cmd, "topic").unwrap_or_default().to_owned();
            let player = player_of(source)?.uuid();
            let mut refused = None;
            with_view(host, source, |camp, w| {
                use crate::core::research_tree as rt;
                let now = crate::core::World::time(w);
                match rt::ask(camp, w, player, &rt::Request::Queue(topic.clone()), now) {
                    Ok(()) => vec![tr!("message.foundry_settlements.debug_queued", "Queued %s.", topic)],
                    Err(e) => {
                        refused = Some(text(&e));
                        Vec::new()
                    }
                }
            })?;
            refused.map_or(Ok(1), fail)
        }),
        Command::op("foundry debug rename <zone:integer(1,2147483647)> <name:word>", 2).executes(|host, source, cmd| {
            let zone = int(cmd, "zone").unwrap_or(0).max(0) as u32;
            let name = word(cmd, "name").unwrap_or_default().to_owned();
            let viewer = player_of(source)?.uuid();
            with_camp(host, source, |host, camp| {
                let key = (format!("{:032x}", camp.owner), camp.name.clone());
                if !crate::core::zone_tool::rename_selected_zone(camp, viewer, &key, Some(zone), zone, &name) {
                    return fail(tr!("message.foundry_settlements.zone_rename_refused", "Could not rename the selected zone. Use a name of 1 to 48 characters."));
                }
                say(host, tr!("message.foundry_settlements.zone_renamed", "Zone renamed."));
                Ok(1)
            })
        }),
        Command::op("foundry debug answer <id:id> <choice:word>", 2).executes(|host, source, cmd| {
            let player = player_of(source)?;
            let kind = id(cmd, "id").map(|i| i.to_owned()).unwrap_or_default();
            if !super::colonist_requests::debug_answer(host, player, &kind, word(cmd, "choice").unwrap_or_default()) {
                return fail(tr!("message.foundry_settlements.ask_unknown", "No such request."));
            }
            say(host, tr!("message.foundry_settlements.animal_done", "Done."));
            Ok(1)
        }),
        Command::op("foundry debug bills", 2).executes(|host, source, _| {
            with_camp(host, source, |host, camp| {
                say(host, text(&crate::core::ui::butcher::bills_report(camp)));
                Ok(1)
            })
        }),
        Command::op("foundry debug", 2).executes(|host, _source, _| {
            // Diagnostics for tests: the last menu clicks and tool moves the server saw.
            let mut lines: Vec<String> = super::citizens::NOTES.lock().map(|n| n.clone()).unwrap_or_default();
            lines.extend(super::state::traces(40));
            super::state::with_state(|s| {
                for c in &s.camps {
                    lines.extend(c.rt.fails.iter().cloned());
                }
            });
            if lines.is_empty() {
                say(host, lit("(nothing recorded)"));
            }
            for l in lines {
                say(host, lit(l));
            }
            Ok(1)
        }),
        Command::op("foundry visit", 2).executes(|host, source, _| {
            with_camp(host, source, |host, camp| {
                if camp.visitor.is_some() {
                    return fail(tr!("message.foundry_settlements.traveller_here", "A traveller is already here."));
                }
                // Due at the next tick.
                camp.rt.visit_now = true;
                say(host, tr!("message.foundry_settlements.traveller_coming", "A traveller is on the way to %s.", camp.name));
                Ok(1)
            })
        }),
        Command::new("foundry info <colonist:word>").executes(|host, source, cmd| {
            let name = word(cmd, "colonist").unwrap_or_default().to_owned();
            with_view(host, source, |camp, w| match camp.by_name(&name) {
                Some(id) => sheet(camp, w, id),
                None => vec![tr!("message.foundry_settlements.no_colonist", "No colonist named %s.", name)],
            })
        }),
        Command::new("foundry memorials").executes(|host, source, _| {
            let mut lines = Vec::new();
            with_camp(host, source, |host, camp| {
                for m in &camp.memorials {
                    let who = m.profession.map_or_else(|| tr!("message.foundry_settlements.colonist_word", "colonist"), |w| text(&w.title_line()));
                    let remembered = if m.remembered.is_empty() { lit("") } else { tr!("message.foundry_settlements.memorial_remembered", ": %s", m.remembered.join("; ")) };
                    lines.push(trx!(
                        "message.foundry_settlements.memorial_row",
                        "%s (level %s %s) died of %s at %s %s %s%s",
                        lit(m.name.clone()),
                        lit(m.level.to_string()),
                        who,
                        if host.entity_type_dimensions(&m.cause).is_some() {
                            super::lang::entity(&m.cause)
                        } else {
                            crate::core::people::cause_line(&m.cause).map_or_else(|| lit(short(&m.cause)), |l| text(&l))
                        },
                        lit(m.at[0].to_string()),
                        lit(m.at[1].to_string()),
                        lit(m.at[2].to_string()),
                        remembered
                    ));
                }
                if lines.is_empty() {
                    lines.push(tr!("message.foundry_settlements.no_memorials", "Nobody has died. Long may it last."));
                }
                Ok(1)
            })?;
            for l in lines {
                say(host, l);
            }
            if let Ok(player) = player_of(source) {
                super::screens::open(host, player, Screen::Memorials).map_err(Box::new)?;
            }
            Ok(1)
        }),
        Command::new("foundry gift <colonist:word>").executes(|host, source, cmd| {
            let player = player_of(source)?;
            let name = word(cmd, "colonist").unwrap_or_default().to_owned();
            let Some(level) = host.level(DIMENSION) else { return fail(tr!("message.foundry_settlements.no_overworld", "The overworld isn't loaded.")) };
            let pb = player.body(&*host);
            let me = pb.and_then(|b| b.entity().position(&*host)).ok_or_else(|| Box::new(tr!("message.foundry_settlements.where_are_you", "Where are you?")))?;
            let (id, uuid) = with_state(|state| {
                let i = camp_of(state, player.uuid(), Some(me))?;
                let id = state.camps[i].by_name(&name)?;
                Some((id, state.camps[i].colonists[state.camps[i].index(id)?].uuid))
            })
            .ok_or_else(|| Box::new(tr!("message.foundry_settlements.no_colonist", "No colonist named %s.", name)))?;
            let them = level.entity_by_uuid(&*host, EntityUuid(uuid)).and_then(|e| e.position(&*host)).ok_or_else(|| Box::new(tr!("message.foundry_settlements.not_here", "%s isn't here.", name)))?;
            let d2 = (0..3).map(|k| (me[k] - them[k]).powi(2)).sum::<f64>();
            if d2 > 36.0 {
                return fail(tr!("message.foundry_settlements.gift_stand_next", "Stand next to %s to give them something.", name));
            }
            let living = pb.and_then(|b| host.living(b.entity())).ok_or_else(|| Box::new(tr!("message.foundry_settlements.cant_give", "You can't give anything.")))?;
            let held = living.with_hand_item(&*host, Hand::Main, |v| v.project()).flatten().ok_or_else(|| Box::new(tr!("message.foundry_settlements.gift_hold", "Hold what you want to give.")))?;
            let item = held.item().id(&*host).unwrap_or_default().to_owned();
            let count = held.count();
            let resource = ItemResource::of(&held);
            let now = level.game_time(&*host).unwrap_or(0).max(0) as u64;
            let accepted = with_state(|state| {
                let Some(i) = camp_of(state, player.uuid(), Some(me)) else { return None };
                let cargo = state.cargo.entry(uuid).or_default();
                if cargo.inv_free(&*host, &resource) < count {
                    return Some(false);
                }
                let mut staged = super::state::Cargo { stacks: cargo.stacks.clone(), ..Default::default() };
                if staged.inv_add(&*host, &held) != count {
                    return Some(false);
                }
                if !matches!(living.set_hand_item(host, Hand::Main, None), Ok(true)) {
                    return None;
                }
                cargo.stacks = staged.stacks;
                state.camps[i].gifted(id, player.uuid(), &item, now);
                state.dirty = true;
                Some(true)
            });
            match accepted {
                Some(true) => {}
                Some(false) => return fail(tr!("status.foundry_settlements.no_storage_space", "No storage space.")),
                None => return fail(tr!("message.foundry_settlements.cant_give", "You can't give anything.")),
            }
            say(host, tr!("message.foundry_settlements.gift_taken", "%s gratefully takes %s %s.", name, count, short(&item)));
            Ok(1)
        }),
        // RC2 traders and RC3 events.
        Command::new("foundry trade").executes(|host, source, _| {
            let player = player_of(source)?;
            let at = player.body(&*host).and_then(|b| b.entity().position(&*host));
            let seen = with_state(|s| {
                let c = &s.camps[camp_of(s, player.uuid(), at)?];
                Some((c.trade.caravan.as_ref().map(|c| c.uuid), c.trade.guests.iter().any(|g| g.role.hire_fee().is_some()), c.airship_overhead()))
            });
            let Some((leader, hirelings, airship)) = seen else { return fail(tr!("message.foundry_settlements.no_camp", "You have no camp.")) };
            if airship {
                return fail(tr!("message.foundry_settlements.airship_no_radio", "A sky-merchant can only be reached by a powered Signal Console."));
            }
            if leader.is_none() && !hirelings {
                return fail(tr!("message.foundry_settlements.nobody_to_trade", "No trader or hireling is at the camp."));
            }
            if let (Some(uuid), Some(me), Some(level)) = (leader, at, host.level(DIMENSION)) {
                let there = level.entity_by_uuid(&*host, EntityUuid(uuid)).and_then(|e| e.position(&*host));
                if there.is_some_and(|p| (0..3).map(|k| (me[k] - p[k]).powi(2)).sum::<f64>() > 144.0) {
                    return fail(tr!("message.foundry_settlements.walk_to_trader", "Walk up to the trader first."));
                }
            }
            super::screens::open(host, player, Screen::Trade).map_err(Box::new)?;
            Ok(1)
        }),
        Command::new("foundry hire").executes(|host, source, _| {
            let Some(level) = host.level(DIMENSION) else { return fail(tr!("message.foundry_settlements.no_overworld", "The overworld isn't loaded.")) };
            let now = level.game_time(&*host).unwrap_or(0).max(0) as u64;
            with_camp(host, source, |_, camp| {
                let hire = camp
                    .trade
                    .guests
                    .iter()
                    .filter_map(|g| g.role.hire_fee().map(|fee| (g, if crate::core::events::stay_done(g, now) { 0 } else { fee })))
                    .min_by_key(|(_, pay)| *pay)
                    .map(|(g, _)| g.uuid);
                let Some(uuid) = hire else { return fail(tr!("message.foundry_settlements.no_hireling", "Nobody here is looking for work.")) };
                camp.trade_act(&crate::core::traders::Act::Hire(uuid), false, now);
                Ok(1)
            })
        }),
        Command::op("foundry caravan", 2).executes(|host, source, _| {
            with_camp(host, source, |host, camp| {
                if camp.trade.caravan.is_some() {
                    return fail(tr!("message.foundry_settlements.caravan_here", "A caravan is already here."));
                }
                let kind = crate::core::traders::Kind::Bulk;
                camp.rt.trade.force_caravan = Some(kind);
                say(host, tr!("message.foundry_settlements.caravan_coming", "A %s caravan is on its way to %s.", kind.key(), camp.name));
                Ok(1)
            })
        }),
        Command::op("foundry caravan <kind:word>", 2).executes(|host, source, cmd| {
            let Some(kind) = word(cmd, "kind").and_then(crate::core::traders::Kind::parse) else {
                return fail(tr!("message.foundry_settlements.caravan_kinds", "Caravans: bulk, combat, exotic, slaver."));
            };
            with_camp(host, source, |host, camp| {
                if camp.trade.caravan.is_some() {
                    return fail(tr!("message.foundry_settlements.caravan_here", "A caravan is already here."));
                }
                camp.rt.trade.force_caravan = Some(kind);
                say(host, tr!("message.foundry_settlements.caravan_coming", "A %s caravan is on its way to %s.", kind.key(), camp.name));
                Ok(1)
            })
        }),
        Command::new("foundry request list").executes(|host, source, _| {
            let reg = super::colonist_requests::get(&*host);
            let now = overworld_time(host);
            with_camp(host, source, |host, camp| {
                say(host, tr!("message.foundry_settlements.ask_list_header", "Request kinds (%s), open now: %s, promises: %s", reg.len(), camp.asks.open.len(), camp.asks.promises.len()));
                for def in reg.all() {
                    let state = if camp.asks.is_open(&def.id) {
                        tr!("message.foundry_settlements.ask_list_open", "  %s — open", def.id)
                    } else if camp.asks.never.contains(&def.id) {
                        tr!("message.foundry_settlements.ask_list_never", "  %s — refused for good", def.id)
                    } else if crate::core::colonist_requests::run::eligible(camp, &reg, now).iter().any(|d| d.id == def.id) {
                        tr!("message.foundry_settlements.ask_list_ready", "  %s — ready", def.id)
                    } else {
                        tr!("message.foundry_settlements.ask_list_waiting", "  %s — waiting for its reason", def.id)
                    };
                    say(host, state);
                }
                Ok(1)
            })
        }),
        Command::op("foundry request fire <id:id>", 2).executes(|host, source, cmd| {
            let Some(raw_id) = id(cmd, "id") else {
                return fail(tr!("message.foundry_settlements.ask_unknown", "No such request."));
            };
            let reg = super::colonist_requests::get(&*host);
            let now = overworld_time(host);
            let raw_id = raw_id.to_owned();
            with_camp(host, source, |host, camp| match crate::core::colonist_requests::run::fire(camp, &reg, &raw_id, now) {
                Ok(_) => {
                    say(host, tr!("message.foundry_settlements.ask_fired", "The %s request is open: /foundry menu asks.", raw_id));
                    Ok(1)
                }
                Err(err) => fail(super::colonist_requests::error_text(&err)),
            })
        }),
        Command::new("foundry event list").executes(|host, source, _| {
            let reg = super::events::get(&*host);
            let now = overworld_time(host);
            with_camp(host, source, |host, camp| {
                say(host, tr!("message.foundry_settlements.event_list_header", "Registered events (%s):", reg.len()));
                say(host, super::lang::text(&camp.calendar(now).report()));
                for def in reg.all() {
                    let left = camp.event_cooldown_left(def, now);
                    if left == 0 && !camp.event_ground_ok(def, now) {
                        say(host, tr!("message.foundry_settlements.event_list_waiting", "  %s [%s] — waiting for its season, biome or blocks", def.id, def.category.key()));
                    } else if left == 0 {
                        say(host, tr!("message.foundry_settlements.event_list_ready", "  %s [%s] — ready", def.id, def.category.key()));
                    } else {
                        let hours = left.div_ceil(1_000);
                        say(host, tr!("message.foundry_settlements.event_list_cooldown", "  %s [%s] — cooldown %sh", def.id, def.category.key(), hours));
                    }
                }
                Ok(1)
            })
        }),
        Command::op("foundry event fire <id:id>", 2).executes(|host, source, cmd| {
            let Some(raw_id) = id(cmd, "id") else {
                return fail(tr!("message.foundry_settlements.event_unknown", "Unknown event: %s.", ""));
            };
            let reg = super::events::get(&*host);
            let Some(def) = reg.get(raw_id) else {
                return fail(tr!("message.foundry_settlements.event_unknown", "Unknown event: %s.", raw_id));
            };
            let id = def.id.clone();
            with_camp(host, source, |host, camp| {
                camp.rt.trade.force_event_id = Some((id.clone(), None));
                say(host, tr!("message.foundry_settlements.event_coming", "The %s event starts at the next pass.", id));
                Ok(1)
            })
        }),
        Command::op("foundry event fire <id:id> here", 2).executes(|host, source, cmd| {
            let player = player_of(source)?;
            let Some(p) = player.body(&*host).and_then(|b| b.entity().position(&*host)) else {
                return fail(tr!("message.foundry_settlements.only_player", "Only a player can run this."));
            };
            let here = [p[0].floor() as i32, p[1].floor() as i32, p[2].floor() as i32];
            let Some(raw_id) = id(cmd, "id") else {
                return fail(tr!("message.foundry_settlements.event_unknown", "Unknown event: %s.", ""));
            };
            let reg = super::events::get(&*host);
            let Some(def) = reg.get(raw_id) else {
                return fail(tr!("message.foundry_settlements.event_unknown", "Unknown event: %s.", raw_id));
            };
            let id = def.id.clone();
            with_camp(host, source, |host, camp| {
                camp.rt.trade.force_event_id = Some((id.clone(), Some(here)));
                say(host, tr!("message.foundry_settlements.event_coming_here", "The %s event starts here at the next pass.", id));
                Ok(1)
            })
        }),
        Command::op("foundry event next", 2).executes(|host, source, _| {
            let now = overworld_time(host);
            let reg = super::events::get(&*host);
            with_camp(host, source, |host, camp| {
                if !camp.event_settings().enabled {
                    say(host, tr!("message.foundry_settlements.event_next_disabled", "Random events are disabled."));
                    return Ok(1);
                }
                camp.rt.trade.event_registry = Some(std::sync::Arc::clone(&reg));
                match camp.next_planned_event(now) {
                    Some((id, cat, at)) => {
                        let hours = at.saturating_sub(now).div_ceil(1_000);
                        say(host, tr!("message.foundry_settlements.event_next", "Next planned event: %s [%s] in ~%sh.", id, cat.key(), hours));
                    }
                    None => say(host, tr!("message.foundry_settlements.event_next_none", "No eligible random event is planned.")),
                }
                Ok(1)
            })
        }),
        Command::op("foundry event <kind:word>", 2).executes(|host, source, cmd| {
            if word(cmd, "kind").is_some_and(|k| k.eq_ignore_ascii_case("infestation")) {
                return super::infest::cmd_event(host, source);
            }
            let Some(target) = word(cmd, "kind").and_then(crate::core::events::Kind::parse_command) else {
                return fail(tr!("message.foundry_settlements.event_kinds", "Events: wanderer, refugee, crash, visitor, rampage, insanity, migration, sniffer, undead."));
            };
            match target {
                crate::core::events::EventTarget::Recruit(kind) => with_camp(host, source, |host, camp| {
                    camp.rt.trade.force_event = Some(kind);
                    say(host, tr!("message.foundry_settlements.event_coming", "The %s event starts at the next pass.", kind.key()));
                    Ok(1)
                }),
                crate::core::events::EventTarget::Mob(kind) => super::mobs::commands::force_event(host, source, kind),
            }
        }),
        // FACTIONS-EVO F2 (begin): gifts, calls and stripping.
        Command::op("foundry gift <faction:word> <silver:integer(1,100000)>", 2).executes(|host, source, cmd| {
            let name = word(cmd, "faction").unwrap_or_default().to_owned();
            let n = int(cmd, "silver").unwrap_or(1).max(1) as u32;
            let now = overworld_time(host);
            let answer = with_view(host, source, move |camp, w| {
                let Some((id, fname)) = camp.factions.find(&name).map(|f| (f.id, f.name.clone())) else {
                    return vec![tr!("message.foundry_settlements.faction_unknown", "No faction named %s.", name)];
                };
                match camp.send_gift(w, id, n, now) {
                    Ok(points) => vec![trx!("message.foundry_settlements.gift_sent", "%s took your gift: %s goodwill.", lit(fname), text(&crate::core::line::signed(&format!("{points:+.1}"))))],
                    Err(why) => vec![text(&why)],
                }
            });
            with_state(|state| state.dirty = true);
            answer
        }),
        Command::op("foundry call <faction:word>", 2).executes(|host, source, cmd| {
            let name = word(cmd, "faction").unwrap_or_default().to_owned();
            let now = overworld_time(host);
            with_camp(host, source, |host, camp| {
                let Some((id, fname)) = camp.factions.find(&name).map(|f| (f.id, f.name.clone())) else {
                    return fail(tr!("message.foundry_settlements.faction_unknown", "No faction named %s.", name));
                };
                camp.call_caravan(id, now).map_err(|why| Box::new(text(&why)))?;
                say(host, tr!("message.foundry_settlements.call_sent", "%s will send a caravan within a day.", fname));
                Ok(1)
            })
        }),
        Command::op("foundry member strip", 2).executes(|host, source, _| {
            let player = player_of(source)?;
            let at = player.body(&*host).and_then(|b| b.entity().position(&*host)).map_or([0, 64, 0], |p| [p[0].floor() as i32, p[1].floor() as i32, p[2].floor() as i32]);
            let uuid = player.uuid();
            let now = overworld_time(host);
            let mut done = None;
            let answer = with_view(host, source, |camp, w| {
                let stripped = camp.downed_member_near(w, at, STRIP_REACH).and_then(|who| camp.strip_member(w, who, now));
                let Some((name, faction)) = stripped else {
                    return vec![tr!("message.foundry_settlements.strip_no_member", "No downed faction member with clothes is near you.")];
                };
                done = Some((camp.center, faction));
                vec![tr!("message.foundry_settlements.member_stripped", "Stripped %s.", name)]
            });
            if let Some((home, faction)) = done {
                with_state(|state| {
                    crate::core::goodwill::stripped_elsewhere(&mut state.camps, uuid, home, faction, now);
                    state.dirty = true;
                });
            }
            answer
        }),
        // FACTIONS-EVO F2 (end)
        Command::new("foundry survivor <mode:word>").executes(|host, source, cmd| {
            let capture = match word(cmd, "mode").unwrap_or_default().to_ascii_lowercase().as_str() {
                "capture" => true,
                "rescue" => false,
                "release" => {
                    return with_camp(host, source, |host, camp| {
                        let n = camp.send_home();
                        if n == 0 {
                            return fail(tr!("message.foundry_settlements.nobody_to_release", "No refugee or survivor is here to send home."));
                        }
                        say(host, tr!("message.foundry_settlements.release_set", "They will go home once safe and healed: %s.", n));
                        Ok(n as i32)
                    });
                }
                _ => return fail(tr!("message.foundry_settlements.survivor_modes", "Survivors: capture, rescue or release.")),
            };
            with_camp(host, source, |host, camp| {
                let n = camp.set_survivor_capture(capture);
                if n == 0 {
                    return fail(tr!("message.foundry_settlements.no_survivor", "No downed survivor lies near the camp."));
                }
                say(host, if capture {
                    tr!("message.foundry_settlements.survivor_set_cell", "Downed survivors will be taken to a cell.")
                } else {
                    tr!("message.foundry_settlements.survivor_set_bed", "Downed survivors will be carried to a bed.")
                });
                Ok(n as i32)
            })
        }),
        Command::new("foundry guests").executes(|host, source, _| {
            with_camp(host, source, |host, camp| {
                if let Some(c) = camp.trade.caravan.as_ref() {
                    let sender = camp.factions.get(c.faction);
                    say(host, text(&c.list_line(sender)));
                }
                for g in &camp.trade.guests {
                    say(host, trx!("message.foundry_settlements.guests_row", "%s: %s", lit(g.name.clone()), lit(format!("{:?}", g.role))));
                }
                if let Some(v) = camp.visitor.as_ref() {
                    say(host, trx!("message.foundry_settlements.guests_row", "%s: %s", lit(v.name.clone()), lit(format!("Traveller, asks {} {}", v.count, crate::core::short(&v.wants).replace('_', " ")))));
                }
                Ok(camp.trade.guests.len() as i32 + i32::from(camp.visitor.is_some()))
            })
        }),
        Command::new("foundry sculpt <colonist:word> <size:word> <material:word>").executes(|host, source, cmd| {
            let name = word(cmd, "colonist").unwrap_or_default().to_owned();
            let Some(size) = word(cmd, "size").and_then(Size::parse) else {
                return fail(tr!("message.foundry_settlements.sculpt_size", "Size: small, large or grand."));
            };
            let Some(mat) = word(cmd, "material").and_then(crate::core::sculpture_materials::resolve) else {
                return fail(tr!("message.foundry_settlements.sculpt_material", "Material: wood, stone, metal, or any wood/stone/ore type."));
            };
            with_camp(host, source, |host, camp| {
                // `camp` as the name: a sculpture of the colony's best-known deed.
                let about = if name.eq_ignore_ascii_case("camp") { None } else { Some(colonist(camp, &name)?) };
                let id = crate::core::sculpture::order_sculpture_material(camp, about, size, &mat.id).map_err(|l| Box::new(super::lang::text(&l)))?;
                say(host, tr!("message.foundry_settlements.sculpt_ordered", "Sculpture #%s ordered: %s %s. A sculptor's table and Art workers will carve it.", id, size.name(), mat.label.as_str()));
                Ok(1)
            })
        }),
        // BN1: order prosthetics and bionics at the fabrication bench (a negative count takes them off).
        Command::op("foundry fabricate", 2).executes(|host, source, _| {
            with_camp(host, source, |host, camp| {
                for b in &camp.fabrication.bills {
                    let made = crate::core::fabrication::product(&b.item).map_or(b.item.as_str(), |d| d.shown());
                    say(host, trx!("message.foundry_settlements.fabricate_row", "%s x%s", Text::translate(item_key(made), vec![]), lit(b.left.to_string())));
                }
                say(host, tr!("message.foundry_settlements.fabricate_head", "%s pieces on order, %s benches in reach.", camp.fabrication.total(), camp.rt.benches.len()));
                if let Some(line) = camp.bench_room_gap() {
                    say(host, super::lang::text(&line));
                }
                Ok(camp.fabrication.total() as i32)
            })
        }),
        Command::op("foundry fabricate <item:word>", 2).executes(|host, source, cmd| fabricate(host, source, word(cmd, "item").unwrap_or_default().to_owned(), 1)),
        Command::op("foundry fabricate <item:word> <count:integer(-16,16)>", 2).executes(|host, source, cmd| fabricate(host, source, word(cmd, "item").unwrap_or_default().to_owned(), int(cmd, "count").unwrap_or(1) as i32)),
        Command::new("foundry sculptures").executes(|host, source, _| {
            with_camp(host, source, |host, camp| {
                for p in &camp.studio.placed {
                    say(host, trx!(
                        "message.foundry_settlements.sculpture_row",
                        "%s at %s %s %s: %s (beauty %s)",
                        text(&p.title()),
                        lit(p.pos[0].to_string()),
                        lit(p.pos[1].to_string()),
                        lit(p.pos[2].to_string()),
                        text(&p.description()),
                        text(&crate::core::line::signed(&p.beauty.to_string()))
                    ));
                }
                say(host, tr!("message.foundry_settlements.sculpture_head", "%s sculptures stand, %s waiting.", camp.studio.placed.len(), camp.studio.orders.len()));
                Ok(camp.studio.placed.len() as i32)
            })
        }),
        // M1-work-orders
        Command::new("foundry orders").executes(|host, source, _| {
            with_view(host, source, |camp, w| {
                let mut live = crate::core::screens::Live::default();
                for o in camp.orders.iter().filter(|o| !o.done) {
                    let (placed, total) = camp.order_progress(o, &*w);
                    live.orders.push((o.id, placed, total));
                }
                crate::core::work_orders_ui::lines(camp, &live).iter().map(text).collect()
            })
        }),
        Command::new("foundry order <id:integer(1,1000000)> <action:word> [value:integer(-9,99)]").executes(|host, source, cmd| {
            let id = int(cmd, "id").unwrap_or(0) as u32;
            let action = word(cmd, "action").unwrap_or_default().to_ascii_lowercase();
            let value = int(cmd, "value");
            let uuid = player_of(source)?.uuid();
            with_camp(host, source, |host, camp| {
                if !camp.can(uuid, crate::core::permissions::Action::ManageHuts) {
                    return fail(tr!("message.foundry_settlements.no_manage_huts", "Your rank may not manage huts."));
                }
                match (action.as_str(), value) {
                    ("priority", Some(n)) => match camp.set_priority(id, n) {
                        Ok(p) => {
                            say(host, tr!("message.foundry_settlements.order_priority_set", "Order #%s: priority %s.", id, p));
                            Ok(p)
                        }
                        Err(e) => fail_s(e),
                    },
                    ("priority", None) => fail(tr!("message.foundry_settlements.order_priority_value", "Give the priority: /foundry order <id> priority <-9..99>.")),
                    ("cancel", _) => {
                        if camp.cancel_by_player(id) {
                            say(host, tr!("message.foundry_settlements.order_cancelled", "Order #%s cancelled; the blocks already placed stay.", id));
                            Ok(1)
                        } else {
                            fail(tr!("message.foundry_settlements.no_order", "No order #%s.", id))
                        }
                    }
                    _ => fail(tr!("message.foundry_settlements.order_actions", "Actions: priority <n> or cancel.")),
                }
            })
        }),
        // KIDNAP (begin)
        Command::new("foundry captives").executes(|host, source, _| {
            let uuid = player_of(source)?.uuid();
            with_camp(host, source, |host, camp| {
                if !camp.can(uuid, Action::AccessHuts) {
                    return fail(tr!("message.foundry_settlements.no_access_huts", "Your rank may not access huts."));
                }
                for l in crate::core::captivity::known_lines(camp) {
                    say(host, text(&l));
                }
                Ok(camp.kidnapped.len() as i32)
            })
        }),
        Command::new("foundry captive compass <name:word>").executes(|host, source, cmd| {
            let player = player_of(source)?;
            let uuid = player.uuid();
            let name = word(cmd, "name").unwrap_or_default().to_owned();
            let mut found: Option<(crate::core::markers::MapMarker, crate::core::Pos)> = None;
            with_camp(host, source, |_, camp| {
                if !camp.can(uuid, Action::ManageHuts) {
                    return fail(tr!("message.foundry_settlements.no_manage_huts", "Your rank may not manage huts."));
                }
                let Some(marker) = crate::core::markers::find_revealed_marker(camp, &name) else {
                    return fail(tr!("error.foundry_settlements.captive_no_outpost", "No known camp for %s.", name));
                };
                found = Some((marker, camp.hall.unwrap_or(camp.center)));
                Ok(1)
            })?;
            let (marker, origin) = found.expect("set by with_camp");
            if !super::markers::give_compass(host, player, &marker) {
                return fail(tr!("error.foundry_settlements.inventory_full", "No free inventory slot for the compass."));
            }
            say(host, text(&crate::core::markers::location_line(origin, &marker)));
            Ok(1)
        }),
        Command::new("foundry captive letter <name:word>").executes(|host, source, cmd| {
            let player = player_of(source)?;
            let uuid = player.uuid();
            let name = word(cmd, "name").unwrap_or_default().to_owned();
            let mut found: Option<((u128, String), u32)> = None;
            with_camp(host, source, |_, camp| {
                if !camp.can(uuid, Action::AccessHuts) {
                    return fail(tr!("message.foundry_settlements.no_access_huts", "Your rank may not access huts."));
                }
                let Some(idx) = crate::core::captivity::find_record(camp, &name) else {
                    return fail(tr!("error.foundry_settlements.ransom_unknown", "No captive named %s.", name));
                };
                if !crate::core::rumour::has_letter(&camp.kidnapped[idx]) {
                    return fail(tr!("error.foundry_settlements.captive_no_outpost", "No known camp for %s.", name));
                }
                let record_id = camp.kidnapped[idx].info.record_id;
                crate::core::rumour::open_letter(camp, record_id);
                found = Some(((camp.owner, camp.name.clone()), record_id));
                Ok(1)
            })?;
            with_state(|state| state.dirty = true);
            let (camp_key, record_id) = found.expect("set by with_camp");
            super::screens::open_in(host, player, camp_key, Screen::Letter(record_id))
                .map_err(Box::new)?;
            Ok(1)
        }),
        Command::op("foundry captive take <colonist:word> <faction:integer(0,8)>", 2).executes(|host, source, cmd| {
            let name = word(cmd, "colonist").unwrap_or_default().to_owned();
            let faction = int(cmd, "faction").unwrap_or(6).clamp(0, 8) as u8;
            let now = overworld_time(host);
            let answer = with_view(host, source, move |camp, w| {
                let Some(id) = named(camp, &name).or_else(|| named(camp, &name.replace('_', " "))) else {
                    return vec![tr!("message.foundry_settlements.no_colonist_in", "No colonist named %s in %s.", name, camp.name.clone())];
                };
                match crate::core::captivity::take_colonist(camp, w, id, faction, now) {
                    Ok(line) | Err(line) => vec![text(&line)],
                }
            });
            with_state(|state| state.dirty = true);
            answer
        }),
        Command::op("foundry captive truth", 2).executes(|host, source, _| {
            with_camp(host, source, |host, camp| {
                for l in crate::core::captivity::truth_lines(camp) {
                    say(host, text(&l));
                }
                Ok(camp.kidnapped.len() as i32)
            })
        }),
        Command::op("foundry captive age <name:word> <hours:integer(1,10000)>", 2).executes(|host, source, cmd| {
            use crate::core::World;
            let name = word(cmd, "name").unwrap_or_default().to_owned();
            let hours = int(cmd, "hours").unwrap_or(1).max(1) as u32;
            let now = overworld_time(host);
            let answer = with_view(host, source, move |camp, w| {
                let seed = w.world_seed();
                match crate::core::captivity::age_record(camp, &name, hours, seed, now) {
                    Ok(line) | Err(line) => vec![text(&line)],
                }
            });
            with_state(|state| state.dirty = true);
            answer
        }),
        Command::op("foundry captive fate <name:word> <what:word>", 2).executes(|host, source, cmd| {
            let name = word(cmd, "name").unwrap_or_default().to_owned();
            let what = word(cmd, "what").unwrap_or_default().to_owned();
            let now = overworld_time(host);
            let answer = with_view(host, source, move |camp, w| match crate::core::captivity::set_fate(camp, w, &name, &what, now) {
                Ok(line) | Err(line) => vec![text(&line)],
            });
            with_state(|state| state.dirty = true);
            answer
        }),
        Command::op("foundry captive demand <name:word>", 2).executes(|host, source, cmd| {
            let name = word(cmd, "name").unwrap_or_default().to_owned();
            let answer = with_camp(host, source, |host, camp| match crate::core::ransom::force_demand(camp, &name) {
                Ok(line) => {
                    say(host, text(&line));
                    Ok(1)
                }
                Err(line) => fail(text(&line)),
            });
            with_state(|state| state.dirty = true);
            answer
        }),
        Command::op("foundry captive reveal <name:word>", 2).executes(|host, source, cmd| {
            let name = word(cmd, "name").unwrap_or_default().to_owned();
            let answer = with_view(host, source, move |camp, w| match crate::core::prison_camp::reveal_by_name(camp, w, &name) {
                Ok((_, line)) | Err(line) => vec![text(&line)],
            });
            with_state(|state| state.dirty = true);
            answer
        }),
        Command::op("foundry captive rumour <name:word>", 2).executes(|host, source, cmd| {
            let name = word(cmd, "name").unwrap_or_default().to_owned();
            let answer = with_camp(host, source, |host, camp| match crate::core::rumour::force_rumour(camp, &name) {
                Ok(line) => {
                    say(host, text(&line));
                    Ok(1)
                }
                Err(line) => fail(text(&line)),
            });
            with_state(|state| state.dirty = true);
            answer
        }),
        Command::op("foundry captive sleeper <name:word> <value:integer(0,1)>", 2).executes(|host, source, cmd| {
            let name = word(cmd, "name").unwrap_or_default().to_owned();
            let value = int(cmd, "value").unwrap_or(0) != 0;
            let answer = with_camp(host, source, |host, camp| match crate::core::rumour::force_sleeper(camp, &name, value) {
                Ok(line) => {
                    say(host, text(&line));
                    Ok(1)
                }
                Err(line) => fail(text(&line)),
            });
            with_state(|state| state.dirty = true);
            answer
        }),
        Command::new("foundry party").executes(|host, source, _| party(host, source)),
        Command::op("foundry wed <a:word> <b:word>", 2).executes(|host, source, cmd| social_pair(host, source, cmd, false)),
        Command::op("foundry brawl <a:word> <b:word>", 2).executes(|host, source, cmd| social_pair(host, source, cmd, true)),
        Command::op("foundry kin <a:word> <b:word> <tie:word>", 2).executes(|host, source, cmd| {
            let a = word(cmd, "a").unwrap_or_default().to_owned();
            let b = word(cmd, "b").unwrap_or_default().to_owned();
            let tie = word(cmd, "tie").unwrap_or_default().to_owned();
            let answer = with_camp(host, source, |host, camp| match crate::core::kinship::set_tie_by_name(camp, &a, &b, &tie) {
                Ok(line) => {
                    say(host, text(&line));
                    Ok(1)
                }
                Err(line) => fail(text(&line)),
            });
            with_state(|state| state.dirty = true);
            answer
        }),
        Command::new("foundry quest").executes(|host, source, _| quest_commands::run(host, source, quest_commands::Order::List)),
        Command::new("foundry quest accept <name:word>").executes(|host, source, cmd| quest_commands::run(host, source, quest_commands::Order::Accept(word(cmd, "name").unwrap_or_default()))),
        Command::new("foundry quest decline <quest:integer(1,2147483647)>").executes(|host, source, cmd| quest_commands::run(host, source, quest_commands::Order::Decline(number(cmd, "quest")))),
        Command::new("foundry quest send <quest:integer(1,2147483647)> <colonist:word>").executes(|host, source, cmd| {
            quest_commands::run(host, source, quest_commands::Order::Send { id: number(cmd, "quest"), who: word(cmd, "colonist").unwrap_or_default() })
        }),
        Command::new("foundry quest claim <quest:integer(1,2147483647)> <reward:integer(1,3)>").executes(|host, source, cmd| {
            quest_commands::run(host, source, quest_commands::Order::Claim { id: number(cmd, "quest"), choice: number(cmd, "reward") })
        }),
        Command::op("foundry quest offer <kind:word>", 2).executes(|host, source, cmd| quest_commands::run(host, source, quest_commands::Order::Offer(word(cmd, "kind").unwrap_or_default()))),
        Command::op("foundry captive stranger", 2).executes(|host, source, _| {
            let now = overworld_time(host);
            let answer = with_view(host, source, move |camp, w| match crate::core::captive_quests::force_stranger(camp, w, now) {
                Ok(line) | Err(line) => vec![text(&line)],
            });
            with_state(|state| state.dirty = true);
            answer
        }),
        Command::op("foundry birth", 2).executes(|host, source, _| {
            let now = overworld_time(host);
            let answer = with_view(host, source, move |camp, w| match crate::core::births::force_birth(camp, w, now) {
                Ok(line) | Err(line) => vec![text(&line)],
            });
            with_state(|state| state.dirty = true);
            answer
        }),
        // KIDNAP (end)
        Command::op("foundry passion <name:word> <skill:word> <level:word>", 2).executes(|host, source, cmd| {
            let name = word(cmd, "name").unwrap_or_default().to_owned();
            let skill = word(cmd, "skill").unwrap_or_default().to_owned();
            let level = word(cmd, "level").unwrap_or_default().to_owned();
            let answer = with_camp(host, source, |host, camp| match crate::core::passions::set_by_name(camp, &name, &skill, &level) {
                Ok(line) => {
                    say(host, text(&line));
                    Ok(1)
                }
                Err(line) => fail(text(&line)),
            });
            with_state(|state| state.dirty = true);
            answer
        }),
    ]
}

#[cfg(test)]
mod potion_command_tests {
    use super::parse_uuid;

    #[test]
    fn parses_canonical_uuid_and_rejects_malformed_values() {
        assert_eq!(
            parse_uuid("00112233-4455-6677-8899-aabbccddeeff"),
            Some(0x00112233445566778899aabbccddeeff)
        );
        for invalid in [
            "",
            "00112233445566778899aabbccddeeff",
            "00112233-4455-6677-8899-aabbccddeefg",
            "00112233-4455-6677-8899-aabbccddeef",
            "00112233_4455-6677-8899-aabbccddeeff",
        ] {
            assert_eq!(parse_uuid(invalid), None, "accepted {invalid:?}");
        }
    }
}

#[cfg(test)]
mod debug_colony_tests {
    use super::*;

    #[test]
    fn an_animal_of_a_player_is_printed_whole() {
        use crate::core::animals::{AnimalData, MasterRef, Owner};
        let big = u128::MAX - 7;
        let data = AnimalData { owner: Some(Owner::Player(big)), master: Some(MasterRef::Player(big)), pack_key: big, ..Default::default() };
        let json = animal_json(&data).unwrap();
        assert_eq!(json.matches(&big.to_string()).count(), 3);
        assert_eq!(::serde_json::from_str::<AnimalData>(&json).unwrap(), data);
    }

    #[test]
    fn a_paused_world_founds_nothing_until_it_is_open_again() {
        let mut state = State::default();
        crate::engine::state::set_paused_for_test(true);
        assert!(found_camp(&mut state, 1, "Ann", "Mine", [0, 64, 0]).is_err());
        assert!(found_camp(&mut state, FOREIGN_OWNER, "", "Other", [400, 64, 0]).is_err());
        assert!(state.camps.is_empty() && !state.dirty);
        crate::engine::state::set_paused_for_test(false);
        assert!(found_camp(&mut state, 1, "Ann", "Mine", [0, 64, 0]).is_ok());
    }

    #[test]
    fn a_debug_colony_is_not_the_callers_and_keeps_the_distance_rule() {
        let mut state = State::default();
        assert!(found_camp(&mut state, FOREIGN_OWNER, "", "Other", [0, 64, 0]).is_ok());
        assert!(!Claim::of(&state.camps[0]).admits(1));
        assert!(found_camp(&mut state, 1, "Ann", "Mine", [40, 64, 0]).is_err());
        assert!(found_camp(&mut state, 1, "Ann", "Mine", [400, 64, 0]).is_ok());
        assert_eq!(state.camps[1].owner_name, "Ann", "the chronicle names who leads it");
    }

    #[test]
    fn body_set_via_camp_view_marks_state_dirty() {
        use crate::core::body::{Kind, Side, State as PartState};
        use crate::core::body_debug::Want;
        use crate::core::{BlockView, ColonistId, Counts, Face, Pos, Reason, Vec3, World};

        struct DummyWorld;
        impl World for DummyWorld {
            fn time(&self) -> u64 { 0 }
            fn is_night(&self) -> bool { false }
            fn colonist_pos(&self, _: ColonistId) -> Option<Vec3> { None }
            fn walk_to(&mut self, _: ColonistId, _: Pos, _: f64) {}
            fn stop(&mut self, _: ColonistId) {}
            fn block(&self, _: Pos) -> BlockView { BlockView::Air }
            fn container(&self, _: Pos) -> Option<Counts> { None }
            fn cargo(&self, _: ColonistId) -> Counts { Counts::new() }
            fn take(&mut self, _: ColonistId, _: Pos, _: Face, _: &str, _: u32) -> Result<u32, Reason> { Err(Reason::NoStation) }
            fn put(&mut self, _: ColonistId, _: Pos, _: Face, _: &str, _: u32) -> Result<u32, Reason> { Err(Reason::NoStation) }
            fn place(&mut self, _: ColonistId, _: Pos, _: &str, _: Option<f32>, _: &[(String, String)]) -> Result<(), Reason> { Err(Reason::NoStation) }
            fn harvest(&mut self, _: ColonistId, _: Pos) -> Result<(), Reason> { Err(Reason::NoStation) }
            fn use_on(&mut self, _: ColonistId, _: Pos, _: &str) -> Result<(), Reason> { Err(Reason::NoStation) }
            fn eat(&mut self, _: ColonistId, _: &str) -> Result<u32, Reason> { Err(Reason::NoFood) }
            fn sleep(&mut self, _: ColonistId, _: Option<Pos>) -> Result<(), Reason> { Ok(()) }
        }

        let mut state = State::default();
        assert!(found_camp(&mut state, 1, "Ann", "Mine", [0, 64, 0]).is_ok());
        assert!(state.camps[0].recruit(101, "Ada", 0).is_some());
        state.dirty = false;
        let res = mutate_camp_view(&mut state, 0, |camp, _| {
            let mut w = DummyWorld;
            camp.debug_set_part(0, &mut w, Kind::Leg, Some(Side::Left), Want::Missing, 0)
        });
        assert_eq!(res, Ok(1));
        assert!(state.dirty);
        let leg = state.camps[0].colonists[0].body.find(Kind::Leg, Side::Left).unwrap();
        assert_eq!(state.camps[0].colonists[0].body.parts[leg].state, PartState::Missing);
    }
}

#[cfg(test)]
mod kidnap_k11_command_tests {
    /// Parses every `Command::new("...")` and `Command::op("...", level)` in shipped `commands.rs`
    /// (skipping `#[cfg(test)]` items and `//` comment lines), returning `(usage, op_level)`.
    fn registered_commands() -> Vec<(String, Option<u32>)> {
        let mut shipped = include_str!("commands.rs").to_owned();
        while let Some(at) = shipped.find("#[cfg(test)]") {
            let after = at + "#[cfg(test)]".len();
            let end = match shipped[after..].find(['{', ';']).map(|i| after + i) {
                None => shipped.len(),
                Some(i) if shipped.as_bytes()[i] == b';' => i + 1,
                Some(i) => {
                    let mut depth = 0usize;
                    let mut end = shipped.len();
                    for (j, b) in shipped.bytes().enumerate().skip(i) {
                        match b {
                            b'{' => depth += 1,
                            b'}' => {
                                depth -= 1;
                                if depth == 0 {
                                    end = j + 1;
                                    break;
                                }
                            }
                            _ => {}
                        }
                    }
                    end
                }
            };
            shipped.replace_range(at..end, "");
        }
        let mut out = Vec::new();
        for line in shipped.lines() {
            let trimmed = line.trim_start();
            if trimmed.starts_with("//") {
                continue;
            }
            for (needle, is_op) in [("Command::new(\"", false), ("Command::op(\"", true)] {
                let mut rest = trimmed;
                while let Some(at) = rest.find(needle) {
                    let after = &rest[at + needle.len()..];
                    let Some(end) = after.find('"') else { break };
                    let usage = after[..end].to_owned();
                    let op = if is_op {
                        let tail = after[end + 1..].trim_start().strip_prefix(',').unwrap_or("").trim_start();
                        let digits: String = tail.chars().take_while(|c| c.is_ascii_digit()).collect();
                        Some(digits.parse::<u32>().unwrap_or(0))
                    } else {
                        None
                    };
                    out.push((usage, op));
                    rest = &after[end + 1..];
                }
            }
        }
        out
    }

    #[test]
    fn no_usage_has_two_optionals() {
        let cmds = registered_commands();
        assert!(cmds.len() > 80, "command scanner found only {} commands", cmds.len());
        for (usage, _) in &cmds {
            let optionals = usage.matches('[').count();
            assert!(
                optionals <= 1,
                "command usage has {optionals} optional arguments (max 1): {usage}"
            );
            let is_kidnap = usage == "foundry captives"
                || usage.starts_with("foundry captive ")
                || usage.starts_with("foundry ransom ")
                || usage.starts_with("foundry quest ")
                || usage.starts_with("foundry kin ")
                || usage == "foundry birth";
            if is_kidnap {
                assert_eq!(
                    optionals, 0,
                    "KIDNAP command usage must not use optional arguments: {usage}"
                );
            }
        }
    }

    // A word argument ends at a colon, so a command that wants a namespaced item must take an id.
    #[test]
    fn commands_that_need_a_namespaced_item_take_an_id() {
        let cmds = registered_commands();
        for wanted in ["foundry smelt <item:id> <count:integer(0,4096)>", "foundry craft <answer:word> <item:id>", "foundry craft keep <item:id> <count:integer(0,100000)>"] {
            assert!(cmds.iter().any(|(usage, _)| usage == wanted), "{wanted}");
        }
    }

    #[test]
    fn pack_proof_commands_are_registered_for_ops() {
        let cmds = registered_commands();
        for wanted in ["foundry debug pack <colonist:word>", "foundry debug fillpack <colonist:word>", "foundry debug fillpack <colonist:word> <item:word> <room:integer(1,63)>"] {
            assert!(cmds.iter().any(|(usage, op)| usage == wanted && op.is_some_and(|lvl| lvl >= 2)), "{wanted}");
        }
    }

    #[test]
    fn debug_commands_need_op() {
        let cmds = registered_commands();
        for (usage, op) in &cmds {
            if usage == "foundry debug" || usage.starts_with("foundry debug ") {
                assert!(
                    op.is_some_and(|lvl| lvl >= 2),
                    "debug command must require op >= 2: {usage} (got {op:?})"
                );
            }
        }

        let kidnap_debug = [
            "foundry captive take <colonist:word> <faction:integer(0,8)>",
            "foundry captive truth",
            "foundry captive age <name:word> <hours:integer(1,10000)>",
            "foundry captive fate <name:word> <what:word>",
            "foundry captive demand <name:word>",
            "foundry captive reveal <name:word>",
            "foundry captive rumour <name:word>",
            "foundry captive sleeper <name:word> <value:integer(0,1)>",
            "foundry captive stranger",
            "foundry kin <a:word> <b:word> <tie:word>",
            "foundry birth",
        ];
        for expected in kidnap_debug {
            let found = cmds.iter().find(|(u, _)| u == expected);
            assert!(
                matches!(found, Some((_, Some(lvl))) if *lvl >= 2),
                "KIDNAP debug command must be registered with op >= 2: {expected} (found {found:?})"
            );
        }

        let kidnap_player = [
            "foundry captives",
            "foundry ransom pay <name:word>",
            "foundry ransom demand <name:word> <silver:word>",
            "foundry quest accept <name:word>",
            "foundry captive compass <name:word>",
            "foundry captive letter <name:word>",
        ];
        for expected in kidnap_player {
            let found = cmds.iter().find(|(u, _)| u == expected);
            assert!(
                matches!(found, Some((_, None))),
                "KIDNAP player command must be registered as non-op: {expected} (found {found:?})"
            );
        }
    }

    #[test]
    fn recipes_stats_requires_operator_level_two() {
        let command = registered_commands()
            .into_iter()
            .find(|(usage, _)| usage == "foundry recipes stats");
        assert_eq!(command.map(|(_, op)| op), Some(Some(2)));
    }

    #[test]
    fn order_place_takes_vanilla_and_modded_item_ids_on_all_three_forms() {
        use mod_api::{CommandArgument, CommandArgumentValue, CommandInvocation, DimensionKey, Identifier};
        let commands = registered_commands();
        let forms: Vec<&str> = commands.iter().map(|(usage, _)| usage.as_str()).filter(|usage| usage.starts_with("foundry order place ")).collect();
        assert_eq!(forms, ["foundry order place <item:id>", "foundry order place <item:id> <from:block_pos>", "foundry order place <item:id> <from:block_pos> <to:block_pos>"]);
        for item in ["minecraft:cobblestone", "mcwfences:oak_picket_fence"] {
            let value = CommandArgumentValue::Id(Identifier::parse(item).unwrap());
            let cmd = CommandInvocation::new(Vec::new(), vec![CommandArgument::new("item".into(), value)], DimensionKey::OVERWORLD, [0.0; 3], [0.0; 2]);
            assert_eq!(super::order_item(&cmd), item);
        }
    }

    #[test]
    fn machine_commands_require_operator_level_two() {
        let commands = registered_commands();
        for usage in ["foundry machine run <recipe:id> <runs:integer(1,64)>", "foundry machine cancel <run:integer(1,2147483647)>"] {
            let op = commands.iter().find(|(u, _)| u == usage).map(|(_, op)| *op);
            assert_eq!(op, Some(Some(2)), "{usage}");
        }
    }

    #[test]
    fn passion_command_requires_operator_level_two() {
        let command = registered_commands()
            .into_iter()
            .find(|(usage, _)| usage == "foundry passion <name:word> <skill:word> <level:word>");
        assert_eq!(command.map(|(_, op)| op), Some(Some(2)));
    }

    #[test]
    fn queue_snapshot_is_opt_in_and_operator_only() {
        assert!(!super::queue_snapshot_enabled(None));
        assert!(!super::queue_snapshot_enabled(Some("true")));
        assert!(super::queue_snapshot_enabled(Some("1")));
        assert!(super::snapshot_in_session(r#"{"session":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"}"#, "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa").is_some());
        assert!(super::snapshot_in_session(r#"{"session":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"}"#, "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb").is_none());
        for command in ["foundry debug queue_snapshot_request <id:integer(1,1000000)> <session:word>", "foundry debug queue_snapshot <request:integer(1,2147483647)> <session:word>"] {
            assert!(registered_commands().iter().any(|(usage, level)| usage == command && *level == Some(2)));
        }
    }
}
