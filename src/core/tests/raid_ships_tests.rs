//! RAIDS R8: pirate and Norse ship tests on a mock sea world.

use super::*;
use crate::core::camp::{Camp, Workplace};
use crate::core::raid_run;
use crate::core::raids::{self, Active, Culture, Horde, Point, RaidState, Start};
use crate::core::{BlockView, ColonistId, Counts, Face, Pos, Reason, Vec3, Work, World};
use std::collections::{HashMap, HashSet};

const OWNER: u128 = 0x5E4;
const WATER_Y: i32 = 62;

struct Sea {
    time: u64,
    night: bool,
    peaceful: bool,
    online: Vec<u128>,
    blocks: HashMap<Pos, (String, Vec<(String, String)>)>,
    unloaded: HashSet<Pos>,
    ticking_chunk_radius: Option<i32>,
    deny_write_chunk_radius: Option<i32>,
    deny_write_pos: HashSet<Pos>,
    water_depth: i32,
    next_uuid: u128,
    raiders: HashMap<u128, (String, Vec3)>,
    glowing: HashSet<u128>,
    bars: HashMap<(Pos, u64), f32>,
}

impl Default for Sea {
    fn default() -> Sea {
        Sea {
            time: 1000,
            night: false,
            peaceful: false,
            online: vec![OWNER],
            blocks: HashMap::new(),
            unloaded: HashSet::new(),
            ticking_chunk_radius: None,
            deny_write_chunk_radius: None,
            deny_write_pos: HashSet::new(),
            water_depth: 5,
            next_uuid: 1,
            raiders: HashMap::new(),
            glowing: HashSet::new(),
            bars: HashMap::new(),
        }
    }
}

impl Sea {
    fn set(&mut self, p: Pos, id: &str, props: &[(&str, &str)]) {
        self.blocks.insert(p, (id.to_owned(), props.iter().map(|&(k, v)| (k.to_owned(), v.to_owned())).collect()));
    }

    fn default_at(&self, p: Pos) -> (String, Vec<(String, String)>) {
        if p[1] > WATER_Y {
            ("minecraft:air".to_owned(), Vec::new())
        } else if p[1] > WATER_Y - self.water_depth {
            ("minecraft:water".to_owned(), vec![("level".to_owned(), "0".to_owned())])
        } else {
            ("minecraft:sand".to_owned(), Vec::new())
        }
    }

    fn id_at(&self, p: Pos) -> String {
        self.blocks.get(&p).map_or_else(|| self.default_at(p).0, |(id, _)| id.clone())
    }
}

