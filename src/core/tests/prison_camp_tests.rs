//! KIDNAP K7a: prison outpost placement, guards, captive entity, rescue, expiry, and block restore (`specs/KIDNAP.md` §6.2).

use super::*;
use crate::core::captivity::{self, HOUR_TICKS};
use crate::core::claims::Claim;
use crate::core::downed_fate::{Kidnapped, ransom_cost};
use crate::core::factions::FactionKind;
use crate::core::kidnap::{self, CaptiveState, FLAG_OUTPOST_RESCUE, KidnappedRecord, NewsKind};
use crate::core::permissions::{Action, Rank};
use crate::core::prison_camp::{self, BUILD_RADIUS, SavedBlock};
use crate::core::raids::Spawn;
use crate::core::rules::Rules;
use std::collections::{HashMap, HashSet};

const OWNER: u128 = 0xAA00_0001;
const MEMBER: u128 = 0xAA00_0002;
const OUTSIDER: u128 = 0xAA00_0003;

/// Lightweight World mock tailored to K7a outpost placement, entities, and block restore.
struct OutpostWorld {
    time: u64,
    seed: u64,
    peaceful: bool,
    online: Vec<u128>,
    players: HashMap<u128, Vec3>,
    foreign_claims: Vec<Pos>,
    /// Block state map: `(id, props)`. Absent cells default to flat dry terrain (y < 64 stone, y >= 64 air)
    /// unless `unloaded_chunks` contains the chunk.
    blocks: HashMap<Pos, (String, Vec<(String, String)>)>,
    block_entities: HashSet<Pos>,
    unloaded_chunks: HashSet<[i32; 2]>,
    next_uuid: u128,
    guards: HashMap<u128, Spawn>,
    captives: HashMap<u128, (String, Vec3, bool)>,
    walk_targets: HashMap<u128, Pos>,
    removed_raiders: Vec<u128>,
    removed_guests: Vec<u128>,
    cleared_tags: Vec<u128>,
    dropped: Vec<(Pos, String)>,
    /// Each `join_block` call, with how many blocks stood by then.
    joined: Vec<(Pos, usize)>,
}

impl Default for OutpostWorld {
    fn default() -> Self {
        Self {
            time: 1000,
            seed: 42_4242,
            peaceful: false,
            online: vec![OWNER],
            players: HashMap::new(),
            foreign_claims: Vec::new(),
            blocks: HashMap::new(),
            block_entities: HashSet::new(),
            unloaded_chunks: HashSet::new(),
            next_uuid: 0x7000_0000,
            guards: HashMap::new(),
            captives: HashMap::new(),
            walk_targets: HashMap::new(),
            removed_raiders: Vec::new(),
            removed_guests: Vec::new(),
            cleared_tags: Vec::new(),
            dropped: Vec::new(),
            joined: Vec::new(),
        }
    }
}

