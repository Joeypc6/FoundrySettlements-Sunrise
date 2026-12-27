//! Original blueprints: a list of blocks relative to an origin, placed in order (floor, walls, door,
//! roof, fittings), and their bill of materials.

use super::{Counts, Pos, Work};
use serde::{Deserialize, Serialize};

/// One block of a blueprint.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Part {
    /// Offset from the origin, before rotation.
    pub at: Pos,
    /// The block id the world must show when done.
    pub block: String,
    /// The item that places it.
    pub item: String,
    /// The way an oriented block faces before rotation (0 south, 1 west, 2 north, 3 east): the
    /// builder looks that way when placing it.
    #[serde(default)]
    pub facing: Option<u8>,
    /// Block-state properties set after placing (before rotation): an imported building's exact
    /// stairs, slabs, doors and logs.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub props: Vec<(String, String)>,
}

impl Part {
    /// The builder's yaw for this part under rotation `rot`, if it is oriented.
    pub fn yaw(&self, rot: u8) -> Option<f32> {
        self.facing.map(|f| ((f + rot) % 4) as f32 * 90.0)
    }
}

/// A blueprint by name.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Blueprint {
    pub name: String,
    pub parts: Vec<Part>,
    /// The building style it comes from (a MineColonies style such as `medievaloak`), for imported
    /// buildings.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<String>,
    /// A graveyard's named-grave spots as (offset, facing as in [`Part::facing`]): left empty by the
    /// builder, filled by the Undertaker.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub graves: Vec<(Pos, u8)>,
    /// The box around the building, for the cells the builder digs clear. None: it clears none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub volume: Option<Volume>,
}

/// A blueprint's box and its cells, as runs in y, z, x order.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Volume {
    /// The lowest corner, relative to the origin before rotation.
    pub min: Pos,
    pub size: Pos,
    /// Each run is `length << 2 | kind`: 0 left as it is, 1 air, 2 solid ground.
    pub runs: Vec<u32>,
}

impl Volume {
    fn from_kinds(min: Pos, size: Pos, kinds: impl Iterator<Item = u32>) -> Volume {
        let mut runs: Vec<u32> = Vec::new();
        for kind in kinds {
            match runs.last_mut() {
                Some(run) if *run & 3 == kind => *run += 4,
                _ => runs.push(4 | kind),
            }
        }
        Volume { min, size, runs }
    }

    /// The box of the data's `cells` string; None where it doesn't cover the box exactly.
    fn from_cells(min: Pos, size: Pos, text: &str) -> Option<Volume> {
        let mut runs = Vec::new();
        let (mut value, mut shift) = (0u32, 0);
        for byte in base64(text)? {
            value |= u32::from(byte & 0x7f).checked_shl(shift)?;
            shift += 7;
            if byte & 0x80 == 0 {
                runs.push(value);
                (value, shift) = (0, 0);
            }
        }
        let covered: u64 = runs.iter().map(|r| u64::from(r >> 2)).sum();
        (covered == size.iter().map(|&s| s.max(0) as u64).product::<u64>()).then_some(Volume { min, size, runs })
    }

    /// A built-in building's volume: everything above its floor that holds no block is air.
    fn around(parts: &[Part]) -> Option<Volume> {
        let mut min = parts.first()?.at;
        let mut max = min;
        for p in parts {
            for k in 0..3 {
                min[k] = min[k].min(p.at[k]);
                max[k] = max[k].max(p.at[k]);
            }
        }
        let size = [max[0] - min[0] + 1, max[1] - min[1] + 1, max[2] - min[2] + 1];
        let taken: std::collections::HashSet<Pos> = parts.iter().map(|p| p.at).collect();
        let cells = (min[1]..=max[1]).flat_map(|y| (min[2]..=max[2]).flat_map(move |z| (min[0]..=max[0]).map(move |x| [x, y, z])));
        let kinds = cells.map(|p| u32::from(p[1] > min[1] && !taken.contains(&p)));
        Some(Volume::from_kinds(min, size, kinds))
    }

