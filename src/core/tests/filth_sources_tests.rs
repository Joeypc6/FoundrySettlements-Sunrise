//! FILTH (FL2): what makes filth.

use super::*;
use crate::core::body::{Damage, Infection, Kind as Part, Side};
use crate::core::filth::{Kind, Settings};
use crate::core::filth_sources::{SAMPLE_EVERY, Walk, death_filth};
use crate::core::jobs::JobKey;

const AT: Pos = [20, 64, 20];

fn solid(id: &str) -> BlockView {
    BlockView::Block { id: id.into(), mature: false }
}

fn floor(m: &mut Mock, id: &str) {
    for x in 14..=26 {
        for z in 14..=26 {
            m.blocks.insert([x, 63, z], solid(id));
        }
    }
}

fn wipe(camp: &mut Camp, m: &mut Mock) {
    let cells: Vec<Pos> = m.blocks.keys().copied().filter(|p| m.filth_at(*p).is_some()).collect();
    for p in cells {
        m.blocks.remove(&p);
        m.thickness.remove(&p);
    }
    camp.filth = Default::default();
}

fn levels(m: &Mock, kind: Kind) -> u32 {
    m.blocks.keys().filter_map(|p| m.filth_at(*p)).filter(|f| f.0 == kind).map(|f| u32::from(f.1)).sum()
}

/// Walks one colonist over `samples` sampled cells with `load` on its feet; returns how often the load changed.
fn walk(camp: &mut Camp, m: &mut Mock, samples: u64, load: Option<(Kind, u8)>) -> u32 {
    let id = camp.colonists[0].id;
    let mut changed = 0;
    for k in 0..samples {
        let cell = [20 + (k % 2) as i32, 64, 20];
        m.pos.insert(id, [cell[0] as f64 + 0.5, 64.0, 20.5]);
        camp.rt.filth.sources.walkers.insert(id, Walk { cell: AT.map(|v| v + 99), load });
        camp.filth_sources_tick(m, (k + 1) * SAMPLE_EVERY - u64::from(id.0));
        changed += u32::from(camp.rt.filth.sources.walkers[&id].load != load);
        wipe(camp, m);
    }
    changed
}

#[test]
fn loaded_feet_drop_a_level_in_about_twelve_samples_indoors() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    floor(&mut m, "minecraft:oak_planks");
    let load = Some((Kind::Dirt, 8));
    // 4000 samples: 320 indoors, 96 under the open sky, 160 on sterile tile.
    let indoors = walk(&mut camp, &mut m, 4000, load);
    assert!((270..370).contains(&indoors), "{indoors}");
    m.sky = true;
    let outdoors = walk(&mut camp, &mut m, 4000, load);
    assert!((65..130).contains(&outdoors), "{outdoors}");
    m.sky = false;
    floor(&mut m, "foundry_settlements:sterile_tile");
    let sterile = walk(&mut camp, &mut m, 4000, load);
    assert!((125..200).contains(&sterile), "{sterile}");
    camp.rt.filth.settings = Settings { tracking_percent: 0, ..Default::default() };
    assert_eq!(walk(&mut camp, &mut m, 500, load), 0);
}

#[test]
fn soil_is_picked_up_twice_as_fast_in_the_rain_except_sand() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    floor(&mut m, "minecraft:grass_block");
    let dry = walk(&mut camp, &mut m, 4000, None);
    assert!((900..1100).contains(&dry), "{dry}");
    m.sky = true;
    m.weather = recreation::Weather { temperature: 0.8, precipitation: true, raining: true };
    let wet = walk(&mut camp, &mut m, 4000, None);
    assert!((1850..2150).contains(&wet), "{wet}");
    floor(&mut m, "minecraft:sand");
    let sand = walk(&mut camp, &mut m, 4000, None);
    assert!((900..1100).contains(&sand), "{sand}");
    // The ground stays wet a while, then dries.
    floor(&mut m, "minecraft:grass_block");
    m.weather = Default::default();
    camp.rt.filth.sources.rained = Some(0);
    let damp = walk(&mut camp, &mut m, 500, None);
    assert!(damp > 200, "{damp}");
    camp.rt.filth.sources.rained = None;
    let dried = walk(&mut camp, &mut m, 500, None);
    assert!(dried < 175, "{dried}");
}

