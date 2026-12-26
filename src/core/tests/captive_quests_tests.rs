//! KIDNAP K9: rescue and unknown-person quest tests (`specs/KIDNAP.md` §6.3).

use super::*;
use crate::core::captive_quests::{
    self, BREAD, NAME_REVEAL_RADIUS, QuestKind, RESCUE_BREAD, RESCUE_SILVER,
    RESCUE_OFFER_AFTER_HOURS, RESCUE_OFFER_EXPIRY_HOURS, RESCUE_SCOUT_HOURS, STRANGER_EXPIRY_HOURS,
    UNKNOWN_ENTITY_NAME,
};
use crate::core::captivity::{self, HOUR_TICKS, HOURS_PER_DAY};
use crate::core::downed_fate::{Kidnapped, ransom_cost};
use crate::core::kidnap::{CaptiveState, KidnappedRecord, News, NewsKind};
use crate::core::kinship::{Tie, TieKind};
use crate::core::markers;
use crate::core::people;
use crate::core::prison_camp::{self, BUILD_RADIUS};
use crate::core::raids::Spawn;
use crate::core::traders::SILVER;
use std::collections::{HashMap, HashSet};

const OWNER: u128 = 0xBB00_0001;
const OUTSIDER: u128 = 0xBB00_0002;
const STOCK: Pos = [2, 64, 0];

pub(crate) struct QuestWorld {
    pub(crate) time: u64,
    seed: u64,
    pub(crate) peaceful: bool,
    online: Vec<u128>,
    pub(crate) players: HashMap<u128, Vec3>,
    pub(crate) stock: HashMap<Pos, Counts>,
    pub(crate) blocks: HashMap<Pos, (String, Vec<(String, String)>)>,
    /// What lies on the ground after an event or a full stockpile.
    pub(crate) dropped: Vec<(Pos, String, u32)>,
    pub(crate) unloaded_chunks: HashSet<[i32; 2]>,
    /// Room left in a container; one that is not listed takes everything.
    pub(crate) room: HashMap<Pos, u32>,
    /// Chests colonists use only with leave, each with its other half.
    pub(crate) chests: HashMap<Pos, Vec<Pos>>,
    next_uuid: u128,
    pub(crate) guards: HashMap<u128, Spawn>,
    pub(crate) captives: HashMap<u128, (String, Vec3, bool)>,
    renames: Vec<(u128, String)>,
    removed_raiders: Vec<u128>,
    removed_guests: Vec<u128>,
    cleared_tags: Vec<u128>,
}

impl Default for QuestWorld {
    fn default() -> Self {
        Self {
            time: 1_000,
            seed: 91_2345,
            peaceful: false,
            online: vec![OWNER],
            players: HashMap::new(),
            stock: HashMap::new(),
            blocks: HashMap::new(),
            dropped: Vec::new(),
            unloaded_chunks: HashSet::new(),
            room: HashMap::new(),
            chests: HashMap::new(),
            next_uuid: 0x8100_0000,
            guards: HashMap::new(),
            captives: HashMap::new(),
            renames: Vec::new(),
            removed_raiders: Vec::new(),
            removed_guests: Vec::new(),
            cleared_tags: Vec::new(),
        }
    }
}

impl QuestWorld {
    fn set_stock(&mut self, item: &str, count: u32) {
        self.stock.entry(STOCK).or_default().insert(item.to_owned(), count);
    }

    fn stock_of(&self, item: &str) -> u32 {
        self.stock.get(&STOCK).and_then(|c| c.get(item)).copied().unwrap_or(0)
    }

    fn is_loaded(&self, p: Pos) -> bool {
        !self.unloaded_chunks.contains(&[p[0].div_euclid(16), p[2].div_euclid(16)])
    }

    fn state_at(&self, p: Pos) -> Option<(String, Vec<(String, String)>)> {
        if !self.is_loaded(p) {
            return None;
        }
        if let Some(st) = self.blocks.get(&p) {
            return Some(st.clone());
        }
        if p[1] < 64 {
            Some(("minecraft:grass_block".to_owned(), Vec::new()))
        } else {
            Some(("minecraft:air".to_owned(), Vec::new()))
        }
    }
}