    fn cells(&self, kind: u32) -> impl Iterator<Item = Pos> + '_ {
        let [sx, _, sz] = self.size;
        let mut next = 0i32;
        self.runs.iter().flat_map(move |run| {
            let start = next;
            next += (run >> 2) as i32;
            let end = if run & 3 == kind { next } else { start };
            (start..end).map(move |i| [self.min[0] + i % sx, self.min[1] + i / (sx * sz), self.min[2] + i / sx % sz])
        })
    }

    /// Every cell wanted as air, as an offset from the origin before rotation.
    pub fn air(&self) -> impl Iterator<Item = Pos> + '_ {
        self.cells(1)
    }

    /// Every cell wanted as solid ground, as an offset from the origin before rotation.
    pub fn ground(&self) -> impl Iterator<Item = Pos> + '_ {
        self.cells(2)
    }
}

impl Blueprint {
    /// The bill of materials.
    pub fn bill(&self) -> Counts {
        let mut bill = Counts::new();
        for p in &self.parts {
            *bill.entry(p.item.clone()).or_default() += 1;
        }
        bill
    }

    /// Built-in blueprints by name: `workshop`, `<work>_hut` (tier 1) and `<work>_hut_<tier>` (1-5).
    pub fn named(name: &str) -> Option<Blueprint> {
        if name == "workshop" {
            return Some(workshop());
        }
        let rest = name.strip_suffix("_hut").map(|w| (w, 1)).or_else(|| {
            let (w, t) = name.rsplit_once("_hut_")?;
            Some((w, t.parse().ok()?))
        })?;
        let work = super::building::work_of(rest.0)?;
        (1..=MAX_TIER).contains(&rest.1).then(|| hut(work, rest.1))
    }

    /// The workplace this blueprint makes, and its tier, if it is a hut.
    pub fn workplace(&self) -> Option<(Work, u8)> {
        let (w, t) = self.name.rsplit_once("_hut_")?;
        Some((super::building::work_of(w)?, t.parse().ok()?))
    }

    /// The building this blueprint is a level of, by its own id (`baker`, `cook`, `townhall`, ...): a hut's
    /// name before `_hut_`, else the name before its level (`residence_2`, `tavern_1`).
    pub fn building_id(&self) -> Option<String> {
        if let Some((w, _)) = self.name.rsplit_once("_hut_") {
            return super::building::file_id(w);
        }
        let (b, l) = self.name.rsplit_once('_')?;
        l.parse::<u8>().ok()?;
        Some(b.to_owned())
    }

    /// Where the workstation sits, relative to the origin before rotation (a mod's block in place of
    /// the vanilla one counts).
    pub fn station(&self) -> Option<Pos> {
        let (work, _) = self.workplace()?;
        let block = station_block(work);
        self.parts
            .iter()
            .find(|p| p.block == block || MOD_BLOCKS.iter().any(|m| m.vanilla == block && m.block == p.block))
            .map(|p| p.at)
    }

    /// The blueprint with optional mods' blocks where they're installed: a hut of a high enough tier
    /// takes the best one there is; without the mod it keeps the vanilla block.
    pub fn with_mods(mut self, installed: impl Fn(&str) -> bool) -> Blueprint {
        let Some((work, tier)) = self.workplace() else { return self };
        for part in &mut self.parts {
            let best = MOD_BLOCKS
                .iter()
                .filter(|m| m.vanilla == part.block && tier >= m.tier && m.work.is_none_or(|w| w == work) && installed(m.block))
                .max_by_key(|m| m.tier);
            if let Some(m) = best {
                part.block = m.block.to_owned();
                part.item = m.block.to_owned();
            }
        }
        self
    }
}

/// Block-state properties turned `rot` quarter turns clockwise with the building: facings
/// (north, east, south, west), log and pillar axes, banner and sign rotations.
pub fn rotate_props(props: &[(String, String)], rot: u8) -> Vec<(String, String)> {
    const SIDES: [&str; 4] = ["north", "east", "south", "west"];
    let rot = (rot % 4) as usize;
    props
        .iter()
        .map(|(k, v)| {
            let v = match k.as_str() {
                "facing" | "horizontal_facing" => match SIDES.iter().position(|s| s == v) {
                    Some(i) => SIDES[(i + rot) % 4].to_owned(),
                    None => v.clone(),
                },
                "axis" if rot % 2 == 1 => match v.as_str() {
                    "x" => "z".to_owned(),
                    "z" => "x".to_owned(),
                    _ => v.clone(),
                },
                "rotation" => v.parse::<usize>().map_or_else(|_| v.clone(), |r| ((r + 4 * rot) % 16).to_string()),
                _ => v.clone(),
            };
            (k.clone(), v)
        })
        .collect()
}

