//! A container opens: what may not stay in it comes out. Only in the overworld, where the sweeps' levels and camps are.
use super::{ae2, legacy_sweep, part_player};
use mod_api::*;

/// The overworld, if `player` is in it: `pos` of an open in another dimension names a different container.
fn opener_overworld(host: &dyn ServerHost, player: u128) -> Option<LevelRef> {
    let overworld = host.level(super::DIMENSION)?;
    (host.player(player)?.level(host) == Some(overworld)).then_some(overworld)
}

pub fn container_opened(host: &mut dyn ServerHost, player: u128, pos: [i32; 3]) {
    let Some(level) = opener_overworld(&*host, player) else { return };
    part_player::container_opened(host, level, pos, player);
    legacy_sweep::container_opened(host, level, pos);
    ae2::container_opened(host, level, pos);
}

#[cfg(test)]
mod tests {
    use super::container_opened;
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
        dimension: Option<DimensionKey>,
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
            (uuid == PLAYER).then(|| player_ref(WorldEpoch::new(1), PlayerRecord::new(1).expect("a nonzero record"), uuid))
        }
    }
    impl PlayerWorldBackend for Opener {
        fn player_level(&self, _: PlayerRef) -> Option<LevelRef> {
            self.dimension.map(level)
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

    fn looked_up_by_an_open(player: u128, dimension: Option<DimensionKey>) -> Vec<(LevelRef, [i32; 3])> {
        let mut host = Opener { dimension, looked_up: RefCell::new(Vec::new()) };
        container_opened(&mut host, player, CHEST);
        host.looked_up.into_inner()
    }

    #[test]
    fn open_in_another_dimension_never_reaches_the_overworld_chest() {
        assert_eq!(looked_up_by_an_open(PLAYER, Some(DimensionKey::NETHER)), []);
        assert_eq!(looked_up_by_an_open(PLAYER, Some(DimensionKey::END)), []);
    }

    #[test]
    fn open_by_an_opener_with_no_known_level_looks_nothing_up() {
        assert_eq!(looked_up_by_an_open(PLAYER, None), []);
        assert_eq!(looked_up_by_an_open(PLAYER + 1, Some(DimensionKey::OVERWORLD)), []);
    }

    #[test]
    fn open_in_the_overworld_runs_the_part_strip_the_body_sweep_and_the_thaw_on_that_chest() {
        let chest = (level(DimensionKey::OVERWORLD), CHEST);
        assert_eq!(looked_up_by_an_open(PLAYER, Some(DimensionKey::OVERWORLD)), [chest, chest, chest]);
    }
}
