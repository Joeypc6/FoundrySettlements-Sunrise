//! Build previews, as MineColonies' build tool shows them: what a building will look like and where
//! it goes before (and while) it is built.
//!
//! - Holding a hut block (or a town hall) aimed at the ground: the building's first level, placed and
//!   turned as placing the block there would order it, and its plot (room for every level), marked
//!   red where the plot would overlap another order's plot or leave the colony's land.
//! - Every unfinished order near a player of its colony: its blocks not yet placed, and its plot.
//! - Every damaged building near any player: the recorded blocks still missing, in amber.
//!
//! The server works out a [`Ghost`] here and sends it to the client as JSON; the client only draws it.

use super::blueprint::Blueprint;
use super::camp::{overlaps, union, BuildOrder, Camp};
use super::claims::Claim;
use super::damage::GhostBlock;
use super::hall::Txt;
use super::permissions::Action;
use super::{Line, Pos};
use crate::line;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// How far (blocks, horizontally) from a player an order's plot may be and still be shown.
pub const RANGE: i32 = 64;
/// Parts one ghost holds at most (the rest of a huge building is left out, nearest-first is the
/// client's concern).
pub const MAX_PARTS: usize = 8000;
/// Parts one player is sent for all nearby repairs and orders together.
pub const MAX_ORDER_PARTS: usize = 16000;

/// What the client asks for while a hut block is held: the block (item id), where it would be
/// placed and the way it would face (0 north, 1 east, 2 south, 3 west).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ask {
    pub item: String,
    pub at: Pos,
    pub facing: u8,
}

/// The server's answer to an [`Ask`]: the ask echoed (the client drops answers to older asks) and
/// the preview, None when the item stands for no building.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Reply {
    pub ask: Ask,
    pub ghost: Option<Ghost>,
}

/// A building to draw see-through.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Ghost {
    /// The order it shows (0: a hut preview).
    #[serde(default)]
    pub order: u32,
    pub origin: Pos,
    /// Distinct block states: block id and its properties, already turned with the building.
    pub palette: Vec<(String, Vec<(String, String)>)>,
    /// The item each palette entry is placed from, empty where none does.
    #[serde(default)]
    pub items: Vec<String>,
    /// Blocks to draw: offset from `origin` (already turned) and index into `palette`.
    pub parts: Vec<[i32; 4]>,
    /// The plot's corners (inclusive).
    pub plot: (Pos, Pos),
    /// Whether it may be placed there (always true for an order).
    pub ok: bool,
    /// The work spots of the stations in it, outlined apart from the plot.
    #[serde(default)]
    pub spots: Vec<Pos>,
    /// A label over the plot (building, progress, or why it can't be placed).
    pub label: Txt,
    // REPAIR-RP3
    #[serde(default)]
    pub repair: bool,
}

/// Blocks that are never drawn (nothing to see).
fn invisible(block: &str) -> bool {
    matches!(block, "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air" | "minecraft:structure_void" | "")
}

impl Ghost {
    pub(crate) fn push(&mut self, at: Pos, block: &str, props: Vec<(String, String)>, item: &str) -> bool {
        if invisible(block) {
            return true;
        }
        if self.parts.len() >= MAX_PARTS {
            return false;
        }
        let i = match self.palette.iter().zip(&self.items).position(|((b, p), i)| b == block && *p == props && i == item) {
            Some(i) => i,
            None => {
                self.items.push(item.to_owned());
                self.palette.push((block.to_owned(), props));
                self.palette.len() - 1
            }
        };
        let o = self.origin;
        self.parts.push([at[0] - o[0], at[1] - o[1], at[2] - o[2], i as i32]);
        true
    }

    /// The item the block shown at `pos` is placed from.
    pub fn item_at(&self, pos: Pos) -> Option<&str> {
        let (_, i) = self.blocks().find(|(at, _)| *at == pos)?;
        self.items.get(i).map(String::as_str).filter(|item| !item.is_empty())
    }

    /// The absolute positions drawn, with their palette entries.
    pub fn blocks(&self) -> impl Iterator<Item = (Pos, usize)> + '_ {
        let o = self.origin;
        self.parts.iter().map(move |p| ([o[0] + p[0], o[1] + p[1], o[2] + p[2]], p[3].max(0) as usize))
    }
}

/// An order for `bp` at `origin` turned `rot` (not placed anywhere, only to read its positions).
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

/// The ghost of an order's blocks for which `placed(position, block)` is false: what is still to
/// be built. Its plot is the order's plot.
pub fn of_order(order: &BuildOrder, placed: impl Fn(Pos, &str) -> bool) -> Ghost {
    of_order_with_missing(order, placed, &[])
}

