//! The town hall block (MineColonies' hut block, `tools/import_huts.py`) and colony claims
//! (`core::claims`).
//!
//! - Placing a town hall founds a colony there (four colonists arrive, as MineColonies' first
//!   citizens do), or gives the player's colony on that land its town hall. Where it may not stand
//!   (another colony's land, too close to one, a second hall) the placement is cancelled and the
//!   player keeps the block.
//! - Using it opens the town hall's book.
//! - Breaking it leaves the colony standing without a hall until a new one is placed on its land.
//! - Only a colony's owner and the players it let in break or place blocks on its land. The crew's
//!   own fake player always may (it builds for the colony).
//!
//! Protection hooks also fire inside the crew's actions, while the camps are borrowed: they read a
//! copy of the claims (`refresh`), never the camps.

use super::state::{Deferred, try_with_state};
use super::{DIMENSION, FAKE_UUID};
use crate::core::Pos;
use crate::core::camp::Camp;
use crate::core::claims::{self, Claim, Founding};
use crate::core::permissions::Action;
use crate::{tr, trx};
use mod_api::*;
use std::cell::RefCell;
use std::sync::{Mutex, OnceLock};

pub const TOWN_HALL: &str = "foundry_settlements:town_hall";
/// Colonists who arrive with a new colony (MineColonies' `initialCitizenAmount`).
const FIRST_COLONISTS: usize = 4;

static KEY: OnceLock<BlockKey> = OnceLock::new();
static CLAIMS: Mutex<Vec<Claim>> = Mutex::new(Vec::new());

#[cfg(test)]
mod crew_claim_tests {
    use super::*;

    #[test]
    fn crew_edits_require_a_live_colony_and_target_permission() {
        let own = Camp::new(1, "Own", [0, 64, 0]);
        let foreign = Camp::new(2, "Foreign", [400, 64, 0]);
        let claims = vec![Claim::of(&own), Claim::of(&foreign)];
        let crew = Some((own.owner, own.name.clone()));
        for action in [Action::PlaceBlocks, Action::BreakBlocks] {
            assert!(crew_may_edit_in(&claims, crew.as_ref(), own.center, action));
            assert!(crew_may_edit_in(&claims, crew.as_ref(), [800, 64, 0], action));
            assert!(!crew_may_edit_in(&claims, crew.as_ref(), foreign.center, action));
            assert!(!crew_may_edit_in(&claims, None, own.center, action));
            assert!(!crew_may_edit_in(&[], crew.as_ref(), [800, 64, 0], action));
        }
    }

    #[test]
    fn fake_player_scope_restores_after_nesting_and_unwind() {
        let pos = [0, 64, 0];
        assert!(may_with(FAKE_UUID, pos, Action::BreakBlocks, || false));
        let result = std::panic::catch_unwind(|| with_crew_edit(|| {
            assert!(!may_with(FAKE_UUID, pos, Action::BreakBlocks, || false));
            with_crew_edit(|| assert!(!may_with(FAKE_UUID, pos, Action::PlaceBlocks, || false)));
            panic!("exercise unwind restoration");
        }));
        assert!(result.is_err());
        assert!(may_with(FAKE_UUID, pos, Action::BreakBlocks, || false));
    }
}

thread_local! {
    static CREW_CAMP: RefCell<Option<(u128, String)>> = const { RefCell::new(None) };
    static CREW_EDIT: RefCell<bool> = const { RefCell::new(false) };
}

struct Restore<T: 'static> {
    slot: &'static std::thread::LocalKey<RefCell<T>>,
    previous: Option<T>,
}

impl<T> Drop for Restore<T> {
    fn drop(&mut self) {
        self.slot.with(|slot| *slot.borrow_mut() = self.previous.take().unwrap());
    }
}

fn scoped<T, R>(slot: &'static std::thread::LocalKey<RefCell<T>>, value: T, f: impl FnOnce() -> R) -> R {
    let previous = slot.with(|slot| slot.replace(value));
    let _restore = Restore { slot, previous: Some(previous) };
    f()
}

pub(super) fn with_crew_camp<R>(owner: u128, name: String, f: impl FnOnce() -> R) -> R {
    scoped(&CREW_CAMP, Some((owner, name)), f)
}

