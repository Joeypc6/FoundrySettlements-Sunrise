use super::{CampKey, DIMENSION, Screen, with_state};
use crate::core::{ColonistId, permissions::Action};
use crate::tr;
use mod_api::*;

static NEXT_OFFER: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);

pub(super) fn allocate_offers(rows: usize) -> Option<u32> {
    let count = u32::try_from(rows).ok()?;
    if count == 0 { return None; }
    NEXT_OFFER.fetch_update(std::sync::atomic::Ordering::Relaxed, std::sync::atomic::Ordering::Relaxed, |base| {
        base.checked_add(count).filter(|end| *end <= 1 << 22)
    }).ok()
}

pub(super) fn snapshot(host: &dyn Host, stack: &ItemStack) -> Option<Vec<u8>> {
    stack.to_nbt(host).and_then(|nbt| Vec::<u8>::try_from(&Tag::Compound(nbt)).ok())
}

fn matches_snapshot(expected: &[u8], actual: Option<Vec<u8>>) -> bool {
    actual.as_deref() == Some(expected)
}

fn stage(state: &mut super::super::state::State, host: &dyn Host, uuid: u128, slot: usize, expected: &[u8]) -> Option<(super::super::state::CargoTicket, ItemStack)> {
    let cargo = state.cargo.get_mut(&uuid)?;
    let stack = cargo.stacks.get(slot)?;
    if !matches_snapshot(expected, snapshot(host, stack)) { return None; }
    let stack = cargo.stacks.remove(slot);
    let offered = stack.clone();
    match state.stage_pending_cargo(uuid, stack) {
        Ok(ticket) => {
            state.dirty = true;
            Some((ticket, offered))
        }
        Err(stack) => {
            state.cargo.get_mut(&uuid).expect("cargo exists").stacks.insert(slot, stack);
            None
        }
    }
}

/// Settles a staged stack; `left` of its units stay with the colonist.
fn finish(state: &mut super::super::state::State, uuid: u128, ticket: super::super::state::CargoTicket, left: u32) {
    if left > 0 && !state.cargo.contains_key(&uuid) { return; }
    if let Some(mut stack) = state.take_pending_cargo(uuid, ticket) {
        if left > 0 {
            if left < stack.count() { stack.set_count(left).expect("nonempty remainder"); }
            state.cargo.get_mut(&uuid).expect("cargo exists").stacks.push(stack);
        }
        state.dirty = true;
    }
}