#[test]
fn the_ground_soil_comes_from_never_receives_it() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    floor(&mut m, "minecraft:grass_block");
    walk(&mut camp, &mut m, 1000, Some((Kind::Dirt, 8)));
    assert_eq!(levels(&m, Kind::Dirt), 0);
    // A full cell on a plank islet in a dirt yard: nothing spills onto the yard.
    m.blocks.insert([20, 63, 20], solid("minecraft:oak_planks"));
    m.set_filth(AT, Some((Kind::Dirt, 5))).unwrap();
    let id = camp.colonists[0].id;
    m.pos.insert(id, [20.5, 64.0, 20.5]);
    for k in 0..200 {
        camp.rt.filth.sources.walkers.insert(id, Walk { cell: [0, 0, 0], load: Some((Kind::Dirt, 8)) });
        camp.filth_sources_tick(&mut m, (k + 1) * SAMPLE_EVERY - u64::from(id.0));
    }
    assert_eq!(levels(&m, Kind::Dirt), 5);
}

#[test]
fn a_cow_on_planks_leaves_about_eight_levels_a_day() {
    let mut m = Mock::default();
    let mut camp = camp_with(0, &mut m);
    floor(&mut m, "minecraft:oak_planks");
    camp.rt.animals = vec![(1, Creature { handle: 1, kind: "minecraft:cow".into(), pos: [20.5, 64.0, 20.5], hostile: false, can_breed: false, woolly: false, tamed: false, downed: false, corpse: false, baby: false, owner: None, calm: false, mad: false, carrying_loot: false, prey: None })];
    let mut made = 0;
    // Ten days of passes.
    for k in 0..1200 {
        camp.filth_sources_tick(&mut m, k * 200);
        made += levels(&m, Kind::AnimalFilth);
        wipe(&mut camp, &mut m);
    }
    assert!((55..110).contains(&made), "{made}");
}

#[test]
fn a_walking_bleeder_leaves_more_than_six_levels() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let id = camp.colonists[0].id;
    let torso = camp.colonists[0].body.find(Part::Torso, Side::Center).unwrap();
    camp.colonists[0].body.hurt(torso, 12.0, Damage::Cut);
    for k in 0..12 {
        m.pos.insert(id, [30.5 + f64::from(k * 3), 64.0, 30.5]);
        camp.drip_blood(&mut m, 40 * (k as u64 + 1));
    }
    assert_eq!(levels(&m, Kind::Blood), 12);
}

#[test]
fn a_bad_infection_brings_up_two_levels_of_vomit() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let id = camp.colonists[0].id;
    m.pos.insert(id, [20.5, 64.0, 20.5]);
    let torso = camp.colonists[0].body.find(Part::Torso, Side::Center).unwrap();
    camp.colonists[0].body.hurt(torso, 2.0, Damage::Cut);
    let wound = |camp: &mut Camp, severity| camp.colonists[0].body.parts[torso].injuries[0].infection = Some(Infection { severity, immunity: 0.0, tended_q: None, tended_left: 0.0 });
    wound(&mut camp, 0.4);
    for k in 0..400 {
        camp.poison_pass(&mut m, k * 120);
    }
    assert_eq!(levels(&m, Kind::Vomit), 0);
    wound(&mut camp, 0.6);
    for k in 0..2000 {
        camp.poison_pass(&mut m, k * 120);
        if levels(&m, Kind::Vomit) > 0 {
            break;
        }
    }
    assert_eq!(levels(&m, Kind::Vomit), 2);
}