pub(super) fn with_crew_edit<R>(f: impl FnOnce() -> R) -> R {
    scoped(&CREW_EDIT, true, f)
}

fn crew_may_edit_in(claims: &[Claim], crew: Option<&(u128, String)>, pos: Pos, action: Action) -> bool {
    let Some((owner, name)) = crew else { return false };
    if !claims.iter().any(|claim| claim.owner == *owner && claim.name == *name) {
        return false;
    }
    claims::claimed_by(claims, pos).is_none_or(|i| claims[i].can(*owner, action))
}

pub(super) fn crew_may_edit(pos: Pos, action: Action) -> bool {
    CREW_CAMP.with(|crew| {
        let claims = CLAIMS.lock().unwrap_or_else(|e| e.into_inner());
        crew_may_edit_in(&claims, crew.borrow().as_ref(), pos, action)
    })
}

pub fn register(r: &mut dyn Registrar) {
    let key = r.block_key(TOWN_HALL);
    let _ = KEY.set(key);
    r.block_part(key, TownHallPart);
}

/// The claims protection reads, refreshed whenever camps are founded, lose or get a hall, or load.
pub fn refresh(camps: &[Camp]) {
    let list: Vec<Claim> = camps.iter().map(Claim::of).collect();
    if let Ok(mut c) = CLAIMS.lock() {
        *c = list;
    }
    // FIRE-F2: the managed ground the fire hooks read.
    super::fire::refresh(camps);
}

/// The owner and name of the colony whose claim holds `p`.
pub(crate) fn claim_at(p: crate::core::Pos) -> Option<(u128, String)> {
    let claims = CLAIMS.lock().unwrap_or_else(|e| e.into_inner());
    claims::claimed_by(&claims, p).map(|i| (claims[i].owner, claims[i].name.clone()))
}

/// Whether `p` is on the land of a colony other than the one whose claim centre is `own` (raid spawns).
pub fn foreign_claim(p: crate::core::Pos, own: crate::core::Pos) -> bool {
    CLAIMS.lock().is_ok_and(|c| c.iter().any(|c| c.heart() != own && c.holds(p)))
}

/// Whether a claim's research bonuses differ from the snapshot (research finished since): refreshed then.
pub(crate) fn refresh_if_bonuses_changed(camps: &[Camp]) {
    let changed = {
        let c = CLAIMS.lock().unwrap_or_else(|e| e.into_inner());
        use crate::core::research_effects::{DropKind, drop_permille};
        c.len() != camps.len() || c.iter().zip(camps).any(|(old, camp)| old.farming != drop_permille(camp, DropKind::Crop) || old.ores != drop_permille(camp, DropKind::Ore))
    };
    if changed {
        refresh(camps);
    }
}

/// The `block_drops` hook: research (FARMING, MORE_ORES) adds items to what a crew or an allowed player harvests
/// on a colony's land. Added as clones of what the break already dropped, so each keeps its own kind and motion.
pub fn block_drops(level: &dyn LevelHost, event: &mut BlockDropsEvent<'_>) -> Flow {
    let Some(block) = level.state_block(event.state) else { return Flow::Continue };
    let pos = [event.pos.x, event.pos.y, event.pos.z];
    let permille = drop_bonus_core(event.breaker, pos, block);
    if permille == 0 {
        return Flow::Continue;
    }
    for i in 0..event.drops.len() {
        let Some(mut drop) = event.drops.get(i).and_then(|d| d.to_item_drop()) else { continue };
        let extra = crate::core::research_effects::extra_items(drop.stack.count(), permille, crate::core::research_effects::roll_at(pos, i as u64));
        if extra == 0 {
            continue;
        }
        if drop.stack.set_count(drop.stack.count() + extra).is_ok() {
            let _ = event.drops.replace(i, drop);
        }
    }
    Flow::Continue
}