/// Invited players (the Friend rank) and up may take from a colonist's pack.
fn may_take(camp: &crate::core::camp::Camp, player: u128) -> bool {
    camp.admits(player) && camp.can(player, Action::TossItem)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn handle(host: &mut dyn ServerHost, player: PlayerRef, camp_id: &CampKey, screen: Screen, id: ColonistId, slot: usize, expected: &[u8], hand_over: bool) -> bool {
    if !host.transaction_matches(None) { return false; }
    let is_inventory = matches!(screen, Screen::ColonistTab(who, _) if who == id)
        || matches!(screen, Screen::Tab { window: crate::core::ui::registry::Window::Body, target, .. } if target == id.0);
    if !is_inventory || !crate::core::ui::registry::tab_of_screen(screen).is_some_and(|t| t.id == crate::core::ui::body::INVENTORY.id) || slot >= super::super::state::Cargo::SLOTS { return false; }
    let Some(level) = host.level(DIMENSION) else { return false };
    let staged = with_state(|state| {
        let body = player.body(&*host)?;
        if body.entity().level(&*host) != Some(level) { return None; }
        let player_pos = body.entity().position(&*host)?;
        let camp = state.camps.iter().find(|camp| camp.owner == camp_id.0 && camp.name == camp_id.1)?;
        if !may_take(camp, player.uuid()) { return None; }
        let uuid = camp.colonists.iter().find(|c| c.id == id)?.uuid;
        let entity = level.entity_by_uuid(&*host, EntityUuid(uuid))?;
        if entity.is_alive(&*host) != Some(true) { return None; }
        let pos = entity.position(&*host)?;
        if !pos.iter().chain(player_pos.iter()).all(|v| v.is_finite()) || (0..3).map(|i| (pos[i] - player_pos[i]).powi(2)).sum::<f64>() > 36.0 { return None; }
        stage(state, &*host, uuid, slot, expected).map(|(ticket, stack)| (uuid, pos, ticket, stack))
    });
    let Some((uuid, pos, ticket, stack)) = staged else { return false };
    let count = stack.count();
    let left = if hand_over {
        match player.give_stack(host, stack) {
            Ok(rest) => {
                let left = rest.map_or(0, |rest| rest.count());
                if left > 0 { let _ = player.tell(host, tr!("message.foundry_settlements.hand_over_full", "Your inventory is full.")); }
                left
            }
            Err(_) => count,
        }
    } else if let Ok(Some(dropped)) = level.spawn_item(host, pos[0], pos[1] + 0.5, pos[2], stack, 10) {
        if let Some(item) = host.item_entity(dropped) { let _ = item.set_target(host, Some(player.uuid())); }
        0
    } else {
        count
    };
    with_state(|state| finish(state, uuid, ticket, left));
    left < count
}

struct Taken {
    ticket: super::super::state::CargoTicket,
    key: u128,
    gear: Option<crate::core::corpses::Gear>,
}

/// Takes the stack at `slot` of the body's stacks off the body into the pending ledger.
fn lift(state: &mut super::super::state::State, camp: usize, corpse: u32, slot: usize) -> Option<(Taken, ItemStack)> {
    let k = state.camps[camp].corpses.iter().position(|c| c.id == corpse)?;
    let key = state.camps[camp].corpses[k].gear_key;
    let cargo = state.cargo.get_mut(&key)?;
    if slot >= cargo.stacks.len() { return None; }
    let stack = cargo.stacks.remove(slot);
    let offered = stack.clone();
    match state.stage_pending_cargo(key, stack) {
        Ok(ticket) => {
            let gear = &mut state.camps[camp].corpses[k].gear;
            let gear = (slot < gear.len()).then(|| gear.remove(slot));
            state.dirty = true;
            Some((Taken { ticket, key, gear }, offered))
        }
        Err(stack) => {
            state.cargo.get_mut(&key).expect("cargo exists").stacks.insert(slot, stack);
            None
        }
    }
}

/// Settles a lifted stack; `left` of its units go back to where it was.
fn settle(state: &mut super::super::state::State, camp: usize, corpse: u32, slot: usize, taken: Taken, left: u32) {
    let Some(mut stack) = state.take_pending_cargo(taken.key, taken.ticket) else { return };
    let body = state.camps[camp].corpses.iter_mut().find(|c| c.id == corpse);
    if left > 0 {
        if left < stack.count() { stack.set_count(left).expect("nonempty remainder"); }
        let stacks = &mut state.cargo.entry(taken.key).or_default().stacks;
        stacks.insert(slot.min(stacks.len()), stack);
        if let (Some(body), Some(gear)) = (body, taken.gear) {
            body.gear.insert(slot.min(body.gear.len()), gear);
        }
    } else if state.cargo.get(&taken.key).is_some_and(|c| c.stacks.is_empty()) {
        state.cargo.remove(&taken.key);
        if let Some(body) = body { body.gear_key = 0; }
    }
    state.dirty = true;
}

/// What taking from a body needs of the server, so the take loop also runs against a plain state.
trait Looting {
    /// Takes the stack at `slot` off the body.
    fn lift(&mut self, slot: usize) -> Option<(Taken, ItemStack)>;
    /// Hands `stack` to the player; how many of it did not fit.
    fn give(&mut self, stack: ItemStack) -> u32;
    /// Returns `left` of the lifted stack to the body.
    fn settle(&mut self, slot: usize, taken: Taken, left: u32);
}

/// Offers the stack at `slot` (`one`) or every stack from there; whether any did not fit.
fn take_stacks(side: &mut impl Looting, mut slot: usize, one: bool) -> bool {
    let mut full = false;
    while let Some((taken, stack)) = side.lift(slot) {
        let left = side.give(stack);
        side.settle(slot, taken, left);
        full |= left > 0;
        if one { break; }
        if left > 0 { slot += 1; }
    }
    full
}

struct PlayerLoot<'a> {
    host: &'a mut dyn ServerHost,
    player: PlayerRef,
    level: LevelRef,
    camp_id: &'a CampKey,
    corpse: u32,
    expected: Option<&'a [u8]>,
    camp: usize,
    /// Whether the player got anything.
    took: bool,
}

