//! #329: a body item left in an old save is turned into its corpse wherever it lies, so players never keep one.
use super::{legacy_bodies::safe_placement, part_item, state::State};
use crate::core::{
    legacy_bodies::{self, Step},
    part_items,
};
use mod_api::*;
use std::ops::ControlFlow;

const RADIUS: f64 = 48.0;
const LAST_SLOT: u32 = 40;

enum Verdict {
    Keep,
    Drop,
    Replace(ItemStack),
}

fn container_spot(pos: [i32; 3], mut safe: impl FnMut([i32; 3]) -> bool) -> Option<[i32; 3]> {
    const SIDES: [[i32; 2]; 8] = [[1, 0], [-1, 0], [0, 1], [0, -1], [1, 1], [1, -1], [-1, 1], [-1, -1]];
    // Beside the container at its own height first; its lid only holds a body on sturdy tops like a barrel's.
    [0, -1, 1]
        .into_iter()
        .flat_map(|dy| SIDES.map(|[dx, dz]| [dx, dy, dz]))
        .chain([[0, 1, 0]])
        .filter_map(|[dx, dy, dz]| Some([pos[0].checked_add(dx)?, pos[1].checked_add(dy)?, pos[2].checked_add(dz)?]))
        .find(|at| safe(*at))
}