impl World for Sea {
    fn time(&self) -> u64 {
        self.time
    }
    fn is_night(&self) -> bool {
        self.night
    }
    fn peaceful(&self) -> bool {
        self.peaceful
    }
    fn any_online(&self, players: &[u128]) -> bool {
        players.iter().any(|p| self.online.contains(p))
    }
    fn colonist_pos(&self, _c: ColonistId) -> Option<Vec3> {
        None
    }
    fn walk_to(&mut self, _c: ColonistId, _target: Pos, _speed: f64) {}
    fn stop(&mut self, _c: ColonistId) {}
    fn block(&self, p: Pos) -> BlockView {
        if self.unloaded.contains(&p) {
            return BlockView::Unloaded;
        }
        let id = self.id_at(p);
        if id == "minecraft:air" || id == "minecraft:water" {
            BlockView::Air
        } else {
            BlockView::Block { id, mature: false }
        }
    }
    fn full_state(&self, p: Pos) -> Option<(String, Vec<(String, String)>)> {
        if self.unloaded.contains(&p) {
            return None;
        }
        Some(self.blocks.get(&p).cloned().unwrap_or_else(|| self.default_at(p)))
    }
    fn restore_block(&mut self, pos: Pos, block: &str, props: &[(String, String)]) -> bool {
        if self.unloaded.contains(&pos) || self.deny_write_pos.contains(&pos) {
            return false;
        }
        if let Some(r) = self.deny_write_chunk_radius {
            if (pos[0] >> 4).abs().max((pos[2] >> 4).abs()) > r {
                return false;
            }
        }
        self.blocks.insert(pos, (block.to_owned(), props.to_vec()));
        true
    }
    fn chunk_ticking(&self, p: Pos) -> bool {
        if self.unloaded.contains(&p) {
            return false;
        }
        self.ticking_chunk_radius.is_none_or(|r| (p[0] >> 4).abs().max((p[2] >> 4).abs()) <= r)
    }
    fn container(&self, _p: Pos) -> Option<Counts> {
        None
    }
    fn cargo(&self, _c: ColonistId) -> Counts {
        Counts::new()
    }
    fn take(&mut self, _c: ColonistId, _from: Pos, _face: Face, _item: &str, _n: u32) -> Result<u32, Reason> {
        Err(Reason::Refused("no".into()))
    }
    fn put(&mut self, _c: ColonistId, _to: Pos, _face: Face, _item: &str, _n: u32) -> Result<u32, Reason> {
        Err(Reason::Refused("no".into()))
    }
    fn place(&mut self, _c: ColonistId, _pos: Pos, _item: &str, _yaw: Option<f32>, _props: &[(String, String)]) -> Result<(), Reason> {
        Err(Reason::Refused("no".into()))
    }
    fn harvest(&mut self, _c: ColonistId, _pos: Pos) -> Result<(), Reason> {
        Err(Reason::Refused("no".into()))
    }
    fn use_on(&mut self, _c: ColonistId, _pos: Pos, _item: &str) -> Result<(), Reason> {
        Err(Reason::Refused("no".into()))
    }
    fn eat(&mut self, _c: ColonistId, _item: &str) -> Result<u32, Reason> {
        Err(Reason::Refused("no".into()))
    }
    fn sleep(&mut self, _c: ColonistId, _bed: Option<Pos>) -> Result<(), Reason> {
        Err(Reason::Refused("no".into()))
    }
    fn raider_spawn(&mut self, req: &Spawn) -> Vec<u128> {
        let id = self.next_uuid;
        self.next_uuid += 1;
        self.raiders.insert(id, (req.kind.to_owned(), req.at));
        vec![id]
    }
    fn raider_pos(&self, uuid: u128) -> Option<Vec3> {
        self.raiders.get(&uuid).map(|(_, p)| *p)
    }
    fn raider_remove(&mut self, uuid: u128) {
        self.raiders.remove(&uuid);
    }
    fn raider_glow(&mut self, uuid: u128) {
        self.glowing.insert(uuid);
    }
    fn raid_bar(&mut self, bar: &raids::Bar) {
        self.bars.insert(bar.key, bar.progress);
    }
    fn raid_bar_remove(&mut self, key: (Pos, u64)) {
        self.bars.remove(&key);
    }
}

fn colony() -> Camp {
    let mut camp = Camp::new(OWNER, "Port", [0, WATER_Y + 2, 0]);
    for i in 0u32..8 {
        camp.enlist(u128::from(i) + 1, &format!("C{i}"), 0);
    }
    camp.raids.beds = 8;
    camp.workplaces.push(Workplace { id: 1, work: Work::Build, tier: 1, origin: [0, WATER_Y + 2, 0], rot: 0, station: [0, WATER_Y + 2, 0], upgrading: None, style: None, building: String::new() });
    camp
}

fn launch_ship(culture: Culture, amount: u32) -> (Camp, Sea) {
    let mut camp = colony();
    let mut sea = Sea::default();
    let spawn = [80, WATER_Y, 0];
    let mut active = Active {
        culture,
        faction: raids::raid_faction(None, culture),
        started: sea.time,
        nights_left: SHIP_NIGHTS_LEFT,
        amount,
        level: 100,
        diff_mod: 1.0,
        beds: 8,
        points: vec![Point { spawn, horde: Horde::of(amount), ship: true, ship_amount: amount, ..Point::default() }],
        ..Active::default()
    };
    assert!(raid_run::launch(&mut camp, &mut sea, &mut active));
    camp.raids.begin(active);
    (camp, sea)
}

