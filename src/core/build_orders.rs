use super::blueprint::Blueprint;
use super::build_menu::{self, EntryTarget};
use super::camp::{BuildOrder, Camp};
use super::claims::Claim;
use super::construction::{Kind, Stage};
use super::{corpses, damage, placement, site, work_orders_ui, Counts, Line, Pos};
use crate::line;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CancelOutcome {
    Cancelled,
    RefusedRepair,
    Missing,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DeconstructError {
    OutsideClaim { colony: String },
    TownHall,
    HutBlock,
    Grave,
    Protected,
    AlreadyOrdered,
    NotDeconstructable,
}

impl DeconstructError {
    pub fn line(&self) -> Line {
        match self {
            DeconstructError::OutsideClaim { colony } => {
                line!("message.foundry_settlements.deconstruct_outside", "Outside %s's claim.", colony)
            }
            DeconstructError::TownHall => {
                line!("message.foundry_settlements.deconstruct_town_hall", "The town hall cannot be deconstructed.")
            }
            DeconstructError::HutBlock => {
                line!("message.foundry_settlements.deconstruct_hut", "Hut blocks cannot be deconstructed here; remove the hut from its window.")
            }
            DeconstructError::Grave => {
                line!("message.foundry_settlements.deconstruct_grave", "Graves cannot be deconstructed.")
            }
            DeconstructError::Protected => {
                line!("message.foundry_settlements.deconstruct_protected", "That block is protected and cannot be deconstructed.")
            }
            DeconstructError::AlreadyOrdered => {
                line!("message.foundry_settlements.deconstruct_already", "That structure already has an open order.")
            }
            DeconstructError::NotDeconstructable => {
                line!("message.foundry_settlements.deconstruct_invalid", "Only built props and player-built structures can be deconstructed.")
            }
        }
    }
}

pub fn is_repair(order: &BuildOrder) -> bool {
    order.kind == Kind::Repair || order.ghosts
}

pub fn can_cancel_in_build_window(order: &BuildOrder) -> bool {
    !order.done && !is_repair(order)
}

pub fn cancel_placed_order(camp: &mut Camp, id: u32) -> CancelOutcome {
    let Some(order) = camp.orders.iter().find(|o| o.id == id && !o.done) else {
        return CancelOutcome::Missing;
    };
    if is_repair(order) {
        return CancelOutcome::RefusedRepair;
    }
    if camp.cancel_order(id) {
        CancelOutcome::Cancelled
    } else {
        CancelOutcome::Missing
    }
}

pub fn step_order_priority(camp: &mut Camp, id: u32, up: bool) -> Option<i32> {
    work_orders_ui::step_priority(camp, id, up)
}

pub fn missing_materials(camp: &Camp, order: &BuildOrder, stock: &Counts) -> Vec<(String, u32)> {
    if order.kind == Kind::Remove {
        return Vec::new();
    }
    let mut bill: Vec<(String, u32)> = order.blueprint.bill().into_iter().collect();
    bill.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    if !camp.rt.build_need.is_empty() {
        return bill
            .into_iter()
            .filter_map(|(item, n)| {
                let need = camp.rt.build_need.get(&item).copied().unwrap_or(0);
                (need > 0).then(|| (item, n.min(need)))
            })
            .collect();
    }
    placement::missing_materials(&bill, stock)
}

pub(crate) fn order_covers(order: &BuildOrder, pos: Pos) -> bool {
    (0..order.blueprint.parts.len()).any(|i| order.part_pos(i) == pos)
}

fn find_catalogue_block_item(camp: &Camp, block_id: &str) -> Option<String> {
    build_menu::catalogue_for(camp).into_iter().find_map(|e| match e.target {
        EntryTarget::Block { block, item } if block == block_id => Some(item),
        _ => None,
    })
}

pub fn order_deconstruct(
    camp: &mut Camp,
    claim: &Claim,
    pos: Pos,
    block_id: &str,
    is_container: bool,
) -> Result<u32, DeconstructError> {
    if !claim.holds(pos) {
        return Err(DeconstructError::OutsideClaim { colony: camp.name.clone() });
    }
    if camp.hall == Some(pos) || block_id == damage::TOWN_HALL {
        return Err(DeconstructError::TownHall);
    }
    if block_id.starts_with("foundry_settlements:hut_")
        || camp.workplaces.iter().any(|w| w.origin == pos || w.station == pos)
    {
        return Err(DeconstructError::HutBlock);
    }
    if block_id == corpses::NAMED_GRAVE
        || block_id == corpses::GRAVE
        || block_id == corpses::BLOCK
        || camp.burials.iter().any(|b| b.grave == pos)
    {
        return Err(DeconstructError::Grave);
    }
    if site::is_protected(block_id, is_container) {
        return Err(DeconstructError::Protected);
    }
    if camp.orders.iter().any(|o| !o.done && !o.ghosts && order_covers(o, pos)) {
        return Err(DeconstructError::AlreadyOrdered);
    }
    if let Some(standing) = camp.standing_orders().into_iter().find(|o| order_covers(o, pos)) {
        if standing.blueprint.workplace().is_some() {
            return Err(DeconstructError::HutBlock);
        }
        let bp = standing.blueprint.clone();
        let origin = standing.origin;
        let rot = standing.rot;
        return Ok(push_remove_order(camp, bp, origin, rot));
    }
    let Some(item) = find_catalogue_block_item(camp, block_id) else {
        return Err(DeconstructError::NotDeconstructable);
    };
    let bp = placement::block_blueprint(block_id, &item);
    Ok(push_remove_order(camp, bp, pos, 0))
}

fn push_remove_order(camp: &mut Camp, blueprint: Blueprint, origin: Pos, rot: u8) -> u32 {
    let id = camp.next();
    camp.orders.push(BuildOrder {
        id,
        blueprint,
        origin,
        rot: rot % 4,
        staging: None,
        urgent: false,
        done: false,
        clear: false,
        builders: Vec::new(),
        reserve: None,
        stage: Stage::Remove,
        kind: Kind::Remove,
        priority: 0,
        claimed_by: None,
        claimed_hut: None,
        ghosts: false,
        clear_total: 0,
        fill_total: 0,
    });
    camp.rt.last_plan = None;
    id
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::blueprint::{Blueprint, Part};
    use crate::core::construction;
    use crate::core::furniture;
    use crate::core::{BlockView, ColonistId, Face, Reason, Vec3, Work, World};
    use std::collections::HashMap;

    #[derive(Default)]
    struct StockWorld {
        containers: HashMap<Pos, Counts>,
    }

    impl World for StockWorld {
        fn time(&self) -> u64 { 0 }
        fn is_night(&self) -> bool { false }
        fn colonist_pos(&self, _c: ColonistId) -> Option<Vec3> { None }
        fn walk_to(&mut self, _c: ColonistId, _target: Pos, _speed: f64) {}
        fn stop(&mut self, _c: ColonistId) {}
        fn block(&self, _p: Pos) -> BlockView { BlockView::Air }
        fn container(&self, p: Pos) -> Option<Counts> { self.containers.get(&p).cloned() }
        fn cargo(&self, _c: ColonistId) -> Counts { Counts::new() }
        fn take(&mut self, _c: ColonistId, _from: Pos, _face: Face, _item: &str, _n: u32) -> Result<u32, Reason> { Ok(0) }
        fn put(&mut self, _c: ColonistId, _to: Pos, _face: Face, _item: &str, _n: u32) -> Result<u32, Reason> { Ok(0) }
        fn place(&mut self, _c: ColonistId, _pos: Pos, _item: &str, _yaw: Option<f32>, _props: &[(String, String)]) -> Result<(), Reason> { Ok(()) }
        fn harvest(&mut self, _c: ColonistId, _pos: Pos) -> Result<(), Reason> { Ok(()) }
        fn use_on(&mut self, _c: ColonistId, _pos: Pos, _item: &str) -> Result<(), Reason> { Ok(()) }
        fn eat(&mut self, _c: ColonistId, _item: &str) -> Result<u32, Reason> { Ok(0) }
        fn sleep(&mut self, _c: ColonistId, _bed: Option<Pos>) -> Result<(), Reason> { Ok(()) }
        fn stock_take(&mut self, from: Pos, item: &str, n: u32) -> u32 {
            let Some(c) = self.containers.get_mut(&from) else { return 0 };
            let have = c.get(item).copied().unwrap_or(0);
            let took = have.min(n);
            if took == have { c.remove(item); } else { c.insert(item.to_owned(), have - took); }
            took
        }
        fn stock_give(&mut self, to: Pos, item: &str, n: u32) -> u32 {
            let Some(c) = self.containers.get_mut(&to) else { return 0 };
            *c.entry(item.to_owned()).or_default() += n;
            n
        }
    }

    fn single_bp(name: &str, block: &str) -> Blueprint {
        Blueprint {
            name: name.into(),
            parts: vec![Part { at: [0, 0, 0], block: block.into(), item: block.into(), facing: None, props: Vec::new() }],
            style: None,
            graves: Vec::new(),
            volume: None,
        }
    }

    #[test]
    fn cancel_placed_order_refunds_staged_materials_to_stockpile() {
        let mut w = StockWorld::default();
        let stock_pos = [0, 64, 0];
        let staging_pos = [3, 64, 0];
        w.containers.insert(stock_pos, Counts::new());
        w.containers.insert(staging_pos, [("minecraft:oak_planks".into(), 6), ("minecraft:cobblestone".into(), 4)].into_iter().collect());

        let mut camp = Camp::new(1, "Ashford", stock_pos);
        camp.rt.stockpiles = vec![stock_pos];
        let bp = single_bp("oak_planks", "minecraft:oak_planks");
        let id = camp.place_order(bp, [5, 64, 0], 0, Some(staging_pos), &[], None).unwrap();

        assert_eq!(cancel_placed_order(&mut camp, id), CancelOutcome::Cancelled);
        assert!(camp.orders.is_empty());
        assert_eq!(camp.rt.returns, vec![staging_pos]);

        camp.pay_returns(&mut w);
        assert_eq!(w.containers.get(&staging_pos).and_then(|c| c.get("minecraft:oak_planks")).copied().unwrap_or(0), 0);
        assert_eq!(w.containers[&stock_pos].get("minecraft:oak_planks").copied(), Some(6));
        assert_eq!(w.containers[&stock_pos].get("minecraft:cobblestone").copied(), Some(4));
    }

    #[test]
    fn repair_orders_cannot_be_cancelled_from_build_window() {
        let mut camp = Camp::new(1, "Ashford", [0, 64, 0]);
        let bp = single_bp("repair_wall", "minecraft:cobblestone");
        let repair_id = camp.place_order(bp.clone(), [4, 64, 0], 0, None, &[], None).unwrap();
        camp.orders.iter_mut().find(|o| o.id == repair_id).unwrap().kind = Kind::Repair;

        let ghost_id = camp.place_order(bp, [8, 64, 0], 0, None, &[], None).unwrap();
        camp.orders.iter_mut().find(|o| o.id == ghost_id).unwrap().ghosts = true;

        assert!(!can_cancel_in_build_window(camp.orders.iter().find(|o| o.id == repair_id).unwrap()));
        assert!(!can_cancel_in_build_window(camp.orders.iter().find(|o| o.id == ghost_id).unwrap()));
        assert_eq!(cancel_placed_order(&mut camp, repair_id), CancelOutcome::RefusedRepair);
        assert_eq!(cancel_placed_order(&mut camp, ghost_id), CancelOutcome::RefusedRepair);
        assert_eq!(camp.orders.len(), 2);
    }

    #[test]
    fn priority_step_reorders_placed_list_and_builder_selection() {
        let mut camp = Camp::new(1, "Ashford", [0, 64, 0]);
        let builder = camp.recruit(1, "Bea", 0).unwrap();
        let a = camp.place_order(single_bp("a", "minecraft:oak_planks"), [4, 64, 0], 0, None, &[], None).unwrap();
        let b = camp.place_order(single_bp("b", "minecraft:cobblestone"), [8, 64, 0], 0, None, &[], None).unwrap();
        let c = camp.place_order(single_bp("c", "minecraft:bricks"), [12, 64, 0], 0, None, &[], None).unwrap();

        assert_eq!(work_orders_ui::sorted(&camp).iter().map(|o| o.id).collect::<Vec<_>>(), vec![a, b, c]);
        assert_eq!(step_order_priority(&mut camp, c, true), Some(1));
        assert_eq!(step_order_priority(&mut camp, c, true), Some(2));
        assert_eq!(step_order_priority(&mut camp, a, false), Some(-1));

        assert_eq!(work_orders_ui::sorted(&camp).iter().map(|o| o.id).collect::<Vec<_>>(), vec![c, b, a]);
        let picked = construction::pick_order(&camp.orders, builder).unwrap();
        assert_eq!(camp.orders[picked].id, c);
    }

    #[test]
    fn deconstruct_refuses_hut_town_hall_grave_protected_and_outside_claim() {
        let mut camp = Camp::new(1, "Ashford", [0, 64, 0]);
        camp.hall = Some([0, 64, 0]);
        camp.burials.push(corpses::Burial { name: "Ada".into(), grave: [2, 64, 0], died: 0, buried: 0, hut: None, body: None });
        let hut_id = camp.place_order(super::super::blueprint::hut(Work::Farm, 1), [10, 64, 0], 0, None, &[], None).unwrap();
        camp.finish_order(hut_id, 1);
        let claim = Claim::of(&camp);

        assert!(matches!(order_deconstruct(&mut camp, &claim, [500, 64, 500], furniture::DINING_TABLE, false), Err(DeconstructError::OutsideClaim { .. })));
        assert_eq!(order_deconstruct(&mut camp, &claim, [0, 64, 0], damage::TOWN_HALL, false), Err(DeconstructError::TownHall));
        assert_eq!(order_deconstruct(&mut camp, &claim, [1, 64, 0], damage::TOWN_HALL, false), Err(DeconstructError::TownHall));
        assert_eq!(order_deconstruct(&mut camp, &claim, [10, 64, 0], "foundry_settlements:hut_farm", false), Err(DeconstructError::HutBlock));
        assert_eq!(order_deconstruct(&mut camp, &claim, [3, 64, 0], "foundry_settlements:hut_builder", false), Err(DeconstructError::HutBlock));
        assert_eq!(order_deconstruct(&mut camp, &claim, [2, 64, 0], "minecraft:oak_planks", false), Err(DeconstructError::Grave));
        assert_eq!(order_deconstruct(&mut camp, &claim, [4, 64, 0], corpses::NAMED_GRAVE, false), Err(DeconstructError::Grave));
        assert_eq!(order_deconstruct(&mut camp, &claim, [5, 64, 0], "minecraft:bedrock", false), Err(DeconstructError::Protected));
        assert_eq!(order_deconstruct(&mut camp, &claim, [6, 64, 0], "minecraft:chest", true), Err(DeconstructError::Protected));
        assert_eq!(order_deconstruct(&mut camp, &claim, [7, 64, 0], "minecraft:dirt", false), Err(DeconstructError::NotDeconstructable));
    }

    #[test]
    fn deconstruct_built_prop_and_structure_orders_removal_and_refunds_to_stock() {
        let mut w = StockWorld::default();
        let stock_pos = [0, 64, 0];
        w.containers.insert(stock_pos, Counts::new());
        let mut camp = Camp::new(1, "Ashford", stock_pos);
        camp.rt.stockpiles = vec![stock_pos];
        let claim = Claim::of(&camp);

        // Built prop clicked directly inside claim.
        let prop_pos = [3, 64, 0];
        let prop_order = order_deconstruct(&mut camp, &claim, prop_pos, furniture::DINING_TABLE, false).unwrap();
        assert_eq!(camp.orders.iter().find(|o| o.id == prop_order).unwrap().kind, Kind::Remove);
        assert_eq!(order_deconstruct(&mut camp, &claim, prop_pos, furniture::DINING_TABLE, false), Err(DeconstructError::AlreadyOrdered));
        assert!(camp.finish_order(prop_order, 10));
        camp.pay_refunds(&mut w);
        assert_eq!(w.containers[&stock_pos].get(furniture::DINING_TABLE).copied(), Some(1));

        // Player-built multi-block structure.
        let wall_bp = Blueprint {
            name: "wall".into(),
            parts: vec![
                Part { at: [0, 0, 0], block: "minecraft:cobblestone".into(), item: "minecraft:cobblestone".into(), facing: None, props: Vec::new() },
                Part { at: [1, 0, 0], block: "minecraft:cobblestone".into(), item: "minecraft:cobblestone".into(), facing: None, props: Vec::new() },
            ],
            style: None,
            graves: Vec::new(),
            volume: None,
        };
        let built_id = camp.place_order(wall_bp, [6, 64, 0], 0, None, &[], None).unwrap();
        camp.finish_order(built_id, 20);

        let rm_id = order_deconstruct(&mut camp, &claim, [7, 64, 0], "minecraft:cobblestone", false).unwrap();
        assert!(camp.finish_order(rm_id, 30));
        camp.pay_refunds(&mut w);
        assert_eq!(w.containers[&stock_pos].get("minecraft:cobblestone").copied(), Some(2));
    }
}