/// The extra drops (thousandths) a break of `block` at `pos` by `breaker` gets: only on claimed land, by the
/// camp's crew or a player allowed to break there. Reads the claims copy only (no state lock), so it holds
/// inside host calls made under the state's lock.
pub(crate) fn drop_bonus_core(breaker: Option<u128>, pos: Pos, block: &str) -> u32 {
    let Some(kind) = crate::core::research_effects::drop_kind(block) else { return 0 };
    let c = CLAIMS.lock().unwrap_or_else(|e| e.into_inner());
    claims::claimed_by(&c, pos).map_or(0, |i| c[i].drop_bonus(breaker, FAKE_UUID, kind))
}

fn is_hall(state: BlockState) -> bool {
    KEY.get() == Some(&state.block())
}

fn text(line: &crate::core::Line) -> Text {
    super::lang::text(line)
}

/// Whether `player` is an operator that bypasses colony permissions: a permission level of at least
/// `op_bypass_level` AND creative mode (MineColonies asks for both).
pub(super) fn op_bypass(host: &dyn ServerHost, player: u128) -> bool {
    let Some(p) = host.player(player) else { return false };
    let level = p.permission_level(host).unwrap_or(0);
    let creative = p.game_mode(host) == Some(GameMode::Creative);
    bypass_core(i32::from(level), creative)
}

/// The state half of [`op_bypass`]. This runs inside protection hooks, which the game also fires inside host calls
/// made under the state's lock: held, nobody bypasses (the plain rank check decides).
pub(crate) fn bypass_core(level: i32, creative: bool) -> bool {
    try_with_state(|s| crate::core::permissions::op_bypasses(level, s.rules.op_bypass_level, creative)).unwrap_or(false)
}

/// May `player` do `action` at `pos`? Unclaimed land, a rank of the colony that has the action, an
/// operator past the bypass level, or the crew. The server decides; a client is never trusted.
fn may(host: &dyn ServerHost, player: u128, pos: Pos, action: Action) -> bool {
    may_with(player, pos, action, || op_bypass(host, player))
}

/// [`may`] with the operator bypass supplied. The decision never waits for the camps' state, so it holds inside
/// host calls made under its lock too: the claims copy is a lock of its own (nothing calls the host while it is
/// held, so a blocking lock can't hang), and a held state only withholds the bypass (fail closed).
pub(crate) fn may_with(player: u128, pos: Pos, action: Action, bypass: impl FnOnce() -> bool) -> bool {
    if player == FAKE_UUID {
        return if CREW_EDIT.with(|edit| *edit.borrow()) { crew_may_edit(pos, action) } else { true };
    }
    let c = CLAIMS.lock().unwrap_or_else(|e| e.into_inner());
    let Some(i) = claims::claimed_by(&c, pos) else { return true };
    if c[i].can(player, action) {
        return true;
    }
    let (perms, owner) = (c[i].perms.clone(), c[i].owner);
    drop(c);
    perms.can_with_bypass(player, owner, action, bypass())
}

/// What the founding pre-check of a town hall at `pos` says.
pub(crate) enum FoundingCheck {
    Ok,
    Refused(crate::core::Line),
    /// The state is held: no verdict is possible, so the placement is refused.
    Busy,
}

pub(crate) fn founding_check(uuid: u128, pos: Pos) -> FoundingCheck {
    let Some(rules) = try_with_state(|s| s.rules.clone()) else { return FoundingCheck::Busy };
    let c = CLAIMS.lock().unwrap_or_else(|e| e.into_inner());
    match claims::founding(&c, uuid, pos, &rules) {
        Ok(_) => FoundingCheck::Ok,
        Err(why) => FoundingCheck::Refused(why),
    }
}

/// Like [`may`], but the land must be a colony's (hut blocks only stand on one).
fn may_on_claim(host: &dyn ServerHost, player: u128, pos: Pos, action: Action) -> bool {
    on_claim(pos) && may(host, player, pos, action)
}

/// The claim holding `pos`, by its place in the refreshed list.
pub(crate) fn claim_of(pos: Pos) -> Option<usize> {
    claims::claimed_by(&CLAIMS.lock().unwrap_or_else(|e| e.into_inner()), pos)
}

/// Whether `pos` is on a colony's land.
pub(crate) fn on_claim(pos: Pos) -> bool {
    claims::claimed_by(&CLAIMS.lock().unwrap_or_else(|e| e.into_inner()), pos).is_some()
}

