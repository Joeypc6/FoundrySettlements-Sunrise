//! Hut blocks (MineColonies' `blockhut*`, `tools/import_huts.py`), as in MineColonies:
//! - placed on the colony's land, a hut block orders its building's first level in the colony's style,
//!   around it and turned the way it faces (the building's own hut block sits at its anchor, so the
//!   placed block is already part of it); the plot keeps room for the later levels;
//! - placed elsewhere it is refused (the player keeps it: `resync` puts their client right);
//! - broken while its building is still only an order, the order is cancelled;
//! - used, it opens the hut window (`core::ui::hut`); a hut still being built, or a residence (which has
//!   no workplace), opens its colony's list of huts.

use super::buildings;
use super::state::{Deferred, try_with_state};
use super::FAKE_UUID;
use crate::core::Work;
use crate::core::blueprint::Blueprint;
use crate::core::claims;
use crate::tr;
use mod_api::*;
use std::sync::OnceLock;

/// Every hut block and the building it stands for (a work's name, or `residence`).
static KEYS: OnceLock<Vec<(BlockKey, &'static str)>> = OnceLock::new();

const FACINGS: [&str; 4] = ["north", "east", "south", "west"];

pub fn register(r: &mut dyn Registrar) {
    let mut keys = Vec::new();
    // A block per work's own hut, per extra building (H1a), the tavern and the residence.
    for name in Work::ALL.iter().filter(|w| w.has_hut()).map(|w| w.name()).chain(crate::core::building::extra_ids()).chain(std::iter::once("residence")) {
        let key = r.block_key(&format!("foundry_settlements:hut_{name}"));
        r.block_part(key, HutPart);
        keys.push((key, name));
    }
    let _ = KEYS.set(keys);
}

/// The building a hut block stands for.
pub fn building_of(state: BlockState) -> Option<&'static str> {
    KEYS.get()?.iter().find(|(k, _)| *k == state.block()).map(|(_, n)| *n)
}

fn facing(host: &dyn Host, state: BlockState) -> Option<usize> {
    let meta = host.block_states().metadata()?;
    let v = state.property(&*meta, "facing").ok()??.to_string();
    FACINGS.iter().position(|f| *f == v)
}

/// The first level of `building` in `style` (the fallback style where it hasn't one).
pub fn first_level(host: &dyn Host, style: &str, building: &str) -> Option<Blueprint> {
    let id = crate::core::building::file_id(building).unwrap_or_else(|| building.to_owned());
    buildings::styled(host, style, &id, 1)
}

/// The turn that brings the building's own hut block (at its anchor) round to `placed`.
pub fn turn(bp: &Blueprint, placed: usize) -> u8 {
    let own = bp
        .parts
        .iter()
        .find(|p| p.at == [0, 0, 0])
        .and_then(|p| p.props.iter().find(|(k, _)| k == "facing"))
        .and_then(|(_, v)| FACINGS.iter().position(|f| f == v))
        .unwrap_or(0);
    ((placed + 4 - own) % 4) as u8
}

/// A player places a hut block: only on a colony's land that lets them in.
pub fn may_place(player: u128, pos: [i32; 3], list: &[claims::Claim]) -> bool {
    claims::claimed_by(list, pos).is_some_and(|i| list[i].can(player, crate::core::permissions::Action::PlaceHuts))
}

/// The colony (index) whose land `pos` is and that lets `player` in or place huts there; `None` is off land.
pub fn land_of(list: &[claims::Claim], player: u128, pos: [i32; 3]) -> Option<usize> {
    claims::claimed_by(list, pos).filter(|i| list[*i].admits(player) || list[*i].can(player, crate::core::permissions::Action::PlaceHuts))
}

/// Backstop for a hut block that got placed off land anyway (the `entity_place` veto did not stop it):
/// the block is taken out again, so no hut ever stands where the refusal was shown.
fn take_back(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) {
    let air = host.block_states().metadata().and_then(|meta| meta.default_state(meta.key("minecraft:air")?).ok());
    if let Some(air) = air {
        let _ = level.set_block(host, pos, air, BlockUpdateFlags::CLIENTS);
    }
}

/// What a refused hut placement gives back to the placer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refund {
    /// Creative players keep an endless supply: nothing to give back.
    Nothing,
    /// The hut item goes back to the player (inventory, or at their feet when it is full).
    Item,
}

/// A hut block taken back out after it was placed off land: survival players get the item back.
pub fn refund_for(creative: bool) -> Refund {
    if creative { Refund::Nothing } else { Refund::Item }
}

/// The seam the refund goes through: the engine's players (`give_stack`) or a test's mock.
pub trait Players {
    fn is_creative(&self, player: u128) -> bool;
    /// Gives one `item` as `/give` does: the inventory first, what does not fit at the player's feet.
    fn give_one(&mut self, player: u128, item: &str);
}