impl Looting for PlayerLoot<'_> {
    fn lift(&mut self, slot: usize) -> Option<(Taken, ItemStack)> {
        let host = &*self.host;
        let (camp, lifted) = with_state(|state| {
            let body = self.player.body(host)?;
            if body.entity().level(host) != Some(self.level) { return None; }
            let at = body.entity().position(host)?;
            let ci = state.camps.iter().position(|c| c.owner == self.camp_id.0 && c.name == self.camp_id.1)?;
            let camp = &state.camps[ci];
            if !may_take(camp, self.player.uuid()) { return None; }
            let record = camp.corpses.iter().find(|c| c.id == self.corpse && c.placed)?;
            if (0..3).map(|i| (f64::from(record.pos[i]) + 0.5 - at[i]).powi(2)).sum::<f64>() > 36.0 { return None; }
            if let Some(expected) = self.expected {
                let stack = state.cargo.get(&record.gear_key)?.stacks.get(slot)?;
                if !matches_snapshot(expected, snapshot(host, stack)) { return None; }
            }
            lift(state, ci, self.corpse, slot).map(|taken| (ci, taken))
        })?;
        self.camp = camp;
        Some(lifted)
    }

    fn give(&mut self, stack: ItemStack) -> u32 {
        let count = stack.count();
        let left = match self.player.give_stack(self.host, stack) {
            Ok(rest) => rest.map_or(0, |rest| rest.count()),
            Err(_) => count,
        };
        self.took |= left < count;
        left
    }

    fn settle(&mut self, slot: usize, taken: Taken, left: u32) {
        with_state(|state| settle(state, self.camp, self.corpse, slot, taken, left));
    }
}

/// Gives the player one of a body's stacks (`one`: its slot and snapshot), or all of them.
pub(super) fn loot(host: &mut dyn ServerHost, player: PlayerRef, camp_id: &CampKey, screen: Screen, corpse: u32, one: Option<(usize, &[u8])>) -> bool {
    if !host.transaction_matches(None) || screen != Screen::Corpse(corpse) { return false; }
    let Some(level) = host.level(DIMENSION) else { return false };
    let mut side = PlayerLoot { host: &mut *host, player, level, camp_id, corpse, expected: one.map(|(_, expected)| expected), camp: 0, took: false };
    let full = take_stacks(&mut side, one.map_or(0, |(slot, _)| slot), one.is_some());
    let took = side.took;
    if full { let _ = player.tell(host, tr!("message.foundry_settlements.hand_over_full", "Your inventory is full.")); }
    took
}

#[cfg(test)]
mod tests {
    use super::{finish, matches_snapshot, snapshot, stage};
    use crate::engine::state::{Cargo, State};
    use mod_api::prelude::ItemsHost;
    use mod_api::testing::FakeHost;
    use mod_api::*;

    #[test]
    fn requires_exact_snapshot() {
        assert!(matches_snapshot(&[1, 2], Some(vec![1, 2])));
        assert!(!matches_snapshot(&[1, 2], Some(vec![1, 3])));
        assert!(!matches_snapshot(&[1, 2], None));
    }

