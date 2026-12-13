use super::blueprint;
use super::camp::Camp;
use super::claims::Claim;
use super::construction::Kind;
use super::damage;
use super::permissions::Action;
use super::placement::CellState;
use super::Pos;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub pos: Pos,
    pub block: String,
    pub item: String,
    pub props: Vec<(String, String)>,
    pub turn: Option<u8>,
    pub order: Option<u32>,
    pub repair: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Decision {
    Refused,
    Missing,
    Needs(String),
    Place(Target),
}

pub fn decide(camp: &Camp, player: u128, pos: Pos, cell: &CellState, held: Option<&str>) -> Decision {
    if !camp.permissions.is_member(player, camp.owner) || !camp.can(player, Action::PlaceBlocks) || !Claim::of(camp).holds(pos) {
        return Decision::Refused;
    }
    let Some(pos) = first_half(camp, pos) else { return Decision::Missing };
    if !Claim::of(camp).holds(pos) {
        return Decision::Refused;
    }
    if !matches!(cell, CellState::Air | CellState::Fluid) {
        return Decision::Missing;
    }
    if camp.damage.get(pos).is_some_and(|g| g.item.is_none()) {
        return Decision::Missing;
    }
    let repair = camp.damage.get(pos).and_then(|g| {
        g.item.as_ref().map(|item| Target {
            pos,
            block: g.block.clone(),
            item: item.clone(),
            props: damage::restorable(&g.props),
            turn: None,
            order: camp.orders.iter().find(|o| !o.done && o.ghosts && (0..o.blueprint.parts.len()).any(|i| o.part_pos(i) == pos)).map(|o| o.id),
            repair: true,
        })
    });
    let target = repair.or_else(|| camp.orders.iter().filter(|o| !o.done && !o.ghosts && o.kind != Kind::Remove).find_map(|o| {
        o.blueprint.parts.iter().enumerate().find(|(i, _)| o.part_pos(*i) == pos).map(|(_, p)| Target {
            pos,
            block: p.block.clone(),
            item: p.item.clone(),
            props: blueprint::rotate_props(&p.props, o.rot),
            turn: p.facing.map(|f| (f + o.rot) % 4),
            order: Some(o.id),
            repair: false,
        })
    }));
    let Some(target) = target else { return Decision::Missing };
    if held != Some(target.item.as_str()) {
        return Decision::Needs(target.item);
    }
    Decision::Place(target)
}

/// The cell a contribution into `pos` places: a repair ghost's second half (door top, bed head) is placed from its
/// first half, and None where that half has no ghost.
fn first_half(camp: &Camp, pos: Pos) -> Option<Pos> {
    let Some(ghost) = camp.damage.get(pos).filter(|g| damage::prop(&g.props, "half") == Some("upper") || damage::prop(&g.props, "part") == Some("head")) else {
        return Some(pos);
    };
    damage::partner(pos, &ghost.block, &ghost.props).filter(|other| camp.damage.get(*other).is_some_and(|g| g.block == ghost.block))
}

pub fn placed(camp: &mut Camp, target: &Target) {
    if let Some(order) = target.order {
        camp.release_order_material(order, &target.item, 1);
    }
    if target.repair {
        camp.settle_ghost(target.pos);
    }
    camp.rt.last_plan = None;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::blueprint::{Blueprint, Part};

    const POS: Pos = [5, 64, 0];
    const ITEM: &str = "minecraft:oak_planks";

    fn setup() -> (Camp, u32) {
        let mut camp = Camp::new(1, "Test", [0, 64, 0]);
        let bp = Blueprint {
            name: "wall".into(),
            parts: vec![Part { at: [0, 0, 0], block: ITEM.into(), item: ITEM.into(), facing: None, props: Vec::new() }],
            style: None,
            graves: Vec::new(),
            volume: None,
        };
        let id = camp.place_order(bp, POS, 0, None, &[], None).unwrap();
        (camp, id)
    }

    #[test]
    fn checks_identity_item_and_live_cell() {
        let (mut camp, id) = setup();
        assert!(matches!(decide(&camp, 1, POS, &CellState::Air, Some(ITEM)), Decision::Place(_)));
        assert_eq!(decide(&camp, 1, POS, &CellState::Air, Some("minecraft:stone")), Decision::Needs(ITEM.into()));
        assert_eq!(decide(&camp, 2, POS, &CellState::Air, Some(ITEM)), Decision::Refused);
        assert_eq!(decide(&camp, 1, [999, 64, 0], &CellState::Air, Some(ITEM)), Decision::Refused);
        camp.permissions.set_rank(2, super::super::permissions::Rank::Friend);
        camp.permissions.set(super::super::permissions::Rank::Friend, Action::PlaceBlocks, false).unwrap();
        assert_eq!(decide(&camp, 2, POS, &CellState::Air, Some(ITEM)), Decision::Refused);
        assert_eq!(decide(&camp, 1, POS, &CellState::Solid { id: ITEM.into(), container: false }, Some(ITEM)), Decision::Missing);
        camp.orders.iter_mut().find(|o| o.id == id).unwrap().done = true;
        assert_eq!(decide(&camp, 1, POS, &CellState::Air, Some(ITEM)), Decision::Missing);
    }

    #[test]
    fn placement_releases_one_order_reservation() {
        let (mut camp, id) = setup();
        let stock = [1, 64, 0];
        camp.rt.build_supply.set_order(id, vec![(stock, ITEM.into(), 2)], Vec::new());
        let Decision::Place(target) = decide(&camp, 1, POS, &CellState::Air, Some(ITEM)) else { panic!("expected contribution") };
        placed(&mut camp, &target);
        assert_eq!(camp.rt.build_supply.reserved_at(stock, ITEM), 1);
    }

    #[test]
    fn repair_target_uses_recorded_item_and_orientation() {
        let (mut camp, id) = setup();
        camp.orders.iter_mut().find(|o| o.id == id).unwrap().done = true;
        camp.rt.damage.settings.cap = usize::MAX;
        let seen = damage::Seen { pos: POS, block: ITEM.into(), props: vec![("axis".into(), "x".into())], turned: false };
        assert!(camp.record_removed(POS, vec![seen], 0));
        let Decision::Place(target) = decide(&camp, 1, POS, &CellState::Air, Some(ITEM)) else { panic!("expected repair") };
        assert!(target.repair);
        assert_eq!(target.props, vec![("axis".into(), "x".into())]);
        placed(&mut camp, &target);
        assert!(camp.damage.get(POS).is_none());
    }

    #[test]
    fn rotated_order_preserves_builder_facing() {
        let (mut camp, _) = setup();
        camp.orders[0].blueprint.parts[0].facing = Some(3);
        camp.orders[0].rot = 2;
        let Decision::Place(target) = decide(&camp, 1, POS, &CellState::Air, Some(ITEM)) else { panic!("expected contribution") };
        assert_eq!(target.turn, Some(1));
    }
}
