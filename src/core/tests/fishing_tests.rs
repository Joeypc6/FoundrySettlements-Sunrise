//! F57-fisher: the rod, the pond rules, the bite roll, the carry cap, the loot luck and the rod's wear.

use super::*;
use crate::core::fishing::{self, ROD_DURABILITY};
use crate::core::modules::{self, RequestKind};
use std::cell::Cell;

/// A pond east of the camp: water at y 63 (`x0..x0+2`, 3 wide in z) with grass round it.
fn pond(m: &mut Mock, x0: i32) {
    for x in (x0 - 1)..=(x0 + 3) {
        for z in -2..=2 {
            let water = (x0..x0 + 3).contains(&x) && (-1..=1).contains(&z);
            m.blocks.insert([x, 63, z], BlockView::Block { id: if water { "minecraft:water" } else { "minecraft:grass_block" }.into(), mature: false });
        }
    }
}

fn fisher_camp(m: &mut Mock) -> Camp {
    let mut camp = camp_with(1, m);
    camp.colonists[0].hired = Some(Work::Fish);
    camp.colonists[0].priorities.set(Work::Fish, 1);
    for w in Work::ALL {
        if w != Work::Fish {
            camp.colonists[0].priorities.set(w, 0);
        }
    }
    camp
}

fn rods_in(m: &Mock) -> u32 {
    in_stock(m, "minecraft:fishing_rod")
}

#[test]
fn fisher_without_a_rod_shows_no_tool_and_asks_for_one() {
    let mut m = Mock::default();
    let mut camp = fisher_camp(&mut m);
    pond(&mut m, 5);
    run(&mut camp, &mut m, 600, |_, _| false);
    assert!(m.caught.is_empty());
    assert_eq!(camp.colonists[0].status.to_english(), "No Tool (fishing rod)");
    assert!(camp.rt.tool_demand.get(&ToolKind::Rod).is_some_and(|n| *n > 0));
    // The hut asks for one rod, whatever its level.
    camp.workplaces.push(super::camp::Workplace { id: 2, work: Work::Fish, tier: 3, origin: [0, 64, 0], rot: 0, station: [0, 64, 0], upgrading: None, style: None, building: String::new() });
    let needs = modules::hut_needs(&camp, 2, &Counts::new());
    assert_eq!(needs, vec![("minecraft:fishing_rod", RequestKind::Tool, 1)]);
}

#[test]
fn fisher_walks_to_water_within_three_blocks_and_complains_past_twelve() {
    let mut m = Mock::default();
    pond(&mut m, 5);
    let water = [6, 63, 0];
    let stand = fishing::stand_near(&m, water, [0, 64, 0]).expect("a shore spot");
    let near = (stand[0] - water[0]).abs().max((stand[2] - water[2]).abs());
    assert!((1..=fishing::MIN_DISTANCE_TO_WATER).contains(&near), "{stand:?}");
    assert_eq!(m.block(stand), BlockView::Air);
    assert_eq!(m.block([stand[0], stand[1] - 1, stand[2]]).id(), Some("minecraft:grass_block"));
    // A pond ringed by water further than three blocks from any ground has no spot.
    let mut lake = Mock::default();
    for x in -6..=6 {
        for z in -6..=6 {
            lake.blocks.insert([x, 63, z], BlockView::Block { id: "minecraft:water".into(), mature: false });
        }
    }
    assert_eq!(fishing::stand_near(&lake, [0, 63, 0], [0, 64, 0]), None);
    assert!(!fishing::is_far(12) && fishing::is_far(13));
    // A pond 20 blocks away is found (range 50) and the hut page says it is far.
    let mut m = Mock::default();
    let mut camp = fisher_camp(&mut m);
    pond(&mut m, 20);
    run(&mut camp, &mut m, 5, |_, _| false);
    let d = camp.rt.pond_dist.expect("a pond is known");
    assert!(fishing::is_far(d), "{d}");
    // Past 50 blocks nothing is found.
    let mut m = Mock::default();
    let mut camp = fisher_camp(&mut m);
    pond(&mut m, 60);
    run(&mut camp, &mut m, 5, |_, _| false);
    assert_eq!(camp.rt.pond_dist, None);
    assert!(camp.rt.ponds.len() <= fishing::MAX_PONDS);
}

#[test]
fn catch_chance_rises_with_skill() {
    assert_eq!(fishing::catch_p(0), 0.3);
    assert_eq!(fishing::catch_p(4), 0.3, "skill / 5 is integer division");
    assert_eq!(fishing::catch_p(50), 0.6);
    assert_eq!(fishing::catch_p(99), 0.87);
    assert_eq!(fishing::catch_p(500), 1.0, "capped at a sure bite");
    assert!(fishing::catch_p(10) > fishing::catch_p(0) && fishing::catch_p(60) > fishing::catch_p(10));
    let mean = |skill: u32| (0..2000u64).map(|s| u64::from(fishing::checks_until_bite(skill, s))).sum::<u64>();
    assert!(mean(50) < mean(0), "skill shortens the wait");
    for skill in [0u32, 10, 50] {
        let hits = (0..60_000u64).filter(|r| fishing::bites(skill, fishing::mix(*r))).count() as f32 / 60_000.0;
        assert!((hits - fishing::catch_p(skill)).abs() < 0.01, "skill {skill}: {hits}");
    }
    // Exactly: rolls 0..=29 bite at skill 0; 30 does not.
    assert!(fishing::bites(0, 0) && fishing::bites(0, 29) && !fishing::bites(0, 30));
    // The cast is never shorter than the base and ends on a roll.
    let t = fishing::cast_ticks(100, 0, 7);
    assert!(t >= 100 + fishing::FISHING_TIMEOUT && (t - 100) % fishing::FISHING_TIMEOUT == 0);
}