impl OutpostWorld {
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

impl World for OutpostWorld {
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
    fn join_block(&mut self, pos: Pos) {
        self.joined.push((pos, self.blocks.len()));
    }
    fn clear_block(&mut self, pos: Pos, id: &str) -> Result<(), Reason> {
        if self.block(pos).id() != Some(id) {
            return Err(Reason::Refused("not there".into()));
        }
        self.blocks.insert(pos, ("minecraft:air".to_owned(), Vec::new()));
        Ok(())
    }
    fn drop_item(&mut self, p: Pos, item: &str) -> bool {
        self.dropped.push((p, item.to_owned()));
        true
    }
    fn container(&self, _: Pos) -> Option<Counts> {
        None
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
    fn any_online(&self, players: &[u128]) -> bool {
        players.iter().any(|p| self.online.contains(p))
    }
    fn world_seed(&self) -> u64 {
        self.seed
    }
    fn peaceful(&self) -> bool {
        self.peaceful
    }
    fn foreign_claim(&self, p: Pos, _own: Pos) -> bool {
        let c = [p[0].div_euclid(16), p[2].div_euclid(16)];
        self.foreign_claims.iter().any(|&fc| {
            let fcc = [fc[0].div_euclid(16), fc[2].div_euclid(16)];
            (c[0] - fcc[0]).abs() <= 4 && (c[1] - fcc[1]).abs() <= 4
        })
    }
    fn player_within(&self, pos: Pos, radius: f64) -> bool {
        let r2 = radius * radius;
        let cx = f64::from(pos[0]) + 0.5;
        let cz = f64::from(pos[2]) + 0.5;
        self.players.values().any(|at| {
            let dx = at[0] - cx;
            let dz = at[2] - cz;
            dx * dx + dz * dz <= r2
        })
    }
    fn player_pos(&self, player: u128) -> Option<Vec3> {
        self.players.get(&player).copied()
    }
    fn has_block_entity(&self, pos: Pos) -> bool {
        self.block_entities.contains(&pos)
    }
    fn outpost_spawn_guard(&mut self, _camp_center: Pos, _record_id: u32, spawn: &Spawn) -> Option<u128> {
        self.next_uuid += 1;
        let u = self.next_uuid;
        self.guards.insert(u, spawn.clone());
        Some(u)
    }
    fn outpost_spawn_captive(&mut self, _camp_center: Pos, _record_id: u32, name: &str, at: Vec3, downed: bool) -> Option<u128> {
        self.next_uuid += 1;
        let u = self.next_uuid;
        self.captives.insert(u, (name.to_owned(), at, !downed));
        Some(u)
    }
    fn outpost_set_captive_free(&mut self, uuid: u128, free: bool) {
        if let Some(entry) = self.captives.get_mut(&uuid) {
            entry.2 = free;
        }
    }
    fn outpost_clear_tags(&mut self, uuid: u128) {
        self.cleared_tags.push(uuid);
    }
    fn guest_spawn(&mut self, name: &str, at: Vec3) -> Result<u128, Reason> {
        self.next_uuid += 1;
        let u = self.next_uuid;
        self.captives.insert(u, (name.to_owned(), at, true));
        Ok(u)
    }
    fn guest_pos(&self, uuid: u128) -> Option<Vec3> {
        self.captives.get(&uuid).map(|(_, at, _)| *at)
    }
    fn guest_walk(&mut self, uuid: u128, target: Pos, _speed: f64) {
        self.walk_targets.insert(uuid, target);
    }
    fn guest_remove(&mut self, uuid: u128) {
        self.captives.remove(&uuid);
        self.removed_guests.push(uuid);
    }
    fn raider_remove(&mut self, uuid: u128) {
        self.guards.remove(&uuid);
        self.removed_raiders.push(uuid);
    }
}

fn setup_camp() -> (Camp, OutpostWorld) {
    let mut camp = Camp::new(OWNER, "Haven", [0, 64, 0]);
    camp.hall = Some([0, 64, 0]);
    camp.enlist(0x1001, "Ada", 100);
    camp.enlist(0x1002, "Bram", 100);
    camp.permissions.set_rank(MEMBER, Rank::Friend);
    assert!(camp.can(MEMBER, Action::AccessHuts));
    assert!(!camp.can(OUTSIDER, Action::AccessHuts));
    camp.rt.rules = Rules::default();
    // Silence random fate rolls so tests isolate K7a mechanics.
    camp.rt.rules.captive_escape_percent = 0;
    camp.rt.rules.captive_execute_enemy_percent = 0;
    camp.rt.rules.captive_execute_other_percent = 0;
    camp.rt.rules.captive_turn_enemy_percent = 0;
    camp.rt.rules.captive_turn_other_percent = 0;
    camp.rt.rules.captive_death_news_percent = 0;
    let w = OutpostWorld::default();
    (camp, w)
}

fn take_ada(camp: &mut Camp, w: &OutpostWorld, faction: u8) -> u32 {
    let idx = camp.colonists.iter().position(|c| c.name == "Ada").unwrap();
    let id = camp.colonists[idx].id;
    let mut c = camp.colonists[idx].clone();
    let look = c.look_id();
    let level = c.level();
    kidnap::slim(&mut c);
    let info = Kidnapped {
        record_id: c.id.0,
        name: c.name.clone(),
        faction,
        by_kind: "barbarian".to_owned(),
        since: w.time,
        ransom: ransom_cost(level),
        demanded: false,
    };
    camp.kidnapped.push(KidnappedRecord::new(info, c, look, w.time));
    camp.colonist_taken_at(id, w.time);
    id.0
}

fn reveal_and_build(camp: &mut Camp, w: &mut OutpostWorld, rid: u32) -> (Pos, u128) {
    let pos = prison_camp::reveal_record(camp, w, rid).expect("reveal succeeds");
    w.players.insert(OWNER, [f64::from(pos[0]) + 10.0, 64.0, f64::from(pos[2])]);
    let now = w.time;
    prison_camp::pass(camp, w, now);
    let built_pos = camp.kidnapped[0].reveal.as_ref().expect("reveal open").pos;
    assert!(camp.kidnapped[0].reveal.as_ref().unwrap().built, "outpost should be built");
    let captive_uuid = camp.outpost_sites[0].captive_entity.expect("captive spawned");
    (built_pos, captive_uuid)
}

#[test]
fn camp_fences_and_bars_join_once_the_whole_camp_stands() {
    let (mut camp, mut w) = setup_camp();
    let rid = take_ada(&mut camp, &w, FactionKind::Barbarians.slot());
    let (origin, _) = reveal_and_build(&mut camp, &mut w, rid);

    let mut want: Vec<Pos> = prison_camp::outpost_layout()
        .into_iter()
        .filter(|(_, block, _)| matches!(*block, "minecraft:oak_fence" | "minecraft:oak_fence_gate" | "minecraft:iron_bars"))
        .map(|(off, ..)| [origin[0] + off[0], origin[1] + off[1], origin[2] + off[2]])
        .collect();
    let mut got: Vec<Pos> = w.joined.iter().map(|&(p, _)| p).collect();
    want.sort_unstable();
    got.sort_unstable();
    assert!(!want.is_empty());
    assert_eq!(got, want, "every fence, gate and bar joins once, nothing else does");
    assert!(w.joined.iter().all(|&(_, standing)| standing == w.blocks.len()), "no block was placed after the first join");
}

#[test]
fn a_camp_under_trees_has_no_holes_in_its_fence() {
    let (mut camp, mut w) = setup_camp();
    let pos = [194, 64, 307];
    let (off, ..) = prison_camp::outpost_layout().into_iter().find(|(_, block, _)| *block == "minecraft:oak_fence").unwrap();
    let post = [pos[0] + off[0], pos[1] + off[1], pos[2] + off[2]];
    w.blocks.insert(post, ("minecraft:spruce_leaves".into(), vec![("distance".into(), "2".into())]));
    let site = prison_camp::build_site_blocks_and_guards(&mut camp, &mut w, 1, FactionKind::Barbarians.slot(), 1, 0, "Ada", false, pos);
    assert_eq!(w.blocks[&post].0, "minecraft:oak_fence");
    let saved = site.blocks.iter().find(|b| b.pos == post).unwrap();
    assert_eq!((saved.block.as_str(), saved.props.len()), ("minecraft:spruce_leaves", 1), "the leaves come back when the camp goes");
}

#[test]
fn a_camp_levels_snow_and_moss_out_of_its_fence_line() {
    let (mut camp, mut w) = setup_camp();
    let pos = [194, 64, 307];
    let at = |dx, dy, dz| [pos[0] + dx, pos[1] + dy, pos[2] + dz];
    let ground = [
        (at(-4, 0, 0), "minecraft:snow_block", "minecraft:oak_fence"),
        (at(4, 0, 0), "minecraft:moss_block", "minecraft:oak_fence"),
        (at(-4, 1, 0), "minecraft:snow_block", "minecraft:air"),
        (at(0, 0, -4), "minecraft:moss_block", "minecraft:air"),
    ];
    for (p, block, _) in ground {
        w.blocks.insert(p, (block.into(), Vec::new()));
    }
    let chest = at(4, 0, 1);
    w.blocks.insert(chest, ("minecraft:chest".into(), Vec::new()));
    w.block_entities.insert(chest);
    let built = at(4, 0, -1);
    w.blocks.insert(built, ("minecraft:bricks".into(), Vec::new()));

    let site = prison_camp::build_site_blocks_and_guards(&mut camp, &mut w, 1, FactionKind::Barbarians.slot(), 1, 0, "Ada", false, pos);
    for (p, block, placed) in ground {
        assert_eq!(w.blocks[&p].0, placed);
        let saved = site.blocks.iter().find(|b| b.pos == p).unwrap();
        assert_eq!(saved.block, block);
    }
    assert_eq!((w.blocks[&chest].0.as_str(), w.blocks[&built].0.as_str()), ("minecraft:chest", "minecraft:bricks"));

    prison_camp::move_blocks_to_ruins(&mut camp, pos, site.blocks);
    prison_camp::restore_ruins(&mut camp, &mut w);
    for (p, block, _) in ground {
        assert_eq!(w.blocks[&p].0, block);
    }
}

#[test]
fn only_connecting_blocks_join() {
    for id in ["minecraft:oak_fence", "minecraft:oak_fence_gate", "minecraft:iron_bars", "minecraft:glass_pane", "minecraft:cobblestone_wall"] {
        assert!(crate::core::joins_neighbours(id), "{id}");
    }
    for id in ["minecraft:ladder", "minecraft:torch", "minecraft:campfire", "minecraft:oak_planks", "minecraft:white_wool"] {
        assert!(!crate::core::joins_neighbours(id), "{id}");
    }
}

#[test]
fn spot_outside_claims_and_deterministic() {
    let (mut camp, mut w) = setup_camp();
    let rid = take_ada(&mut camp, &w, FactionKind::Barbarians.slot());
    let rec = camp.kidnapped[0].clone();
    let own = Claim::of(&camp);

    let p1 = prison_camp::pick_spot(&camp, &rec, w.seed, |p| own.holds(p)).expect("spot found");
    let p2 = prison_camp::pick_spot(&camp, &rec, w.seed, |p| own.holds(p)).expect("spot deterministic");
    assert_eq!(p1, p2, "same seed and record must pick the exact same spot");
    assert!(!own.holds(p1), "spot must lie outside own claim");

    let dist = ((p1[0] as f64).hypot(p1[2] as f64)).round() as i32;
    assert!((200..=400).contains(&dist), "spot distance {dist} must be within 200..=400");

    // Placing a foreign claim on `p1` rotates the bearing to another unclaimed spot.
    w.foreign_claims.push(p1);
    let p3 = prison_camp::pick_spot(&camp, &rec, w.seed, |p| own.holds(p) || w.foreign_claim(p, camp.center))
        .expect("rotated spot found");
    assert_ne!(p3, p1, "spot must rotate away from foreign claim");
    assert!(!own.holds(p3) && !w.foreign_claim(p3, camp.center), "rotated spot must be outside all claims");
    let _ = rid;
}

#[test]
fn expiry_moves_them() {
    let (mut camp, mut w) = setup_camp();
    let rid = take_ada(&mut camp, &w, FactionKind::Barbarians.slot());
    let (pos, captive_uuid) = reveal_and_build(&mut camp, &mut w, rid);
    let until = camp.kidnapped[0].reveal.as_ref().unwrap().until;

    // While player is within 128 blocks of a built outpost, deadline does NOT expire it.
    camp.kidnapped[0].hours = until + 5;
    let now = w.time;
    prison_camp::pass(&mut camp, &mut w, now);
    assert!(camp.kidnapped[0].reveal.is_some(), "built outpost must not expire while player is within 128");

    // Player leaves beyond 128 blocks: outpost expires, captors move them, status becomes Unknown, fate rolls resume.
    w.players.insert(OWNER, [f64::from(pos[0]) + BUILD_RADIUS + 50.0, 64.0, f64::from(pos[2])]);
    prison_camp::pass(&mut camp, &mut w, now);
    assert!(camp.kidnapped[0].reveal.is_none(), "reveal must be cleared on expiry");
    assert_eq!(camp.kidnapped[0].news.what, NewsKind::Unknown, "status must become unknown");
    assert!(!captivity::paused_for_event(&camp.kidnapped[0]), "daily fate rolls must resume");
    assert!(w.removed_guests.contains(&captive_uuid), "captive entity must be removed on expiry");
    assert!(
        camp.rt.jail.notes.iter().any(|l| l.key == "message.foundry_settlements.captive_outpost_moved"),
        "must announce that captors moved the captive"
    );
}

#[test]
fn guarded_cannot_free() {
    let (mut camp, mut w) = setup_camp();
    let rid = take_ada(&mut camp, &w, FactionKind::Barbarians.slot());
    let (_pos, captive_uuid) = reveal_and_build(&mut camp, &mut w, rid);
    assert!(camp.kidnapped[0].reveal.as_ref().unwrap().guards >= 2);

    let err = prison_camp::try_free_captive(&mut camp, OWNER, false, captive_uuid).unwrap_err();
    assert_eq!(err.key, "error.foundry_settlements.captive_guarded");
    assert_eq!(camp.kidnapped[0].state, CaptiveState::Held);

    // Kill all guards: now freeing succeeds.
    let guard_ids = camp.outpost_sites[0].guard_entities.clone();
    for g in guard_ids {
        assert!(prison_camp::on_guard_died(&mut camp, g));
    }
    assert_eq!(camp.kidnapped[0].reveal.as_ref().unwrap().guards, 0);
    assert!(prison_camp::try_free_captive(&mut camp, OWNER, false, captive_uuid).is_ok());
    assert_eq!(camp.kidnapped[0].state, CaptiveState::Escorted { player: OWNER });
}

#[test]
fn guards_stay_dead_after_reload() {
    let (mut camp, mut w) = setup_camp();
    let rid = take_ada(&mut camp, &w, FactionKind::Barbarians.slot());
    let (_pos, _captive_uuid) = reveal_and_build(&mut camp, &mut w, rid);
    let initial = camp.outpost_sites[0].guard_entities.len();
    assert!(initial >= 2);
    let killed = camp.outpost_sites[0].guard_entities[0];
    assert!(prison_camp::on_guard_died(&mut camp, killed));
    assert_eq!(camp.kidnapped[0].reveal.as_ref().unwrap().guards as usize, initial - 1);

    // Round-trip save & reload via serde_json.
    let json = serde_json::to_string(&camp).expect("camp serializes");
    let mut reloaded: Camp = serde_json::from_str(&json).expect("camp deserializes");
    reloaded.rt.rules = camp.rt.rules.clone();

    let guards_before = w.guards.len();
    let now = w.time;
    prison_camp::pass(&mut reloaded, &mut w, now);
    assert_eq!(w.guards.len(), guards_before, "reload must not respawn or duplicate guards");
    assert_eq!(reloaded.kidnapped[0].reveal.as_ref().unwrap().guards as usize, initial - 1);
    assert!(!reloaded.outpost_sites[0].guard_entities.contains(&killed));
}

#[test]
fn only_members_free() {
    let (mut camp, mut w) = setup_camp();
    let rid = take_ada(&mut camp, &w, FactionKind::Barbarians.slot());
    let (_pos, captive_uuid) = reveal_and_build(&mut camp, &mut w, rid);
    for g in camp.outpost_sites[0].guard_entities.clone() {
        prison_camp::on_guard_died(&mut camp, g);
    }

    // Outsider without AccessHuts is refused.
    let err = prison_camp::try_free_captive(&mut camp, OUTSIDER, false, captive_uuid).unwrap_err();
    assert_eq!(err.key, "error.foundry_settlements.captive_members_only");
    assert_eq!(camp.kidnapped[0].state, CaptiveState::Held);

    // Spectator member is also refused.
    let err_spec = prison_camp::try_free_captive(&mut camp, MEMBER, true, captive_uuid).unwrap_err();
    assert_eq!(err_spec.key, "error.foundry_settlements.captive_spectator");
    assert_eq!(camp.kidnapped[0].state, CaptiveState::Held);

    // Non-spectator member with AccessHuts succeeds.
    assert!(prison_camp::try_free_captive(&mut camp, MEMBER, false, captive_uuid).is_ok());
    assert_eq!(camp.kidnapped[0].state, CaptiveState::Escorted { player: MEMBER });
}

#[test]
fn stale_entity_discarded() {
    let (mut camp, mut w) = setup_camp();
    let rid = take_ada(&mut camp, &w, FactionKind::Barbarians.slot());
    let (_pos, captive_uuid) = reveal_and_build(&mut camp, &mut w, rid);
    let guard_uuid = camp.outpost_sites[0].guard_entities[0];

    // Live outpost entities are known.
    assert!(prison_camp::is_known_entity(&[camp.clone()], captive_uuid));
    assert!(prison_camp::is_known_entity(&[camp.clone()], guard_uuid));
    // An unknown/orphaned entity UUID is stale.
    assert!(!prison_camp::is_known_entity(&[camp.clone()], 0xDEAD_BEEF));

    // Once the camp is deleted (empty camps slice), both become stale.
    assert!(!prison_camp::is_known_entity(&[], captive_uuid));
    assert!(!prison_camp::is_known_entity(&[], guard_uuid));

    // Once the reveal closes without Escorted state, both become stale.
    camp.kidnapped[0].reveal = None;
    assert!(!prison_camp::is_known_entity(&[camp.clone()], captive_uuid));
    assert!(!prison_camp::is_known_entity(&[camp], guard_uuid));
}

#[test]
fn arrival_restores_once() {
    let (mut camp, mut w) = setup_camp();
    let orig_id = camp.colonists.iter().find(|c| c.name == "Ada").unwrap().id;
    let orig_look = camp.colonists.iter().find(|c| c.name == "Ada").unwrap().look_id();
    let rid = take_ada(&mut camp, &w, FactionKind::Barbarians.slot());
    let (_pos, captive_uuid) = reveal_and_build(&mut camp, &mut w, rid);
    for g in camp.outpost_sites[0].guard_entities.clone() {
        prison_camp::on_guard_died(&mut camp, g);
    }
    assert!(prison_camp::try_free_captive(&mut camp, OWNER, false, captive_uuid).is_ok());
    assert_ne!(camp.kidnapped[0].flags & FLAG_OUTPOST_RESCUE, 0);

    // Move captive and player into the colony claim around [0, 64, 0].
    w.captives.get_mut(&captive_uuid).unwrap().1 = [2.5, 64.0, 2.5];
    w.players.insert(OWNER, [1.5, 64.0, 1.5]);
    let now = w.time;
    prison_camp::tick(&mut camp, &mut w, now);

    assert!(camp.kidnapped.is_empty(), "captive record must be removed on arrival");
    assert_eq!(camp.colonists.iter().filter(|c| c.id == orig_id).count(), 1, "restored exactly once");
    let ada = camp.colonists.iter().find(|c| c.id == orig_id).unwrap();
    assert_eq!(ada.look_id(), orig_look, "look_uuid preserved");
    assert!(w.cleared_tags.contains(&captive_uuid), "outpost tags cleared on rejoin");

    // Second tick must NOT duplicate Ada.
    prison_camp::tick(&mut camp, &mut w, now + 20);
    assert_eq!(camp.colonists.iter().filter(|c| c.id == orig_id).count(), 1);
}

#[test]
fn lag_travels_unseen() {
    let (mut camp, mut w) = setup_camp();
    let orig_id = camp.colonists.iter().find(|c| c.name == "Ada").unwrap().id;
    let rid = take_ada(&mut camp, &w, FactionKind::Barbarians.slot());
    let (pos, captive_uuid) = reveal_and_build(&mut camp, &mut w, rid);
    for g in camp.outpost_sites[0].guard_entities.clone() {
        prison_camp::on_guard_died(&mut camp, g);
    }
    assert!(prison_camp::try_free_captive(&mut camp, OWNER, false, captive_uuid).is_ok());

    // Place player 80 blocks away (>48 lag radius) from the captive.
    w.players.insert(OWNER, [f64::from(pos[0]) + 80.0, 64.0, f64::from(pos[2])]);
    let now = w.time;
    prison_camp::tick(&mut camp, &mut w, now);

    let CaptiveState::Escaping { arrives, safe } = camp.kidnapped[0].state else {
        panic!("expected Escaping state after falling behind, got {:?}", camp.kidnapped[0].state);
    };
    assert!(safe, "outpost rescue travel unseen must be safe");
    assert!(arrives >= camp.kidnapped[0].hours + 4, "200..400 blocks at 50 blocks/h should take >= 4 h, got {arrives}");
    assert_ne!(camp.kidnapped[0].flags & FLAG_OUTPOST_RESCUE, 0, "outpost rescue flag stays until home");
    assert!(w.removed_guests.contains(&captive_uuid), "escort entity discarded when travelling unseen");

    // Advance captive time past `arrives`: Ada arrives home safely.
    w.time += u64::from(arrives - camp.kidnapped[0].hours + 1) * HOUR_TICKS;
    let now2 = w.time;
    captivity::social_pass(&mut camp, &mut w, now2);
    assert!(camp.kidnapped.is_empty());
    assert!(camp.colonists.iter().any(|c| c.id == orig_id));
}

#[test]
fn blocks_restored_only_if_unchanged() {
    let (mut camp, mut w) = setup_camp();
    let p_same = [250, 64, 0];
    let p_changed = [251, 64, 0];
    let p_unloaded = [400, 64, 0];

    // World currently holds the placed outpost blocks at p_same and p_unloaded,
    // while a player replaced p_changed with cobblestone.
    w.blocks.insert(p_same, ("minecraft:oak_fence".to_owned(), Vec::new()));
    w.blocks.insert(p_changed, ("minecraft:cobblestone".to_owned(), Vec::new()));
    w.blocks.insert(p_unloaded, ("minecraft:iron_bars".to_owned(), Vec::new()));
    w.unloaded_chunks.insert([p_unloaded[0].div_euclid(16), p_unloaded[2].div_euclid(16)]);

    camp.ruins.push(prison_camp::Ruins {
        origin: p_same,
        blocks: vec![
            SavedBlock { pos: p_same, block: "minecraft:short_grass".into(), props: Vec::new(), placed: "minecraft:oak_fence".into() },
            SavedBlock { pos: p_changed, block: "minecraft:air".into(), props: Vec::new(), placed: "minecraft:oak_fence".into() },
            SavedBlock { pos: p_unloaded, block: "minecraft:air".into(), props: Vec::new(), placed: "minecraft:iron_bars".into() },
        ],
    });

    prison_camp::restore_ruins(&mut camp, &mut w);
    assert_eq!(w.blocks.get(&p_same).unwrap().0, "minecraft:short_grass", "unchanged block must be restored");
    assert_eq!(w.blocks.get(&p_changed).unwrap().0, "minecraft:cobblestone", "player-modified block must stay untouched");
    assert_eq!(camp.ruins.len(), 1);
    assert_eq!(camp.ruins[0].blocks.len(), 1, "unloaded block stays queued");

    // Load the unloaded chunk and restore again: now it restores and ruins empties.
    w.unloaded_chunks.clear();
    prison_camp::restore_ruins(&mut camp, &mut w);
    assert_eq!(w.blocks.get(&p_unloaded).unwrap().0, "minecraft:air");
    assert!(camp.ruins.is_empty());
}

#[test]
fn peaceful_clears_guards() {
    let (mut camp, mut w) = setup_camp();
    let rid = take_ada(&mut camp, &w, FactionKind::Barbarians.slot());
    let (_pos, captive_uuid) = reveal_and_build(&mut camp, &mut w, rid);
    let spawned_guards = camp.outpost_sites[0].guard_entities.clone();
    assert!(!spawned_guards.is_empty());

    // Switch to peaceful: guards are removed and Reveal.guards becomes 0.
    w.peaceful = true;
    let now = w.time;
    prison_camp::pass(&mut camp, &mut w, now);
    assert_eq!(camp.kidnapped[0].reveal.as_ref().unwrap().guards, 0);
    assert!(camp.outpost_sites[0].guard_entities.is_empty());
    for g in spawned_guards {
        assert!(w.removed_raiders.contains(&g), "guard {g} must be removed on peaceful");
    }
    // Captive can now be freed immediately.
    assert!(prison_camp::try_free_captive(&mut camp, OWNER, false, captive_uuid).is_ok());
}

#[test]
fn saved_single_cot_is_rebuilt_as_two_halves() {
    let (_, mut w) = setup_camp();
    let (head, foot) = ([2, 64, 1], [2, 64, 2]);
    let cot = crate::core::prison::PRISONER_COT;
    let state = |facing: &str, part: &str| vec![("facing".to_owned(), facing.to_owned()), ("part".to_owned(), part.to_owned())];
    assert!(w.restore_block(head, cot, &state("south", "foot")));
    let cells = [crate::core::jail::WorldCell { cot: head, foot: Some(foot), trough: None, door: None, desk: [0, 64, 0] }];
    crate::core::jail::mend_cots(&mut w, &cells);
    assert_eq!(w.full_state(head), Some((cot.to_owned(), state("north", "head"))));
    assert_eq!(w.full_state(foot), Some((cot.to_owned(), state("north", "foot"))));
}

#[test]
fn lone_cot_with_free_cell_is_converted_to_two_halves() {
    let (_, mut w) = setup_camp();
    let (foot, head) = ([2, 64, 2], [2, 64, 1]);
    let cot = crate::core::prison::PRISONER_COT;
    let state = |facing: &str, part: &str| vec![("facing".to_owned(), facing.to_owned()), ("part".to_owned(), part.to_owned())];
    assert!(w.restore_block(foot, cot, &state("north", "foot")));
    crate::core::jail::mend_lone_cots(&mut w, &[foot]);
    assert_eq!(w.full_state(foot), Some((cot.to_owned(), state("north", "foot"))));
    assert_eq!(w.full_state(head), Some((cot.to_owned(), state("north", "head"))));
    assert!(w.dropped.is_empty());
}

#[test]
fn lone_cot_with_blocked_cell_is_removed_and_dropped() {
    let (_, mut w) = setup_camp();
    let (foot, head) = ([2, 64, 2], [2, 64, 1]);
    let cot = crate::core::prison::PRISONER_COT;
    let state = |facing: &str, part: &str| vec![("facing".to_owned(), facing.to_owned()), ("part".to_owned(), part.to_owned())];
    assert!(w.restore_block(foot, cot, &state("north", "foot")));
    assert!(w.restore_block(head, "minecraft:stone", &[]));
    crate::core::jail::mend_lone_cots(&mut w, &[foot]);
    assert_eq!(w.block(foot), BlockView::Air);
    assert_eq!(w.block(head), BlockView::Block { id: "minecraft:stone".to_owned(), mature: false });
    assert_eq!(w.dropped, vec![(foot, cot.to_owned())]);
}

#[test]
fn intact_two_part_cot_is_untouched() {
    let (_, mut w) = setup_camp();
    let (foot, head) = ([2, 64, 2], [2, 64, 1]);
    let cot = crate::core::prison::PRISONER_COT;
    let state = |facing: &str, part: &str| vec![("facing".to_owned(), facing.to_owned()), ("part".to_owned(), part.to_owned())];
    assert!(w.restore_block(foot, cot, &state("north", "foot")));
    assert!(w.restore_block(head, cot, &state("north", "head")));
    crate::core::jail::mend_lone_cots(&mut w, &[foot, head]);
    assert_eq!(w.full_state(foot), Some((cot.to_owned(), state("north", "foot"))));
    assert_eq!(w.full_state(head), Some((cot.to_owned(), state("north", "head"))));
    assert!(w.dropped.is_empty());
}

const FOOT: i32 = 4;

fn bearing_dist(camp: &Camp, pos: Pos) -> i32 {
    let origin = camp.hall.unwrap_or(camp.center);
    let (dx, dz) = (f64::from(pos[0] - origin[0]), f64::from(pos[2] - origin[2]));
    dx.hypot(dz).round().clamp(f64::from(prison_camp::OUTPOST_MIN_DIST), f64::from(prison_camp::OUTPOST_MAX_DIST)) as i32
}

fn bearing_spot(camp: &Camp, pos: Pos, step: usize, dist: i32) -> Pos {
    let origin = camp.hall.unwrap_or(camp.center);
    let base = f64::from(pos[2] - origin[2]).atan2(f64::from(pos[0] - origin[0]));
    let angle = base + (step as f64) * (std::f64::consts::PI / 6.0);
    [origin[0] + (f64::from(dist) * angle.cos()).round() as i32, origin[1], origin[2] + (f64::from(dist) * angle.sin()).round() as i32]
}

fn paint_water(w: &mut OutpostWorld, at: Pos) {
    for dx in -FOOT..=FOOT {
        for dz in -FOOT..=FOOT {
            w.blocks.insert([at[0] + dx, 63, at[2] + dz], ("minecraft:water".to_owned(), Vec::new()));
        }
    }
}

fn paint_steep_corners(w: &mut OutpostWorld, at: Pos) {
    for (dx, dz) in [(-FOOT, -FOOT), (FOOT, -FOOT), (-FOOT, FOOT), (FOOT, FOOT)] {
        for y in 64..=71 {
            w.blocks.insert([at[0] + dx, y, at[2] + dz], ("minecraft:stone".to_owned(), Vec::new()));
        }
    }
}

fn start_reveal(camp: &mut Camp, w: &mut OutpostWorld) -> Pos {
    let rid = take_ada(camp, w, FactionKind::Barbarians.slot());
    let pos = prison_camp::reveal_record(camp, w, rid).expect("reveal succeeds");
    w.players.insert(OWNER, [f64::from(pos[0]) + 10.0, 64.0, f64::from(pos[2])]);
    pos
}

#[test]
fn surface_ignores_leaf_canopy_and_finds_forest_floor() {
    let (mut camp, mut w) = setup_camp();
    let pos = start_reveal(&mut camp, &mut w);
    for dx in -FOOT..=0 {
        for dz in -FOOT..=FOOT {
            for y in 68..=70 {
                w.blocks.insert([pos[0] + dx, y, pos[2] + dz], ("minecraft:birch_leaves".to_owned(), Vec::new()));
            }
        }
    }
    assert_eq!(prison_camp::find_build_surface(&camp, &w, pos), Ok([pos[0], 64, pos[2]]), "canopy must not count as ground");
    let now = w.time;
    prison_camp::pass(&mut camp, &mut w, now);
    let rev = camp.kidnapped[0].reveal.as_ref().expect("reveal open");
    assert!(rev.built, "outpost must be built under the canopy");
    assert_eq!(rev.pos, [pos[0], 64, pos[2]], "outpost must sit on the forest floor, not on the treetops");
}

#[test]
fn all_loaded_bearings_steep_with_water_current_falls_back_to_dry_bearing() {
    let (mut camp, mut w) = setup_camp();
    let pos = start_reveal(&mut camp, &mut w);
    let dist = bearing_dist(&camp, pos);
    paint_water(&mut w, pos);
    for step in 1..prison_camp::BEARING_TRIES {
        paint_steep_corners(&mut w, bearing_spot(&camp, pos, step, dist));
    }
    let first_dry = bearing_spot(&camp, pos, 1, dist);
    assert_eq!(
        prison_camp::find_build_surface(&camp, &w, pos),
        Ok([first_dry[0], 64, first_dry[2]]),
        "water current spot must fall back to the first dry bearing"
    );
    let now = w.time;
    prison_camp::pass(&mut camp, &mut w, now);
    let rev = camp.kidnapped[0].reveal.as_ref().expect("reveal open");
    assert!(rev.built, "outpost must not deadlock on the water spot");
    assert_eq!(rev.pos, [first_dry[0], 64, first_dry[2]]);
}

#[test]
fn all_loaded_bearings_water_steps_to_alternate_radius() {
    let (mut camp, mut w) = setup_camp();
    let pos = start_reveal(&mut camp, &mut w);
    let dist = bearing_dist(&camp, pos);
    paint_water(&mut w, pos);
    for step in 1..prison_camp::BEARING_TRIES {
        paint_water(&mut w, bearing_spot(&camp, pos, step, dist));
    }
    let alt_d = [dist - 32, dist + 32, dist - 64, dist + 64]
        .into_iter()
        .map(|d| d.clamp(prison_camp::OUTPOST_MIN_DIST, prison_camp::OUTPOST_MAX_DIST))
        .find(|&d| d != dist)
        .expect("an alternate radius exists");
    let alt = bearing_spot(&camp, pos, 0, alt_d);
    assert_eq!(prison_camp::find_build_surface(&camp, &w, pos), Ok([alt[0], 64, alt[2]]), "ocean ring must widen to a dry radius");
    let now = w.time;
    prison_camp::pass(&mut camp, &mut w, now);
    let rev = camp.kidnapped[0].reveal.as_ref().expect("reveal open");
    assert!(rev.built && rev.pos == [alt[0], 64, alt[2]], "outpost must be built on the alternate radius");

    let (mut camp, mut w) = setup_camp();
    let pos = start_reveal(&mut camp, &mut w);
    paint_water(&mut w, pos);
    for step in 1..prison_camp::BEARING_TRIES {
        paint_water(&mut w, bearing_spot(&camp, pos, step, dist));
    }
    w.unloaded_chunks.insert([alt[0].div_euclid(16), alt[2].div_euclid(16)]);
    assert_eq!(prison_camp::find_build_surface(&camp, &w, pos), Err(Some(alt)), "unloaded alternate spot must shift the reveal");
}