/// Gives the hut item back to `player` unless they are in creative.
pub fn refund_hut(players: &mut dyn Players, player: u128, item: &str) {
    if refund_for(players.is_creative(player)) == Refund::Item {
        players.give_one(player, item);
    }
}

/// The engine's players.
struct HostPlayers<'a>(&'a mut dyn ServerHost);

impl Players for HostPlayers<'_> {
    fn is_creative(&self, player: u128) -> bool {
        self.0.player(player).is_some_and(|p| p.game_mode(&*self.0) == Some(GameMode::Creative))
    }

    fn give_one(&mut self, player: u128, item: &str) {
        let host = &mut *self.0;
        let Some(p) = host.player(player) else { return };
        let Some(key) = Identifier::parse(item).ok().and_then(|id| host.item_key(&id)) else { return };
        let Some(stack) = ItemStack::new(key, 1) else { return };
        let _ = p.give_stack(host, stack);
    }
}

/// Gives the hut item `item` back to `player`.
fn refund(host: &mut dyn ServerHost, player: u128, item: &str) {
    refund_hut(&mut HostPlayers(host), player, item);
}

/// The refusal for a hut block off the colony's land.
pub fn off_land() -> Text {
    tr!("message.foundry_settlements.hut_off_land", "Place huts on your colony's land (place a town hall first).")
}

fn tell(host: &mut dyn ServerHost, player: u128, line: Text) {
    if let Some(p) = host.player(player) {
        let _ = p.tell(host, line);
    }
}

/// A hut block was broken: an unfinished order for its building is cancelled.
pub fn broken(host: &mut dyn ServerHost, player: u128, pos: [i32; 3]) {
    if let Some(Some(id)) = broken_core(player, pos) {
        tell(host, player, tr!("message.foundry_settlements.hut_cancelled", "Order #%s cancelled: its hut block was taken away.", id));
    }
}

/// The state half of [`broken`]: the cancelled order's id, or `None` when the state is held and the work was
/// deferred (the break hook also runs inside host calls made under the lock).
pub(crate) fn broken_core(player: u128, pos: [i32; 3]) -> Option<Option<u32>> {
    let done = try_with_state(|s| {
        for camp in &mut s.camps {
            if let Some(i) = camp.orders.iter().position(|o| o.origin == pos && !o.done && !o.ghosts) {
                let o = camp.orders.remove(i);
                camp.rt.last_plan = None;
                s.dirty = true;
                return Some(o.id);
            }
        }
        None
    });
    if done.is_none() {
        super::state::defer(Deferred::HutBroken { player, pos });
    }
    done
}

/// The camp a hut block placed at `pos` belongs to and its style: the state half of a placement.
pub(crate) enum Site {
    /// The state is held (the placement hook fired inside a host call made under its lock).
    Held,
    OffLand,
    Camp(usize, String),
}

pub(crate) fn site_core(uuid: u128, pos: [i32; 3]) -> Site {
    match try_with_state(|s| {
        let list: Vec<claims::Claim> = s.camps.iter().map(claims::Claim::of).collect();
        let i = land_of(&list, uuid, pos)?;
        Some((i, s.camps[i].style.clone().unwrap_or_else(|| buildings::FALLBACK.to_owned())))
    }) {
        None => Site::Held,
        Some(None) => Site::OffLand,
        Some(Some((i, style))) => Site::Camp(i, style),
    }
}