fn refuse(host: &mut dyn ServerHost, player: u128, why: Text) {
    if let Some(p) = host.player(player) {
        let _ = p.tell(host, why);
    }
}

/// REPAIR-RP2: whether `player` is one of the colony's own whose land `pos` is.
pub(crate) fn member(player: u128, pos: Pos) -> bool {
    let c = CLAIMS.lock().unwrap_or_else(|e| e.into_inner());
    claims::claimed_by(&c, pos).is_some_and(|i| c[i].perms.is_member(player, c[i].owner))
}

/// Whose land `pos` is, for the refusal.
fn owner_name(pos: Pos) -> String {
    let c = CLAIMS.lock().unwrap_or_else(|e| e.into_inner());
    claims::claimed_by(&c, pos).map(|i| c[i].name.clone()).unwrap_or_default()
}

/// A player places a block: refused on another colony's land, and a town hall where it may not stand.
/// A refusal sends the player's held stacks again: their client already took the item as it predicted.
pub fn entity_place(host: &mut dyn ServerHost, event: &mut EntityPlaceEvent) -> Flow {
    let flow = place_decision(host, event);
    if matches!(flow, Flow::Cancel) {
        if let Some(uuid) = event.placer.and_then(|p| p.uuid(host)).filter(|u| *u != FAKE_UUID) {
            super::resync::refused(uuid);
        }
    }
    flow
}

/// Told when something needs a colony while the save can't be read.
pub(crate) fn paused_message() -> Text {
    tr!("message.foundry_settlements.colonies_paused", "Colonies are paused: this world's colony save can't be read.")
}

/// Whether a player's town hall or hut block is refused (the block and the item stay as they were).
pub(crate) fn placement_paused(player: u128, colony_block: bool) -> bool {
    player != FAKE_UUID && colony_block && super::state::paused()
}

fn place_decision(host: &mut dyn ServerHost, event: &mut EntityPlaceEvent) -> Flow {
    let Some(placer) = event.placer else { return Flow::Continue };
    if super::kind_of(host, placer) != "minecraft:player" {
        return Flow::Continue;
    }
    let Some(uuid) = placer.uuid(host) else { return Flow::Continue };
    let pos = [event.pos.x, event.pos.y, event.pos.z];
    if placement_paused(uuid, is_hall(event.state) || super::huts::building_of(event.state).is_some()) {
        refuse(host, uuid, paused_message());
        return Flow::Cancel;
    }
    // A big bed covers more than the clicked cell.
    let cells = super::big_beds::cells_of_state(&*host, event.state, pos).unwrap_or_else(|| vec![pos]);
    if let Some(&cell) = cells.iter().find(|&&cell| !may(host, uuid, cell, Action::PlaceBlocks)) {
        refuse(host, uuid, tr!("message.foundry_settlements.claimed_place", "This land belongs to %s.", owner_name(cell)));
        return Flow::Cancel;
    }
    if uuid != FAKE_UUID && super::huts::building_of(event.state).is_some() {
        let ok = may_on_claim(host, uuid, pos, Action::PlaceHuts);
        if !ok {
            refuse(host, uuid, super::huts::off_land());
            return Flow::Cancel;
        }
    }
    // REPAIR-RP2: a town hall back on its own ghost founds nothing.
    if is_hall(event.state) && uuid != FAKE_UUID && !super::damage::on_hall_ghost(uuid, pos) {
        let level = host.player(uuid).and_then(|p| p.level(&*host));
        if level.is_none() || level != host.level(DIMENSION) {
            refuse(host, uuid, tr!("message.foundry_settlements.found_overworld_only", "Camps can only be founded in the overworld for now."));
            return Flow::Cancel;
        }
        match founding_check(uuid, pos) {
            FoundingCheck::Ok => {}
            FoundingCheck::Refused(why) => {
                refuse(host, uuid, trx!("message.foundry_settlements.hall_refused", "The town hall can't stand here: %s.", text(&why)));
                return Flow::Cancel;
            }
            // The rules can't be read inside a host call under the state's lock: the veto can't wait, so it refuses.
            FoundingCheck::Busy => {
                refuse(host, uuid, tr!("message.foundry_settlements.hall_busy", "Try placing the town hall again in a moment."));
                return Flow::Cancel;
            }
        }
    }
    Flow::Continue
}