#[test]
fn only_a_rotting_corpse_seeps_bile() {
    let mut m = Mock::default();
    let mut camp = camp_with(0, &mut m);
    camp.add_corpse("Raider".into(), crate::core::corpses::Origin::Raider, true, None, AT, 0);
    camp.corpses[0].placed = true;
    let run = |camp: &mut Camp, m: &mut Mock, rot: f32| {
        camp.corpses[0].rot = rot;
        for k in 0..60 {
            camp.filth_sources_tick(m, k * 1000);
        }
        let made = levels(m, Kind::Bile);
        camp.rt.filth.sources.bile_at = None;
        wipe(camp, m);
        made
    };
    assert_eq!(run(&mut camp, &mut m, 0.5), 0);
    assert!(run(&mut camp, &mut m, 1.5) > 0);
    assert_eq!(run(&mut camp, &mut m, 2.5), 0);
}

#[test]
fn rotted_food_and_broken_things_leave_trash() {
    let mut m = Mock::default();
    m.time = 1_000_000;
    let mut camp = camp_with(1, &mut m);
    m.blocks.insert(STOCK, solid("minecraft:chest"));
    m.containers.entry(STOCK).or_default().insert("minecraft:beef".into(), 8);
    camp.plan(&m);
    camp.rt.rot_scale = 100_000.0;
    for _ in 0..3 {
        m.time += crate::core::perish::PASS;
        camp.step_ledger(&mut m);
    }
    assert_eq!(levels(&m, Kind::Trash), 1, "once, beside the container");
    let id = camp.colonists[0].id;
    m.pos.insert(id, [20.5, 64.0, 20.5]);
    camp.rt.filth.sources.broken.push(id);
    let now = m.time;
    camp.filth_sources_tick(&mut m, now);
    assert_eq!(m.filth_at(AT), Some((Kind::Trash, 1)));
}

#[test]
fn deaths_and_explosions_dirty_the_claim() {
    assert_eq!(death_filth("minecraft:cow"), Some((Kind::Blood, 2)));
    assert_eq!(death_filth("minecraft:bee"), Some((Kind::InsectBlood, 2)));
    assert_eq!(death_filth("minecraft:slime"), Some((Kind::Slime, 2)));
    assert_eq!(death_filth("minecraft:husk"), Some((Kind::Blood, 2)));
    for none in ["minecraft:skeleton", "minecraft:creeper", "minecraft:player", "foundry_settlements:colonist"] {
        assert_eq!(death_filth(none), None, "{none}");
    }
    let mut m = Mock::default();
    let mut camp = camp_with(0, &mut m);
    let far = [AT[0] + (camp.claim_radius + 2) * 16, 64, AT[2]];
    camp.filth_events(&mut m, &[("minecraft:cow".into(), AT), ("minecraft:cow".into(), far)], &[vec![[24, 64, 24], far]]);
    assert_eq!((m.filth_at(AT), m.filth_at([24, 64, 24]), m.filth_at(far)), (Some((Kind::Blood, 2)), Some((Kind::Rubble, 2)), None));
}

#[test]
fn dug_rock_and_removed_blocks_leave_rubble() {
    let mut m = Mock::default();
    let mut camp = camp_with(0, &mut m);
    let made = |camp: &mut Camp, m: &mut Mock, job: JobKey, id: &str| {
        let mut n = 0;
        for _ in 0..1000 {
            camp.rubble_of(m, &job, AT, id);
            n += u32::from(m.filth_at(AT).is_some());
            wipe(camp, m);
        }
        n
    };
    let dig = made(&mut camp, &mut m, JobKey::Dig { pos: AT }, "minecraft:stone");
    assert!((150..250).contains(&dig), "{dig}");
    assert_eq!(made(&mut camp, &mut m, JobKey::Dig { pos: AT }, "minecraft:dirt"), 0);
    let clear = made(&mut camp, &mut m, JobKey::Clear { order: 1, pos: AT }, "minecraft:oak_planks");
    assert!((200..300).contains(&clear), "{clear}");
    assert_eq!(made(&mut camp, &mut m, JobKey::Clear { order: 1, pos: AT }, "minecraft:oak_leaves"), 0);
}