pub fn of_order_with_missing(order: &BuildOrder, placed: impl Fn(Pos, &str) -> bool, missing: &[(String, u32)]) -> Ghost {
    let mut g = Ghost { order: order.id, origin: order.origin, plot: order.plot(), ok: true, ..Ghost::default() };
    let mut left = 0usize;
    // A removal order's ghost cells are the ones already cleared: nothing is placed there.
    let removal = order.kind == super::construction::Kind::Remove;
    for (i, part) in order.blueprint.parts.iter().enumerate() {
        let at = order.part_pos(i);
        if placed(at, &part.block) {
            continue;
        }
        left += 1;
        if !g.push(at, &part.block, super::blueprint::rotate_props(&part.props, order.rot), if removal { "" } else { &part.item }) {
            break;
        }
    }
    let total = order.blueprint.parts.len();
    let placed_n = total.saturating_sub(left);
    g.label = match super::build_supply::needs_line(missing) {
        Some(needs) => Txt::from(line!(
            "preview.foundry_settlements.order_needs",
            "Order #%s: %s (%s/%s) - %s",
            order.id,
            order.blueprint.name.replace('_', " "),
            placed_n,
            total,
            needs
        )),
        None => Txt::from(line!(
            "preview.foundry_settlements.order",
            "Order #%s: %s (%s/%s placed)",
            order.id,
            order.blueprint.name.replace('_', " "),
            placed_n,
            total
        )),
    };
    g
}

/// The whole of `bp` at `origin` turned `rot`, as a hut block placed there would order it.
pub fn of_blueprint(bp: &Blueprint, origin: Pos, rot: u8, plot: (Pos, Pos)) -> Ghost {
    let order = probe(bp, origin, rot);
    let mut g = Ghost { origin, plot, ok: true, ..Ghost::default() };
    for (i, part) in bp.parts.iter().enumerate() {
        if !g.push(order.part_pos(i), &part.block, super::blueprint::rotate_props(&part.props, rot), &part.item) {
            break;
        }
    }
    g
}

/// The plot `bp` at `origin` turned `rot` keeps: its own bounds and every one of `levels` at the
/// same origin and turn (as `Camp::place_order` reserves it).
pub fn plot_of(bp: &Blueprint, origin: Pos, rot: u8, levels: &[Blueprint]) -> (Pos, Pos) {
    let mut plot = probe(bp, origin, rot).bounds();
    for level in levels.iter().filter(|l| !l.parts.is_empty()) {
        plot = union(plot, probe(level, origin, rot).bounds());
    }
    if !levels.is_empty() {
        plot = super::mine_shaft::with_shaft(bp, origin, rot, plot);
    }
    plot
}

/// Whether a new building's plot may go there: inside the colony's land (`claim`) and clear of every
/// other order's plot (the same rule `Camp::place_order` applies).
pub fn check_plot(camp: &Camp, claim: &Claim, plot: (Pos, Pos)) -> Result<(), Line> {
    let (a, b) = plot;
    for [x, z] in [[a[0], a[2]], [a[0], b[2]], [b[0], a[2]], [b[0], b[2]]] {
        if !claim.holds([x, a[1], z]) {
            return Err(line!("error.foundry_settlements.plot_off_land", "the plot reaches past %s's land", claim.name.clone()));
        }
    }
    if let Some(other) = camp.orders.iter().find(|o| !o.ghosts && o.held().any(|held| overlaps(plot, held))) {
        return Err(line!(
            "error.foundry_settlements.overlaps_building",
            "the building (with room for its upgrades) overlaps %s's plot (order #%s)",
            other.blueprint.name.replace('_', " "),
            other.id
        ));
    }
    Ok(())
}

/// Whether an order's plot comes within `range` blocks (horizontally) of `at`.
pub fn near(plot: (Pos, Pos), at: [f64; 3], range: i32) -> bool {
    let d = |p: f64, lo: i32, hi: i32| {
        let p = p.floor() as i32;
        if p < lo { lo - p } else if p > hi { p - hi } else { 0 }
    };
    d(at[0], plot.0[0], plot.1[0]) <= range && d(at[2], plot.0[2], plot.1[2]) <= range
}

/// Squared horizontal distance from `at` to the middle of `plot`.
fn distance(plot: (Pos, Pos), at: [f64; 3]) -> i64 {
    let (a, b) = plot;
    let c = [(a[0] + b[0]) as f64 / 2.0, (a[2] + b[2]) as f64 / 2.0];
    ((c[0] - at[0]).powi(2) + (c[1] - at[2]).powi(2)) as i64
}