/// A player right-clicks a block (server, before the block's and the item's own use): inside a colony's
/// claim, refused to a rank without RIGHTCLICK_BLOCK. Huts and the town hall keep their own
/// ACCESS_HUTS / ownership check; containers are held by [`container_opened`].
pub fn right_click(host: &mut dyn ServerHost, event: &mut RightClickBlockEvent<'_>) -> Flow {
    let uuid = event.click.player;
    if uuid == FAKE_UUID {
        return Flow::Continue;
    }
    let pos = event.click.pos;
    let Some(level) = host.player(uuid).and_then(|p| p.level(&*host)) else { return Flow::Continue };
    let hut_or_hall = level.block_state(&*host, pos).is_some_and(|s| is_hall(s) || super::huts::building_of(s).is_some());
    for action in crate::core::permissions::click_requires(hut_or_hall) {
        if !may(host, uuid, pos, *action) {
            refuse(host, uuid, tr!("message.foundry_settlements.perm_rightclick", "Your rank in %s may not use blocks here.", owner_name(pos)));
            *event.cancellation_result = InteractionResult::Fail;
            super::resync::refused(uuid);
            return Flow::Cancel;
        }
    }
    Flow::Continue
}

/// One of the game's menus is about to open for a player (every route: right-click, a guest's click,
/// the hopper-minecart and chest-boat opens, the ender chest): a container menu on a block inside a
/// colony's claim needs OPEN_CONTAINER, or nothing opens.
pub fn container_opened(host: &mut dyn ServerHost, event: &mut ContainerOpenedEvent<'_>) -> Flow {
    // Menus with no block (a villager, a mount, a vehicle's chest, the ender chest) have no claim to ask.
    let Some(pos) = event.pos else { return Flow::Continue };
    if event.player == FAKE_UUID || !crate::core::permissions::is_container_menu(event.kind) {
        return Flow::Continue;
    }
    if may(host, event.player, pos, Action::OpenContainer) {
        return Flow::Continue;
    }
    refuse(host, event.player, tr!("message.foundry_settlements.perm_open_container", "Your rank in %s may not open containers.", owner_name(pos)));
    Flow::Cancel
}

/// A player breaks a block: refused on another colony's land; a colony's own town hall leaves it
/// without one.
pub fn break_block(host: &mut dyn ServerHost, event: &mut BreakBlockEvent<'_>) -> Flow {
    let Some(player) = host.players().acting_player() else { return Flow::Continue };
    let uuid = player.uuid();
    if uuid == FAKE_UUID {
        return if may(host, uuid, event.pos, Action::BreakBlocks) { Flow::Continue } else { Flow::Cancel };
    }
    if !may(host, uuid, event.pos, Action::BreakBlocks) {
        refuse(host, uuid, tr!("message.foundry_settlements.claimed_break", "This land belongs to %s.", owner_name(event.pos)));
        return Flow::Cancel;
    }
    if super::huts::building_of(event.state).is_some() {
        if !may(host, uuid, event.pos, Action::BreakHuts) {
            refuse(host, uuid, tr!("message.foundry_settlements.perm_break_huts", "Your rank in %s may not break huts.", owner_name(event.pos)));
            return Flow::Cancel;
        }
        super::huts::broken(host, uuid, event.pos);
    }
    if is_hall(event.state) {
        // FACTIONS-EVO S2
        if owner_name(event.pos).is_empty() && !super::state::paused() {
            if let Some(level) = host.player(uuid).and_then(|p| p.level(&*host)) {
                super::discovery::resolve_hall(&*host, level, event.pos);
            }
            // FACTIONS-EVO S3: breaking an inhabited faction colony's town hall ruins it.
            super::faction_npcs::hall_broken(uuid, event.pos);
        }
        hall_broken(host, uuid, event.pos);
    }
    Flow::Continue
}

