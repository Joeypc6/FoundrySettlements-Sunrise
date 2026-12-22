use super::{CampKey, DIMENSION, Screen, with_state};
use crate::core::{ColonistId, permissions::Action};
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

fn finish(state: &mut super::super::state::State, uuid: u128, ticket: super::super::state::CargoTicket, accepted: bool) {
    if !accepted && !state.cargo.contains_key(&uuid) { return; }
    if let Some(stack) = state.take_pending_cargo(uuid, ticket) {
        if !accepted { state.cargo.get_mut(&uuid).expect("cargo exists").stacks.push(stack); }
        state.dirty = true;
    }
}

pub(super) fn handle(host: &mut dyn ServerHost, player: PlayerRef, camp_id: &CampKey, screen: Screen, id: ColonistId, slot: usize, expected: &[u8]) {
    if !host.transaction_matches(None) { return; }
    let is_inventory = matches!(screen, Screen::ColonistTab(who, _) if who == id)
        || matches!(screen, Screen::Tab { window: crate::core::ui::registry::Window::Body, target, .. } if target == id.0);
    if !is_inventory || !crate::core::ui::registry::tab_of_screen(screen).is_some_and(|t| t.id == crate::core::ui::body::INVENTORY.id) || slot >= super::super::state::Cargo::SLOTS { return; }
    let Some(level) = host.level(DIMENSION) else { return };
    let staged = with_state(|state| {
        let body = player.body(&*host)?;
        if body.entity().level(&*host) != Some(level) { return None; }
        let player_pos = body.entity().position(&*host)?;
        let camp = state.camps.iter().find(|camp| camp.owner == camp_id.0 && camp.name == camp_id.1)?;
        if !camp.admits(player.uuid()) || !camp.can(player.uuid(), Action::ManageHuts) { return None; }
        let uuid = camp.colonists.iter().find(|c| c.id == id)?.uuid;
        let entity = level.entity_by_uuid(&*host, EntityUuid(uuid))?;
        if entity.is_alive(&*host) != Some(true) { return None; }
        let pos = entity.position(&*host)?;
        if !pos.iter().chain(player_pos.iter()).all(|v| v.is_finite()) || (0..3).map(|i| (pos[i] - player_pos[i]).powi(2)).sum::<f64>() > 36.0 { return None; }
        stage(state, &*host, uuid, slot, expected).map(|(ticket, stack)| (uuid, pos, ticket, stack))
    });
    let Some((uuid, pos, ticket, stack)) = staged else { return };
    let result = level.spawn_item(host, pos[0], pos[1] + 0.5, pos[2], stack, 10);
    if let Ok(Some(dropped)) = result {
        if let Some(item) = host.item_entity(dropped) { let _ = item.set_target(host, Some(player.uuid())); }
        with_state(|state| finish(state, uuid, ticket, true));
    } else {
        with_state(|state| finish(state, uuid, ticket, false));
    }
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
        finish(&mut state, 1, first, false);
        assert_eq!(state.cargo[&1].stacks.len(), 2);
        assert!(named.matches(&state.cargo[&1].stacks[1]));
        assert_eq!(state.cargo[&1].stacks[1].count(), 4);
        let (second, _) = stage(&mut state, &host, 1, 0, &offered).unwrap();
        finish(&mut state, 1, first, true);
        assert!(stage(&mut state, &host, 1, 0, &offered).is_none());
        state.cargo.remove(&1);
        finish(&mut state, 1, second, false);
        let retained = state.take_pending_cargo(1, second).unwrap();
        assert!(named.matches(&retained));
        assert_eq!(retained.count(), 4);
        state.cargo.insert(1, Cargo { stacks: vec![retained], ..Default::default() });
        let (third, _) = stage(&mut state, &host, 1, 0, &offered).unwrap();
        finish(&mut state, 1, third, true);
        assert!(state.cargo[&1].stacks.is_empty());
        assert!(state.take_pending_cargo(1, third).is_none());
    }
}