impl World for QuestWorld {
    fn time(&self) -> u64 {
        self.time
    }
    fn is_night(&self) -> bool {
        false
    }
    fn colonist_pos(&self, _: ColonistId) -> Option<Vec3> {
        None
    }
    fn walk_to(&mut self, _: ColonistId, _: Pos, _: f64) {}
    fn stop(&mut self, _: ColonistId) {}
    fn block(&self, p: Pos) -> BlockView {
        let Some((id, _)) = self.state_at(p) else {
            return BlockView::Unloaded;
        };
        if id == "minecraft:air" || id == "minecraft:cave_air" || id == "minecraft:void_air" {
            BlockView::Air
        } else {
            BlockView::Block { id, mature: false }
        }
    }
    fn block_id(&self, p: Pos) -> Option<String> {
        let (id, _) = self.state_at(p)?;
        (id != "minecraft:air").then_some(id)
    }
    fn full_state(&self, p: Pos) -> Option<(String, Vec<(String, String)>)> {
        self.state_at(p)
    }
    fn restore_block(&mut self, pos: Pos, block: &str, props: &[(String, String)]) -> bool {
        if !self.is_loaded(pos) {
            return false;
        }
        self.blocks.insert(pos, (block.to_owned(), props.to_vec()));
        true
    }
    fn container(&self, p: Pos) -> Option<Counts> {
        // Both halves of a double chest show what the first one holds.
        let at = self.chests.get(&p).map_or(p, |members| members[0]);
        self.stock.get(&at).filter(|_| self.is_loaded(p)).cloned()
    }
    fn is_colony_storage(&self, p: Pos) -> bool {
        self.chests.contains_key(&p)
    }
    fn storage_members(&self, p: Pos) -> Vec<Pos> {
        self.chests.get(&p).cloned().unwrap_or_else(|| vec![p])
    }
    fn cargo(&self, _: ColonistId) -> Counts {
        Counts::new()
    }
    fn take(&mut self, _: ColonistId, _: Pos, _: Face, _: &str, _: u32) -> Result<u32, Reason> {
        Err(Reason::NoStation)
    }
    fn put(&mut self, _: ColonistId, _: Pos, _: Face, _: &str, _: u32) -> Result<u32, Reason> {
        Err(Reason::NoStation)
    }
    fn place(&mut self, _: ColonistId, _: Pos, _: &str, _: Option<f32>, _: &[(String, String)]) -> Result<(), Reason> {
        Err(Reason::NoStation)
    }
    fn harvest(&mut self, _: ColonistId, _: Pos) -> Result<(), Reason> {
        Err(Reason::NoStation)
    }
    fn use_on(&mut self, _: ColonistId, _: Pos, _: &str) -> Result<(), Reason> {
        Err(Reason::NoStation)
    }
    fn eat(&mut self, _: ColonistId, _: &str) -> Result<u32, Reason> {
        Err(Reason::NoFood)
    }
    fn sleep(&mut self, _: ColonistId, _: Option<Pos>) -> Result<(), Reason> {
        Ok(())
    }
    fn stock_take(&mut self, at: Pos, item: &str, n: u32) -> u32 {
        if !self.is_loaded(at) {
            return 0;
        }
        let Some(c) = self.stock.get_mut(&at) else { return 0 };
        let have = c.get(item).copied().unwrap_or(0);
        let take = have.min(n);
        if take > 0 {
            let left = have - take;
            if left == 0 {
                c.remove(item);
            } else {
                c.insert(item.to_owned(), left);
            }
        }
        take
    }
    fn stock_give(&mut self, at: Pos, item: &str, n: u32) -> u32 {
        if !self.is_loaded(at) {
            return 0;
        }
        let Some(c) = self.stock.get_mut(&at) else { return 0 };
        let room = self.room.entry(at).or_insert(u32::MAX);
        let fits = n.min(*room);
        *room -= fits;
        *c.entry(item.to_owned()).or_default() += fits;
        fits
    }
    fn stock_spill(&mut self, at: Pos, item: &str, n: u32) -> u32 {
        self.dropped.push((at, item.to_owned(), n));
        n
    }
    fn spawn_event_items(&mut self, at: Pos, _: Option<&str>, item: Option<&str>, count: u32, _: bool) -> u32 {
        self.dropped.push((at, item.unwrap_or_default().to_owned(), count));
        1
    }
    fn player_pos(&self, uuid: u128) -> Option<Vec3> {
        self.players.get(&uuid).copied()
    }
    fn player_within(&self, pos: Pos, radius: f64) -> bool {
        let r2 = radius * radius;
        self.players.values().any(|p| {
            let dx = p[0] - (f64::from(pos[0]) + 0.5);
            let dy = p[1] - f64::from(pos[1]);
            let dz = p[2] - (f64::from(pos[2]) + 0.5);
            dx * dx + dy * dy + dz * dz <= r2
        })
    }
    fn any_online(&self, players: &[u128]) -> bool {
        players.iter().any(|p| self.online.contains(p))
    }
    fn world_seed(&self) -> u64 {
        self.seed
    }
    fn peaceful(&self) -> bool {
        self.peaceful
    }
    fn guest_spawn(&mut self, name: &str, at: Vec3) -> Result<u128, Reason> {
        self.next_uuid += 1;
        let u = self.next_uuid;
        self.captives.insert(u, (name.to_owned(), at, false));
        Ok(u)
    }
    fn guest_pos(&self, uuid: u128) -> Option<Vec3> {
        self.captives.get(&uuid).map(|(_, p, _)| *p)
    }
    fn guest_rename(&mut self, uuid: u128, name: &str) {
        self.renames.push((uuid, name.to_owned()));
        if let Some(entry) = self.captives.get_mut(&uuid) {
            entry.0 = name.to_owned();
        }
    }
    fn guest_remove(&mut self, uuid: u128) {
        self.captives.remove(&uuid);
        self.removed_guests.push(uuid);
    }
    fn raider_remove(&mut self, uuid: u128) {
        self.guards.remove(&uuid);
        self.removed_raiders.push(uuid);
    }
    fn outpost_spawn_guard(&mut self, _: Pos, _: u32, spawn: &Spawn) -> Option<u128> {
        self.next_uuid += 1;
        let u = self.next_uuid;
        self.guards.insert(u, spawn.clone());
        Some(u)
    }
    fn outpost_spawn_captive(&mut self, _: Pos, _: u32, name: &str, at: Vec3, downed: bool) -> Option<u128> {
        self.next_uuid += 1;
        let u = self.next_uuid;
        self.captives.insert(u, (name.to_owned(), at, downed));
        Some(u)
    }
    fn outpost_set_captive_free(&mut self, _: u128, _: bool) {}
    fn outpost_clear_tags(&mut self, uuid: u128) {
        self.cleared_tags.push(uuid);
    }
}