#[test]
fn fisher_stops_at_ten_fish_and_deposits() {
    let mut m = Mock::default();
    let mut camp = fisher_camp(&mut m);
    pond(&mut m, 5);
    stock(&mut m, "minecraft:fishing_rod", 1);
    let most = Cell::new(0);
    run(&mut camp, &mut m, 6000, |c, m| {
        let n = fishing::carried(m.cargo.get(&c.colonists[0].id).unwrap_or(&Counts::new()));
        most.set(most.get().max(n));
        false
    });
    assert!(m.caught.len() > 10, "{} catches", m.caught.len());
    assert!(most.get() <= fishing::MAX_FISHES_IN_INV, "carried {}", most.get());
    assert_eq!(most.get(), fishing::MAX_FISHES_IN_INV, "he fills up before walking home");
    assert!(in_stock(&m, "minecraft:cod") >= 10, "the stockpile has his fish");
    assert_eq!(rods_in(&m), 0, "the rod stays with him");
}

#[test]
fn loot_comes_from_the_fishing_table_with_luck_equal_primary_skill() {
    let mut m = Mock::default();
    let mut camp = fisher_camp(&mut m);
    pond(&mut m, 5);
    stock(&mut m, "minecraft:fishing_rod", 1);
    camp.colonists[0].xp.0[Work::Fish.index()] = people::xp_for(4);
    assert_eq!(camp.colonists[0].skill(Work::Fish), 4);
    assert!(run(&mut camp, &mut m, 3000, |_, m| !m.luck.is_empty()));
    assert_eq!(m.luck[0], 4.0);
}

#[test]
fn the_catch_table_is_vanillas_three_pools_without_the_open_water_test() {
    let table: serde_json::Value = serde_json::from_str(include_str!("../../../data/foundry_settlements/loot_table/gameplay/fishing.json")).unwrap();
    assert_eq!(fishing::LOOT_TABLE, "foundry_settlements:gameplay/fishing");
    assert_eq!(table["type"], "minecraft:fishing");
    let entries = table["pools"][0]["entries"].as_array().unwrap();
    let rows: Vec<(&str, i64, i64)> = entries.iter().map(|e| (e["value"].as_str().unwrap(), e["weight"].as_i64().unwrap(), e["quality"].as_i64().unwrap())).collect();
    assert_eq!(
        rows,
        [
            ("minecraft:gameplay/fishing/junk", 10, -2),
            ("minecraft:gameplay/fishing/treasure", 5, 2),
            ("minecraft:gameplay/fishing/fish", 85, -1),
        ]
    );
    // A colonist has no hook in open water: a condition would keep the treasure out for good.
    assert!(entries.iter().all(|e| e.get("condition").is_none() && e.get("conditions").is_none()));
}

#[test]
fn rod_wears_one_per_catch_and_is_replaced_from_stock() {
    let mut m = Mock::default();
    let mut camp = fisher_camp(&mut m);
    pond(&mut m, 5);
    stock(&mut m, "minecraft:fishing_rod", 2);
    assert!(run(&mut camp, &mut m, 60_000, |_, m| !m.worn_out.is_empty()), "{} catches", m.caught.len());
    assert_eq!(m.caught.len() as u32, ROD_DURABILITY, "one wear per catch");
    assert_eq!(m.worn_out, vec!["minecraft:fishing_rod".to_owned()]);
    assert_eq!(rods_in(&m), 1, "the second rod is still in stock");
    // The next job fetches it.
    assert!(run(&mut camp, &mut m, 5000, |_, m| m.caught.len() as u32 > ROD_DURABILITY));
    assert_eq!(rods_in(&m), 0);
}

#[test]
fn the_rod_stack_keeps_its_wear_between_casts_and_breaks_at_durability() {
    let mut m = Mock::default();
    let mut camp = fisher_camp(&mut m);
    pond(&mut m, 5);
    stock(&mut m, "minecraft:fishing_rod", 1);
    assert!(run(&mut camp, &mut m, 3000, |_, m| m.caught.len() >= 5));
    let casts = m.caught.len() as i32;
    // The damage is the stack's own (one point a catch), not a counter the camp keeps: the camp holds none.
    let damage: i32 = m.tool_damage.values().sum();
    assert_eq!(damage, casts);
    assert!(m.worn_out.is_empty(), "far from the durability");
    assert!(run(&mut camp, &mut m, 60_000, |_, m| !m.worn_out.is_empty()));
    assert_eq!(m.max_wear as u32, ROD_DURABILITY, "it broke at the vanilla durability, not before");
    assert!(m.tool_damage.is_empty(), "a broken rod takes its damage with it");
    assert_eq!(rods_in(&m), 0);
}

