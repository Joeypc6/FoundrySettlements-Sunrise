use super::blueprint::{self, Blueprint, Part};
use super::build_menu::{format_cost, EntryTarget};
use super::camp::{overlaps, union, BuildOrder, Camp};
use super::claims::Claim;
use super::modules::item_name;
use super::preview::{self, Ghost};
use super::site;
use super::work_spot;
use super::{Counts, Line, Pos};
use crate::line;
use std::collections::HashSet;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CellState {
    Air,
    Fluid,
    Solid { id: String, container: bool },
    Unloaded,
}

/// Whether a placement takes the block for a fluid, or fire: neither air nor a floor.
pub fn is_fluid(id: &str) -> bool {
    matches!(
        id,
        "minecraft:water"
            | "minecraft:lava"
            | "minecraft:bubble_column"
            | "minecraft:fire"
            | "minecraft:soul_fire"
            | "foundry_settlements:flood_water"
            | "foundry_settlements:event_lava"
    )
}

impl CellState {
    pub fn is_floor(&self) -> bool {
        matches!(self, CellState::Solid { .. })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlacementError {
    OutsideLand { colony: String },
    OtherClaim { colony: String },
    OverlapsOrder { building: String, order_id: u32 },
    RestrictedZone(Pos),
    Blocked { pos: Pos, block: String },
    WaterBelow(Pos),
    NoFloor(Pos),
    WorkSpotBlocked(Pos),
    WrongBuilding(super::workstation_rule::Violation),
    ZoneNotSupported,
}

impl PlacementError {
    pub fn line(&self) -> Line {
        match self {
            PlacementError::OutsideLand { colony } => {
                line!("error.foundry_settlements.plot_off_land", "the plot reaches past %s's land", colony.clone())
            }
            PlacementError::OtherClaim { colony } => {
                line!("error.foundry_settlements.overlaps_claim", "reaches into %s's claim", colony.clone())
            }
            PlacementError::OverlapsOrder { building, order_id } => line!(
                "error.foundry_settlements.overlaps_building",
                "the building (with room for its upgrades) overlaps %s's plot (order #%s)",
                building.clone(),
                *order_id
            ),
            PlacementError::RestrictedZone(p) => line!(
                "error.foundry_settlements.overlaps_restricted",
                "the blueprint overlaps a restricted zone at %s",
                super::line::coords_list(*p)
            ),
            PlacementError::Blocked { block, .. } => line!(
                "error.foundry_settlements.placement_blocked",
                "blocked by %s which may not be cleared",
                item_name(block)
            ),
            PlacementError::WaterBelow(_) => {
                line!("error.foundry_settlements.mining_water_below", "water lies in the ground below")
            }
            PlacementError::NoFloor(_) => line!("error.foundry_settlements.placement_no_floor", "needs a solid floor underneath"),
            PlacementError::WorkSpotBlocked(_) => {
                line!("error.foundry_settlements.placement_work_spot", "the work spot in front of the station is blocked")
            }
            PlacementError::WrongBuilding(v) => v.line(),
            PlacementError::ZoneNotSupported => line!("error.foundry_settlements.placement_zone_pending", "zone placement uses the zone tool"),
        }
    }
}

pub fn rotate_step(rot: u8, delta: i32) -> u8 {
    (i32::from(rot) + delta).rem_euclid(4) as u8
}

pub fn has_facing(block: &str) -> bool {
    let short = super::short(block);
    blueprint::two_part(block)
        || short.ends_with("_stairs")
        || short.ends_with("_door")
        || short.ends_with("_trapdoor")
        || short.ends_with("_fence_gate")
        || short.ends_with("_bed")
        || short.ends_with("_furnace")
        || short.ends_with("_chest")
        || short.ends_with("_banner")
        || short.ends_with("_sign")
        || short.ends_with("_button")
        || short.starts_with("sculpture_")
        || short.starts_with("hut_")
        || short == "rf_converter"
        || block.strip_prefix("foundry_settlements:").is_some_and(|path| path.ends_with("_chair") || path.ends_with("_dining_table"))
        || matches!(
            short,
            "chest"
                | "trapped_chest"
                | "ender_chest"
                | "barrel"
                | "furnace"
                | "blast_furnace"
                | "smoker"
                | "stonecutter"
                | "lectern"
                | "loom"
                | "crafter"
                | "grindstone"
                | "anvil"
                | "bell"
                | "campfire"
                | "soul_campfire"
                | "ladder"
                | "lever"
                | "painting"
                | "ice_box"
                | "dining_table"
                | "chair"
                | "butcher_table"
                | "fireplace"
                | "fabrication_bench"
                | "sculptors_table"
                | "prisoner_cot"
                | "animal_bed"
                | "medium_animal_bed"
                | "large_animal_bed"
                | "animal_sleeping_spot"
                | "wedding_spot"
                | "stirling_generator"
                | "steam_alloy_smelter"
                | "charging_station"
                | "oak_full_drawers_4"
        )
}

pub fn block_blueprint(block: &str, item: &str) -> Blueprint {
    let oriented = has_facing(block);
    // Part::facing 2 = north matches props [("facing", "north")] across all four clockwise turns.
    let (facing, props) = if oriented {
        (Some(2), vec![("facing".to_owned(), "north".to_owned())])
    } else {
        (None, Vec::new())
    };
    Blueprint {
        name: format!("build_{}", super::short(block)),
        parts: vec![Part { at: [0, 0, 0], block: block.to_owned(), item: item.to_owned(), facing, props }],
        style: None,
        graves: Vec::new(),
        volume: None,
    }
}

pub fn entry_block_blueprint(target: &EntryTarget) -> Option<Blueprint> {
    match target {
        EntryTarget::Block { block, item } => Some(block_blueprint(block, item)),
        EntryTarget::Hut { .. } | EntryTarget::Zone(_) => None,
    }
}

fn probe(bp: &Blueprint, origin: Pos, rot: u8) -> BuildOrder {
    BuildOrder {
        id: 0,
        blueprint: bp.clone(),
        origin,
        rot: rot % 4,
        staging: None,
        urgent: false,
        done: false,
        clear: false,
        builders: Vec::new(),
        reserve: None,
        stage: Default::default(),
        kind: Default::default(),
        priority: 0,
        claimed_by: None,
        claimed_hut: None,
        ghosts: false,
        clear_total: 0,
        fill_total: 0,
    }
}

pub fn footprint(bp: &Blueprint, origin: Pos, rot: u8, levels: &[Blueprint]) -> (Pos, Pos) {
    let rot = rot % 4;
    let mut plot = preview::plot_of(bp, origin, rot, levels);
    let order = probe(bp, origin, rot);
    for (i, part) in bp.parts.iter().enumerate() {
        let at = order.part_pos(i);
        let turn = part.facing.map(|f| (f + rot) % 4);
        for (other, _, _) in blueprint::companions(&part.block, at, turn) {
            plot = union(plot, (other, other));
        }
    }
    if bp.building_id().is_some_and(|b| super::mine_ask::is_mining_site(&b)) {
        plot = super::mine_ask::site_plot(plot);
    }
    plot
}

pub fn ghost_of(bp: &Blueprint, origin: Pos, rot: u8, plot: (Pos, Pos)) -> Ghost {
    let rot = rot % 4;
    let mut g = preview::of_blueprint(bp, origin, rot, plot);
    g.spots = work_spot::spots_of(bp, origin, rot).into_iter().map(|(_, spot)| spot).collect();
    let order = probe(bp, origin, rot);
    let existing: HashSet<Pos> = (0..bp.parts.len()).map(|i| order.part_pos(i)).collect();
    for (i, part) in bp.parts.iter().enumerate() {
        let at = order.part_pos(i);
        let turn = part.facing.map(|f| (f + rot) % 4);
        for (other, prop, value) in blueprint::companions(&part.block, at, turn) {
            if !existing.contains(&other) {
                let mut props = blueprint::rotate_props(&part.props, rot);
                if let Some(slot) = props.iter_mut().find(|(k, _)| k == prop) {
                    slot.1 = value;
                } else {
                    props.push((prop.to_owned(), value));
                }
                g.push(other, &part.block, props, &part.item);
            }
        }
    }
    g
}

pub fn validate(
    camp: &Camp,
    claim: &Claim,
    bp: &Blueprint,
    origin: Pos,
    rot: u8,
    plot: (Pos, Pos),
    cell: impl Fn(Pos) -> CellState,
) -> Result<(), PlacementError> {
    validate_with_claims(camp, claim, &[], bp, origin, rot, plot, cell)
}

pub fn validate_with_claims(
    camp: &Camp,
    claim: &Claim,
    other_claims: &[Claim],
    bp: &Blueprint,
    origin: Pos,
    rot: u8,
    plot: (Pos, Pos),
    cell: impl Fn(Pos) -> CellState,
) -> Result<(), PlacementError> {
    let rot = rot % 4;
    let (a, b) = plot;
    for [x, z] in [[a[0], a[2]], [a[0], b[2]], [b[0], a[2]], [b[0], b[2]]] {
        if let Some(other) = other_claims.iter().find(|c| c.holds([x, a[1], z])) {
            return Err(PlacementError::OtherClaim { colony: other.name.clone() });
        }
        if !claim.holds([x, a[1], z]) {
            return Err(PlacementError::OutsideLand { colony: claim.name.clone() });
        }
    }
    if let Some(other) = camp.orders.iter().find(|o| !o.ghosts && o.held().any(|held| overlaps(plot, held))) {
        return Err(PlacementError::OverlapsOrder {
            building: other.blueprint.name.replace('_', " "),
            order_id: other.id,
        });
    }
    let order = probe(bp, origin, rot);
    let mut occupied: Vec<(Pos, &str)> = Vec::with_capacity(bp.parts.len());
    let mut occupied_set: HashSet<Pos> = HashSet::with_capacity(bp.parts.len());
    for (i, part) in bp.parts.iter().enumerate() {
        let at = order.part_pos(i);
        if camp.restricted(at) {
            return Err(PlacementError::RestrictedZone(at));
        }
        occupied.push((at, part.block.as_str()));
        occupied_set.insert(at);
        let turn = part.facing.map(|f| (f + rot) % 4);
        for (other, _, _) in blueprint::companions(&part.block, at, turn) {
            if camp.restricted(other) {
                return Err(PlacementError::RestrictedZone(other));
            }
            occupied.push((other, part.block.as_str()));
            occupied_set.insert(other);
        }
    }
    for &(p, want) in &occupied {
        match cell(p) {
            CellState::Unloaded => return Err(PlacementError::NoFloor(p)),
            CellState::Solid { id, container } if !blueprint::same_block(&id, want) && site::is_protected(&id, container) => {
                return Err(PlacementError::Blocked { pos: p, block: id });
            }
            _ => {}
        }
    }
    if let Some(v) = super::workstation_rule::check_blueprint(camp, bp, origin, rot) {
        return Err(PlacementError::WrongBuilding(v));
    }
    let spots = work_spot::spots_of(bp, origin, rot);
    let others: Vec<(Pos, Pos)> = camp.orders.iter().flat_map(|o| work_spot::spots_of(&o.blueprint, o.origin, o.rot)).collect();
    if let Some(&(_, spot)) = others.iter().find(|(_, spot)| occupied_set.contains(spot)) {
        return Err(PlacementError::WorkSpotBlocked(spot));
    }
    for (i, &(_, spot)) in spots.iter().enumerate() {
        let taken = occupied_set.contains(&spot)
            || spots.iter().enumerate().any(|(j, &(s, p))| j != i && (p == spot || s == spot))
            || others.iter().any(|&(s, p)| p == spot || s == spot);
        if !claim.holds(spot) {
            return Err(PlacementError::OutsideLand { colony: claim.name.clone() });
        }
        if taken || matches!(cell(spot), CellState::Solid { .. } | CellState::Fluid | CellState::Unloaded) {
            return Err(PlacementError::WorkSpotBlocked(spot));
        }
    }
    if let Some(volume) = &bp.volume {
        for rel in volume.air() {
            let p = order.at(rel);
            if occupied_set.contains(&p) {
                continue;
            }
            if let CellState::Solid { id, container } = cell(p) {
                if site::is_protected(&id, container) {
                    return Err(PlacementError::Blocked { pos: p, block: id });
                }
            }
        }
    }
    for p in super::mine_shaft::shaft_cells(bp, origin, rot) {
        if camp.restricted(p) {
            return Err(PlacementError::RestrictedZone(p));
        }
        if !claim.holds(p) {
            return Err(PlacementError::OutsideLand { colony: claim.name.clone() });
        }
        match cell(p) {
            CellState::Fluid => return Err(PlacementError::WaterBelow(p)),
            CellState::Solid { id, container } if site::is_protected(&id, container) => {
                return Err(PlacementError::Blocked { pos: p, block: id });
            }
            _ => {}
        }
    }
    let min_y = occupied.iter().map(|(p, _)| p[1]).min();
    if bp.building_id().is_some_and(|b| super::mine_ask::is_mining_site(&b)) {
        if let Some(surface_y) = min_y
            && let Some(ground) = super::mine_ask::underground_box(plot, surface_y)
        {
            for p in super::mine_ask::ground_sample_cells(ground) {
                if matches!(cell(p), CellState::Fluid) {
                    return Err(PlacementError::WaterBelow(p));
                }
            }
        }
    }
    if let Some(min_y) = min_y {
        for &(p, _) in &occupied {
            if p[1] == min_y && !cell([p[0], p[1] - 1, p[2]]).is_floor() {
                return Err(PlacementError::NoFloor(p));
            }
        }
    }
    Ok(())
}

pub fn missing_materials(cost: &[(String, u32)], stock: &Counts) -> Vec<(String, u32)> {
    cost.iter()
        .filter_map(|(item, need)| {
            let have = stock.get(item).copied().unwrap_or(0);
            (have < *need).then(|| (item.clone(), need - have))
        })
        .collect()
}

pub fn format_missing(missing: &[(String, u32)]) -> String {
    if missing.is_empty() {
        return String::new();
    }
    let shown: Vec<String> = missing.iter().take(2).map(|(item, n)| format!("{n} {}", item_name(item))).collect();
    if missing.len() > 2 {
        format!("{}, +{} more", shown.join(", "), missing.len() - 2)
    } else {
        shown.join(", ")
    }
}

pub fn hint_line(controls: &str, entry_name: &str, cost: &[(String, u32)], missing: &[(String, u32)], refusal: Option<&str>) -> String {
    let mut out = format!("{controls} | {entry_name}");
    if !cost.is_empty() {
        let cost_txt = format_cost(cost).to_english();
        out.push_str(&format!(" ({cost_txt})"));
    }
    if !missing.is_empty() {
        out.push_str(&format!(" | Missing: {}", format_missing(missing)));
    }
    if let Some(why) = refusal.filter(|s| !s.is_empty()) {
        out.push_str(&format!(" | {why}"));
    }
    out
}

/// The hint as lines no wider than `max`: whole ` | ` parts where they fit, words otherwise.
pub fn wrap_hint(text: &str, max: f32, width: impl Fn(&str) -> f32) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for part in text.split(" | ") {
        match lines.last_mut() {
            Some(line) if width(&format!("{line} | {part}")) <= max => *line = format!("{line} | {part}"),
            _ => {
                let mut line = String::new();
                for word in part.split_whitespace() {
                    let longer = if line.is_empty() { word.to_owned() } else { format!("{line} {word}") };
                    if line.is_empty() || width(&longer) <= max {
                        line = longer;
                    } else {
                        lines.push(std::mem::replace(&mut line, word.to_owned()));
                    }
                }
                lines.push(line);
            }
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::Work;

    fn test_camp() -> Camp {
        Camp::new(7, "Ashford", [8, 64, 8])
    }

    fn flat_ground(p: Pos) -> CellState {
        if p[1] < 64 {
            CellState::Solid { id: "minecraft:stone".into(), container: false }
        } else {
            CellState::Air
        }
    }

    #[test]
    fn single_block_validity_covers_all_rules() {
        let mut camp = test_camp();
        let claim = Claim::of(&camp);
        let bp = block_blueprint("minecraft:oak_planks", "minecraft:oak_planks");
        let origin = [10, 64, 10];
        let plot = footprint(&bp, origin, 0, &[]);

        // Valid spot on flat ground inside colony land.
        assert_eq!(validate(&camp, &claim, &bp, origin, 0, plot, flat_ground), Ok(()));

        // Outside colony land.
        let far = [200, 64, 200];
        let far_plot = footprint(&bp, far, 0, &[]);
        assert!(matches!(validate(&camp, &claim, &bp, far, 0, far_plot, flat_ground), Err(PlacementError::OutsideLand { .. })));

        // No floor underneath (air at y-1, or fluid at y-1).
        assert_eq!(validate(&camp, &claim, &bp, origin, 0, plot, |_| CellState::Air), Err(PlacementError::NoFloor(origin)));
        assert_eq!(
            validate(&camp, &claim, &bp, origin, 0, plot, |p| if p[1] < 64 { CellState::Fluid } else { CellState::Air }),
            Err(PlacementError::NoFloor(origin))
        );

        // Protected block in the way (bedrock or container) is refused; clearable dirt is allowed.
        let with_bedrock = |p: Pos| {
            if p == origin {
                CellState::Solid { id: "minecraft:bedrock".into(), container: false }
            } else {
                flat_ground(p)
            }
        };
        assert!(matches!(validate(&camp, &claim, &bp, origin, 0, plot, with_bedrock), Err(PlacementError::Blocked { pos, .. }) if pos == origin));

        let with_chest = |p: Pos| {
            if p == origin {
                CellState::Solid { id: "minecraft:chest".into(), container: true }
            } else {
                flat_ground(p)
            }
        };
        assert!(matches!(validate(&camp, &claim, &bp, origin, 0, plot, with_chest), Err(PlacementError::Blocked { pos, .. }) if pos == origin));

        let with_dirt = |p: Pos| {
            if p == origin {
                CellState::Solid { id: "minecraft:dirt".into(), container: false }
            } else {
                flat_ground(p)
            }
        };
        assert_eq!(validate(&camp, &claim, &bp, origin, 0, plot, with_dirt), Ok(()));

        // Overlapping an existing order is refused.
        camp.place_order(bp.clone(), origin, 0, None, &[], None).unwrap();
        assert!(matches!(validate(&camp, &claim, &bp, origin, 0, plot, flat_ground), Err(PlacementError::OverlapsOrder { .. })));
    }

    #[test]
    fn multi_block_hut_validity_checks_bounds_protected_and_floor() {
        let mut camp = test_camp();
        let claim = Claim::of(&camp);
        let bp = blueprint::hut(Work::Build, 1);
        let origin = [12, 64, 12];
        let plot = footprint(&bp, origin, 0, &[]);

        assert_eq!(validate(&camp, &claim, &bp, origin, 0, plot, flat_ground), Ok(()));

        // Missing floor under one corner of the hut.
        let corner = [plot.0[0], 63, plot.0[2]];
        let hole = |p: Pos| if p == corner { CellState::Air } else { flat_ground(p) };
        assert!(matches!(validate(&camp, &claim, &bp, origin, 0, plot, hole), Err(PlacementError::NoFloor(_))));

        // Protected hut block inside the interior air volume.
        let inside = [origin[0], 65, origin[2]];
        let blocked = |p: Pos| {
            if p == inside {
                CellState::Solid { id: "foundry_settlements:hut_farm".into(), container: false }
            } else {
                flat_ground(p)
            }
        };
        assert!(matches!(validate(&camp, &claim, &bp, origin, 0, plot, blocked), Err(PlacementError::Blocked { pos, .. }) if pos == inside));

        // Overlapping another hut's plot.
        camp.place_order(bp.clone(), origin, 0, None, &[], None).unwrap();
        let shifted = [origin[0] + 1, 64, origin[2]];
        let shifted_plot = footprint(&bp, shifted, 0, &[]);
        assert!(matches!(validate(&camp, &claim, &bp, shifted, 0, shifted_plot, flat_ground), Err(PlacementError::OverlapsOrder { .. })));
    }

    #[test]
    fn rotation_matches_what_gets_built_for_stairs_door_bed_and_hut() {
        let origin = [10, 64, 10];
        let expected_facings = ["north", "east", "south", "west"];
        let expected_bed_heads = [[10, 64, 9], [11, 64, 10], [10, 64, 11], [9, 64, 10]];

        // Single-block stairs: ghost facing matches BuildOrder rotated props on all 4 turns.
        let stairs = block_blueprint("minecraft:oak_stairs", "minecraft:oak_stairs");
        for rot in 0..4u8 {
            let mut camp = test_camp();
            let id = camp.place_order(stairs.clone(), origin, rot, None, &[], None).unwrap();
            let order = camp.orders.iter().find(|o| o.id == id).unwrap();
            let g = ghost_of(&stairs, origin, rot, footprint(&stairs, origin, rot, &[]));
            let order_props = blueprint::rotate_props(&order.blueprint.parts[0].props, order.rot);
            assert_eq!(g.palette[0].1, order_props);
            assert_eq!(order_props, vec![("facing".to_owned(), expected_facings[rot as usize].to_owned())]);
        }

        // Single-block bed: ghost includes both foot and head at the exact rotated cell.
        let bed = block_blueprint("minecraft:red_bed", "minecraft:red_bed");
        for rot in 0..4u8 {
            let mut camp = test_camp();
            let id = camp.place_order(bed.clone(), origin, rot, None, &[], None).unwrap();
            let order = camp.orders.iter().find(|o| o.id == id).unwrap();
            let turn = order.blueprint.parts[0].facing.map(|f| (f + order.rot) % 4);
            let (head, _, _) = blueprint::second_half("minecraft:red_bed", order.part_pos(0), turn).unwrap();
            assert_eq!(head, expected_bed_heads[rot as usize], "rot {rot}");
            let plot = footprint(&bed, origin, rot, &[]);
            let g = ghost_of(&bed, origin, rot, plot);
            let positions: Vec<Pos> = g.blocks().map(|(p, _)| p).collect();
            assert_eq!(positions, vec![origin, head], "rot {rot}");
            assert!(g.palette.iter().any(|(_, props)| props.contains(&("facing".into(), expected_facings[rot as usize].into()))));
        }

        // Single-block door: ghost includes lower and upper half.
        let door = block_blueprint("minecraft:oak_door", "minecraft:oak_door");
        for rot in 0..4u8 {
            let plot = footprint(&door, origin, rot, &[]);
            let g = ghost_of(&door, origin, rot, plot);
            let positions: Vec<Pos> = g.blocks().map(|(p, _)| p).collect();
            assert_eq!(positions, vec![origin, [origin[0], origin[1] + 1, origin[2]]], "rot {rot}");
        }

        // Multi-block hut: every ghost block matches BuildOrder::part_pos and rotate_props on all 4 turns.
        let hut = blueprint::hut(Work::Cook, 1);
        for rot in 0..4u8 {
            let mut camp = test_camp();
            let id = camp.place_order(hut.clone(), origin, rot, None, &[], None).unwrap();
            let order = camp.orders.iter().find(|o| o.id == id).unwrap();
            let g = ghost_of(&hut, origin, rot, footprint(&hut, origin, rot, &[]));
            let ghost_set: HashSet<Pos> = g.blocks().map(|(p, _)| p).collect();
            for i in 0..order.blueprint.parts.len() {
                assert!(ghost_set.contains(&order.part_pos(i)), "rot {rot} missing part {i}");
            }
        }
    }

    #[test]
    fn rotate_step_wraps_both_ways() {
        assert_eq!(rotate_step(0, 1), 1);
        assert_eq!(rotate_step(3, 1), 0);
        assert_eq!(rotate_step(0, -1), 3);
        assert_eq!(rotate_step(1, -1), 0);
    }

    #[test]
    fn missing_materials_and_hint_line_show_controls_cost_and_shortfall() {
        let cost = vec![("minecraft:oak_planks".to_owned(), 10), ("minecraft:cobblestone".to_owned(), 4)];
        let mut stock = Counts::new();
        stock.insert("minecraft:oak_planks".to_owned(), 6);
        stock.insert("minecraft:cobblestone".to_owned(), 4);
        let missing = missing_materials(&cost, &stock);
        assert_eq!(missing, vec![("minecraft:oak_planks".to_owned(), 4)]);
        let line = hint_line("R rotate, click place, Esc cancel", "Oak planks", &cost, &missing, Some("needs a solid floor underneath"));
        assert!(line.contains("R rotate, click place, Esc cancel"));
        assert!(line.contains("Oak planks"));
        assert!(line.contains("Missing: 4 oak planks"));
        assert!(line.contains("needs a solid floor underneath"));
    }

    #[test]
    fn a_long_hint_wraps_at_its_parts_and_loses_nothing() {
        let width = |s: &str| s.len() as f32;
        let hint = "R rotate | Bed | Missing: 2 planks";
        assert_eq!(wrap_hint(hint, 100.0, width), [hint]);
        assert_eq!(wrap_hint(hint, 16.0, width), ["R rotate | Bed", "Missing: 2", "planks"]);
    }

    #[test]
    fn the_site_check_covers_the_shaft_behind_the_built_in_mine() {
        let camp = test_camp();
        let claim = Claim::of(&camp);
        let bp = blueprint::hut(Work::Mine, 1);
        let levels: Vec<Blueprint> = (1..=blueprint::MAX_TIER).map(|t| blueprint::hut(Work::Mine, t)).collect();
        let origin = [12, 64, 12];
        let plot = footprint(&bp, origin, 0, &levels);
        assert_eq!((plot.0[2], plot.1[2]), (5, 18));
        let chest = [12, 64, 5];
        let taken = |p: Pos| if p == chest { CellState::Solid { id: "minecraft:chest".into(), container: true } } else { flat_ground(p) };
        assert_eq!(
            validate_with_claims(&camp, &claim, &[], &bp, origin, 0, plot, taken),
            Err(PlacementError::Blocked { pos: chest, block: "minecraft:chest".into() })
        );
        let wet = [12, 61, 5];
        let water = |p: Pos| if p == wet { CellState::Fluid } else { flat_ground(p) };
        assert_eq!(validate_with_claims(&camp, &claim, &[], &bp, origin, 0, plot, water), Err(PlacementError::WaterBelow(wet)));
        assert_eq!(validate_with_claims(&camp, &claim, &[], &bp, origin, 0, plot, flat_ground), Ok(()));
    }

    #[test]
    fn event_fluids_are_fluids_for_a_placement() {
        for id in ["minecraft:water", "foundry_settlements:flood_water", "foundry_settlements:event_lava"] {
            assert!(is_fluid(id), "{id}");
        }
        assert!(!is_fluid("minecraft:short_grass") && !is_fluid("minecraft:basalt"));
    }

    #[test]
    fn mining_site_preview_extends_below_and_refuses_buildings_water_and_other_claims() {
        let mut camp = test_camp();
        let claim = Claim::of(&camp);
        let bp = blueprint::hut(Work::Mine, 1);
        let origin = [12, 64, 12];
        let plot = footprint(&bp, origin, 0, &[]);
        assert!(plot.0[1] <= origin[1] - super::super::mine_ask::UNDERGROUND_DEPTH);
        assert_eq!(validate_with_claims(&camp, &claim, &[], &bp, origin, 0, plot, flat_ground), Ok(()));

        // Water in the ground below is refused with WaterBelow.
        let water_pos = [origin[0], origin[1] - 5, origin[2]];
        let with_water = |p: Pos| if p == water_pos { CellState::Fluid } else { flat_ground(p) };
        assert_eq!(validate_with_claims(&camp, &claim, &[], &bp, origin, 0, plot, with_water), Err(PlacementError::WaterBelow(water_pos)));

        // Another colony's claim overlapping the site is refused with OtherClaim.
        let other = Camp::new(9, "Rivermoor", [origin[0], 64, origin[2]]);
        let other_claim = Claim::of(&other);
        assert_eq!(
            validate_with_claims(&camp, &claim, &[other_claim], &bp, origin, 0, plot, flat_ground),
            Err(PlacementError::OtherClaim { colony: "Rivermoor".into() })
        );

        // An existing building underneath the mining site is refused with OverlapsOrder.
        let cellar = block_blueprint("minecraft:oak_planks", "minecraft:oak_planks");
        let cellar_id = camp.place_order(cellar, [origin[0], origin[1] - 6, origin[2]], 0, None, &[], None).unwrap();
        assert!(matches!(
            validate_with_claims(&camp, &claim, &[], &bp, origin, 0, plot, flat_ground),
            Err(PlacementError::OverlapsOrder { order_id, .. }) if order_id == cellar_id
        ));
    }
}
