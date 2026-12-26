use std::collections::{BTreeMap, HashMap, HashSet};

use super::bionics;
use super::body::Medicine;
use super::camp::{Camp, Workplace, ZoneKind};
use super::garments;
use super::icebox;
use super::part_items;
use super::part_spoil;
use super::perish;
use super::power_machines;
use super::{Counts, Pos, World, short};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum Category {
    Food = 0,
    Materials = 1,
    Weapons = 2,
    Apparel = 3,
    Medicine = 4,
    BodyParts = 5,
    Misc = 6,
}

impl Category {
    pub const ALL: [Category; 7] = [
        Category::Food,
        Category::Materials,
        Category::Weapons,
        Category::Apparel,
        Category::Medicine,
        Category::BodyParts,
        Category::Misc,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Category::Food => "ui.foundry_settlements.stock_cat_food",
            Category::Materials => "ui.foundry_settlements.stock_cat_materials",
            Category::Weapons => "ui.foundry_settlements.stock_cat_weapons",
            Category::Apparel => "ui.foundry_settlements.stock_cat_apparel",
            Category::Medicine => "ui.foundry_settlements.stock_cat_medicine",
            Category::BodyParts => "ui.foundry_settlements.stock_cat_body_parts",
            Category::Misc => "ui.foundry_settlements.stock_cat_misc",
        }
    }

    pub fn of(item: &str) -> Category {
        let s = short(item);
        if part_items::is_part_item(item)
            || part_spoil::is_loose_part(item)
            || bionics::DEFS.iter().any(|d| d.id == item)
            || s.starts_with("part_")
            || s.starts_with("bionic_")
            || s.starts_with("advanced_bionic_")
            || s.starts_with("simple_prosthetic_")
            || s.starts_with("relic_")
            || matches!(s, "peg_leg" | "wooden_hand" | "wooden_arm" | "wooden_foot" | "cochlear_implant")
        {
            return Category::BodyParts;
        }
        if super::tonics::Tonic::of_item(item).is_some() {
            return Category::Medicine;
        }
        if Medicine::of_item(item) != Medicine::None {
            return Category::Medicine;
        }
        if s.ends_with("_medicine") || s == "medicine" || s.contains("bandage") {
            return Category::Medicine;
        }
        if garments::parse_item_id(item).is_some()
            || s.ends_with("_helmet")
            || s.ends_with("_chestplate")
            || s.ends_with("_leggings")
            || s.ends_with("_boots")
            || matches!(s, "elytra" | "turtle_helmet" | "carved_pumpkin")
        {
            return Category::Apparel;
        }
        if super::utility_gear::Gear::of_item(item).is_some()
            || s.ends_with("_sword")
            || matches!(s, "bow" | "crossbow" | "arrow" | "spectral_arrow" | "tipped_arrow" | "trident" | "shield" | "mace")
            || s.ends_with("_rifle")
            || s.ends_with("_pistol")
            || s.ends_with("_spear")
        {
            return Category::Weapons;
        }
        if perish::is_food(item)
            || s.starts_with("cooked_")
            || s.ends_with("_stew")
            || s.ends_with("_soup")
            || s.ends_with("_pie")
            || matches!(
                s,
                "bread"
                    | "apple"
                    | "baked_potato"
                    | "cookie"
                    | "cake"
                    | "carrot"
                    | "potato"
                    | "beetroot"
                    | "melon_slice"
                    | "sweet_berries"
                    | "dried_kelp"
                    | "rice"
                    | "rice_bowl"
                    | "corn"
                    | "roasted_corn"
                    | "strawberry"
                    | "soybean"
                    | "milk_bucket"
                    | "egg"
            )
        {
            return Category::Food;
        }
        if is_material(s) {
            return Category::Materials;
        }
        Category::Misc
    }
}