#[test]
fn crawling_bleeding_colonist_leaves_blood_trail() {
    use super::super::crawl::{Crawl, WAIT_TICKS};
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let id = camp.colonists[0].id;
    // Remove both legs so the colonist is downed, and add a bleeding torso cut.
    for side in [Side::Left, Side::Right] {
        let leg = camp.colonists[0].body.find(Part::Leg, side).unwrap();
        camp.colonists[0].body.hurt(leg, 100.0, Damage::Cut);
    }
    let torso = camp.colonists[0].body.find(Part::Torso, Side::Center).unwrap();
    camp.colonists[0].body.hurt(torso, 6.0, Damage::Cut);
    assert!(camp.colonists[0].body.bleed_rate() > 0.0);
    // Give them a bed to crawl toward and start the crawl past WAIT_TICKS.
    let bed = [28, 64, 20];
    camp.colonists[0].bed = Some(bed);
    camp.rt.crawl.insert(id, Crawl::new(0));
    let path = [[20, 64, 20], [21, 64, 20], [22, 64, 20]];
    for (step, cell) in path.iter().enumerate() {
        let pos = [cell[0] as f64 + 0.5, cell[1] as f64, cell[2] as f64 + 0.5];
        m.pos.insert(id, pos);
        camp.crawl_step(0, &mut m, pos, WAIT_TICKS + 20 + step as u64 * 10);
    }
    for cell in path {
        assert_eq!(m.filth_at(cell), Some((Kind::Blood, 1)), "crawl trail at {cell:?}");
    }
}

#[test]
fn surgery_and_amputation_leave_blood_under_bed() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let bed = [22, 64, 22];
    // Place a bed block at `bed` (not plain air): blood spills onto an adjacent floor cell.
    m.blocks.insert(bed, solid("minecraft:red_bed"));
    assert!(camp.surgery_blood(&mut m, bed, false, false));
    assert_eq!(levels(&m, Kind::Blood), 1, "minor surgery drops level 1 blood");
    wipe(&mut camp, &mut m);
    assert!(camp.surgery_blood(&mut m, bed, true, false));
    assert_eq!(levels(&m, Kind::Blood), 2, "amputation drops level 2 blood");
    wipe(&mut camp, &mut m);
    assert!(camp.surgery_blood(&mut m, bed, false, true));
    assert_eq!(levels(&m, Kind::Blood), 2, "failed surgery drops level 2 blood");
}

#[test]
fn combat_hits_and_colonist_death_leave_blood_splatter() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let id = camp.colonists[0].id;
    // Non-bleeding damage types and non-bleeding mobs leave no blood.
    camp.filth_combat_hits(
        &mut m,
        &[
            ("minecraft:player".into(), AT, "minecraft:drown".into(), 10.0),
            ("minecraft:skeleton".into(), AT, "minecraft:player_attack".into(), 10.0),
        ],
    );
    assert_eq!(levels(&m, Kind::Blood), 0);
    // Repeated heavy player/animal hits inside the claim drop blood splatter and splash neighbours.
    let mut hits = Vec::new();
    for _ in 0..12 {
        hits.push(("minecraft:player".into(), AT, "minecraft:mob_attack".into(), 10.0));
    }
    camp.filth_combat_hits(&mut m, &hits);
    assert!(levels(&m, Kind::Blood) >= 5, "heavy combat hits build a blood pool");
    assert!(camp.filth_cells(&m).len() >= 2, "heavy hits / overflow widen across adjacent cells");
    // Colonist death queues level-3 blood at the death spot.
    wipe(&mut camp, &mut m);
    let death_pos = [26, 64, 26];
    assert!(camp.died(id, "stab", death_pos, 1000).is_some());
    camp.filth_tick(&mut m);
    assert_eq!(m.filth_at(death_pos), Some((Kind::Blood, 3)));
}
