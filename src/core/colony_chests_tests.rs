use super::camp::Camp;
use super::claims::Claim;
use super::colony_chests::ColonyChests;
use super::{BlockView, ColonistId, Counts, Face, Pos, Reason, Vec3, World};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
struct StorageWorld {
    chunks: BTreeMap<[i32; 2], Vec<Pos>>,
    foreign: BTreeSet<Pos>,
    counts: BTreeMap<Pos, Counts>,
    pairs: BTreeMap<Pos, Vec<Pos>>,
}

impl World for StorageWorld {
    fn time(&self) -> u64 { 0 }
    fn is_night(&self) -> bool { false }
    fn colonist_pos(&self, _: ColonistId) -> Option<Vec3> { None }
    fn walk_to(&mut self, _: ColonistId, _: Pos, _: f64) {}
    fn stop(&mut self, _: ColonistId) {}
    fn block(&self, _: Pos) -> BlockView { BlockView::Air }
    fn container(&self, pos: Pos) -> Option<Counts> { self.counts.get(&pos).cloned() }
    fn storage_in_chunk(&self, chunk: [i32; 2]) -> Option<Vec<Pos>> { self.chunks.get(&chunk).cloned() }
    fn is_colony_storage(&self, pos: Pos) -> bool { self.counts.contains_key(&pos) }
    fn storage_members(&self, pos: Pos) -> Vec<Pos> { self.pairs.get(&pos).cloned().unwrap_or_else(|| vec![pos]) }
    fn foreign_claim(&self, pos: Pos, _: Pos) -> bool { self.foreign.contains(&pos) }
    fn cargo(&self, _: ColonistId) -> Counts { Counts::new() }
    fn take(&mut self, _: ColonistId, _: Pos, _: Face, _: &str, _: u32) -> Result<u32, Reason> { Ok(0) }
    fn put(&mut self, _: ColonistId, _: Pos, _: Face, _: &str, _: u32) -> Result<u32, Reason> { Ok(0) }
    fn place(&mut self, _: ColonistId, _: Pos, _: &str, _: Option<f32>, _: &[(String, String)]) -> Result<(), Reason> { Ok(()) }
    fn harvest(&mut self, _: ColonistId, _: Pos) -> Result<(), Reason> { Ok(()) }
    fn use_on(&mut self, _: ColonistId, _: Pos, _: &str) -> Result<(), Reason> { Ok(()) }
    fn eat(&mut self, _: ColonistId, _: &str) -> Result<u32, Reason> { Ok(0) }
    fn sleep(&mut self, _: ColonistId, _: Option<Pos>) -> Result<(), Reason> { Ok(()) }
}

#[test]
fn stock_counts_a_plain_chest_once_and_obeys_both_halves() {
    let mut camp = Camp::new(1, "Test", [0, 64, 0]);
    camp.claim_radius = 0;
    let p = [14, 64, 0];
    let half = [15, 64, 0];
    let mut world = StorageWorld::default();
    let counts = [("minecraft:oak_planks".to_owned(), 5)].into_iter().collect();
    world.counts.insert(p, counts);
    world.counts.insert(half, [("minecraft:oak_planks".to_owned(), 5)].into_iter().collect());
    world.pairs.insert(p, vec![p, half]);
    world.pairs.insert(half, vec![p, half]);
    camp.colony_chests.known.insert(p);
    camp.rt.stockpiles.push(half);
    assert_eq!(camp.stock(&world, "minecraft:oak_planks"), 5);
    camp.colony_chests.toggle_keep_out(half);
    assert_eq!(camp.stock(&world, "minecraft:oak_planks"), 0);
    camp.colony_chests.toggle_keep_out(half);
    world.foreign.insert(half);
    assert_eq!(camp.stock(&world, "minecraft:oak_planks"), 0);
    world.foreign.clear();
    let outside = [16, 64, 0];
    world.counts.insert(outside, Counts::new());
    world.pairs.insert(p, vec![p, outside]);
    world.pairs.insert(half, vec![p, outside]);
    assert_eq!(camp.stock(&world, "minecraft:oak_planks"), 0);
}

#[test]
fn scans_loaded_claim_chunks_and_keeps_cache_for_unloaded_chunks() {
    let mut camp = Camp::new(1, "Test", [0, 64, 0]);
    camp.claim_radius = 0;
    let own = Claim::of(&camp);
    let p = [1, 64, 1];
    let foreign = [2, 64, 1];
    let mut world = StorageWorld::default();
    world.chunks.insert([0, 0], vec![p, foreign]);
    world.foreign.insert(foreign);
    camp.rt.colony_chest_scan.refresh(&mut camp.colony_chests, &own, &world, 0);
    assert_eq!(camp.colony_chests.known.iter().copied().collect::<Vec<_>>(), vec![p]);
    world.chunks.clear();
    camp.rt.colony_chest_scan.refresh(&mut camp.colony_chests, &own, &world, 20);
    assert!(camp.colony_chests.known.contains(&p));
    camp.hall = Some([16, 64, 0]);
    let moved = Claim::of(&camp);
    camp.rt.colony_chest_scan.refresh(&mut camp.colony_chests, &moved, &world, 21);
    assert!(camp.colony_chests.known.is_empty());
}

#[test]
fn use_requires_storage_own_land_and_no_foreign_claim_or_keep_out() {
    let mut camp = Camp::new(1, "Test", [0, 64, 0]);
    camp.claim_radius = 0;
    let own = Claim::of(&camp);
    let other = Claim::of(&Camp::new(2, "Other", [0, 64, 0]));
    let mut chests = ColonyChests::default();
    let p = [15, 64, 15];
    assert!(chests.may_use(p, true, &own, false));
    assert!(!chests.may_use([16, 64, 15], true, &own, false));
    assert!(!chests.may_use(p, false, &own, false));
    assert!(!chests.may_use(p, true, &own, other.holds(p)));
    assert!(chests.toggle_keep_out(p));
    assert!(!chests.may_use(p, true, &own, false));
    assert!(!chests.toggle_keep_out(p));
    assert!(chests.may_use(p, true, &own, false));
}

#[test]
fn replacing_a_negative_chunk_keeps_other_chunks_and_exclusions() {
    let mut chests = ColonyChests::default();
    let old = [-1, 64, -16];
    let other = [-17, 64, -16];
    let new = [-16, 80, -1];
    chests.replace_chunk([-1, -1], [old]);
    chests.replace_chunk([-2, -1], [other]);
    chests.toggle_keep_out(old);
    chests.replace_chunk([-1, -1], [new, other]);
    assert_eq!(chests.known.into_iter().collect::<Vec<_>>(), vec![other, new]);
    assert!(chests.kept_out.contains(&old));
}

#[test]
fn saved_camp_preserves_exclusions_but_not_cache_and_old_saves_load() {
    let mut camp = Camp::new(1, "Test", [0, 64, 0]);
    let p = [1, 64, 2];
    camp.colony_chests.replace_chunk([0, 0], [p]);
    camp.colony_chests.toggle_keep_out(p);
    let mut value = serde_json::to_value(&camp).unwrap();
    let loaded: Camp = serde_json::from_value(value.clone()).unwrap();
    assert!(loaded.colony_chests.kept_out.contains(&p));
    assert!(loaded.colony_chests.known.is_empty());
    value.as_object_mut().unwrap().remove("colony_chests");
    let old: Camp = serde_json::from_value(value).unwrap();
    assert!(old.colony_chests.kept_out.is_empty());
}