fn setup_camp() -> (Camp, QuestWorld) {
    let mut camp = Camp::new(OWNER, "Oakhaven", [0, 64, 0]);
    camp.hall = Some([0, 64, 0]);
    camp.rt.stockpiles.push(STOCK);
    let w = QuestWorld::default();
    (camp, w)
}

fn add_held_captive(camp: &mut Camp, id: u32, name: &str, faction: u8, hours: u32) -> ColonistId {
    let cid = camp.recruit(0x5000 + u128::from(id), name, 100).unwrap();
    let idx = camp.index(cid).unwrap();
    let mut col = camp.colonists.remove(idx);
    let look = col.look_id();
    let level = col.level();
    crate::core::kidnap::slim(&mut col);
    let info = Kidnapped {
        record_id: cid.0,
        name: name.to_owned(),
        faction,
        by_kind: "foundry_settlements:barbarian".to_owned(),
        since: 100,
        ransom: ransom_cost(level),
        demanded: false,
    };
    let mut rec = KidnappedRecord::new(info, col, look, 1_000);
    rec.hours = hours;
    rec.done = hours;
    camp.kidnapped.push(rec);
    cid
}

#[test]
fn one_of_each() {
    let (mut camp, mut w) = setup_camp();
    let ada = camp.recruit(0x1001, "Ada", 100).unwrap();
    let bram = add_held_captive(&mut camp, 2, "Bram", 6, RESCUE_OFFER_AFTER_HOURS);
    let cora = add_held_captive(&mut camp, 3, "Cora", 6, RESCUE_OFFER_AFTER_HOURS);
    camp.kin.push(Tie { a: ada, b: bram, kind: TieKind::Lover });
    camp.kin.push(Tie { a: ada, b: cora, kind: TieKind::Sibling });

    // First pass offers at most one Rescue quest (for Bram, not both).
    captive_quests::pass(&mut camp, &mut w, 1_000);
    assert_eq!(camp.quests.iter().filter(|q| q.kind == QuestKind::Rescue).count(), 1);
    assert_eq!(camp.quests.len(), 1);

    // Triggering a Stranger quest gives 1 Rescue + 1 Stranger (total 2, the default cap).
    captive_quests::force_stranger(&mut camp, &w, 2_000).expect("stranger quest starts");
    assert_eq!(camp.quests.iter().filter(|q| q.kind == QuestKind::Rescue).count(), 1);
    assert_eq!(camp.quests.iter().filter(|q| q.kind == QuestKind::Stranger).count(), 1);
    assert_eq!(camp.quests.len(), camp.cap_of(super::super::scheduler::Cap::Quests) as usize);

    // A second stranger quest is refused, and another pass never adds a second rescue quest.
    assert!(captive_quests::force_stranger(&mut camp, &w, 3_000).is_err());
    camp.captive_clock += u64::from(HOURS_PER_DAY) * HOUR_TICKS;
    camp.rt.rules.captive_stranger_percent = 100;
    captive_quests::pass(&mut camp, &mut w, 4_000);
    assert_eq!(camp.quests.iter().filter(|q| q.kind == QuestKind::Rescue).count(), 1);
    assert_eq!(camp.quests.iter().filter(|q| q.kind == QuestKind::Stranger).count(), 1);
    assert_eq!(camp.quests.len(), 2);
}