fn is_material(s: &str) -> bool {
    s.ends_with("_log")
        || s.ends_with("_planks")
        || s.ends_with("_wood")
        || s.ends_with("_ingot")
        || s.ends_with("_nugget")
        || s.ends_with("_ore")
        || s.ends_with("_wool")
        || s.ends_with("_seeds")
        || s.ends_with("_dye")
        || s.ends_with("_brick")
        || s.ends_with("_bricks")
        || s.ends_with("_sand")
        || s.ends_with("_glass")
        || s.ends_with("_concrete")
        || s.ends_with("_terracotta")
        || s.starts_with("raw_")
        || matches!(
            s,
            "cobblestone"
                | "hearth_mash"
                | "brimleaf"
                | "calming_herb"
                | "cobbled_deepslate"
                | "stone"
                | "deepslate"
                | "granite"
                | "diorite"
                | "andesite"
                | "dirt"
                | "gravel"
                | "sand"
                | "clay_ball"
                | "clay"
                | "brick"
                | "glass"
                | "obsidian"
                | "coal"
                | "charcoal"
                | "diamond"
                | "emerald"
                | "silver"
                | "lapis_lazuli"
                | "redstone"
                | "quartz"
                | "amethyst_shard"
                | "netherite_scrap"
                | "flint"
                | "stick"
                | "bamboo"
                | "string"
                | "leather"
                | "rabbit_hide"
                | "feather"
                | "bone"
                | "paper"
                | "wheat"
                | "sugar_cane"
                | "gunpowder"
                | "glowstone_dust"
                | "slime_ball"
                | "blaze_rod"
                | "ender_pearl"
                | "phantom_membrane"
                | "ice"
                | "packed_ice"
                | "blue_ice"
                | "snowball"
        )
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum StorageKind {
    Stockpile,
    /// A building's storage, by its building id; empty when the blueprint names none.
    Hut(String),
    Staging,
    IceBox,
    Freezer,
    Placed,
    Carried,
    /// The AE2 network, counted once whatever its terminals.
    Network,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StockLocation {
    pub kind: StorageKind,
    pub count: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StockEntry {
    pub item: String,
    pub count: u32,
    pub category: Category,
    pub locations: Vec<StockLocation>,
    pub quality: Option<u8>,
    pub rot_pct: Option<u8>,
    pub deterioration_pct: Option<u8>,
}

#[derive(Default)]
struct Acc {
    count: u32,
    locations: BTreeMap<StorageKind, u32>,
    quality: Option<u8>,
    rot_pct: Option<u8>,
    deterioration_pct: Option<u8>,
}

impl Acc {
    fn add(&mut self, kind: StorageKind, n: u32) {
        if n == 0 {
            return;
        }
        self.count = self.count.saturating_add(n);
        let entry = self.locations.entry(kind).or_default();
        *entry = entry.saturating_add(n);
    }

    fn note_quality(&mut self, q: u8) {
        self.quality = Some(self.quality.map_or(q, |cur| cur.max(q)));
    }

    fn note_rot(&mut self, rot: f32) {
        let pct = (rot.clamp(0.0, 1.0) * 100.0).round() as u8;
        if pct > 0 {
            self.rot_pct = Some(self.rot_pct.map_or(pct, |cur| cur.max(pct)));
        }
    }

    fn note_hp(&mut self, hp: f32) {
        let wear = ((1.0 - hp.clamp(0.0, 1.0)) * 100.0).round() as u8;
        if wear > 0 {
            self.deterioration_pct = Some(self.deterioration_pct.map_or(wear, |cur| cur.max(wear)));
        }
    }
}

fn in_colony(camp: &Camp, pos: Pos) -> bool {
    let dx = (pos[0] - camp.center[0]).abs();
    let dz = (pos[2] - camp.center[2]).abs();
    if dx <= camp.radius && dz <= camp.radius {
        return true;
    }
    camp.zones.iter().any(|z| z.contains(pos))
        || camp.rt.rooms.rooms.iter().any(|r| r.cells.contains(&pos))
        || camp.footprint(pos).is_some()
}

fn record_container(
    camp: &Camp,
    w: &dyn World,
    pos: Pos,
    kind: StorageKind,
    seen: &mut HashSet<Pos>,
    items: &mut HashMap<String, Acc>,
) {
    if !seen.insert(pos) {
        return;
    }
    let Some(counts) = w.container(pos) else {
        return;
    };
    for (item, n) in counts {
        if n > 0 {
            items.entry(item).or_default().add(kind.clone(), n);
        }
    }
    for (item, q, n) in w.container_quality(pos) {
        if n > 0 {
            if let Some(acc) = items.get_mut(&item) {
                acc.note_quality(q);
            }
        }
    }
    if let Some(box_ledger) = camp.ledger.at(pos) {
        for (item, lots) in &box_ledger.lots {
            let Some(acc) = items.get_mut(item) else { continue };
            for lot in lots {
                if lot.n == 0 {
                    continue;
                }
                if let Some(q) = lot.q {
                    if q != 2 {
                        acc.note_quality(q);
                    }
                }
                if perish::is_food(item) || perish::needs_freezer(item) {
                    acc.note_rot(lot.rot);
                }
                acc.note_hp(lot.hp);
            }
        }
    }
    for sp in w.stack_components(pos) {
        if sp.count == 0 {
            continue;
        }
        if let (Some(acc), Some(data)) = (items.get_mut(&sp.item), sp.data) {
            acc.note_rot(part_spoil::rot_of_age(data.age));
            acc.note_hp(data.hp);
        }
    }
}

/// Aggregates every item the colony owns across all storage kinds, counting each source once.
pub fn aggregate(camp: &Camp, w: &dyn World, include_carried: bool) -> Vec<StockEntry> {
    let mut seen_containers: HashSet<Pos> = HashSet::new();
    let mut seen_blocks: HashSet<Pos> = HashSet::new();
    let mut items: HashMap<String, Acc> = HashMap::new();

    // 1. Ice boxes.
    for b in &camp.freezer.boxes {
        record_container(camp, w, b.pos, StorageKind::IceBox, &mut seen_containers, &mut items);
    }
    for &p in &camp.rt.stockpiles {
        if w.block(p).id() == Some(icebox::ICE_BOX) {
            record_container(camp, w, p, StorageKind::IceBox, &mut seen_containers, &mut items);
        }
    }

    // 2. Electric freezers.
    for &p in &camp.rt.electric_freezers {
        record_container(camp, w, p, StorageKind::Freezer, &mut seen_containers, &mut items);
    }
    for &p in &camp.rt.stockpiles {
        if w.block(p).id() == Some(power_machines::ELECTRIC_FREEZER) {
            record_container(camp, w, p, StorageKind::Freezer, &mut seen_containers, &mut items);
        }
    }

    // 3. Hut storage (workplace stations, containers inside finished huts, open staging chests).
    for wp in &camp.workplaces {
        record_container(camp, w, wp.station, StorageKind::Hut(wp.building_id().to_owned()), &mut seen_containers, &mut items);
    }
    for o in camp.orders.iter().filter(|o| o.done) {
        let building = o.blueprint.building_id().unwrap_or_default();
        for k in 0..o.blueprint.parts.len() {
            let p = o.part_pos(k);
            if camp.machines.iter().any(|m| m.at == p) {
                continue;
            }
            record_container(camp, w, p, StorageKind::Hut(building.clone()), &mut seen_containers, &mut items);
        }
    }
    for o in camp.orders.iter().filter(|o| !o.done) {
        if let Some(p) = o.staging {
            record_container(camp, w, p, StorageKind::Staging, &mut seen_containers, &mut items);
        }
    }

    // 4. Stockpiles (runtime list plus any stockpile zone cells not yet scanned).
    for &p in &camp.rt.stockpiles {
        if !camp.machines.iter().any(|m| m.at == p) {
            record_container(camp, w, p, StorageKind::Stockpile, &mut seen_containers, &mut items);
        }
    }
    for z in camp.zones.iter().filter(|z| z.kind == ZoneKind::Stockpile) {
        for p in z.cells() {
            if !camp.machines.iter().any(|m| m.at == p) {
                record_container(camp, w, p, StorageKind::Stockpile, &mut seen_containers, &mut items);
            }
        }
    }

    for (item, &n) in &camp.rt.net.items {
        if n > 0 {
            items.entry(item.clone()).or_default().add(StorageKind::Network, n);
        }
    }

    // 5. Item blocks placed in the colony (body parts and placed sculptures).
    for part in w.placed_parts() {
        if !in_colony(camp, part.pos) || !seen_blocks.insert(part.pos) {
            continue;
        }
        let acc = items.entry(part.item).or_default();
        acc.add(StorageKind::Placed, 1);
        acc.note_rot(part.rot);
        acc.note_hp(part.hp);
    }
    for &p in &camp.rt.art {
        if !seen_blocks.insert(p) {
            continue;
        }
        if let Some(id) = w.block(p).id() {
            items.entry(id.to_owned()).or_default().add(StorageKind::Placed, 1);
        }
    }

    // 6. Optionally carried by colonists.
    if include_carried {
        for c in &camp.colonists {
            for (item, n) in w.cargo(c.id) {
                if n > 0 {
                    items.entry(item).or_default().add(StorageKind::Carried, n);
                }
            }
            for (item, data, n) in w.cargo_parts(c.id) {
                if n == 0 {
                    continue;
                }
                if let (Some(acc), Some(data)) = (items.get_mut(&item), data) {
                    acc.note_rot(part_spoil::rot_of_age(data.age));
                    acc.note_hp(data.hp);
                }
            }
            if let Some(hand) = &c.hand {
                let acc = items.entry(hand.item.clone()).or_default();
                acc.add(StorageKind::Carried, 1);
                acc.note_rot(hand.rot);
                acc.note_hp(hand.hp);
            }
        }
    }

    // Attach wardrobe garment quality & wear metadata for garments present in stock.
    for g in &camp.wardrobe {
        let id = g.kind.item_id(g.material);
        if let Some(acc) = items.get_mut(&id) {
            let q = g.quality as u8;
            if q != 2 {
                acc.note_quality(q);
            }
            if g.max_hp > 0.0 && g.hp < g.max_hp {
                acc.note_hp(g.hp / g.max_hp);
            }
        }
    }

    finish(items)
}

/// Synthesizes stock entries from a plain item count map (used when only `Live::stock` is supplied).
pub fn from_counts(counts: &Counts) -> Vec<StockEntry> {
    let mut items: HashMap<String, Acc> = HashMap::new();
    for (item, &n) in counts {
        if n > 0 {
            items.entry(item.clone()).or_default().add(StorageKind::Stockpile, n);
        }
    }
    finish(items)
}

fn finish(items: HashMap<String, Acc>) -> Vec<StockEntry> {
    let mut out: Vec<StockEntry> = items
        .into_iter()
        .filter(|(_, acc)| acc.count > 0)
        .map(|(item, acc)| {
            let mut locations: Vec<StockLocation> = acc
                .locations
                .into_iter()
                .map(|(kind, count)| StockLocation { kind, count })
                .collect();
            locations.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.kind.cmp(&b.kind)));
            let category = Category::of(&item);
            StockEntry {
                item,
                count: acc.count,
                category,
                locations,
                quality: acc.quality,
                rot_pct: acc.rot_pct,
                deterioration_pct: acc.deterioration_pct,
            }
        })
        .collect();
    out.sort_by(|a, b| a.category.cmp(&b.category).then_with(|| b.count.cmp(&a.count)).then_with(|| a.item.cmp(&b.item)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::blueprint;
    use crate::core::camp::{Camp, Zone, ZoneKind};
    use crate::core::part_spoil::{HeldPart, PlacedPart};
    use crate::core::perish::Lot;
    use crate::core::{BlockView, ColonistId, Work};

    #[derive(Default)]
    struct MockWorld {
        containers: HashMap<Pos, Counts>,
        blocks: HashMap<Pos, String>,
        qualities: HashMap<Pos, Vec<(String, u8, u32)>>,
        cargo: HashMap<ColonistId, Counts>,
        placed: Vec<PlacedPart>,
    }

    impl World for MockWorld {
        fn time(&self) -> u64 {
            0
        }
        fn is_night(&self) -> bool {
            false
        }
        fn colonist_pos(&self, _c: ColonistId) -> Option<crate::core::Vec3> {
            None
        }
        fn walk_to(&mut self, _c: ColonistId, _target: Pos, _speed: f64) {}
        fn stop(&mut self, _c: ColonistId) {}
        fn block(&self, p: Pos) -> BlockView {
            match self.blocks.get(&p) {
                Some(id) => BlockView::Block { id: id.clone(), mature: false },
                None => BlockView::Air,
            }
        }
        fn container(&self, p: Pos) -> Option<Counts> {
            self.containers.get(&p).cloned()
        }
        fn container_quality(&self, p: Pos) -> Vec<(String, u8, u32)> {
            self.qualities.get(&p).cloned().unwrap_or_default()
        }
        fn cargo(&self, c: ColonistId) -> Counts {
            self.cargo.get(&c).cloned().unwrap_or_default()
        }
        fn placed_parts(&self) -> Vec<PlacedPart> {
            self.placed.clone()
        }
        fn take(&mut self, _c: ColonistId, _from: Pos, _face: crate::core::Face, _item: &str, _n: u32) -> Result<u32, crate::core::Reason> {
            Ok(0)
        }
        fn put(&mut self, _c: ColonistId, _to: Pos, _face: crate::core::Face, _item: &str, _n: u32) -> Result<u32, crate::core::Reason> {
            Ok(0)
        }
        fn place(&mut self, _c: ColonistId, _pos: Pos, _item: &str, _yaw: Option<f32>, _props: &[(String, String)]) -> Result<(), crate::core::Reason> {
            Ok(())
        }
        fn harvest(&mut self, _c: ColonistId, _pos: Pos) -> Result<(), crate::core::Reason> {
            Ok(())
        }
        fn use_on(&mut self, _c: ColonistId, _pos: Pos, _item: &str) -> Result<(), crate::core::Reason> {
            Ok(())
        }
        fn eat(&mut self, _c: ColonistId, _item: &str) -> Result<u32, crate::core::Reason> {
            Ok(0)
        }
        fn sleep(&mut self, _c: ColonistId, _bed: Option<Pos>) -> Result<(), crate::core::Reason> {
            Ok(())
        }
    }

    #[test]
    fn categorizes_all_seven_groups() {
        assert_eq!(Category::of("minecraft:bread"), Category::Food);
        assert_eq!(Category::of("minecraft:cobblestone"), Category::Materials);
        assert_eq!(Category::of("minecraft:iron_sword"), Category::Weapons);
        assert_eq!(Category::of("minecraft:iron_chestplate"), Category::Apparel);
        assert_eq!(Category::of("foundry_settlements:herbal_medicine"), Category::Medicine);
        assert_eq!(Category::of("foundry_settlements:wooden_arm"), Category::BodyParts);
        assert_eq!(Category::of("minecraft:name_tag"), Category::Misc);
    }

    #[test]
    fn aggregates_every_storage_kind_exactly_once() {
        let mut camp = Camp::new(1, "Oak", [0, 64, 0]);
        camp.radius = 32;
        let c1 = camp.recruit(100, "Ada", 0).unwrap();
        let mut w = MockWorld::default();

        // Stockpile chest inside a stockpile zone AND in rt.stockpiles.
        let sp = [2, 64, 0];
        camp.zones.push(Zone { name: None, id: 1, kind: ZoneKind::Stockpile, min: [2, 64, 0], max: [4, 64, 0] });
        camp.rt.stockpiles.push(sp);
        w.containers.insert(sp, [("minecraft:bread".into(), 10), ("minecraft:iron_sword".into(), 1)].into());
        w.qualities.insert(sp, vec![("minecraft:iron_sword".into(), 4, 1)]);
        camp.ledger.at_mut(sp, 0).lots.insert(
            "minecraft:bread".into(),
            vec![Lot { n: 10, rot: 0.35, bad: 0, hp: 0.80, q: None, born: 0 }],
        );

        // Ice box ALSO listed in rt.stockpiles (as camp.scan does): must only count once, as IceBox.
        let ib = [3, 64, 0];
        camp.freezer.boxes.push(crate::core::icebox::IceBox::new(ib));
        camp.rt.stockpiles.push(ib);
        w.blocks.insert(ib, icebox::ICE_BOX.into());
        w.containers.insert(ib, [("minecraft:bread".into(), 6)].into());

        // Electric freezer ALSO listed in rt.stockpiles: must only count once, as Freezer.
        let fr = [4, 64, 0];
        camp.rt.electric_freezers.push(fr);
        camp.rt.stockpiles.push(fr);
        w.blocks.insert(fr, power_machines::ELECTRIC_FREEZER.into());
        w.containers.insert(fr, [("minecraft:bread".into(), 4)].into());

        // Hut storage: workplace station + finished hut chest.
        let order = camp.place_order(blueprint::hut(Work::Build, 1), [10, 64, 0], 0, None, &[], None).unwrap();
        camp.finish_order(order, 1);
        let station = camp.workplaces[0].station;
        w.containers.insert(station, [("minecraft:oak_log".into(), 20)].into());

        // Placed body part block inside colony, plus one outside colony (must be ignored).
        w.placed.push(PlacedPart {
            pos: [5, 64, 0],
            item: "foundry_settlements:part_heart".into(),
            hp: 0.75,
            rot: 0.40,
            owner: None,
            last: 0,
        });
        w.placed.push(PlacedPart {
            pos: [500, 64, 500],
            item: "foundry_settlements:part_heart".into(),
            hp: 1.0,
            rot: 0.0,
            owner: None,
            last: 0,
        });

        // Colonist carried cargo + held hand part.
        w.cargo.insert(c1, [("minecraft:bread".into(), 2)].into());
        camp.colonists[0].hand = Some(HeldPart::new("foundry_settlements:part_kidney", 0.9, 0.2, 0));

        let with_carried = aggregate(&camp, &w, true);
        let bread = with_carried.iter().find(|e| e.item == "minecraft:bread").unwrap();
        assert_eq!(bread.count, 10 + 6 + 4 + 2);
        assert_eq!(bread.rot_pct, Some(35));
        assert_eq!(bread.deterioration_pct, Some(20));
        assert_eq!(bread.locations.len(), 4);

        let sword = with_carried.iter().find(|e| e.item == "minecraft:iron_sword").unwrap();
        assert_eq!(sword.count, 1);
        assert_eq!(sword.quality, Some(4));

        let logs = with_carried.iter().find(|e| e.item == "minecraft:oak_log").unwrap();
        assert_eq!(logs.count, 20);
        assert!(matches!(logs.locations[0].kind, StorageKind::Hut(_)));

        let heart = with_carried.iter().find(|e| e.item == "foundry_settlements:part_heart").unwrap();
        assert_eq!(heart.count, 1);
        assert_eq!(heart.rot_pct, Some(40));
        assert_eq!(heart.deterioration_pct, Some(25));
        assert_eq!(heart.locations, vec![StockLocation { kind: StorageKind::Placed, count: 1 }]);

        let kidney = with_carried.iter().find(|e| e.item == "foundry_settlements:part_kidney").unwrap();
        assert_eq!(kidney.count, 1);
        assert_eq!(kidney.locations, vec![StockLocation { kind: StorageKind::Carried, count: 1 }]);

        let without_carried = aggregate(&camp, &w, false);
        let bread_stored = without_carried.iter().find(|e| e.item == "minecraft:bread").unwrap();
        assert_eq!(bread_stored.count, 10 + 6 + 4);
        assert!(without_carried.iter().all(|e| e.item != "foundry_settlements:part_kidney"));
    }
}