    #[test]
    fn stage_preserves_exact_stack_and_rejects_reentry() {
        let mut host = FakeHost::new();
        let id = Identifier::parse("minecraft:stone").unwrap();
        host.registries.resolve_items(vec![id.clone()]).unwrap();
        let plain = ItemResource::of(&ItemStack::of(host.item_key(&id).unwrap()));
        let named = plain.with_component(&host, &ComponentId::new("minecraft:custom_name").unwrap(), Tag::String("kept".into())).unwrap();
        let mut state = State::default();
        state.cargo.insert(1, Cargo { stacks: vec![named.to_stack(4).unwrap(), named.to_stack(4).unwrap()], ..Default::default() });
        let offered = snapshot(&host, &state.cargo[&1].stacks[0]).unwrap();
        assert!(!matches_snapshot(&offered, None));
        assert!(stage(&mut state, &host, 1, 0, &[0]).is_none());
        let (first, _) = stage(&mut state, &host, 1, 0, &offered).unwrap();
        assert!(stage(&mut state, &host, 1, 0, &offered).is_none());
        finish(&mut state, 1, first, u32::MAX);
        assert_eq!(state.cargo[&1].stacks.len(), 2);
        assert!(named.matches(&state.cargo[&1].stacks[1]));
        assert_eq!(state.cargo[&1].stacks[1].count(), 4);
        let (second, _) = stage(&mut state, &host, 1, 0, &offered).unwrap();
        finish(&mut state, 1, first, 0);
        assert!(stage(&mut state, &host, 1, 0, &offered).is_none());
        state.cargo.remove(&1);
        finish(&mut state, 1, second, 4);
        let retained = state.take_pending_cargo(1, second).unwrap();
        assert!(named.matches(&retained));
        assert_eq!(retained.count(), 4);
        state.cargo.insert(1, Cargo { stacks: vec![retained], ..Default::default() });
        let (third, _) = stage(&mut state, &host, 1, 0, &offered).unwrap();
        finish(&mut state, 1, third, 0);
        assert!(state.cargo[&1].stacks.is_empty());
        assert!(state.take_pending_cargo(1, third).is_none());
    }

    #[test]
    fn partial_hand_over_keeps_only_the_remainder() {
        let mut host = FakeHost::new();
        let id = Identifier::parse("minecraft:stone").unwrap();
        host.registries.resolve_items(vec![id.clone()]).unwrap();
        let stone = ItemResource::of(&ItemStack::of(host.item_key(&id).unwrap()));
        let mut state = State::default();
        state.cargo.insert(1, Cargo { stacks: vec![stone.to_stack(10).unwrap()], ..Default::default() });
        let offered = snapshot(&host, &state.cargo[&1].stacks[0]).unwrap();
        let (ticket, _) = stage(&mut state, &host, 1, 0, &offered).unwrap();
        finish(&mut state, 1, ticket, 3);
        assert_eq!(state.cargo[&1].inv_count(&stone), 3);
        assert!(state.take_pending_cargo(1, ticket).is_none());
    }

    #[test]
    fn looting_a_body_neither_loses_nor_duplicates() {
        use super::{lift, settle};
        use crate::core::Slot;
        use crate::core::corpses::{Gear, Origin};
        let mut host = FakeHost::new();
        let id = Identifier::parse("minecraft:stone").unwrap();
        host.registries.resolve_items(vec![id.clone()]).unwrap();
        let stone = ItemResource::of(&ItemStack::of(host.item_key(&id).unwrap()));
        let (mut camp, ..) = crate::core::ui::paper_tests::camp();
        camp.raider_died("Ada", None, [0, 64, 0], 0);
        let body = camp.corpses.last().unwrap().id;
        camp.set_corpse_gear(body, 7, vec![Gear::from_slot("minecraft:stone", Slot::MainHand)]);
        assert_eq!(camp.corpses.last().unwrap().origin, Origin::Raider);
        let mut state = State::default();
        state.camps.push(camp);
        state.cargo.insert(7, Cargo { stacks: vec![stone.to_stack(1).unwrap(), stone.to_stack(10).unwrap()], ..Default::default() });
        let at = |s: &State| s.camps[0].corpses.iter().find(|c| c.id == body).unwrap().clone();

        let (taken, _) = lift(&mut state, 0, body, 0).unwrap();
        assert!(at(&state).gear.is_empty() && lift(&mut state, 0, body, 0).is_none());
        settle(&mut state, 0, body, 0, taken, 1);
        assert_eq!((at(&state).gear.len(), state.cargo[&7].stacks[0].count()), (1, 1));

        let (taken, _) = lift(&mut state, 0, body, 1).unwrap();
        settle(&mut state, 0, body, 1, taken, 4);
        assert_eq!(state.cargo[&7].stacks[1].count(), 4);
        for _ in 0..2 {
            let (taken, _) = lift(&mut state, 0, body, 0).unwrap();
            settle(&mut state, 0, body, 0, taken, 0);
        }
        assert!(!state.cargo.contains_key(&7) && at(&state).gear_key == 0);
        assert!(lift(&mut state, 0, body, 0).is_none());
    }