#[test]
fn scouts_take_goods_once() {
    let (mut camp, mut w) = setup_camp();
    let ada = camp.recruit(0x1001, "Ada", 100).unwrap();
    let bram = add_held_captive(&mut camp, 2, "Bram", 6, RESCUE_OFFER_AFTER_HOURS);
    camp.kin.push(Tie { a: ada, b: bram, kind: TieKind::Lover });

    captive_quests::pass(&mut camp, &mut w, 1_000);
    assert_eq!(camp.quests.len(), 1);

    // Outsider cannot accept.
    assert!(captive_quests::queue_accept(&mut camp, "Bram", OUTSIDER).is_err());

    // Insufficient supplies: nothing deducted, quest remains unaccepted.
    w.set_stock(SILVER, RESCUE_SILVER);
    w.set_stock(BREAD, RESCUE_BREAD - 1);
    captive_quests::queue_accept(&mut camp, "Bram", OWNER).expect("queued");
    captive_quests::process_queue(&mut camp, &mut w, 1_020);
    assert!(!camp.quest_state.rescue_accepted);
    assert_eq!(w.stock_of(SILVER), RESCUE_SILVER);
    assert_eq!(w.stock_of(BREAD), RESCUE_BREAD - 1);

    // Stockpile has plenty; two presses before the tick only take 80 silver + 8 bread ONCE.
    w.set_stock(SILVER, 200);
    w.set_stock(BREAD, 20);
    captive_quests::queue_accept(&mut camp, "Bram", OWNER).expect("first press queued");
    captive_quests::queue_accept(&mut camp, "Bram", OWNER).expect("second press queued before tick");
    captive_quests::process_queue(&mut camp, &mut w, 1_040);
    assert!(camp.quest_state.rescue_accepted);
    assert_eq!(w.stock_of(SILVER), 200 - RESCUE_SILVER);
    assert_eq!(w.stock_of(BREAD), 20 - RESCUE_BREAD);

    // Further accepts after acceptance are rejected.
    assert!(captive_quests::queue_accept(&mut camp, "Bram", OWNER).is_err());

    // Before 12 h pass, scouts haven't returned yet.
    camp.captive_clock += (RESCUE_SCOUT_HOURS - 1) * HOUR_TICKS;
    captive_quests::pass(&mut camp, &mut w, 2_000);
    assert!(camp.kidnapped[0].reveal.is_none());
    assert_eq!(camp.quests.len(), 1);

    // At 12 h, scouts bring the outpost reveal and close the quest.
    camp.captive_clock += HOUR_TICKS;
    captive_quests::pass(&mut camp, &mut w, 3_000);
    assert!(camp.kidnapped[0].reveal.is_some());
    assert!(camp.quests.is_empty());
    assert!(!camp.quest_state.rescue_accepted);
}