fn safe_container_spot(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<[i32; 3]> {
    container_spot(pos, |at| safe_placement(host, level, at))
}

fn is_body(id: &str) -> bool {
    id == part_items::COLONIST_BODY || id == part_items::STRANGER_BODY
}

fn floor_pos(p: [f64; 3]) -> [i32; 3] {
    [
        p[0].floor() as i32,
        p[1].floor() as i32,
        p[2].floor() as i32,
    ]
}

fn judge(
    host: &dyn ServerHost,
    level: LevelRef,
    state: &mut State,
    stack: &ItemStack,
    at: [i32; 3],
    now: u64,
) -> Verdict {
    let Some(id) = stack.item().id(host) else {
        return Verdict::Keep;
    };
    if !is_body(id) || stack.count() != 1 {
        return Verdict::Keep;
    }
    let colonist = id == part_items::COLONIST_BODY;
    let res = ItemResource::of(stack);
    let Some(body) = part_item::resource_body(&res) else {
        return Verdict::Keep;
    };
    let token = part_item::migration_token(&res);
    if token.is_none() && !safe_placement(host, level, at) {
        return Verdict::Keep;
    }
    match legacy_bodies::sweep_step(
        &state.camps,
        &state.committed_body_tokens,
        token.as_deref(),
        &body,
        at,
    ) {
        Step::Remove => Verdict::Drop,
        Step::Retain => Verdict::Keep,
        Step::Mark(target) => {
            let mut bytes = [0u8; 16];
            if getrandom::getrandom(&mut bytes).is_err() {
                return Verdict::Keep;
            }
            let token: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
            if state
                .camps
                .iter()
                .any(|c| c.migrated_bodies.iter().any(|m| m.token == token))
            {
                return Verdict::Keep;
            }
            let Some(marked) = part_item::mark_body(host, stack, &body, &token) else {
                return Verdict::Keep;
            };
            legacy_bodies::create(&mut state.camps[target], token, body, at, now, colonist);
            state.dirty = true;
            Verdict::Replace(marked)
        }
    }
}

/// Every [`crate::core::part_spoil::PASS`] ticks: body items near players, in their inventories and in colonist cargo.
pub fn pass(host: &mut dyn ServerHost, level: LevelRef, state: &mut State, now: u64) {
    if state.camps.is_empty() {
        return;
    }
    for player in host.players().server_players() {
        if player.level(&*host) != Some(level) {
            continue;
        }
        let Some(here) = player.entity().position(&*host) else {
            continue;
        };
        inventory(host, level, state, player, floor_pos(here), now);
        ground(host, level, state, here, now);
    }
    cargo(host, level, state, now);
}

fn inventory(
    host: &mut dyn ServerHost,
    level: LevelRef,
    state: &mut State,
    player: PlayerRef,
    at: [i32; 3],
    now: u64,
) {
    let h: &dyn Host = &*host;
    let found: Vec<(u32, ItemStack)> = player
        .with_inventory(h, |view| {
            view.iter()
                .filter(|(slot, _)| *slot <= LAST_SLOT)
                .filter_map(|(slot, v)| {
                    v.item()
                        .id(h)
                        .is_some_and(is_body)
                        .then(|| v.project().map(|s| (slot, s)))
                        .flatten()
                })
                .collect()
        })
        .unwrap_or_default();
    for (slot, stack) in found {
        match judge(&*host, level, state, &stack, at, now) {
            Verdict::Keep => {}
            Verdict::Drop => {
                let _ = player.set_inventory_slot(host, slot, None);
            }
            Verdict::Replace(marked) => {
                let _ = player.set_inventory_slot(host, slot, Some(marked));
            }
        }
    }
}

fn ground(host: &mut dyn ServerHost, level: LevelRef, state: &mut State, here: [f64; 3], now: u64) {
    let (min, max) = (
        [here[0] - RADIUS, here[1] - 32.0, here[2] - RADIUS],
        [here[0] + RADIUS, here[1] + 32.0, here[2] + RADIUS],
    );
    let mut found: Vec<(EntityRef, ItemStack, [f64; 3])> = Vec::new();
    let _ = level.visit_entities_in(&*host, min, max, &mut |e| {
        if let (Some(ie), Some(p)) = (host.item_entity(e), e.position(&*host)) {
            if let Some(Some(stack)) = ie.with_stack(&*host, |v| {
                v.item()
                    .id(&*host)
                    .is_some_and(is_body)
                    .then(|| v.project())
                    .flatten()
            }) {
                found.push((e, stack, p));
            }
        }
        ControlFlow::Continue(())
    });
    for (entity, stack, p) in found {
        match judge(&*host, level, state, &stack, floor_pos(p), now) {
            Verdict::Keep => {}
            Verdict::Drop => {
                let _ = entity.discard(host);
            }
            Verdict::Replace(marked) => {
                if entity.discard(host) {
                    let _ = level.spawn_item(host, p[0], p[1], p[2], marked, 10);
                }
            }
        }
    }
}

fn cargo(host: &mut dyn ServerHost, level: LevelRef, state: &mut State, now: u64) {
    let wanted: Vec<(u128, usize, ItemStack)> = state
        .cargo
        .iter()
        .flat_map(|(uuid, c)| {
            c.stacks
                .iter()
                .enumerate()
                .filter(|(_, s)| s.item().id(&*host).is_some_and(is_body))
                .map(|(i, s)| (*uuid, i, s.clone()))
        })
        .collect();
    let mut gone: Vec<(u128, usize)> = Vec::new();
    for (uuid, i, stack) in wanted {
        let Some(p) = level
            .entity_by_uuid(&*host, EntityUuid(uuid))
            .and_then(|e| e.position(&*host))
        else {
            continue;
        };
        match judge(&*host, level, state, &stack, floor_pos(p), now) {
            Verdict::Keep => {}
            Verdict::Drop => gone.push((uuid, i)),
            Verdict::Replace(marked) => {
                if let Some(slot) = state.cargo.get_mut(&uuid).and_then(|c| c.stacks.get_mut(i)) {
                    *slot = marked;
                }
            }
        }
    }
    gone.sort_by(|a, b| b.1.cmp(&a.1));
    for (uuid, i) in gone {
        if let Some(c) = state.cargo.get_mut(&uuid) {
            if i < c.stacks.len() {
                c.stacks.remove(i);
            }
        }
    }
}

/// The overworld, if `player` is in it: `pos` of an open in another dimension names a different container.
fn opener_overworld(host: &dyn ServerHost, player: u128) -> Option<LevelRef> {
    let overworld = host.level(super::DIMENSION)?;
    (host.player(player)?.level(host) == Some(overworld)).then_some(overworld)
}

/// A container is opened: its body items are judged like any other holder's.
pub fn container_opened(host: &mut dyn ServerHost, player: u128, pos: [i32; 3]) {
    let Some(level) = opener_overworld(&*host, player) else { return };
    let now = level.game_time(&*host).unwrap_or(0).max(0) as u64;
    let Some(cap) = level.capability(host, &ITEMS, pos, None) else {
        return;
    };
    // With no safe cell, `pos` keeps unmarked bodies where they are while saved ones are still removed.
    let spot = safe_container_spot(&*host, level, pos).unwrap_or(pos);
    for slot in 0..cap.size(host) {
        if cap.amount(host, slot) != 1 {
            continue;
        }
        let Some(res) = cap.resource(host, slot) else {
            continue;
        };
        if !res.item().id(&*host).is_some_and(is_body) {
            continue;
        }
        let Some(stack) = res.to_stack(1) else {
            continue;
        };
        let verdict = super::state::try_with_state(|s| judge(&*host, level, s, &stack, spot, now))
            .unwrap_or(Verdict::Keep);
        if matches!(verdict, Verdict::Keep) {
            continue;
        }
        let got = host
            .transaction(|h, tx| cap.extract(h, tx, &res, 1).map_err(|_| ()))
            .unwrap_or(0);
        if let (1, Verdict::Replace(marked)) = (got, verdict) {
            let _ = level.spawn_item(
                host,
                f64::from(spot[0]) + 0.5,
                f64::from(spot[1]) + 0.2,
                f64::from(spot[2]) + 0.5,
                marked,
                10,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{container_opened, container_spot};
    use mod_api::__private::game::{player_ref, BackendRefOf};
    use mod_api::prelude::{EntitiesHost, LevelBlocksBackend, LevelTimeBackend, PlayerWorldBackend, PlayersHost};
    use mod_api::*;
    use std::cell::RefCell;

    const CHEST: [i32; 3] = [10, 64, 10];
    const PLAYER: u128 = 0x329;

    fn level(dimension: DimensionKey) -> LevelRef {
        LevelRef::new(WorldEpoch::new(1), dimension)
    }

    /// A server with one player in `dimension`, recording the level of every container looked up.
    struct Opener {
        dimension: DimensionKey,
        looked_up: RefCell<Vec<(LevelRef, [i32; 3])>>,
    }

    impl Backend for Opener {}
    impl Host for Opener {
        fn backend(&self) -> Option<BackendRef<'_>> {
            Some(BackendRef::of(self))
        }
    }
    impl ServerHost for Opener {}
    mod_api::impl_backend_areas!(Opener, except(player_world, level_blocks, level_time));
    mod_api::impl_host_areas!(Opener, except(entities, players));
    mod_api::impl_server_host_areas!(Opener);
    impl EntitiesHost for Opener {
        fn level(&self, dimension: &str) -> Option<LevelRef> {
            (dimension == "minecraft:overworld").then(|| level(DimensionKey::OVERWORLD))
        }
    }
    impl PlayersHost for Opener {
        fn player(&self, uuid: u128) -> Option<PlayerRef> {
            (uuid == PLAYER).then(|| player_ref(EntityRef::new(WorldEpoch::new(1), 1), uuid))
        }
    }
    impl PlayerWorldBackend for Opener {
        fn player_level(&self, _: PlayerRef) -> Option<LevelRef> {
            Some(level(self.dimension))
        }
    }
    impl LevelTimeBackend for Opener {
        fn level_game_time(&self, _: LevelRef) -> Option<i64> {
            Some(0)
        }
    }
    impl LevelBlocksBackend for Opener {
        fn level_with_capability_site(&self, at: BlockSide, _: &mut dyn FnMut(&dyn LevelHost, BlockCapabilitySite)) -> Result<(), LevelReadError> {
            self.looked_up.borrow_mut().push((at.level, at.pos));
            Ok(())
        }
    }

    fn looked_up_by_an_open_in(dimension: DimensionKey) -> Vec<(LevelRef, [i32; 3])> {
        let mut host = Opener { dimension, looked_up: RefCell::new(Vec::new()) };
        container_opened(&mut host, PLAYER, CHEST);
        host.looked_up.into_inner()
    }

    #[test]
    fn open_in_another_dimension_never_reaches_the_overworld_chest() {
        assert_eq!(looked_up_by_an_open_in(DimensionKey::NETHER), []);
        assert_eq!(looked_up_by_an_open_in(DimensionKey::END), []);
    }

    #[test]
    fn open_in_the_overworld_sweeps_that_chest() {
        assert_eq!(looked_up_by_an_open_in(DimensionKey::OVERWORLD), [(level(DimensionKey::OVERWORLD), CHEST)]);
    }

    #[test]
    fn chest_on_a_flat_floor_puts_the_body_beside_it() {
        let spot = container_spot(CHEST, |at| at[1] == 64 && at != CHEST);
        assert_eq!(spot, Some([11, 64, 10]));
    }

    #[test]
    fn walled_in_barrel_keeps_the_body_on_its_lid() {
        assert_eq!(container_spot(CHEST, |at| at == [10, 65, 10]), Some([10, 65, 10]));
        assert_eq!(container_spot(CHEST, |_| false), None);
    }
}