/// The unfinished orders of `camp` a player at `at` sees, nearest first.
pub fn orders_near(camp: &Camp, at: [f64; 3]) -> Vec<&BuildOrder> {
    let mut out: Vec<&BuildOrder> = camp.orders.iter().filter(|o| !o.done && !o.ghosts && near(o.plot(), at, RANGE)).collect();
    out.sort_by_key(|o| distance(o.plot(), at));
    out
}

/// The ghosts of the orders near a player at `at`, at most `budget` parts together.
pub fn ghosts_near(camp: &Camp, at: [f64; 3], placed: impl Fn(Pos, &str) -> bool, mut budget: usize) -> Vec<Ghost> {
    let mut out = Vec::new();
    for o in orders_near(camp, at) {
        if budget == 0 {
            break;
        }
        let mut g = of_order_with_missing(o, &placed, camp.order_missing(o.id));
        g.parts.truncate(budget);
        budget -= g.parts.len();
        out.push(g);
    }
    out
}

// REPAIR-RP3
fn tight(cells: &[&GhostBlock]) -> Option<(Pos, Pos)> {
    cells.iter().map(|g| (g.pos, g.pos)).reduce(union)
}

fn repair_label(camp: &Camp, building: Pos, left: usize) -> Txt {
    let name = camp.damaged_building_name(building);
    Txt::from(line!("preview.foundry_settlements.repair", "Repair: %s (%s blocks)", name, left))
}

/// One ghost per damaged building near `at`, of every colony: the recorded cells `filled` does not hold, nearest first.
pub fn repairs_near(camps: &[Camp], at: [f64; 3], filled: impl Fn(Pos, &str) -> bool, mut budget: usize) -> Vec<Ghost> {
    let mut found = Vec::new();
    for camp in camps {
        let mut buildings: BTreeMap<(Pos, Pos), Vec<&GhostBlock>> = BTreeMap::new();
        for g in camp.damage.ghosts() {
            buildings.entry((g.building, g.order_origin())).or_default().push(g);
        }
        for ((building, origin), mut cells) in buildings {
            // Far buildings are dropped before the world is read.
            if !tight(&cells).is_some_and(|all| near(all, at, RANGE)) {
                continue;
            }
            // A turned block stands there; its ghost goes when the book drops it.
            cells.retain(|g| g.turned || !filled(g.pos, &g.block));
            if let Some(plot) = tight(&cells).filter(|plot| near(*plot, at, RANGE)) {
                found.push((camp, building, origin, plot, cells));
            }
        }
    }
    found.sort_by_key(|(_, _, _, plot, _)| distance(*plot, at));
    let mut out = Vec::new();
    for (camp, building, origin, plot, cells) in found {
        if budget == 0 {
            break;
        }
        let mut g = Ghost { origin, plot, ok: true, repair: true, label: repair_label(camp, building, cells.len()), ..Ghost::default() };
        for cell in cells {
            // The server refuses a turned ghost, so it names no item.
            let item = cell.item.as_deref().filter(|_| !cell.turned).unwrap_or("");
            if !g.push(cell.pos, &cell.block, cell.props.clone(), item) {
                break;
            }
        }
        g.parts.truncate(budget);
        budget -= g.parts.len();
        out.push(g);
    }
    out
}

/// Everything a player at `at` is sent: repairs of any colony first, then their own colony's (`own`) orders.
pub fn visible(camps: &[Camp], own: Option<usize>, at: [f64; 3], placed: impl Fn(Pos, &str) -> bool) -> Vec<Ghost> {
    let mut out = repairs_near(camps, at, &placed, MAX_ORDER_PARTS);
    let left = MAX_ORDER_PARTS - out.iter().map(|g| g.parts.len()).sum::<usize>();
    if let Some(camp) = own.and_then(|i| camps.get(i)) {
        out.extend(ghosts_near(camp, at, &placed, left));
    }
    out
}

/// Takes the item names from ghosts `player` can't contribute to, so their client passes the click through.
pub fn withhold_items(camps: &[Camp], own: Option<usize>, player: u128, ghosts: &mut [Ghost]) {
    for g in ghosts {
        let camp = if g.repair {
            camps.iter().find(|c| c.damage.ghosts().iter().any(|d| d.order_origin() == g.origin))
        } else {
            own.and_then(|i| camps.get(i))
        };
        if !camp.is_some_and(|c| c.permissions.is_member(player, c.owner) && c.can(player, Action::PlaceBlocks)) {
            g.items.clear();
        }
    }
}