/// A hut block of `building` (placed facing `placed`) stands at `pos`: its first level is ordered around it.
/// Where the state is held the order is made at the start of the next tick.
pub(crate) fn order_hut(host: &mut dyn ServerHost, uuid: u128, building: &'static str, placed: usize, pos: [i32; 3], level: LevelRef, item: String) {
    // Paused: no claim is known, so "off land" would take the block out and refund it.
    if super::state::paused() {
        return;
    }
    // REPAIR-RP2: a hut block back on its own ghost orders nothing (a held state defers below).
    if try_with_state(|s| super::damage::refills(&s.camps, pos, &item)) == Some(true) {
        return;
    }
    let (camp, style) = match site_core(uuid, pos) {
        Site::Held => {
            super::state::defer(Deferred::HutPlaced { player: uuid, building, facing: placed, pos, level, item });
            return;
        }
        Site::OffLand => {
            // Off land anyway (the `entity_place` veto did not stop it): the block comes out again and survival gets the item back.
            tell(host, uuid, off_land());
            take_back(host, level, pos);
            refund(host, uuid, &item);
            super::resync::refused(uuid);
            return;
        }
        Site::Camp(camp, style) => (camp, style),
    };
    // NET7: without AE2 the network hub is not placed.
    if building == crate::core::net_hub::HUB && !super::ae2_net::installed(&*host) {
        tell(host, uuid, tr!("message.foundry_settlements.hub_needs_ae2", "The Network Hub needs AE2."));
        take_back(host, level, pos);
        refund(host, uuid, &item);
        super::resync::refused(uuid);
        return;
    }
    let Some(bp) = first_level(&*host, &style, building) else {
        tell(host, uuid, tr!("message.foundry_settlements.hut_no_blueprint", "No %s building in the %s style.", building, style));
        return;
    };
    let rot = turn(&bp, placed);
    let levels = buildings::levels(&*host, &bp);
    let result = try_with_state(|s| {
        let c = s.camps.get_mut(camp)?;
        let r = c.place_order(bp, pos, rot, None, &levels, None);
        s.dirty = true;
        Some(r.map(|id| (id, c.orders.iter().find(|o| o.id == id).map(|o| o.blueprint.bill()).unwrap_or_default())))
    });
    match result {
        Some(Some(Ok((id, bill)))) => {
            let parts: Vec<String> = bill.iter().map(|(i, n)| format!("{n} {}", crate::core::short(i))).collect();
            tell(host, uuid, tr!("message.foundry_settlements.hut_ordered", "Order #%s: %s, level 1 (%s style). Bill: %s", id, building, style, parts.join(", ")));
        }
        Some(Some(Err(why))) => tell(host, uuid, crate::trx!("message.foundry_settlements.hut_refused", "The hut can't be built here: %s.", super::lang::text(&why))),
        Some(None) => {}
        None => super::state::defer(Deferred::HutPlaced { player: uuid, building, facing: placed, pos, level, item }),
    }
}

/// Whether a warden's desk has prisoners or arrestable guests to show; `None` when the state is held.
pub(crate) fn prisoners_core() -> Option<bool> {
    try_with_state(|s| s.camps.iter().any(|c| c.colonists.iter().any(|x| x.prisoner.is_some()) || c.trade.guests.iter().any(|g| !g.leaving)))
}

/// The camp and workplace of the hut block at `pos`, for a player the camp admits: what a use of the
/// block opens. `None` for a block with no workplace (still being built, a residence, a stranger).
pub(crate) fn workplace_of(camps: &[crate::core::camp::Camp], uuid: u128, pos: [i32; 3]) -> Option<(super::screens::CampKey, u32)> {
    camps.iter().filter(|c| c.admits(uuid)).find_map(|c| {
        let w = c.workplaces.iter().find(|w| w.origin == pos)?;
        Some(((c.owner, c.name.clone()), w.id))
    })
}

/// [`workplace_of`] on the state; `None` when the state is held.
pub(crate) fn workplace_core(uuid: u128, pos: [i32; 3]) -> Option<Option<(super::screens::CampKey, u32)>> {
    try_with_state(|s| workplace_of(&s.camps, uuid, pos))
}

/// A hut block with no workplace (on order, a residence): its colony's list of huts.
fn open_hut_list(host: &mut dyn ServerHost, player: PlayerRef, at: [i32; 3]) -> Result<(), Text> {
    let uuid = player.uuid();
    let camp = try_with_state(|s| s.camps.iter().find(|c| c.admits(uuid) && crate::core::hall::huts(c).iter().any(|h| h.at == at)).map(|c| (c.owner, c.name.clone())))
        .flatten()
        .ok_or_else(|| tr!("message.foundry_settlements.hut_unknown", "This hut isn't part of your colony; place hut blocks on your colony's land."))?;
    super::screens::open_in(host, player, camp, crate::core::screens::Screen::Orders)
}

pub struct HutPart;

#[mod_api::sunrise_part]
impl BlockPart for HutPart {
    /// Placed: the building's first level is ordered around it.
    fn set_placed_by(&self, host: &mut dyn ServerHost, event: &mut SetPlacedByEvent<'_>) {
        let Some(placer) = event.placer else { return };
        let Some(uuid) = placer.uuid(host) else { return };
        if uuid == FAKE_UUID {
            return; // the crew placing a building's own hut block
        }
        let Some(building) = building_of(event.state) else { return };
        let placed = facing(&*host, event.state).unwrap_or(0);
        let Some(item) = event.state.block().id(&*host).map(str::to_owned) else { return };
        order_hut(host, uuid, building, placed, event.pos, event.level, item);
    }