#[test]
fn size_table() {
    assert_eq!(ShipSize::for_amount(1), ShipSize::Small);
    assert_eq!(ShipSize::for_amount(5), ShipSize::Small);
    assert_eq!(ShipSize::for_amount(6), ShipSize::Medium);
    assert_eq!(ShipSize::for_amount(17), ShipSize::Medium);
    assert_eq!(ShipSize::for_amount(18), ShipSize::Big);
    assert_eq!(ShipSize::for_amount(40), ShipSize::Big);
    assert_eq!((ShipSize::Small.spawners(), ShipSize::Medium.spawners(), ShipSize::Big.spawners()), (1, 4, 10));
    assert_eq!(ShipSize::Small.landing(), (2, 0, 0));
    assert_eq!(ShipSize::Medium.landing(), (1, 1, 1));
    assert_eq!(ShipSize::Big.landing(), (2, 2, 1));
    for culture in [Culture::Pirate, Culture::Norsemen] {
        for size in [ShipSize::Small, ShipSize::Medium, ShipSize::Big] {
            let bp = blueprint(culture, size).expect("ship blueprint");
            assert_eq!(bp.spawners.len() as u32, size.spawners(), "{culture:?} {size:?}");
            assert!(!bp.parts.is_empty());
        }
    }
    assert!(blueprint(Culture::Barbarian, ShipSize::Small).is_none());
}

#[test]
fn fit_needs_85_percent_and_depth() {
    let mut sea = Sea::default();
    let ship = blueprint(Culture::Pirate, ShipSize::Small).unwrap();
    let at = [50, WATER_Y, 50];
    assert!(fits(&sea, at, Culture::Pirate, 4));
    assert_eq!(fit_at(&sea, [50, WATER_Y + 1, 50], ship, 0), Some(at), "one below works");
    // Depth < 3 fails.
    sea.water_depth = 2;
    assert!(!fits(&sea, at, Culture::Pirate, 4));
    sea.water_depth = 3;
    assert!(fits(&sea, at, Culture::Pirate, 4));
    // Ice and waterlogged-passable cells count as suitable surface.
    let ([min_x, max_x], [min_z, max_z]) = footprint_bounds(ship, 0);
    for x in min_x..=max_x {
        for z in min_z..=max_z {
            if (x, z) != (0, 0) {
                if (x + z) % 2 == 0 {
                    sea.set([at[0] + x, WATER_Y, at[2] + z], "minecraft:ice", &[]);
                } else {
                    sea.set([at[0] + x, WATER_Y, at[2] + z], "minecraft:rail", &[("waterlogged", "true")]);
                }
            }
        }
    }
    assert!(fit_at(&sea, at, ship, 0).is_some());
    // Solid block within 5 above makes a cell unsuitable; >15% bad fails.
    let total = ((max_x - min_x + 1) * (max_z - min_z + 1)) as usize;
    let max_bad = total - (0.85 * total as f64) as usize;
    let mut placed = 0;
    for x in min_x..=max_x {
        for z in min_z..=max_z {
            if placed < max_bad {
                sea.set([at[0] + x, WATER_Y + 5, at[2] + z], "minecraft:stone", &[]);
                placed += 1;
            }
        }
    }
    assert!(fit_at(&sea, at, ship, 0).is_some(), "at 85% threshold still fits");
    sea.set([at[0] + max_x, WATER_Y + 3, at[2] + max_z], "minecraft:stone", &[]);
    assert!(fit_at(&sea, at, ship, 0).is_none(), "past 15% bad fails");
}

#[test]
fn spawner_removed_per_kill_threshold() {
    let (mut camp, mut sea) = launch_ship(Culture::Pirate, 12);
    let p = &camp.raids.active.as_ref().unwrap().points[0];
    assert_eq!(p.spawners.len(), 4);
    assert_eq!(p.spawners_initial, 4);
    // maxRaiderCount = 2 * 12 = 24; threshold = 24 / 4 = 6; 7th kill removes one spawner.
    let first_spawner = p.spawners[0];
    assert_eq!(sea.id_at(first_spawner), SPAWNER);
    for k in 1..=7 {
        let uid = 10_000 + k;
        camp.raids.active.as_mut().unwrap().points[0].members.push(Member { uuid: uid, kind: "foundry_settlements:pirate".into(), elite: false, turned_record: None });
        assert!(raid_run::died(&mut camp, uid));
        let left = camp.raids.active.as_ref().unwrap().points[0].spawners.len();
        if k <= 6 {
            assert_eq!(left, 4, "not yet at kill {k}");
        } else {
            assert_eq!(left, 3, "removed on 7th kill");
        }
    }
    sea.time += 20;
    raid_run::tick(&mut camp, &mut sea);
    assert_eq!(sea.id_at(first_spawner), "minecraft:air", "removed spawner cleared in world");
}