#[test]
fn stranger_name_hidden() {
    let (mut camp, mut w) = setup_camp();
    let _ = camp.recruit(0x1001, "Ada", 100).unwrap();

    let note = captive_quests::force_stranger(&mut camp, &w, 1_000).expect("stranger quest");
    let q = camp.quests.iter().find(|q| q.kind == QuestKind::Stranger).unwrap();
    let stranger = q.stranger.clone().expect("pure stranger");
    let real_name = captive_quests::stranger_name(&camp, &stranger);
    let pos = q.reveal.as_ref().unwrap().pos;

    // Announcement, markers, and `/foundry captives` never leak the real name while unnamed.
    assert!(!note.to_english().contains(&real_name), "announcement leaked name: {}", note.to_english());
    let ms = markers::markers(&camp);
    assert_eq!(ms.len(), 1);
    assert!(!ms[0].label.to_english().contains(&real_name));
    for l in captivity::known_lines(&camp) {
        assert!(!l.to_english().contains(&real_name), "known_lines leaked name: {}", l.to_english());
    }

    // Approach to 60 blocks (within BUILD_RADIUS 128, outside NAME_REVEAL_RADIUS 16):
    // outpost builds, but captive entity is named "Unknown captive", NOT real_name.
    w.players.insert(OWNER, [f64::from(pos[0]) + 60.0, 64.0, f64::from(pos[2])]);
    captive_quests::pass(&mut camp, &mut w, 1_200);
    let rev = camp.quests[0].reveal.as_ref().unwrap();
    assert!(rev.built);
    assert!(!rev.named);
    let captive_uuid = camp.outpost_sites[0].captive_entity.expect("captive spawned");
    assert_eq!(w.captives[&captive_uuid].0, UNKNOWN_ENTITY_NAME);
    assert_ne!(w.captives[&captive_uuid].0, real_name);

    // Move within 16 blocks: name is revealed and entity is renamed.
    w.players.insert(
        OWNER,
        [f64::from(rev.pos[0]) + (NAME_REVEAL_RADIUS - 4.0), 64.0, f64::from(rev.pos[2])],
    );
    captive_quests::tick(&mut camp, &mut w, 1_220);
    assert!(camp.quests[0].reveal.as_ref().unwrap().named);
    assert_eq!(w.captives[&captive_uuid].0, real_name);
    assert!(w.renames.iter().any(|(u, n)| *u == captive_uuid && n == &real_name));
}