    /// Used: the hut window.
    fn use_without_item(&self, host: HostSide, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        match host {
            HostSide::Server(host) => {
                if event.click.player == FAKE_UUID {
                    return Some(InteractionResult::Pass);
                }
                let Some(p) = host.player(event.click.player) else { return Some(InteractionResult::Pass) };
                // Held (a click made inside a host call under the lock): nothing opens now.
                let Some(prisoners) = prisoners_core() else { return Some(InteractionResult::Pass) };
                // The warden's desk shows the prisoners and their orders while there are any (RC1), and the arrest list while guests are about (B-3).
                if building_of(event.state) == Some("warden") && prisoners {
                    if let Err(e) = super::screens::open(host, p, crate::core::screens::Screen::Prison) {
                        let _ = p.tell(host, e);
                    }
                    return Some(InteractionResult::SuccessServer);
                }
                let Some(workplace) = workplace_core(event.click.player, event.click.pos) else { return Some(InteractionResult::Pass) };
                let opened = match workplace {
                    Some((camp, wp)) => super::screens::open_in(host, p, camp, crate::core::screens::Screen::Hut(wp)),
                    None => open_hut_list(host, p, event.click.pos),
                };
                if let Err(e) = opened {
                    let _ = p.tell(host, e);
                }
                Some(InteractionResult::SuccessServer)
            }
            HostSide::Client(_) => Some(InteractionResult::Success),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::camp::Camp;

    #[test]
    fn a_survival_placer_gets_the_hut_back_and_a_creative_one_does_not() {
        assert_eq!(refund_for(false), Refund::Item);
        assert_eq!(refund_for(true), Refund::Nothing);
    }

    /// A mock player: `slots` slots, stacks of up to 64, and an overflow list for what lands at the feet.
    struct MockPlayers {
        creative: bool,
        slots: Vec<Option<(String, u32)>>,
        overflow: Vec<String>,
    }

    impl MockPlayers {
        fn new(creative: bool, slots: usize) -> Self {
            MockPlayers { creative, slots: vec![None; slots], overflow: Vec::new() }
        }
        fn held(&self, item: &str) -> u32 {
            self.slots.iter().flatten().filter(|(i, _)| i == item).map(|(_, n)| n).sum()
        }
    }

    impl Players for MockPlayers {
        fn is_creative(&self, _player: u128) -> bool {
            self.creative
        }
        fn give_one(&mut self, _player: u128, item: &str) {
            if let Some((_, n)) = self.slots.iter_mut().flatten().find(|(i, n)| i == item && *n < 64) {
                *n += 1;
            } else if let Some(slot) = self.slots.iter_mut().find(|s| s.is_none()) {
                *slot = Some((item.to_owned(), 1));
            } else {
                self.overflow.push(item.to_owned());
            }
        }
    }

    const HUT: &str = "foundry_settlements:hut_farm";

    #[test]
    fn a_survival_refund_lands_in_the_inventory_and_stacks() {
        let mut p = MockPlayers::new(false, 2);
        refund_hut(&mut p, 1, HUT);
        refund_hut(&mut p, 1, HUT);
        assert_eq!(p.held(HUT), 2);
        assert_eq!(p.slots.iter().flatten().count(), 1, "the second hut stacks");
        assert!(p.overflow.is_empty());
    }

    #[test]
    fn a_full_inventory_sends_the_refund_to_the_feet() {
        let mut p = MockPlayers::new(false, 1);
        p.slots[0] = Some(("minecraft:stone".into(), 64));
        refund_hut(&mut p, 1, HUT);
        assert_eq!(p.held(HUT), 0);
        assert_eq!(p.overflow, vec![HUT.to_owned()]);
        // A full stack of huts is full too.
        let mut q = MockPlayers::new(false, 1);
        q.slots[0] = Some((HUT.into(), 64));
        refund_hut(&mut q, 1, HUT);
        assert_eq!((q.held(HUT), q.overflow.len()), (64, 1));
    }

    #[test]
    fn a_creative_placer_gets_nothing() {
        let mut p = MockPlayers::new(true, 2);
        refund_hut(&mut p, 1, HUT);
        assert_eq!(p.held(HUT), 0);
        assert!(p.overflow.is_empty());
    }

    #[test]
    fn huts_only_stand_on_land_that_lets_the_player_in() {
        let owner = 7u128;
        let camp = Camp::new(owner, "Test", [12, 100, 40]);
        let list = vec![claims::Claim::of(&camp)];
        // On the colony's land: allowed for the owner.
        assert_eq!(land_of(&list, owner, [12, 100, 40]), Some(0));
        // Far off its land (the round 104 test placed a farm hut at x=105): refused.
        assert_eq!(land_of(&list, owner, [105, 100, 40]), None);
        // With no colony at all every spot is off land.
        assert_eq!(land_of(&[], owner, [12, 100, 40]), None);
        // A stranger on the colony's own land is refused too.
        assert_eq!(land_of(&list, 99, [12, 100, 40]), None);
    }
}