// REPAIR-RP1
/// A wall variant's floor form (`wall_torch` is `torch`, `_wall_` is `_`).
pub fn floor_form(id: &str) -> String {
    id.replace("wall_torch", "torch").replace("_wall_", "_")
}

/// Whether a placed block counts as the blueprint's: the same block, or its wall form (a torch,
/// sign, banner or head lands on a wall or the floor by what's beside it).
pub fn same_block(placed: &str, want: &str) -> bool {
    // Dirt grows grass (or is tilled or trodden into a path): still the building's dirt.
    const DIRT: [&str; 6] = ["minecraft:dirt", "minecraft:grass_block", "minecraft:podzol", "minecraft:mycelium", "minecraft:dirt_path", "minecraft:farmland"];
    placed == want || floor_form(placed) == floor_form(want) || (want == "minecraft:dirt" && DIRT.contains(&placed))
}

/// [`same_block`] for the block that stands at `at`: under a full block grass turns to dirt by itself, so
/// dirt there stands for wanted grass. In the open it does not, and grass is still owed.
pub fn stands<W: super::World + ?Sized>(w: &W, at: Pos, placed: &str, want: &str) -> bool {
    same_block(placed, want)
        || (want == "minecraft:grass_block" && placed == "minecraft:dirt" && {
            let above = [at[0], at[1] + 1, at[2]];
            let lets_light = w.block(above).id().is_none_or(|id| ["glass", "_leaves", "_pane", "_bars"].iter().any(|end| id.ends_with(end)));
            !lets_light && w.walk_cell(above).is_some_and(|cell| cell.solid == Some((0.0, 1.0)))
        })
}

/// Two-part beds (vanilla beds and the 1x2 prisoner's cot, excluding the 1x1 animal bed).
pub fn is_two_part_bed(block: &str) -> bool {
    (block.ends_with("_bed") && block != super::animals::ANIMAL_BED && !super::animals::big_beds::is_big(block)) || block == super::prison::PRISONER_COT || matches!(block, "foundry_settlements:sleeping_spot" | "foundry_settlements:bedroll")
}

/// Blocks of two halves (doors, beds, tall plants): placed by one item facing the builder's way,
/// so their facing becomes the builder's turn and their halves are left to the game.
pub fn two_part(block: &str) -> bool {
    block.ends_with("_door") || is_two_part_bed(block) || ["tall_grass", "large_fern", "sunflower", "lilac", "rose_bush", "peony", "pitcher_plant", "tall_seagrass"].iter().any(|t| block.ends_with(t))
}

/// Every other cell of a block that takes more than one, with the state property each one gets: a
/// two-part block's second half, or a big animal bed's other cells.
pub fn companions(block: &str, at: Pos, turn: Option<u8>) -> Vec<(Pos, &'static str, String)> {
    if super::animals::big_beds::is_big(block) {
        return super::animals::big_beds::others(block, at, turn);
    }
    second_half(block, at, turn).into_iter().map(|(p, key, value)| (p, key, value.to_owned())).collect()
}

/// The other half of a two-part block placed at `at` facing the builder's `turn` (0 south, 1 west,
/// 2 north, 3 east): where it goes and the state property that makes it the second half (a door's
/// upper half, a bed's head one step the way the bed faces). None for a plain block.
pub fn second_half(block: &str, at: Pos, turn: Option<u8>) -> Option<(Pos, &'static str, &'static str)> {
    if !two_part(block) {
        return None;
    }
    if is_two_part_bed(block) {
        let (dx, dz) = match turn.map(|t| t % 4) {
            Some(1) => (-1, 0),
            Some(2) => (0, -1),
            Some(3) => (1, 0),
            _ => (0, 1),
        };
        Some(([at[0] + dx, at[1], at[2] + dz], "part", "head"))
    } else {
        Some(([at[0], at[1] + 1, at[2]], "half", "upper"))
    }
}