/// `(model tint, plot outline)` as ARGB of a world ghost: amber for repairs, blue and white for orders.
pub fn world_colors(repair: bool) -> (u32, u32) {
    if repair { (0x90FF_B060, 0xC0FF_A040) } else { (0x80B0_D0FF, 0xC0FF_FFFF) }
}

/// The hut a hut block's item stands for: `foundry_settlements:hut_farm` is `farm`.
pub fn hut_of(item: &str) -> Option<&str> {
    let name = item.strip_prefix("foundry_settlements:hut_")?;
    (super::building::canonical(name).is_some() || name == "residence").then_some(name)
}

/// The way a hut block placed by a player looking along `yaw` (degrees, Minecraft's: 0 south, 90 west,
/// 180 north, -90 east) faces: toward the player, as 0 north, 1 east, 2 south, 3 west.
pub fn facing_from_yaw(yaw: f32) -> u8 {
    // The way they look: 0 south, 1 west, 2 north, 3 east.
    let look = ((yaw as f64 / 90.0 + 0.5).floor() as i64).rem_euclid(4);
    // The opposite way (0 south, 1 west, 2 north, 3 east) as north/east/south/west.
    [2u8, 3, 0, 1][((look + 2) % 4) as usize]
}

/// The block a held block would go in: the aimed block itself where it can be replaced (grass, snow),
/// else the block next to the aimed face.
pub fn placement_cell(pos: Pos, face: [i32; 3], replaceable: bool) -> Pos {
    if replaceable { pos } else { [pos[0] + face[0], pos[1] + face[1], pos[2] + face[2]] }
}

/// The outline of a station's work spot (ARGB, amber).
pub const SPOT_LINE: u32 = 0xFFFF_C040;

/// How a ghost is tinted and its plot outlined: `(model tint, line colour)` as ARGB, green where it
/// may be placed and red where it may not.
pub fn colors(ok: bool) -> (u32, u32) {
    if ok { (0x99FF_FFFF, 0xFF40_FF60) } else { (0x99FF_8080, 0xFFFF_4040) }
}