#[test]
fn blocks_restored() {
    let (mut camp, mut sea) = launch_ship(Culture::Norsemen, 4);
    let placed_count = camp.raids.active.as_ref().unwrap().points[0].ship_blocks.len();
    assert!(placed_count > 100);
    let sample_pos = camp.raids.active.as_ref().unwrap().points[0].ship_blocks[0].pos;
    let orig_block = camp.raids.active.as_ref().unwrap().points[0].ship_blocks[0].block.clone();
    assert_ne!(sea.id_at(sample_pos), orig_block);
    // Player replaces one ship block with cobblestone; it must stay after restore.
    let player_pos = camp.raids.active.as_ref().unwrap().points[0].ship_blocks[1].pos;
    sea.set(player_pos, "minecraft:cobblestone", &[]);
    // Player breaks the single spawner and kills all raiders -> defeated.
    let spawner = camp.raids.active.as_ref().unwrap().points[0].spawners[0];
    sea.set(spawner, "minecraft:air", &[]);
    let members: Vec<u128> = camp.raids.active.as_ref().unwrap().points[0].members.iter().map(|m| m.uuid).collect();
    for u in members {
        raid_run::died(&mut camp, u);
        sea.raider_remove(u);
    }
    sea.time += 20;
    raid_run::tick(&mut camp, &mut sea);
    assert!(camp.raids.active.is_none(), "defeated when 0 spawners and 0 raiders");
    assert_ne!(sea.id_at(sample_pos), orig_block, "defeated ship stays until next nightfall");
    assert!(!camp.raids.ship_restore.is_empty());
    // Next nightfall restores the ship blocks, keeping the player's cobblestone.
    raid_run::nightfall(&mut camp, &mut sea);
    assert!(camp.raids.ship_restore.is_empty());
    assert!(camp.raids.restore.is_empty());
    assert_eq!(sea.id_at(sample_pos), orig_block);
    assert_eq!(sea.id_at(player_pos), "minecraft:cobblestone");
}

#[test]
fn landing_parties_spawn_every_500_ticks_and_respect_caps() {
    let (mut camp, mut sea) = launch_ship(Culture::Pirate, 12);
    // Medium ship: 4 spawners, landing party (1 melee, 1 archer, 1 chief) = 3 at launch.
    assert_eq!(raid_run::alive(camp.raids.active.as_ref().unwrap()), 3);
    // After 500 ticks, alive (3) < 2 * 4 (8), so another 3 spawn -> 6.
    sea.time += 500;
    raid_run::tick(&mut camp, &mut sea);
    assert_eq!(raid_run::alive(camp.raids.active.as_ref().unwrap()), 6);
    // Another 500 ticks: alive (6) < 8, another 3 spawn -> 9.
    sea.time += 500;
    raid_run::tick(&mut camp, &mut sea);
    assert_eq!(raid_run::alive(camp.raids.active.as_ref().unwrap()), 9);
    // Another 500 ticks: alive (9) >= 2 * 4 (8), no more spawn.
    sea.time += 500;
    raid_run::tick(&mut camp, &mut sea);
    assert_eq!(raid_run::alive(camp.raids.active.as_ref().unwrap()), 9);
}

#[test]
fn unbeaten_ship_sails_off_after_three_nightfalls() {
    let (mut camp, mut sea) = launch_ship(Culture::Pirate, 4);
    let sample_pos = camp.raids.active.as_ref().unwrap().points[0].ship_blocks[0].pos;
    let orig_block = camp.raids.active.as_ref().unwrap().points[0].ship_blocks[0].block.clone();
    for night in 1..=3 {
        raid_run::nightfall(&mut camp, &mut sea);
        sea.time += 20;
        raid_run::tick(&mut camp, &mut sea);
        if night < 3 {
            assert!(camp.raids.active.is_some(), "still active after nightfall {night}");
        }
    }
    assert!(camp.raids.active.is_none(), "sails off on 3rd nightfall");
    assert_eq!(sea.id_at(sample_pos), orig_block, "unbeaten ship restored immediately");
}