    struct Pockets {
        state: State,
        body: u32,
        room: u32,
        got: u32,
    }

    impl super::Looting for Pockets {
        fn lift(&mut self, slot: usize) -> Option<(super::Taken, ItemStack)> {
            super::lift(&mut self.state, 0, self.body, slot)
        }
        fn give(&mut self, stack: ItemStack) -> u32 {
            let fit = stack.count().min(self.room);
            self.room -= fit;
            self.got += fit;
            stack.count() - fit
        }
        fn settle(&mut self, slot: usize, taken: super::Taken, left: u32) {
            super::settle(&mut self.state, 0, self.body, slot, taken, left);
        }
    }

    fn pockets(room: u32) -> Pockets {
        use crate::core::Slot;
        use crate::core::corpses::Gear;
        let mut host = FakeHost::new();
        let id = Identifier::parse("minecraft:stone").unwrap();
        host.registries.resolve_items(vec![id.clone()]).unwrap();
        let stone = ItemResource::of(&ItemStack::of(host.item_key(&id).unwrap()));
        let (mut camp, ..) = crate::core::ui::paper_tests::camp();
        camp.raider_died("Ada", None, [0, 64, 0], 0);
        let body = camp.corpses.last().unwrap().id;
        camp.set_corpse_gear(body, 7, vec![Gear::from_slot("minecraft:stone", Slot::MainHand)]);
        let mut state = State::default();
        state.camps.push(camp);
        state.cargo.insert(7, Cargo { stacks: vec![stone.to_stack(1).unwrap(), stone.to_stack(10).unwrap(), stone.to_stack(3).unwrap()], ..Default::default() });
        Pockets { state, body, room, got: 0 }
    }

    /// The units still on the body, stack by stack, and its listed gear.
    fn on_body(p: &Pockets) -> (Vec<u32>, usize) {
        let counts = p.state.cargo.get(&7).map_or_else(Vec::new, |c| c.stacks.iter().map(ItemStack::count).collect());
        (counts, p.state.camps[0].corpses.iter().find(|c| c.id == p.body).unwrap().gear.len())
    }

    #[test]
    fn a_full_inventory_loses_nothing_and_the_rest_stays_on_the_body() {
        use super::take_stacks;
        let mut p = pockets(0);
        assert!(take_stacks(&mut p, 0, false));
        assert_eq!((on_body(&p), p.got), ((vec![1, 10, 3], 1), 0));
        assert!(take_stacks(&mut p, 1, true), "one stack with no room stays too");
        assert_eq!((on_body(&p), p.got), ((vec![1, 10, 3], 1), 0));

        let mut p = pockets(5);
        assert!(take_stacks(&mut p, 0, false));
        assert_eq!((on_body(&p), p.got), ((vec![6, 3], 0), 5), "the gear fit, then part of the next stack");
        p.room = 64;
        assert!(!take_stacks(&mut p, 0, false));
        assert_eq!((on_body(&p), p.got), ((Vec::new(), 0), 14), "every unit arrived once");
        assert!(!take_stacks(&mut p, 0, false) && p.got == 14, "an empty body gives nothing");
    }

    #[test]
    fn taking_one_stack_leaves_the_others() {
        let mut p = pockets(64);
        assert!(!super::take_stacks(&mut p, 1, true));
        assert_eq!((on_body(&p), p.got), ((vec![1, 3], 1), 10));
    }

    #[test]
    fn only_invited_players_and_up_may_take() {
        use crate::core::permissions::Rank;
        let (mut camp, ..) = crate::core::ui::paper_tests::camp();
        assert!(super::may_take(&camp, camp.owner));
        assert!(!super::may_take(&camp, 999));
        camp.permissions.set_rank(999, Rank::Friend);
        assert!(super::may_take(&camp, 999));
        camp.permissions.set_rank(999, Rank::Hostile);
        assert!(!super::may_take(&camp, 999));
    }
}