#[test]
fn stranger_joins_with_room() {
    let (mut camp, mut w) = setup_camp();
    let _ = camp.recruit(0x1001, "Ada", 100).unwrap();

    captive_quests::force_stranger(&mut camp, &w, 1_000).expect("stranger quest");
    let stranger = camp.quests[0].stranger.clone().unwrap();
    let real_name = captive_quests::stranger_name(&camp, &stranger);
    let (expected_skill, expected_level) = captive_quests::stranger_skill(&stranger);
    let pos = camp.quests[0].reveal.as_ref().unwrap().pos;

    // Build outpost at 10 blocks so name is also revealed.
    w.players.insert(OWNER, [f64::from(pos[0]) + 10.0, 64.0, f64::from(pos[2])]);
    captive_quests::pass(&mut camp, &mut w, 1_200);
    let captive_uuid = camp.outpost_sites[0].captive_entity.unwrap();

    // Cannot free while guards live.
    assert!(prison_camp::try_free_captive(&mut camp, OWNER, false, captive_uuid).is_err());

    // Defeat all guards.
    let guard_uuids: Vec<u128> = camp.outpost_sites[0].guard_entities.clone();
    for g in guard_uuids {
        assert!(prison_camp::on_guard_died(&mut camp, g));
    }
    assert_eq!(camp.quests[0].reveal.as_ref().unwrap().guards, 0);

    // Free stranger -> escorted.
    prison_camp::try_free_captive(&mut camp, OWNER, false, captive_uuid).expect("freed");
    assert_eq!(camp.quest_state.stranger_escort, Some(OWNER));

    // Escort into camp claim -> stranger joins with wanderer skill & level.
    w.players.insert(OWNER, [1.5, 64.0, 1.5]);
    w.captives.get_mut(&captive_uuid).unwrap().1 = [1.5, 64.0, 1.5];
    captive_quests::tick(&mut camp, &mut w, 1_400);

    assert!(camp.quests.is_empty());
    assert!(camp.outpost_sites.is_empty());
    assert_eq!(camp.quest_state.stranger_escort, None);
    let joined = camp.colonists.iter().find(|c| c.name == real_name).expect("stranger joined");
    assert_eq!(joined.xp.0[expected_skill.index()], people::xp_for(expected_level));
    assert_eq!(joined.priorities.0[expected_skill.index()], 1);
    assert!(w.cleared_tags.contains(&captive_uuid));

    // Now fill the camp to its cap and rescue a second stranger -> leaves with thanks, no join.
    let cap = camp.cap();
    let mut k = 10u128;
    while camp.colonists.len() < cap {
        k += 1;
        camp.recruit(0x2000 + k, &format!("Col{k}"), 200).unwrap();
    }
    assert_eq!(camp.colonists.len(), cap);

    captive_quests::force_stranger(&mut camp, &w, 5_000).expect("second stranger");
    let pos2 = camp.quests[0].reveal.as_ref().unwrap().pos;
    w.players.insert(OWNER, [f64::from(pos2[0]) + 10.0, 64.0, f64::from(pos2[2])]);
    captive_quests::pass(&mut camp, &mut w, 5_200);
    let captive_uuid2 = camp.outpost_sites[0].captive_entity.unwrap();
    for g in camp.outpost_sites[0].guard_entities.clone() {
        prison_camp::on_guard_died(&mut camp, g);
    }
    prison_camp::try_free_captive(&mut camp, OWNER, false, captive_uuid2).expect("freed");
    w.players.insert(OWNER, [1.5, 64.0, 1.5]);
    w.captives.get_mut(&captive_uuid2).unwrap().1 = [1.5, 64.0, 1.5];
    captive_quests::tick(&mut camp, &mut w, 5_400);

    assert!(camp.quests.is_empty());
    assert_eq!(camp.colonists.len(), cap, "cap must not be exceeded");
    assert!(w.removed_guests.contains(&captive_uuid2));
}

#[test]
fn rescue_quest_lapses_after_48_hours() {
    let (mut camp, mut w) = setup_camp();
    let ada = camp.recruit(0x1001, "Ada", 100).unwrap();
    let bram = add_held_captive(&mut camp, 2, "Bram", 6, RESCUE_OFFER_AFTER_HOURS);
    camp.kin.push(Tie { a: ada, b: bram, kind: TieKind::Lover });

    captive_quests::pass(&mut camp, &mut w, 1_000);
    assert_eq!(camp.quests.len(), 1);

    camp.captive_clock += RESCUE_OFFER_EXPIRY_HOURS * HOUR_TICKS;
    captive_quests::pass(&mut camp, &mut w, 2_000);
    assert!(camp.quests.is_empty());
    // Does not immediately re-offer for the same captive.
    captive_quests::pass(&mut camp, &mut w, 2_200);
    assert!(camp.quests.is_empty());
}

