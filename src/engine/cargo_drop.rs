use super::{CampKey, DIMENSION, Screen, with_state};
use crate::core::{ColonistId, permissions::Action};
use mod_api::*;

pub(super) fn snapshot(host: &dyn Host, stack: &ItemStack) -> Option<Vec<u8>> {
    stack.to_nbt(host).and_then(|nbt| Vec::<u8>::try_from(&Tag::Compound(nbt)).ok())
}

fn matches_snapshot(expected: &[u8], actual: Option<Vec<u8>>) -> bool {
    actual.as_deref() == Some(expected)
}

fn transfer(host: &mut dyn ServerHost, cargo: &mut super::super::state::Cargo, slot: usize, expected: &[u8], spawn: impl FnOnce(&mut dyn ServerHost, ItemStack) -> bool) -> bool {
    let Some(stack) = cargo.stacks.get(slot) else { return false };
    if !matches_snapshot(expected, snapshot(host, stack)) || !spawn(host, stack.clone()) { return false; }
    cargo.stacks.remove(slot);
    true
}

pub(super) fn handle(host: &mut dyn ServerHost, player: PlayerRef, camp_id: &CampKey, screen: Screen, id: ColonistId, slot: usize, expected: &[u8]) {
    if !host.transaction_matches(None) { return; }
    if !matches!(screen, Screen::ColonistTab(who, tab) if who == id && tab == crate::core::ui::registry::slot(&crate::core::ui::body::INVENTORY)) || slot >= super::super::state::Cargo::SLOTS {
        return;
    }
    let Some(level) = host.level(DIMENSION) else { return };
    if player.entity().level(&*host) != Some(level) { return; }
    let Some(player_pos) = player.entity().position(&*host) else { return };
    with_state(|state| {
        let Some(camp) = state.camps.iter().find(|camp| camp.owner == camp_id.0 && camp.name == camp_id.1) else { return };
        if !camp.admits(player.uuid()) || !camp.can(player.uuid(), Action::ManageHuts) { return; }
        let Some(colonist) = camp.colonists.iter().find(|c| c.id == id) else { return };
        let Some(entity) = level.entity_by_uuid(&*host, EntityUuid(colonist.uuid)) else { return };
        if entity.is_alive(&*host) != Some(true) { return; }
        let Some(pos) = entity.position(&*host) else { return };
        if !pos.iter().chain(player_pos.iter()).all(|v| v.is_finite()) || (0..3).map(|i| (pos[i] - player_pos[i]).powi(2)).sum::<f64>() > 36.0 { return; }
        let Some(cargo) = state.cargo.get_mut(&colonist.uuid) else { return };
        if transfer(host, cargo, slot, expected, |host, stack| {
            let Ok(Some(dropped)) = level.spawn_item(host, pos[0], pos[1] + 0.5, pos[2], stack, 10) else { return false };
            let Some(item) = host.item_entity(dropped) else { return false };
            let actual = item.with_stack(&*host, |view| view.project()).flatten().and_then(|stack| snapshot(&*host, &stack));
            if !matches_snapshot(expected, actual) || !item.set_target(host, Some(player.uuid())) {
                dropped.discard(host);
                return false;
            }
            true
        }) {
            state.dirty = true;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::{matches_snapshot, snapshot, transfer};
    use crate::engine::state::Cargo;
    use mod_api::testing::FakeHost;
    use mod_api::*;

    #[test]
    fn requires_the_exact_available_snapshot() {
        assert!(matches_snapshot(&[1, 2], Some(vec![1, 2])));
        assert!(!matches_snapshot(&[1, 2], Some(vec![1, 3])));
        assert!(!matches_snapshot(&[1, 2], None));
    }

    #[test]
    fn rejected_spawn_and_stale_snapshot_leave_exact_cargo_untouched() {
        let mut host = FakeHost::new();
        let id = Identifier::parse("minecraft:stone").unwrap();
        host.registries.resolve_items(vec![id.clone()]).unwrap();
        let plain = ItemResource::of(&ItemStack::of(host.item_key(&id).unwrap()));
        let named = plain.with_component(&host, &ComponentId::new("minecraft:custom_name").unwrap(), Tag::String("kept".into())).unwrap();
        let mut cargo = Cargo { stacks: vec![named.to_stack(4).unwrap()], ..Default::default() };
        let offered = snapshot(&host, &cargo.stacks[0]).unwrap();
        assert!(!transfer(&mut host, &mut cargo, 0, &offered, |_, _| false));
        assert!(named.matches(&cargo.stacks[0]));
        assert_eq!(cargo.stacks[0].count(), 4);
        assert!(!transfer(&mut host, &mut cargo, 0, &[0], |_, _| panic!("stale offer must not spawn")));
        assert!(transfer(&mut host, &mut cargo, 0, &offered, |_, stack| named.matches(&stack) && stack.count() == 4));
        assert!(cargo.stacks.is_empty());
    }
}