/// An imported building as `tools/import_blueprints.py` writes it.
#[derive(Deserialize)]
struct Imported {
    #[serde(default)]
    graves: Vec<[i32; 4]>,
    #[serde(default)]
    size: [i32; 3],
    #[serde(default)]
    cells: Option<String>,
    anchor: [i32; 3],
    palette: Vec<(String, std::collections::BTreeMap<String, String>, String)>,
    /// Base64 of five bytes per block: x, y, z, palette index (u16, little end), in build order.
    parts: String,
}

impl Blueprint {
    /// A building from an imported file, `name` its Foundry name (`build_hut_2`, `townhall_1`):
    /// positions relative to the hut block, which sits one above the origin as Foundry's stations do.
    pub fn from_import(name: &str, style: &str, text: &str) -> Result<Blueprint, String> {
        let imp: Imported = serde_json::from_str(text).map_err(|e| e.to_string())?;
        let bytes = base64(&imp.parts).ok_or("bad parts")?;
        let [ax, ay, az] = imp.anchor;
        let mut parts = Vec::with_capacity(bytes.len() / 5);
        for b in bytes.chunks_exact(5) {
            let i = u16::from_le_bytes([b[3], b[4]]) as usize;
            let (block, props, item) = imp.palette.get(i).ok_or("bad palette index")?;
            let mut props: Vec<(String, String)> = props.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
            let mut facing = None;
            if two_part(block) {
                // The builder's turn: 0 south, 1 west, 2 north, 3 east (see `Part::facing`).
                facing = props.iter().find(|(k, _)| k == "facing").and_then(|(_, v)| ["south", "west", "north", "east"].iter().position(|s| s == v)).map(|f| f as u8);
                props.clear();
            }
            parts.push(Part { at: [b[0] as i32 - ax, b[1] as i32 - ay, b[2] as i32 - az], block: block.clone(), item: item.clone(), facing, props });
        }
        let graves = imp.graves.iter().map(|g| ([g[0] - ax, g[1] - ay, g[2] - az], g[3] as u8)).collect();
        let volume = imp.cells.as_deref().map(|c| Volume::from_cells([-ax, -ay, -az], imp.size, c).ok_or("bad cells")).transpose()?;
        Ok(Blueprint { name: name.to_owned(), parts, style: Some(style.to_owned()), graves, volume })
    }
}

/// Standard base64 (with or without padding).
fn base64(s: &str) -> Option<Vec<u8>> {
    let val = |c: u8| -> Option<u32> {
        Some(match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        } as u32)
    };
    let s = s.trim_end_matches('=').as_bytes();
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    for chunk in s.chunks(4) {
        let mut n = 0u32;
        for (i, &c) in chunk.iter().enumerate() {
            n |= val(c)? << (18 - 6 * i);
        }
        let bytes = n.to_be_bytes();
        out.extend_from_slice(&bytes[1..chunk.len()]);
    }
    Some(out)
}

/// `rot` quarter turns clockwise (seen from above) of an offset.
pub fn rotate(at: Pos, rot: u8) -> Pos {
    let [x, y, z] = at;
    match rot % 4 {
        0 => [x, y, z],
        1 => [-z, y, x],
        2 => [-x, y, -z],
        _ => [z, y, -x],
    }
}

/// The yaw (degrees) a builder faces for rotation `rot`, so doors and stairs face out of the building.
pub fn yaw(rot: u8) -> f32 {
    [0.0, 90.0, 180.0, 270.0][(rot % 4) as usize]
}

fn part(at: Pos, block: &str) -> Part {
    Part { at, block: block.to_owned(), item: block.to_owned(), facing: None, props: Vec::new() }
}

/// The camp's own timber-frame wall block.
pub const TIMBER_FRAME: &str = "foundry_settlements:timber_frame";
/// The camp's own wooden shingle roof block.
pub const SHINGLES: &str = "foundry_settlements:shingles";