#[test]
fn water_life_multipliers_ink_chance_and_off_switch() {
    use crate::core::mobs::water::{self, WaterCounts};

    let empty = WaterCounts::default();
    let two_fish = WaterCounts { school: 2, ink: 0, helper: 0 };
    let school = WaterCounts { school: 3, ink: 0, helper: 0 };
    let squid = WaterCounts { school: 0, ink: 2, helper: 0 };
    let dolphin = WaterCounts { school: 0, ink: 0, helper: 1 };
    let school_dolphin = WaterCounts { school: 3, ink: 1, helper: 1 };

    // Each row of the water-life table and their product.
    assert!((water::bite_multiplier(empty, true) - 0.8).abs() < 1e-6);
    assert!((water::bite_multiplier(two_fish, true) - 1.0).abs() < 1e-6);
    assert!((water::bite_multiplier(school, true) - 1.25).abs() < 1e-6);
    assert!((water::bite_multiplier(dolphin, true) - 1.0).abs() < 1e-6);
    assert!((water::bite_multiplier(school_dolphin, true) - 1.5625).abs() < 1e-6);

    // Ink chance and dolphin luck bonus.
    assert_eq!(water::ink_chance(empty, true), 0.0);
    assert!((water::ink_chance(squid, true) - 0.1).abs() < 1e-6);
    assert_eq!(water::ink_chance(squid, false), 0.0);
    assert_eq!(water::luck_bonus(school, true), 0.0);
    assert_eq!(water::luck_bonus(dolphin, true), 1.0);
    assert_eq!(water::luck_bonus(dolphin, false), 0.0);

    // Off switch equals today's catch_p and bites.
    for counts in [empty, school, squid, dolphin, school_dolphin] {
        assert_eq!(water::bite_multiplier(counts, false), 1.0);
        for skill in [0, 10, 50, 99] {
            assert_eq!(fishing::catch_p_with(skill, counts, false), fishing::catch_p(skill));
            assert_eq!(fishing::cast_ticks_with(100, skill, counts, false, 42), fishing::cast_ticks(100, skill, 42));
        }
    }

    // catch_p_with scales and clamps properly.
    assert!((fishing::catch_p_with(0, empty, true) - 0.24).abs() < 1e-6);
    assert!((fishing::catch_p_with(0, school, true) - 0.375).abs() < 1e-6);
    assert!((fishing::catch_p_with(0, school_dolphin, true) - 0.46875).abs() < 1e-6);
    assert_eq!(fishing::catch_p_with(500, school_dolphin, true), 1.0);

    // Debug/UI summary matches spec examples.
    assert_eq!(water::summary(WaterCounts { school: 0, ink: 3, helper: 0 }, true), "ink, bite x0.8");
    assert_eq!(water::summary(WaterCounts { school: 3, ink: 3, helper: 0 }, true), "school, ink, bite x1.25");
    assert_eq!(water::summary(school_dolphin, true), "school, ink, helper, bite x1.56");
}

#[test]
fn dolphin_adds_luck_and_squids_yield_ink_sacs() {
    use crate::core::mobs::water::WaterCounts;

    // Dolphin adds +1 luck on top of Fisher skill.
    let mut m = Mock::default();
    m.water_life = WaterCounts { school: 3, ink: 0, helper: 1 };
    let mut camp = fisher_camp(&mut m);
    pond(&mut m, 5);
    stock(&mut m, "minecraft:fishing_rod", 1);
    camp.colonists[0].xp.0[Work::Fish.index()] = people::xp_for(4);
    assert!(run(&mut camp, &mut m, 3000, |_, m| !m.luck.is_empty()));
    assert_eq!(m.luck[0], 5.0);

    // With fisher_water_life off, dolphin adds no luck.
    let mut m2 = Mock::default();
    m2.water_life = WaterCounts { school: 3, ink: 0, helper: 1 };
    let mut camp2 = fisher_camp(&mut m2);
    camp2.rt.rules.fisher_water_life = false;
    pond(&mut m2, 5);
    stock(&mut m2, "minecraft:fishing_rod", 1);
    camp2.colonists[0].xp.0[Work::Fish.index()] = people::xp_for(4);
    assert!(run(&mut camp2, &mut m2, 3000, |_, m| !m.luck.is_empty()));
    assert_eq!(m2.luck[0], 4.0);

    // Ink catch rate is ~10% when squids are near.
    let ink_counts = WaterCounts { school: 3, ink: 2, helper: 0 };
    let hits = (0..10_000u64).filter(|r| fishing::is_ink_catch(ink_counts, true, fishing::mix(*r))).count() as f32 / 10_000.0;
    assert!((hits - 0.1).abs() < 0.015, "ink rate {hits}");
}
