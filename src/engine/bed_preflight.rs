use crate::core::beds::{geometry::Facing, preflight::{self, Preflight, VerifiedFootprint}};
use crate::core::{permissions::Action, Pos};
use mod_api::*;

pub(crate) struct Checks<'a> {
    pub(crate) host: &'a mut dyn ServerHost,
    pub(crate) level: LevelRef,
    pub(crate) player: PlayerRef,
}

impl Preflight for Checks<'_> {
    fn outside_transaction(&mut self) -> bool {
        self.host.current_transaction(|_, _| ()).is_none()
    }
    fn allowed(&mut self, pos: Pos) -> bool {
        super::townhall::may_with(self.player.uuid(), pos, Action::PlaceBlocks, || super::townhall::op_bypass(&*self.host, self.player.uuid()))
    }
    fn replaceable(&mut self, pos: Pos) -> bool {
        self.level.block_state(&*self.host, pos).is_some_and(|state| self.host.block_states().replaceable(state) == Some(true))
    }
    fn supported(&mut self, pos: Pos) -> bool {
        pos[1].checked_sub(1).is_some_and(|y| self.level.block_face_sturdy(&*self.host, [pos[0], y, pos[2]], BlockFace::Up, SupportType::Full) == Some(true))
    }
    fn unoccupied(&mut self, pos: Pos) -> bool {
        let min = pos.map(f64::from);
        let max = min.map(|v| v + 1.0);
        let mut occupied = false;
        self.level.visit_entities_in(&*self.host, min, max, &mut |entity| {
            if entity.is_alive(&*self.host) != Some(false) && self.host.living(entity).is_some() { occupied = true; }
            std::ops::ControlFlow::Continue(())
        }).is_ok() && !occupied
    }
    fn probe(&mut self, pos: Pos) -> bool {
        self.host.current_transaction(|_, _| ()).is_none() && super::world::exact_placement_probe(self.host, self.level, pos, log::Level::Warn).is_ok()
    }
}

pub(crate) fn verify(host: &mut dyn ServerHost, player: PlayerRef, level: LevelRef, anchor: Pos, facing: Facing) -> Option<VerifiedFootprint> {
    let body = player.body(&*host)?;
    if player.is_fake(&*host) != Some(false) || body.entity().is_alive(&*host) != Some(true) || player.level(&*host) != Some(level) { return None; }
    preflight::verify(&mut Checks { host, level, player }, anchor, facing)
}

pub(crate) fn veto_missing(footprint: &VerifiedFootprint, expected: [(Pos, BlockState); 4], event: &EntityPlaceEvent) -> Flow {
    let Placement::Multi(writes) = &event.placement else { return Flow::Cancel };
    if !footprint.contains_all(expected.iter().map(|(pos, _)| *pos)) { return Flow::Cancel; }
    if expected.iter().all(|(pos, state)| writes.iter().any(|write| [write.pos.x, write.pos.y, write.pos.z] == *pos && write.state == *state)) { Flow::Continue } else { Flow::Cancel }
}