/// Building blocks builders make themselves before placing them: the block, its 2x2 crafting grid
/// (row-major, no table needed) and how many one craft makes (the game's recipe confirms it).
pub const MADE: [(&str, [&str; 4]); 2] = [
    (TIMBER_FRAME, ["minecraft:oak_planks", "minecraft:stick", "minecraft:stick", "minecraft:oak_planks"]),
    (SHINGLES, ["minecraft:oak_slab", "minecraft:oak_slab", "minecraft:oak_slab", "minecraft:oak_slab"]),
];

/// The grid that makes `item`, if builders make it.
pub fn made(item: &str) -> Option<&'static [&'static str; 4]> {
    MADE.iter().find(|(b, _)| *b == item).map(|(_, g)| g)
}

/// Highest building tier.
pub const MAX_TIER: u8 = 5;

/// The built-in hut's half width at `tier`.
pub fn half_width(tier: u8) -> i32 {
    1 + i32::from(tier.clamp(1, MAX_TIER))
}

/// The workstation block of a profession's hut (vanilla blocks; the hut is the workplace).
pub fn station_block(work: Work) -> &'static str {
    match work {
        Work::Build => "minecraft:crafting_table",
        Work::Farm => "minecraft:composter",
        Work::Mine => "minecraft:stonecutter",
        Work::Haul => "minecraft:barrel",
        Work::Smith => "minecraft:blast_furnace",
        Work::Cook => "minecraft:smoker",
        Work::Guard => "minecraft:target",
        Work::Doctor => "minecraft:brewing_stand",
        Work::Lumber => "minecraft:fletching_table",
        Work::Research => "minecraft:lectern",
        Work::Ranch => "minecraft:hay_block",
        Work::Operate => "minecraft:smithing_table",
        Work::Firefight => "minecraft:bell",
        Work::Hunt => "minecraft:campfire",
        Work::Clean => "minecraft:cauldron",
        Work::Tailor => "minecraft:loom",
        Work::Craft => "minecraft:crafter",
        Work::Art => "minecraft:cartography_table",
        // The prison's own hut block, the warden's desk (`tools/make_blocks.py`).
        Work::Warden => super::prison::WARDEN_DESK,
        Work::Fish => "minecraft:grindstone",
        Work::Electrician => "minecraft:crafting_table",
    }
}

/// A mod's block a hut uses in place of a vanilla one from `tier` up (for one profession's hut, or any).
pub struct ModBlock {
    pub vanilla: &'static str,
    pub tier: u8,
    pub work: Option<Work>,
    pub block: &'static str,
}

/// Optional mod buildings: Iron Furnaces smelters, Iron Chests and Storage Drawers warehouses, a
/// Tinkers' crafting station for smiths, machines in the operator's shop (Powah, Ender IO, GregTech
/// steam, AE2, Sunny Evolution) and a Blood Magic altar in the infirmary. Each loads only when its
/// mod is installed; a hut takes the highest tier there is.
pub const MOD_BLOCKS: &[ModBlock] = &[
    ModBlock { vanilla: "minecraft:crafting_table", tier: 2, work: Some(Work::Smith), block: "tconstruct:crafting_station" },
    ModBlock { vanilla: "minecraft:smithing_table", tier: 3, work: Some(Work::Operate), block: "enderio:stirling_generator" },
    ModBlock { vanilla: "minecraft:smithing_table", tier: 4, work: Some(Work::Operate), block: "gregtech:steam_alloy_smelter" },
    ModBlock { vanilla: "minecraft:smithing_table", tier: 5, work: Some(Work::Operate), block: "ae2:controller" },
    ModBlock { vanilla: "minecraft:smithing_table", tier: 5, work: Some(Work::Operate), block: "sunnyevolution:charging_station" },
    ModBlock { vanilla: "minecraft:brewing_stand", tier: 3, work: Some(Work::Doctor), block: "bloodmagic:altar" },
    ModBlock { vanilla: "minecraft:blast_furnace", tier: 3, work: Some(Work::Smith), block: "ironfurnaces:iron_furnace" },
    ModBlock { vanilla: "minecraft:blast_furnace", tier: 4, work: Some(Work::Smith), block: "ironfurnaces:gold_furnace" },
    ModBlock { vanilla: "minecraft:blast_furnace", tier: 5, work: Some(Work::Smith), block: "ironfurnaces:diamond_furnace" },
    ModBlock { vanilla: "minecraft:chest", tier: 3, work: None, block: "ironchest:iron_chest" },
    ModBlock { vanilla: "minecraft:chest", tier: 4, work: None, block: "ironchest:gold_chest" },
    ModBlock { vanilla: "minecraft:chest", tier: 5, work: None, block: "ironchest:diamond_chest" },
    ModBlock { vanilla: "minecraft:barrel", tier: 2, work: Some(Work::Haul), block: "storagedrawers:oak_full_drawers_4" },
    ModBlock { vanilla: "minecraft:smithing_table", tier: 2, work: Some(Work::Operate), block: "powah:energy_cell_basic" },
];