/// The colony whose town hall stood at `pos` stands without one (applied next tick when the state is held).
pub fn hall_broken(host: &mut dyn ServerHost, player: u128, pos: Pos) {
    let Some(name) = hall_broken_core(player, pos) else { return };
    if let Some(name) = name {
        refuse(host, player, tr!("message.foundry_settlements.hall_broken", "%s has no town hall now; place one on its land to restore it.", name));
    }
}

/// The state half of [`hall_broken`]: the colony's name, or `None` when the state is held and the work was deferred.
pub(crate) fn hall_broken_core(player: u128, pos: Pos) -> Option<Option<String>> {
    let done = try_with_state(|s| {
        let camp = s.camps.iter_mut().find(|c| c.hall == Some(pos))?;
        camp.hall = None;
        let name = camp.name.clone();
        refresh(&s.camps);
        s.dirty = true;
        Some(name)
    });
    if done.is_none() {
        super::state::defer(Deferred::HallBroken { player, pos });
    }
    done
}

/// Founds a colony at the town hall `pos` for `uuid`, or gives the player's colony there its hall,
/// telling the player how it went.
pub(crate) fn found(host: &mut dyn ServerHost, uuid: u128, level: LevelRef, pos: Pos) {
    let _ = found_named(host, uuid, level, pos, None);
}

/// Like [`found`], with an optional preset colony name (used by W1-abandoned's Reactivate screen).
pub(crate) fn found_named(host: &mut dyn ServerHost, uuid: u128, level: LevelRef, pos: Pos, preset_name: Option<String>) -> bool {
    if super::state::paused() {
        refuse(host, uuid, paused_message());
        return false;
    }
    let player_name = host.players().profile_by_uuid(uuid).map(|p| p.name.to_owned()).unwrap_or_else(|| "Settler".to_owned());
    let Some(founded) = try_with_state(|s| {
        // REPAIR-RP2
        if let Some(name) = super::damage::restore_hall(&mut s.camps, uuid, pos) {
            refresh(&s.camps);
            s.dirty = true;
            return Ok((name, false));
        }
        let list: Vec<Claim> = s.camps.iter().map(Claim::of).collect();
        let result = match claims::founding(&list, uuid, pos, &s.rules) {
            Ok(Founding::Hall(i)) => {
                s.camps[i].hall = Some(pos);
                if s.camps[i].owner == uuid && s.camps[i].owner_name.is_empty() {
                    s.camps[i].owner_name = player_name.clone();
                }
                Ok((s.camps[i].name.clone(), false))
            }
            Ok(Founding::New) => {
                let base = preset_name
                    .filter(|n| !n.trim().is_empty())
                    .unwrap_or_else(|| format!("{player_name}'s Colony"));
                let mut name = base.clone();
                let mut n = 2;
                while s.camps.iter().any(|c| c.owner == uuid && c.name.eq_ignore_ascii_case(&name)) {
                    name = format!("{base} {n}");
                    n += 1;
                }
                let mut camp = Camp::new(uuid, &name, pos);
                camp.owner_name = player_name.clone();
                camp.claim_radius = s.rules.initial_colony_size;
                camp.hall = Some(pos);
                s.camps.push(camp);
                Ok((name, true))
            }
            Err(why) => Err(why),
        };
        if result.is_ok() {
            refresh(&s.camps);
            s.dirty = true;
        }
        result
    }) else {
        // Placed inside a host call made under the state's lock: founded at the start of the next tick.
        super::state::defer(Deferred::HallPlaced { player: uuid, level, pos });
        return false;
    };
    match founded {
        Ok((name, true)) => {
            // FACTIONS-EVO S2
            super::discovery::mark_claimed(&*host, pos);
            let at = [pos[0] as f64 + 0.5, pos[1] as f64, pos[2] as f64 + 1.5];
            let mut arrived = Vec::new();
            for _ in 0..FIRST_COLONISTS {
                match super::commands::recruit_one(host, level, uuid, at) {
                    Ok(n) => arrived.push(n),
                    Err(e) => {
                        log::warn!("foundry: a first colonist couldn't come: {e:?}");
                        break;
                    }
                }
            }
            refuse(host, uuid, tr!(
                "message.foundry_settlements.hall_founded",
                "Founded %s. Its land reaches %s chunks around the town hall. %s arrived. Use the town hall to open its book.",
                name,
                claims::CLAIM_RADIUS,
                arrived.join(", ")
            ));
            true
        }
        Ok((name, false)) => {
            refuse(host, uuid, tr!("message.foundry_settlements.hall_restored", "%s has its town hall again.", name));
            true
        }
        // Placed past the placement check (a race): the block stays, the colony unchanged.
        Err(why) => {
            refuse(host, uuid, trx!("message.foundry_settlements.hall_refused", "The town hall can't stand here: %s.", text(&why)));
            false
        }
    }
}