/// World position of a ghost's floating label: centred just above its origin block.
pub fn label_pos(origin: Pos) -> [f64; 3] {
    [origin[0] as f64 + 0.5, origin[1] as f64 + 1.5, origin[2] as f64 + 0.5]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::blueprint::Part;
    use crate::core::damage::Seen;

    fn part(at: Pos, block: &str, props: &[(&str, &str)]) -> Part {
        Part { at, block: block.into(), item: block.into(), facing: None, props: props.iter().map(|(k, v)| ((*k).into(), (*v).into())).collect() }
    }

    fn bp(parts: Vec<Part>) -> Blueprint {
        Blueprint { name: "farm_hut_1".into(), parts, style: Some("medievaloak".into()), graves: Vec::new(), volume: None }
    }

    #[test]
    fn blueprint_ghost_is_turned_and_shares_states() {
        let b = bp(vec![
            part([0, 0, 0], "minecraft:oak_planks", &[]),
            part([1, 0, 0], "minecraft:oak_planks", &[]),
            part([0, 1, 0], "minecraft:oak_stairs", &[("facing", "north")]),
            part([0, 2, 0], "minecraft:air", &[]),
        ]);
        let g = of_blueprint(&b, [10, 64, 10], 1, ([0, 0, 0], [0, 0, 0]));
        assert_eq!(g.palette.len(), 2, "two distinct states, air left out");
        let blocks: Vec<(Pos, usize)> = g.blocks().collect();
        // A quarter turn clockwise: +x goes to +z.
        assert_eq!(blocks[1], ([10, 64, 11], 0));
        assert_eq!(g.palette[1].1, vec![("facing".to_owned(), "east".to_owned())]);
    }

    #[test]
    fn ghost_keeps_the_item_each_block_is_placed_from() {
        let mut parts = vec![part([0, 0, 0], "minecraft:wall_torch", &[]), part([1, 0, 0], "minecraft:stone", &[])];
        parts[0].item = "minecraft:torch".into();
        let g = of_order(&probe(&bp(parts), [0, 70, 0], 0), |_, _| false);
        assert_eq!(g.item_at([0, 70, 0]), Some("minecraft:torch"));
        assert_eq!(g.item_at([1, 70, 0]), Some("minecraft:stone"));
        assert_eq!(g.item_at([2, 70, 0]), None);
        let json = serde_json::to_string(&g).unwrap();
        assert_eq!(serde_json::from_str::<Ghost>(&json).unwrap().item_at([0, 70, 0]), Some("minecraft:torch"));
    }

    #[test]
    fn a_removal_order_ghost_names_no_item() {
        let mut order = probe(&bp(vec![part([0, 0, 0], "minecraft:stone", &[])]), [0, 70, 0], 0);
        order.kind = super::super::construction::Kind::Remove;
        let g = of_order(&order, |_, _| false);
        assert_eq!(g.parts.len(), 1, "the cleared cell is still drawn");
        assert_eq!(g.item_at([0, 70, 0]), None);
    }

    #[test]
    fn a_turned_repair_ghost_names_no_item() {
        for turned in [false, true] {
            let mut camp = Camp::new(1, "Test", [0, 64, 0]);
            camp.rt.damage.settings.cap = usize::MAX;
            let seen = Seen { pos: [2, 64, 0], block: "minecraft:stone".into(), props: Vec::new(), turned };
            assert!(camp.record_removed([2, 64, 0], vec![seen], 0));
            let ghosts = repairs_near(&[camp], [0.5, 64.0, 0.5], |_, _| false, 16);
            assert_eq!(ghosts[0].item_at([2, 64, 0]), (!turned).then_some("minecraft:stone"));
        }
    }

    #[test]
    fn only_a_player_who_may_contribute_is_told_the_items() {
        let mut camp = Camp::new(1, "Test", [0, 64, 0]);
        camp.rt.damage.settings.cap = usize::MAX;
        let seen = Seen { pos: [2, 64, 0], block: "minecraft:stone".into(), props: Vec::new(), turned: false };
        assert!(camp.record_removed([2, 64, 0], vec![seen], 0));
        camp.permissions.set_rank(2, super::super::permissions::Rank::Friend);
        camp.permissions.set(super::super::permissions::Rank::Friend, Action::PlaceBlocks, false).unwrap();
        let camps = [camp];
        // The owner, a friend without the permission, and a stranger.
        for (player, told) in [(1, true), (2, false), (3, false)] {
            let mut ghosts = repairs_near(&camps, [0.5, 64.0, 0.5], |_, _| false, 16);
            withhold_items(&camps, None, player, &mut ghosts);
            assert_eq!(ghosts[0].item_at([2, 64, 0]).is_some(), told, "{player}");
        }
    }

    #[test]
    fn the_owner_is_told_the_item_of_taken_terrain() {
        let mut camp = Camp::new(1, "Test", [0, 64, 0]);
        assert!(camp.record_taken([2, 64, 0], "minecraft:dirt".into(), Vec::new(), 0));
        let camps = [camp];
        for (player, told) in [(1, true), (3, false)] {
            let mut ghosts = repairs_near(&camps, [0.5, 64.0, 0.5], |_, _| false, 16);
            withhold_items(&camps, None, player, &mut ghosts);
            assert_eq!(ghosts[0].item_at([2, 64, 0]).is_some(), told, "{player}");
        }
    }

    #[test]
    fn order_ghost_leaves_out_placed_blocks() {
        let b = bp((0..5).map(|x| part([x, 0, 0], "minecraft:stone", &[])).collect());
        let order = probe(&b, [0, 70, 0], 0);
        let g = of_order(&order, |p, _| p[0] < 2);
        assert_eq!(g.parts.len(), 3);
        assert_eq!(g.label.args[2].en, "2");
        assert_eq!(g.label.args[3].en, "5");
        assert!(g.ok);
    }

    #[test]
    fn plot_covers_every_level() {
        let l1 = bp(vec![part([0, 0, 0], "minecraft:stone", &[]), part([2, 0, 2], "minecraft:stone", &[])]);
        let l2 = bp(vec![part([-3, 0, 0], "minecraft:stone", &[]), part([2, 5, 4], "minecraft:stone", &[])]);
        assert_eq!(plot_of(&l1, [0, 64, 0], 0, &[l1.clone(), l2.clone()]), ([-3, 64, 0], [2, 69, 4]));
        // Turned a half: the corners swap sides.
        assert_eq!(plot_of(&l1, [0, 64, 0], 2, &[l2]), ([-2, 64, -4], [3, 69, 0]));
    }

    #[test]
    fn plot_check_refuses_overlaps_and_off_land() {
        let mut camp = Camp::new(7, "Test", [8, 64, 8]);
        let claim = Claim::of(&camp);
        let b = bp(vec![part([0, 0, 0], "minecraft:stone", &[]), part([4, 0, 4], "minecraft:stone", &[])]);
        let here = plot_of(&b, [8, 64, 8], 0, &[]);
        assert!(check_plot(&camp, &claim, here).is_ok());
        camp.place_order(b.clone(), [8, 64, 8], 0, None, &[], None).unwrap();
        let err = check_plot(&camp, &claim, plot_of(&b, [10, 64, 10], 0, &[])).unwrap_err();
        assert_eq!(err.key, "error.foundry_settlements.overlaps_building");
        assert!(check_plot(&camp, &claim, plot_of(&b, [20, 64, 20], 0, &[])).is_ok());
        // Four chunks out from the hall's chunk is the edge of the land.
        let edge = 16 * (crate::core::claims::CLAIM_RADIUS + 1) - 2;
        let err = check_plot(&camp, &claim, plot_of(&b, [edge, 64, 8], 0, &[])).unwrap_err();
        assert_eq!(err.key, "error.foundry_settlements.plot_off_land");
    }

    #[test]
    fn only_near_unfinished_orders_nearest_first() {
        let mut camp = Camp::new(7, "Test", [0, 64, 0]);
        let b = bp(vec![part([0, 0, 0], "minecraft:stone", &[])]);
        let far = camp.place_order(b.clone(), [40, 64, 0], 0, None, &[], None).unwrap();
        let close = camp.place_order(b.clone(), [5, 64, 0], 0, None, &[], None).unwrap();
        let done = camp.place_order(b.clone(), [6, 64, 6], 0, None, &[], None).unwrap();
        let away = camp.place_order(b, [200, 64, 0], 0, None, &[], None).unwrap();
        camp.orders.iter_mut().find(|o| o.id == done).unwrap().done = true;
        let ids: Vec<u32> = orders_near(&camp, [0.5, 64.0, 0.5]).iter().map(|o| o.id).collect();
        assert_eq!(ids, vec![close, far]);
        assert!(!ids.contains(&away));
    }

    #[test]
    fn order_budget_is_shared() {
        let mut camp = Camp::new(7, "Test", [0, 64, 0]);
        let big = bp((0..MAX_PARTS as i32).map(|i| part([i % 50, i / 2500, (i / 50) % 50], "minecraft:stone", &[])).collect());
        camp.place_order(big.clone(), [0, 64, 0], 0, None, &[], None).unwrap();
        camp.place_order(big.clone(), [0, 80, 0], 0, None, &[], None).unwrap();
        camp.place_order(big, [0, 96, 0], 0, None, &[], None).unwrap();
        let gs = ghosts_near(&camp, [0.0, 64.0, 0.0], |_, _| false, MAX_ORDER_PARTS);
        assert_eq!(gs.iter().map(|g| g.parts.len()).sum::<usize>(), MAX_ORDER_PARTS);
    }

    #[test]
    fn hut_items() {
        assert_eq!(hut_of("foundry_settlements:hut_residence"), Some("residence"));
        assert_eq!(hut_of("foundry_settlements:hut_nonsense"), None);
        assert_eq!(hut_of("minecraft:stone"), None);
    }

    #[test]
    fn facing_follows_the_look_back_at_the_player() {
        // Looking north (yaw 180) the block faces south (2), and so on round.
        assert_eq!(facing_from_yaw(180.0), 2);
        assert_eq!(facing_from_yaw(-180.0), 2);
        assert_eq!(facing_from_yaw(0.0), 0);
        assert_eq!(facing_from_yaw(90.0), 1); // looks west, faces east
        assert_eq!(facing_from_yaw(-90.0), 3); // looks east, faces west
        assert_eq!(facing_from_yaw(269.0), 3);
        assert_eq!(facing_from_yaw(-44.0), 0);
        assert_eq!(facing_from_yaw(46.0), 1);
        assert_eq!(facing_from_yaw(720.0 + 135.0), 2); // 855 = 135: looks north, faces south
    }

    #[test]
    fn placement_is_the_aimed_block_or_its_neighbour() {
        assert_eq!(placement_cell([5, 63, 5], [0, 1, 0], false), [5, 64, 5]);
        assert_eq!(placement_cell([5, 63, 5], [-1, 0, 0], false), [4, 63, 5]);
        assert_eq!(placement_cell([5, 64, 5], [0, 1, 0], true), [5, 64, 5]);
    }

    #[test]
    fn colours_tell_fit_from_refusal() {
        let (tint_ok, line_ok) = colors(true);
        let (tint_no, line_no) = colors(false);
        assert_ne!(line_ok, line_no);
        assert_ne!(tint_ok, tint_no);
        assert_eq!(line_ok >> 24, 0xFF, "plot outline opaque");
        assert!((line_ok >> 8) & 0xFF > (line_ok >> 16) & 0xFF, "green dominates when it fits");
        assert!((line_no >> 16) & 0xFF > (line_no >> 8) & 0xFF, "red dominates when refused");
    }

    #[test]
    fn plot_verdict_colours_overlap_and_off_land() {
        let mut camp = Camp::new(7, "Test", [8, 64, 8]);
        let claim = Claim::of(&camp);
        let b = bp(vec![part([0, 0, 0], "minecraft:stone", &[]), part([4, 0, 4], "minecraft:stone", &[])]);
        let colour = |at: Pos, camp: &Camp| colors(check_plot(camp, &claim, plot_of(&b, at, 0, &[])).is_ok()).1;
        assert_eq!(colour([20, 64, 20], &camp), 0xFF40_FF60, "free land is green");
        camp.place_order(b.clone(), [8, 64, 8], 0, None, &[], None).unwrap();
        assert_eq!(colour([10, 64, 10], &camp), 0xFFFF_4040, "overlap is red");
        let edge = 16 * (crate::core::claims::CLAIM_RADIUS + 1) - 2;
        assert_eq!(colour([edge, 64, 8], &camp), 0xFFFF_4040, "off the land is red");
    }

    #[test]
    fn every_hut_block_item_has_a_building() {
        assert_eq!(hut_of("foundry_settlements:hut_farm"), Some("farm"));
        assert_eq!(hut_of("foundry_settlements:hut_warden"), Some("warden"));
        for w in crate::core::Work::ALL {
            let item = format!("foundry_settlements:hut_{}", w.name());
            assert_eq!(hut_of(&item), Some(w.name()), "{item}");
        }
    }

    #[test]
    fn a_hut_ghost_turned_by_the_look_keeps_its_plot_corner() {
        let b = bp(vec![part([0, 0, 0], "minecraft:stone", &[]), part([2, 0, 3], "minecraft:stone", &[])]);
        for facing in 0..4u8 {
            let g = of_blueprint(&b, [10, 64, 10], facing, plot_of(&b, [10, 64, 10], facing, &[]));
            let (lo, hi) = g.plot;
            assert!(g.blocks().all(|(p, _)| (0..3).all(|i| p[i] >= lo[i] && p[i] <= hi[i])), "turn {facing}");
        }
    }

    // REPAIR-RP3
    const PLANKS: &str = "minecraft:oak_planks";

    fn lose(camp: &mut Camp, building: Pos, cells: impl IntoIterator<Item = Pos>) {
        camp.rt.damage.settings.cap = usize::MAX;
        let seen = cells.into_iter().map(|pos| Seen { pos, block: PLANKS.into(), props: vec![("axis".into(), "y".into())], turned: false }).collect();
        assert!(camp.record_removed(building, seen, 0));
    }

    fn standing(camp: &mut Camp, origin: Pos, name: &str) {
        let mut b = bp(vec![part([0, 0, 0], PLANKS, &[])]);
        b.name = name.into();
        let mut o = probe(&b, origin, 0);
        o.done = true;
        camp.orders.push(o);
    }

    const HERE: [f64; 3] = [0.5, 64.0, 0.5];

    #[test]
    fn one_amber_repair_ghost_per_damaged_building_nearest_first() {
        let mut camp = Camp::new(7, "Test", [0, 64, 0]);
        standing(&mut camp, [30, 64, 0], "farm_hut_1");
        lose(&mut camp, [30, 64, 0], [[30, 64, 0], [32, 66, 1]]);
        lose(&mut camp, [5, 64, 0], [[5, 64, 0]]);
        lose(&mut camp, [200, 64, 0], [[200, 64, 0]]);
        let mut other = Camp::new(8, "Other", [0, 64, 20]);
        lose(&mut other, [0, 64, 20], [[0, 64, 20]]);
        let gs = repairs_near(&[camp, other], HERE, |_, _| false, MAX_ORDER_PARTS);
        assert_eq!(gs.iter().map(|g| g.origin).collect::<Vec<_>>(), vec![[5, 64, 0], [0, 64, 20], [30, 64, 0]]);
        let farm = &gs[2];
        assert!(farm.repair && farm.ok);
        assert_eq!(farm.plot, ([30, 64, 0], [32, 66, 1]));
        assert_eq!(farm.blocks().map(|(p, _)| p).collect::<Vec<_>>(), vec![[30, 64, 0], [32, 66, 1]]);
        assert_eq!(farm.palette, vec![(PLANKS.to_owned(), vec![("axis".to_owned(), "y".to_owned())])]);
        assert_eq!(farm.label.key, "preview.foundry_settlements.repair");
        assert_eq!((farm.label.args[0].en.as_str(), farm.label.args[1].en.as_str()), ("farm hut 1", "2"));
        assert_eq!(gs[0].label.args[0].key, "block.foundry_settlements.town_hall");
    }

    #[test]
    fn taken_terrain_is_labelled_colony_land_at_its_block() {
        let mut camp = Camp::new(7, "Test", [0, 64, 0]);
        assert!(camp.record_taken([3, 63, 3], "minecraft:dirt".into(), Vec::new(), 0));
        let gs = repairs_near(&[camp], HERE, |_, _| false, MAX_ORDER_PARTS);
        assert_eq!(gs.len(), 1);
        assert_eq!(gs[0].origin, [3, 63, 3]);
        assert_eq!(gs[0].label.args[0].key, "message.foundry_settlements.damage_land");
    }

    #[test]
    fn filled_repair_cells_are_left_out() {
        let mut camp = Camp::new(7, "Test", [0, 64, 0]);
        lose(&mut camp, [1, 64, 0], (1..4).map(|x| [x, 64, 0]));
        let camps = [camp];
        let gs = repairs_near(&camps, HERE, |p, block| p[0] == 1 && block == PLANKS, MAX_ORDER_PARTS);
        assert_eq!(gs[0].parts.len(), 2);
        assert_eq!(gs[0].plot, ([2, 64, 0], [3, 64, 0]));
        assert_eq!(gs[0].label.args[1].en, "2");
        assert!(repairs_near(&camps, HERE, |_, _| true, MAX_ORDER_PARTS).is_empty());
    }

    #[test]
    fn a_stranger_sees_repairs_but_no_orders() {
        let mut camp = Camp::new(7, "Test", [0, 64, 0]);
        camp.place_order(bp(vec![part([0, 0, 0], PLANKS, &[])]), [10, 64, 10], 0, None, &[], None).unwrap();
        lose(&mut camp, [5, 64, 0], [[5, 64, 0]]);
        let camps = [camp];
        let stranger = visible(&camps, None, HERE, |_, _| false);
        assert_eq!(stranger.iter().map(|g| g.repair).collect::<Vec<_>>(), vec![true]);
        let member = visible(&camps, Some(0), HERE, |_, _| false);
        assert_eq!(member.iter().map(|g| g.repair).collect::<Vec<_>>(), vec![true, false]);
    }

    #[test]
    fn repairs_take_the_shared_budget_first() {
        let mut camp = Camp::new(7, "Test", [0, 64, 0]);
        let big = bp((0..MAX_PARTS as i32).map(|i| part([i % 50, i / 2500, (i / 50) % 50], PLANKS, &[])).collect());
        camp.place_order(big.clone(), [0, 64, 0], 0, None, &[], None).unwrap();
        camp.place_order(big, [0, 80, 0], 0, None, &[], None).unwrap();
        // Farther than both orders, and still served in full.
        lose(&mut camp, [60, 64, 0], (0..100).map(|y| [60, y, 0]));
        let camps = [camp];
        let gs = visible(&camps, Some(0), HERE, |_, _| false);
        assert_eq!((gs[0].repair, gs[0].parts.len()), (true, 100));
        assert_eq!(gs.iter().map(|g| g.parts.len()).sum::<usize>(), MAX_ORDER_PARTS);
        assert_eq!(repairs_near(&camps, HERE, |_, _| false, 40)[0].parts.len(), 40);
        assert!(ghosts_near(&camps[0], HERE, |_, _| false, 0).is_empty());
    }

    #[test]
    fn a_ghost_order_is_not_drawn_twice() {
        let mut camp = Camp::new(7, "Test", [0, 64, 0]);
        lose(&mut camp, [5, 64, 0], [[5, 64, 0]]);
        let mut order = probe(&bp(vec![part([0, 0, 0], PLANKS, &[])]), [5, 64, 0], 0);
        order.ghosts = true;
        camp.orders.push(order);
        assert!(orders_near(&camp, HERE).is_empty());
        let gs = visible(&[camp], Some(0), HERE, |_, _| false);
        assert_eq!(gs.iter().map(|g| g.repair).collect::<Vec<_>>(), vec![true]);
    }

    #[test]
    fn repairs_are_amber_and_orders_stay_blue() {
        assert_eq!(world_colors(true), (0x90FF_B060, 0xC0FF_A040));
        assert_eq!(world_colors(false), (0x80B0_D0FF, 0xC0FF_FFFF));
    }

    #[test]
    fn label_sits_just_above_origin_block() {
        assert_eq!(label_pos([10, 64, -5]), [10.5, 65.5, -4.5]);
    }
}