/// The vanilla block a mod's block works as for the camp (a furnace, a chest, a crafting table), so a
/// hut built with mod blocks keeps its jobs. Other blocks are themselves.
pub fn acts_as(id: &str) -> &str {
    if id.starts_with("ironfurnaces:") && id.ends_with("_furnace") {
        "minecraft:furnace"
    } else if id.starts_with("ironchest:") && id.ends_with("_chest") {
        "minecraft:chest"
    } else if id == "tconstruct:crafting_station" {
        "minecraft:crafting_table"
    } else {
        id
    }
}

/// How many colonists a workplace of this tier employs.
pub fn workers(tier: u8) -> usize {
    tier as usize + 1
}

/// A profession's hut at `tier` (1-5): a square room 3 + 2*tier wide, walls 2 high (3 from tier 3),
/// a door south, a slab roof, the workstation at the back and a chest beside it. Materials improve
/// with the tier: timber, then a cobblestone floor, stone-brick walls, brick walls, glazed windows.
pub fn hut(work: Work, tier: u8) -> Blueprint {
    let tier = tier.clamp(1, MAX_TIER);
    let r = half_width(tier);
    let height = if tier >= 3 { 3 } else { 2 };
    let floor = if tier >= 2 { "minecraft:cobblestone" } else { "minecraft:oak_planks" };
    let wall = match tier {
        1 | 2 => TIMBER_FRAME,
        3 => "minecraft:stone_bricks",
        _ => "minecraft:bricks",
    };
    let pillar = if tier >= 3 { "minecraft:stone_bricks" } else { "minecraft:oak_log" };
    let mut parts = Vec::new();
    for x in -r..=r {
        for z in -r..=r {
            parts.push(part([x, 0, z], floor));
        }
    }
    for y in 1..=height {
        for x in -r..=r {
            for z in -r..=r {
                let edge = x.abs() == r || z.abs() == r;
                if !edge || (x == 0 && z == r && y <= 2) {
                    continue;
                }
                let corner = x.abs() == r && z.abs() == r;
                let window = tier >= 5 && y == 2 && !corner && (x == 0 || z == 0);
                let block = if corner { pillar } else if window { "minecraft:glass" } else { wall };
                parts.push(part([x, y, z], block));
            }
        }
    }
    parts.push(Part { at: [0, 1, r], block: "minecraft:oak_door".into(), item: "minecraft:oak_door".into(), facing: Some(0), props: Vec::new() });
    for x in -r..=r {
        for z in -r..=r {
            parts.push(part([x, height + 1, z], SHINGLES));
        }
    }
    let station = station_block(work);
    let mut fit = part([0, 1, 1 - r], station);
    if matches!(work, Work::Smith | Work::Cook | Work::Research) {
        // Furnaces and lecterns face into the room (south).
        fit.facing = Some(2);
    }
    parts.push(fit);
    parts.push(part([1, 1, 1 - r], "minecraft:chest"));
    if work == Work::Smith {
        parts.push(part([-1, 1, 1 - r], "minecraft:crafting_table"));
    }
    let volume = Volume::around(&parts);
    Blueprint { name: format!("{}_hut_{tier}", work.name()), parts, style: None, graves: Vec::new(), volume }
}