/// The state half of a use of the town hall: (a colony of the player's owns it, any colony does,
/// a fully abandoned colony does); `None` when held.
pub(crate) fn hall_core(player: u128, pos: Pos) -> Option<(bool, bool, bool)> {
    try_with_state(|s| {
        (
            s.camps.iter().any(|c| c.hall == Some(pos) && c.admits(player)),
            s.camps.iter().any(|c| c.hall == Some(pos)),
            s.camps.iter().any(|c| c.hall == Some(pos) && c.fully_abandoned),
        )
    })
}

/// The town hall block's part.
pub struct TownHallPart;

#[mod_api::sunrise_part]
impl BlockPart for TownHallPart {
    /// Placed: found the colony, or give the player's colony here its hall.
    fn set_placed_by(&self, host: &mut dyn ServerHost, event: &mut SetPlacedByEvent<'_>) {
        let Some(placer) = event.placer else { return };
        let Some(uuid) = placer.uuid(host) else { return };
        if uuid == FAKE_UUID || host.level(DIMENSION) != Some(event.level) {
            return;
        }
        found(host, uuid, event.level, event.pos);
    }

    /// Used: the town hall's book.
    fn use_without_item(&self, host: HostSide, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        match host {
            HostSide::Server(host) => {
                let player = event.click.player;
                if player == FAKE_UUID {
                    return Some(InteractionResult::Pass);
                }
                let Some(p) = host.player(player) else { return Some(InteractionResult::Pass) };
                if super::state::paused() {
                    let _ = p.tell(host, paused_message());
                    return Some(InteractionResult::Consume);
                }
                let pos = event.click.pos;
                let Some((ours, hall, fully_abandoned)) = hall_core(player, pos) else { return Some(InteractionResult::Pass) };
                if fully_abandoned {
                    // W1-abandoned: a fully abandoned colony's hall opens the Reactivate screen for take-over.
                    if let Err(e) = super::screens::open_reactivate(host, p, pos) {
                        let _ = p.tell(host, e);
                    }
                    return Some(InteractionResult::SuccessServer);
                }
                if !hall && owner_name(pos).is_empty() {
                    // W1-abandoned: an ownerless town hall (world-gen abandoned colony) opens the Reactivate screen.
                    let level = p.level(&*host);
                    if level.is_none() || level != host.level(DIMENSION) {
                        let _ = p.tell(host, tr!("message.foundry_settlements.found_overworld_only", "Camps can only be founded in the overworld for now."));
                        return Some(InteractionResult::Consume);
                    }
                    if let Some(level) = level {
                        // FACTIONS-EVO S2
                        if let Some(holder) = super::discovery::hall_inhabited_owner(&*host, level, pos) {
                            let _ = p.tell(host, tr!("message.foundry_settlements.hall_inhabited", "%s lives here.", holder));
                            return Some(InteractionResult::Consume);
                        }
                        if let Err(e) = super::screens::open_reactivate(host, p, pos) {
                            let _ = p.tell(host, e);
                        }
                    }
                    return Some(InteractionResult::SuccessServer);
                }
                if !ours {
                    let _ = p.tell(host, tr!("message.foundry_settlements.town_hall_not_yours", "This town hall belongs to %s.", owner_name(pos)));
                    return Some(InteractionResult::Consume);
                }
                if let Err(e) = super::screens::open(host, p, crate::core::screens::Screen::Camp) {
                    let _ = p.tell(host, e);
                }
                Some(InteractionResult::SuccessServer)
            }
            HostSide::Client(_) => Some(InteractionResult::Success),
        }
    }
}