#[test]
fn unknown_person_can_be_unknown_status_captive() {
    let (mut camp, mut w) = setup_camp();
    let _ = camp.recruit(0x1001, "Ada", 100).unwrap();
    let bram = add_held_captive(&mut camp, 2, "Bram", 6, 96);
    // No news for >72h -> known_status is Unknown.
    camp.kidnapped[0].news = News { what: NewsKind::Alive, hour: 0 };
    assert_eq!(captivity::known_status(&camp.kidnapped[0]), NewsKind::Unknown);
    camp.rt.rules.captive_stranger_known_percent = 100;

    let note = captive_quests::force_stranger(&mut camp, &w, 1_000).expect("quest");
    assert!(!note.to_english().contains("Bram"));
    assert_eq!(camp.quests[0].record, Some(bram.0));
    assert!(camp.quests[0].stranger.is_none());

    let pos = camp.quests[0].reveal.as_ref().unwrap().pos;
    // Build at 60 blocks -> still unnamed.
    w.players.insert(OWNER, [f64::from(pos[0]) + 60.0, 64.0, f64::from(pos[2])]);
    captive_quests::pass(&mut camp, &mut w, 1_200);
    let captive_uuid = camp.outpost_sites[0].captive_entity.unwrap();
    assert_eq!(w.captives[&captive_uuid].0, UNKNOWN_ENTITY_NAME);

    // Within 16 blocks -> Bram is identified and news becomes Alive.
    let built_pos = camp.quests[0].reveal.as_ref().unwrap().pos;
    w.players.insert(OWNER, [f64::from(built_pos[0]) + 8.0, 64.0, f64::from(built_pos[2])]);
    captive_quests::tick(&mut camp, &mut w, 1_220);
    assert_eq!(w.captives[&captive_uuid].0, "Bram");
    assert_eq!(captivity::known_status(&camp.kidnapped[0]), NewsKind::Alive);

    // Defeat guards and free -> hands off to K7a Escorted state, removes quest.
    for g in camp.outpost_sites[0].guard_entities.clone() {
        prison_camp::on_guard_died(&mut camp, g);
    }
    prison_camp::try_free_captive(&mut camp, OWNER, false, captive_uuid).expect("freed");
    assert!(camp.quests.is_empty());
    assert_eq!(camp.kidnapped[0].state, CaptiveState::Escorted { player: OWNER });
}

#[test]
fn stranger_outpost_expires_after_48_hours_and_round_trips_save() {
    let (mut camp, mut w) = setup_camp();
    let _ = camp.recruit(0x1001, "Ada", 100).unwrap();
    captive_quests::force_stranger(&mut camp, &w, 1_000).expect("quest");

    // Save/load round trip preserves quest and quest_state.
    let json = serde_json::to_string(&camp).expect("serialize");
    let mut loaded: Camp = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(loaded.quests, camp.quests);
    assert_eq!(loaded.quest_state, camp.quest_state);

    // Build and then let 48h pass while player is far away -> expires and moves blocks to ruins.
    let pos = loaded.quests[0].reveal.as_ref().unwrap().pos;
    w.players.insert(OWNER, [f64::from(pos[0]) + 60.0, 64.0, f64::from(pos[2])]);
    captive_quests::pass(&mut loaded, &mut w, 1_200);
    assert!(!loaded.outpost_sites.is_empty());

    // Move player away (outside BUILD_RADIUS) and advance 48h.
    w.players.insert(OWNER, [0.0, 64.0, 0.0]);
    loaded.captive_clock += STRANGER_EXPIRY_HOURS * HOUR_TICKS;
    captive_quests::pass(&mut loaded, &mut w, 5_000);
    assert!(loaded.quests.is_empty());
    assert!(loaded.outpost_sites.is_empty());
    assert!(loaded.quest_state.stranger_site_id.is_none());
    // Note: BUILD_RADIUS is referenced so unused-import lint stays happy.
    assert!(BUILD_RADIUS > NAME_REVEAL_RADIUS);
}

#[test]
fn queue_accept_record_takes_goods_once_and_rejects_forged() {
    let (mut camp, mut w) = setup_camp();
    let ada = camp.recruit(0x1001, "Ada", 100).unwrap();
    let bob = add_held_captive(&mut camp, 42, "Bob", 3, 12);
    camp.kin.push(Tie { a: ada, b: bob, kind: TieKind::Lover });
    camp.captive_clock = 12_000;
    captive_quests::pass(&mut camp, &mut w, 1_000);
    assert_eq!(camp.quests.len(), 1);

    // Forged record id is rejected.
    assert!(captive_quests::queue_accept_record(&mut camp, 99999, OWNER).is_err());

    // Duplicate button clicks queue twice, but stockpile is charged only once.
    w.set_stock(SILVER, 200);
    w.set_stock(BREAD, 20);
    assert!(captive_quests::queue_accept_record(&mut camp, bob.0, OWNER).is_ok());
    assert!(captive_quests::queue_accept_record(&mut camp, bob.0, OWNER).is_ok());
    captive_quests::process_queue(&mut camp, &mut w, 1_200);
    assert_eq!(w.stock_of(SILVER), 200 - RESCUE_SILVER);
    assert_eq!(w.stock_of(BREAD), 20 - RESCUE_BREAD);
    assert!(camp.quest_state.rescue_accepted);
    assert!(captive_quests::queue_accept_record(&mut camp, bob.0, OWNER).is_err());
}