/// The camp's first building: a 5x5 timber workshop with a door on the south side (+z before
/// rotation), a shingle roof, a crafting table and a chest inside.
pub fn workshop() -> Blueprint {
    let mut parts = Vec::new();
    // Floor.
    for x in -2..=2 {
        for z in -2..=2 {
            parts.push(part([x, 0, z], "minecraft:oak_planks"));
        }
    }
    // Walls, two high: logs at the corners, timber frame between, a doorway at (0, 1..2, 2).
    for y in 1..=2 {
        for x in -2..=2 {
            for z in -2..=2 {
                let edge = x == -2 || x == 2 || z == -2 || z == 2;
                if !edge || (x == 0 && z == 2) {
                    continue;
                }
                let corner = (x == -2 || x == 2) && (z == -2 || z == 2);
                parts.push(part([x, y, z], if corner { "minecraft:oak_log" } else { TIMBER_FRAME }));
            }
        }
    }
    // The door: one item places both halves.
    parts.push(Part { at: [0, 1, 2], block: "minecraft:oak_door".into(), item: "minecraft:oak_door".into(), facing: Some(0), props: Vec::new() });
    // Roof.
    for x in -2..=2 {
        for z in -2..=2 {
            parts.push(part([x, 3, z], SHINGLES));
        }
    }
    // Fittings.
    parts.push(part([-1, 1, -1], "minecraft:crafting_table"));
    parts.push(part([1, 1, -1], "minecraft:chest"));
    let volume = Volume::around(&parts);
    Blueprint { name: "workshop".into(), parts, style: None, graves: Vec::new(), volume }
}

#[cfg(test)]
mod second_half_tests {
    use super::second_half;

    /// RM3 bug 3: a door is one blueprint part but two blocks, a bed likewise; a builder that sets
    /// one in place (nothing to click against) must add the upper half or the bed head.
    #[test]
    fn doors_get_an_upper_half_and_beds_a_head_the_way_they_face() {
        assert_eq!(second_half("minecraft:oak_door", [3, 64, 5], Some(2)), Some(([3, 65, 5], "half", "upper")));
        assert_eq!(second_half("minecraft:red_bed", [3, 64, 5], Some(0)), Some(([3, 64, 6], "part", "head")));
        assert_eq!(second_half("minecraft:red_bed", [3, 64, 5], Some(1)), Some(([2, 64, 5], "part", "head")));
        assert_eq!(second_half("minecraft:red_bed", [3, 64, 5], Some(2)), Some(([3, 64, 4], "part", "head")));
        assert_eq!(second_half("minecraft:red_bed", [3, 64, 5], Some(3)), Some(([4, 64, 5], "part", "head")));
        assert_eq!(second_half("foundry_settlements:prisoner_cot", [3, 64, 5], Some(2)), Some(([3, 64, 4], "part", "head")));
        assert_eq!(second_half("foundry_settlements:animal_bed", [3, 64, 5], Some(0)), None);
        assert_eq!(second_half("minecraft:tall_grass", [0, 64, 0], None), Some(([0, 65, 0], "half", "upper")));
        assert_eq!(second_half("minecraft:oak_planks", [0, 64, 0], Some(1)), None);
    }

    #[test]
    fn a_big_animal_bed_fills_its_square_behind_the_way_it_faces() {
        use super::companions;
        let at = [3, 64, 5];
        let cells = |turn| companions("foundry_settlements:medium_animal_bed", at, Some(turn)).into_iter().map(|c| (c.0, c.2)).collect::<Vec<_>>();
        // Facing south (turn 0) the bed lies north of its origin, and so on round: cells 1 and 2.
        for (turn, right, back) in [(0, [4, 64, 5], [3, 64, 4]), (1, [3, 64, 4], [4, 64, 5]), (2, [2, 64, 5], [3, 64, 6]), (3, [3, 64, 6], [2, 64, 5])] {
            let found = cells(turn);
            assert_eq!(found.iter().map(|c| c.1.as_str()).collect::<Vec<_>>(), ["1", "2", "3"], "turn {turn}");
            assert_eq!([found[0].0, found[1].0], [right, back], "turn {turn}");
        }
        assert_eq!(companions("foundry_settlements:large_animal_bed", at, Some(2)).len(), 8);
        assert!(!super::is_two_part_bed("foundry_settlements:large_animal_bed"));
        assert_eq!(companions("minecraft:red_bed", at, Some(0)), vec![([3, 64, 6], "part", "head".to_owned())]);
    }
}