#[test]
fn ship_plan_and_save_round_trip() {
    let mut camp = colony();
    let mut sea = Sea::default();
    assert_eq!(raids::start(&mut camp, &mut sea, true, Some(Culture::Pirate), Some(10)), Start::Started);
    let active = camp.raids.active.as_ref().unwrap();
    assert_eq!(active.culture, Culture::Pirate);
    assert!(active.points[0].ship);
    assert_eq!(active.nights_left, SHIP_NIGHTS_LEFT);
    assert_eq!(active.points[0].spawners.len(), 4);
    let encoded = serde_json::to_string(&camp.raids).unwrap();
    let decoded: RaidState = serde_json::from_str(&encoded).unwrap();
    assert_eq!(decoded, camp.raids);
}

#[test]
fn border_chunks_are_not_chosen_and_all_ships_place_intact() {
    for (culture, amount, want_spawners) in [
        (Culture::Pirate, 5, 1),
        (Culture::Pirate, 10, 4),
        (Culture::Pirate, 18, 10),
        (Culture::Norsemen, 5, 1),
        (Culture::Norsemen, 10, 4),
        (Culture::Norsemen, 18, 10),
    ] {
        for step in 0..8u64 {
            let mut camp = colony();
            let mut sea = Sea {
                time: 1000 + step * 97,
                ticking_chunk_radius: Some(7),
                deny_write_chunk_radius: Some(7),
                ..Sea::default()
            };
            assert_eq!(raids::start(&mut camp, &mut sea, true, Some(culture), Some(amount)), Start::Started, "{culture:?} {amount} step {step}");
            let active = camp.raids.active.as_ref().unwrap();
            let point = &active.points[0];
            assert!(point.ship, "{culture:?} {amount} step {step} fell back to land");
            assert_eq!(point.spawners.len(), want_spawners, "{culture:?} {amount} step {step}");
            assert_eq!(point.spawners_initial as usize, want_spawners);
            for r in &point.ship_blocks {
                assert!(sea.chunk_ticking(r.pos), "block placed outside ticking chunks: {:?}", r.pos);
            }
        }
    }
}

#[test]
fn failed_placement_rolls_back_and_retries() {
    let mut sea = Sea::default();
    let at = [64, WATER_Y, 0];
    let ship = blueprint(Culture::Pirate, ShipSize::Medium).unwrap();
    // Deny writes on every rotation's first spawner so all 4 rotations fail placement.
    for rot in 0..4u8 {
        let r = rotate(ship.spawners[0], rot);
        sea.deny_write_pos.insert([at[0] + r[0], at[1] + r[1], at[2] + r[2]]);
    }
    let mut point = Point { spawn: at, horde: Horde::of(10), ship: true, ship_amount: 10, ..Point::default() };
    let mut rng = Rng::new(42);
    assert!(!place(&mut sea, &mut point, Culture::Pirate, &mut rng));
    assert!(point.ship_blocks.is_empty());
    assert!(point.spawners.is_empty());
    for (pos, (id, _)) in &sea.blocks {
        assert_eq!(id, &sea.default_at(*pos).0, "partial block left behind at {pos:?}");
    }
    // In launch, a failed initial ship site retries and places an intact ship elsewhere.
    let mut camp = colony();
    let mut active = Active {
        culture: Culture::Pirate,
        faction: raids::raid_faction(None, Culture::Pirate),
        started: sea.time,
        nights_left: SHIP_NIGHTS_LEFT,
        amount: 10,
        level: 100,
        diff_mod: 1.0,
        beds: 8,
        points: vec![point],
        ..Active::default()
    };
    assert!(raid_run::launch(&mut camp, &mut sea, &mut active));
    assert_eq!(active.points.len(), 1);
    assert!(active.points[0].ship);
    assert_eq!(active.points[0].spawners.len(), 4);
    assert_ne!(active.points[0].spawn, at);
}
