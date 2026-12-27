//! FOOD2 + FOOD3 unit tests: retuned vanilla crop growth/yields, new survival crops
//! (`rice`, `corn`, `strawberry`, `soybean`), Farmer/Cook/perish/trader/research integration,
//! wild grass seed drops, and Jade crop status lines.

use super::*;
use crate::core::crops::{
    self, CROP_DEFS, FERTILITY_DRY, FERTILITY_ENRICHED, FERTILITY_HYDRATED, RANDOM_TICKS_PER_DAY,
    SURVIVAL_SEEDS, allow_growth_step, farmland_fertility, fertility_factor, grass_seed_drop,
    growth_chance, growth_rate, jade_card, jade_status, roll_seeds, roll_yield, temp_factor,
};
use crate::core::fertility::Bed;
use crate::core::food::{self, ATE_RAW_FOOD, gives_raw_mood_penalty};
use crate::core::perish;
use crate::core::research_effects::{self, DropKind};
use crate::core::rules::Rules;
use crate::core::traders::{self, Kind as TraderKind};

const MOIST: Bed = Bed::Soil { fertility: FERTILITY_HYDRATED, dry: false };
const DRY: Bed = Bed::Soil { fertility: FERTILITY_DRY, dry: true };

#[test]
fn crop_growth_stops_below_min_temp_and_scales_with_fertility_and_light() {
    let wheat = crops::def("minecraft:wheat").expect("wheat def");
    let beetroot = crops::def("minecraft:beetroots").expect("beetroot def");
    let potato = crops::def("minecraft:potatoes").expect("potato def");

    // Below min_temp_c or above max_temp_c -> 0.0 growth.
    assert_eq!(temp_factor(wheat, wheat.min_temp_c), 0.0);
    assert_eq!(temp_factor(wheat, wheat.min_temp_c - 5.0), 0.0);
    assert_eq!(temp_factor(wheat, wheat.max_temp_c), 0.0);
    assert_eq!(growth_rate(wheat, -5.0, 15, FERTILITY_HYDRATED, 100), 0.0);
    assert!(!allow_growth_step(wheat, -5.0, 15, FERTILITY_HYDRATED, 100, 0.0));

    // Beetroot and potato tolerate cold better than wheat.
    assert!(temp_factor(beetroot, 0.0) > 0.0, "beetroot grows at 0 C");
    assert!(temp_factor(potato, 0.0) > 0.0, "potato grows at 0 C");
    assert_eq!(temp_factor(wheat, 0.0), 0.0, "wheat halts at 0 C");

    // Optimal band gives 1.0 temperature factor.
    assert_eq!(temp_factor(wheat, 20.0), 1.0);

    // Light below min_light halts growth completely.
    assert_eq!(growth_rate(wheat, 20.0, wheat.min_light - 1, FERTILITY_HYDRATED, 100), 0.0);
    assert!(growth_rate(wheat, 20.0, wheat.min_light, FERTILITY_HYDRATED, 100) > 0.0);

    // Dry farmland grows slower than hydrated; enriched grows faster; low-sensitivity crops (beetroot/potato)
    // lose less speed on dry soil than higher-sensitivity crops (wheat).
    assert_eq!(farmland_fertility(0), FERTILITY_DRY);
    assert_eq!(farmland_fertility(7), FERTILITY_HYDRATED);
    let dry_wheat = fertility_factor(wheat, FERTILITY_DRY);
    let hyd_wheat = fertility_factor(wheat, FERTILITY_HYDRATED);
    let enr_wheat = fertility_factor(wheat, FERTILITY_ENRICHED);
    assert!(dry_wheat < hyd_wheat && hyd_wheat < enr_wheat);
    assert!(
        fertility_factor(beetroot, FERTILITY_DRY) > dry_wheat,
        "beetroot is less fertility-sensitive than wheat"
    );

    // Expected days to mature at optimal conditions matches `growth_days`.
    let p = growth_chance(wheat, 20.0, 15, FERTILITY_HYDRATED, 100);
    let expected_days = f32::from(wheat.max_age) / (p * RANDOM_TICKS_PER_DAY);
    assert!((expected_days - wheat.growth_days).abs() < 0.05, "expected {expected_days} vs {}", wheat.growth_days);

    // crop_growth_percent scales growth rate proportionally.
    let slow = growth_rate(wheat, 20.0, 15, FERTILITY_HYDRATED, 50);
    let normal = growth_rate(wheat, 20.0, 15, FERTILITY_HYDRATED, 100);
    let fast = growth_rate(wheat, 20.0, 15, FERTILITY_HYDRATED, 200);
    assert!((slow - normal * 0.5).abs() < 1e-4);
    assert!((fast - normal * 2.0).abs() < 1e-4);
}

#[test]
fn retuned_vanilla_crop_yields_respect_bounds_and_config_percent() {
    assert_eq!(CROP_DEFS.len(), 11);
    let potato = crops::def("minecraft:potatoes").unwrap();
    let wheat = crops::def("minecraft:wheat").unwrap();

    // Potato yield is nerfed to 1..=2 at 100% (down from vanilla 1..=5).
    assert_eq!(roll_yield(potato, 100, 0.0), 1);
    assert_eq!(roll_yield(potato, 100, 0.99), 2);
    assert_eq!(roll_seeds(potato, 0.5), 0);

    // Scaling yield_percent to 200% doubles the rolled yield; 25% floors at 1.
    assert_eq!(roll_yield(potato, 200, 0.99), 4);
    assert_eq!(roll_yield(potato, 25, 0.0), 1);

    // Wheat drops both grain and separate seeds.
    assert!((1..=2).contains(&roll_yield(wheat, 100, 0.5)));
    assert!((1..=2).contains(&roll_seeds(wheat, 0.5)));

    // Config rules enforce 25..=300 range.
    let mut r = Rules::default();
    assert!(r.set("crop_yield_percent", "25").is_ok());
    assert!(r.set("crop_yield_percent", "300").is_ok());
    assert!(r.set("crop_yield_percent", "10").is_err());
    assert!(r.set("crop_growth_percent", "301").is_err());
    assert_eq!(crops::by_seed("minecraft:wheat_seeds").map(|c| c.id), Some("minecraft:wheat"));
}

#[test]
fn rice_grows_faster_than_corn_while_corn_yields_more_per_harvest() {
    let rice = crops::def("foundry_settlements:rice").expect("rice def");
    let corn = crops::def("foundry_settlements:corn").expect("corn def");

    assert!(rice.growth_days < corn.growth_days, "rice ({}) should grow faster than corn ({})", rice.growth_days, corn.growth_days);
    let p_rice = growth_chance(rice, 24.0, 15, FERTILITY_HYDRATED, 100);
    let p_corn = growth_chance(corn, 24.0, 15, FERTILITY_HYDRATED, 100);
    assert!(p_rice > p_corn * 2.0, "rice per-tick growth chance should be much higher than corn");

    let rice_max = roll_yield(rice, 100, 0.99);
    let corn_min = roll_yield(corn, 100, 0.0);
    assert!(corn_min > rice_max, "corn min yield ({corn_min}) should exceed rice max yield ({rice_max})");
    assert!(roll_seeds(rice, 0.5) >= 1 && roll_seeds(corn, 0.5) >= 1);
}

#[test]
fn strawberries_give_no_raw_food_penalty_and_spoil_faster_than_corn() {
    let sb = crops::def("foundry_settlements:strawberry").expect("strawberry def");
    assert!(sb.raw_safe);
    assert!(!gives_raw_mood_penalty("foundry_settlements:strawberry"));
    assert!(gives_raw_mood_penalty("foundry_settlements:rice"));
    assert!(gives_raw_mood_penalty("foundry_settlements:corn"));
    assert!(gives_raw_mood_penalty("foundry_settlements:soybean"));
    assert!(!gives_raw_mood_penalty("foundry_settlements:rice_bowl"));
    assert!(!gives_raw_mood_penalty("foundry_settlements:roasted_corn"));
    assert!(!gives_raw_mood_penalty("foundry_settlements:soybean_stew"));

    let sb_rot = perish::rot_days("foundry_settlements:strawberry").expect("strawberry rots");
    let corn_rot = perish::rot_days("foundry_settlements:corn").expect("corn rots");
    assert!(sb_rot < corn_rot, "strawberries ({sb_rot}d) should spoil faster than corn ({corn_rot}d)");

    // Colonist eating a strawberry gets no ate_raw_food thought.
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    stock(&mut m, "foundry_settlements:strawberry", 2);
    camp.colonists[0].hunger = 10.0;
    assert!(run(&mut camp, &mut m, 500, |_, m| m.eaten == 1));
    assert!(
        !camp.colonists[0].thoughts.list.iter().any(|t| t.key == ATE_RAW_FOOD.key),
        "strawberries must not add ate_raw_food thought"
    );
}

#[test]
fn farmer_plants_and_harvests_all_new_crops_with_seed_reserve() {
    for &(seed, crop_block, produce) in &[
        ("foundry_settlements:rice_seeds", "foundry_settlements:rice", "foundry_settlements:rice"),
        ("foundry_settlements:corn_seeds", "foundry_settlements:corn", "foundry_settlements:corn"),
        ("foundry_settlements:strawberry_seeds", "foundry_settlements:strawberry", "foundry_settlements:strawberry"),
        ("foundry_settlements:soybean_seeds", "foundry_settlements:soybean", "foundry_settlements:soybean"),
    ] {
        let mut m = Mock::default();
        let mut camp = camp_with(1, &mut m);
        camp.add_zone(ZoneKind::Farm, [2, 63, 2], [2, 64, 2]);
        m.blocks.insert([2, 63, 2], BlockView::Block { id: "minecraft:farmland".into(), mature: false });
        stock(&mut m, seed, 4);

        // Farmer plants the survival crop seed on farmland.
        let planted = run(&mut camp, &mut m, 600, |_, m| {
            matches!(m.blocks.get(&[2, 64, 2]), Some(BlockView::Block { id, .. }) if id == crop_block)
        });
        assert!(planted, "farmer should plant {seed} -> {crop_block}");

        // Mature the crop and verify the farmer harvests it.
        m.blocks.insert([2, 64, 2], BlockView::Block { id: crop_block.into(), mature: true });
        let harvested = run(&mut camp, &mut m, 600, |camp, m| {
            m.containers[&STOCK].get(produce).copied().unwrap_or(0) > 0
                || camp.colonists.iter().any(|c| m.cargo(c.id).get(produce).copied().unwrap_or(0) > 0)
        });
        assert!(harvested, "farmer should harvest mature {crop_block} into {produce}");
    }
}

#[test]
fn cook_prepares_meals_from_new_crops() {
    for &(raw, meal) in &[
        ("foundry_settlements:rice", "foundry_settlements:rice_bowl"),
        ("foundry_settlements:corn", "foundry_settlements:roasted_corn"),
        ("foundry_settlements:soybean", "foundry_settlements:soybean_stew"),
    ] {
        assert!(
            COOKABLE.iter().any(|&(r, o)| r == raw && o == meal),
            "{raw} -> {meal} must be in COOKABLE"
        );
        let raw_nut = food::colonist_nutrition(raw, true).expect("raw nutrition");
        let meal_nut = food::colonist_nutrition(meal, true).expect("meal nutrition");
        assert!(meal_nut > raw_nut * 2.0, "cooked {meal} ({meal_nut}) should restore much more than raw {raw} ({raw_nut})");

        let mut m = Mock::default();
        let mut camp = camp_with(1, &mut m);
        let smoker = [3, 64, 3];
        m.blocks.insert(smoker, BlockView::Block { id: "minecraft:smoker".into(), mature: false });
        m.containers.insert(smoker, Counts::new());
        stock(&mut m, raw, 4);
        stock(&mut m, "minecraft:coal", 2);

        let loaded = run(&mut camp, &mut m, 600, |_, m| {
            m.containers[&smoker].get(raw).copied().unwrap_or(0) > 0
        });
        assert!(loaded, "cook should load {raw} into smoker");
    }
}

#[test]
fn wild_grass_drops_survival_seeds_and_jade_reports_crop_status() {
    // Wild grass drops each survival seed across kind rolls when roll < GRASS_SEED_CHANCE.
    assert!(grass_seed_drop("minecraft:stone", 0.0, 0.0).is_none());
    assert!(grass_seed_drop("minecraft:short_grass", 0.5, 0.0).is_none());
    let mut seen = std::collections::HashSet::new();
    for i in 0..SURVIVAL_SEEDS.len() {
        let s = grass_seed_drop("minecraft:short_grass", 0.01, (i as f32 + 0.1) / SURVIVAL_SEEDS.len() as f32).expect("seed");
        seen.insert(s);
    }
    assert_eq!(seen.len(), SURVIVAL_SEEDS.len());

    // Jade crop status reports mature, too cold, too hot, low light, dry soil, and growing.
    let rice = crops::def("foundry_settlements:rice").unwrap();
    assert_eq!(jade_status(rice, 7, 22.0, 15, &MOIST).key, "message.foundry_settlements.jade_crop_mature");
    assert_eq!(jade_status(rice, 3, 2.0, 15, &MOIST).key, "message.foundry_settlements.jade_crop_cold");
    assert_eq!(jade_status(rice, 3, 50.0, 15, &MOIST).key, "message.foundry_settlements.jade_crop_hot");
    assert_eq!(jade_status(rice, 3, 22.0, 4, &MOIST).key, "message.foundry_settlements.jade_crop_dark");
    assert_eq!(jade_status(rice, 3, 22.0, 15, &DRY).key, "message.foundry_settlements.jade_crop_dry");
    assert_eq!(jade_status(rice, 3, 22.0, 15, &MOIST).key, "message.foundry_settlements.jade_crop_growing");
}

#[test]
fn jade_does_not_say_a_vanilla_crops_growth_twice() {
    let said = |id: &str, age: u8, temp_c: f32| -> Vec<String> {
        jade_card(crops::def(id).unwrap(), age, temp_c, 15, &MOIST).iter().map(|l| l.to_english()).collect()
    };
    assert_eq!(said("minecraft:wheat", 3, 22.0), ["Fertility 100%%"]);
    assert_eq!(said("minecraft:wheat", 7, 22.0), ["Fertility 100%%"]);
    assert_eq!(said("minecraft:wheat", 3, -5.0), ["Growth 42%% - Too cold", "Fertility 100%%"], "rounded down as Jade does");
    assert_eq!(said("foundry_settlements:rice", 3, 22.0), ["Growth 42%%", "Fertility 100%%"]);
    assert_eq!(said("foundry_settlements:rice", 7, 22.0), ["Mature (100%)", "Fertility 100%%"]);
}

#[test]
fn bulk_traders_offer_and_price_new_crops_and_research_applies() {
    let pool = TraderKind::Bulk.pool();
    for &seed in SURVIVAL_SEEDS {
        assert!(pool.iter().any(|&(id, _)| id == seed), "Bulk trader pool missing {seed}");
        assert!(traders::value(seed).is_some(), "trader value missing {seed}");
    }
    for id in [
        "foundry_settlements:rice",
        "foundry_settlements:corn",
        "foundry_settlements:strawberry",
        "foundry_settlements:soybean",
        "foundry_settlements:rice_bowl",
        "foundry_settlements:roasted_corn",
        "foundry_settlements:soybean_stew",
    ] {
        assert!(traders::value(id).is_some(), "trader value missing {id}");
        assert!(perish::rot_days(id).is_some(), "perish rot_days missing {id}");
    }
    for block in [
        "foundry_settlements:rice",
        "foundry_settlements:corn",
        "foundry_settlements:strawberry",
        "foundry_settlements:soybean",
    ] {
        assert_eq!(research_effects::drop_kind(block), Some(DropKind::Crop));
    }
}

#[test]
fn healing_herb_requires_skill_and_harvests_medicine() {
    let herb = crops::def("foundry_settlements:healing_herb").unwrap();
    assert_eq!(herb.produce, "foundry_settlements:herbal_medicine");
    assert_eq!(growth_rate(herb, 0.0, 15, FERTILITY_HYDRATED, 100), 0.0);
    assert!(growth_rate(herb, 20.0, 15, FERTILITY_HYDRATED, 100) > 0.0);
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.colonists[0].set_skill(Work::Farm, 3);
    camp.add_zone(ZoneKind::Farm, [2, 63, 2], [2, 64, 2]);
    m.blocks.insert([2, 63, 2], BlockView::Block { id: "minecraft:farmland".into(), mature: false });
    stock(&mut m, herb.seed, 4);
    assert!(!run(&mut camp, &mut m, 600, |_, m| matches!(m.blocks.get(&[2, 64, 2]), Some(BlockView::Block { id, .. }) if id == herb.id)));
    camp.colonists[0].set_skill(Work::Farm, 4);
    assert!(run(&mut camp, &mut m, 600, |_, m| matches!(m.blocks.get(&[2, 64, 2]), Some(BlockView::Block { id, .. }) if id == herb.id)));
    m.blocks.insert([2, 64, 2], BlockView::Block { id: herb.id.into(), mature: true });
    assert!(run(&mut camp, &mut m, 600, |camp, m| m.containers[&STOCK].get(herb.produce).copied().unwrap_or(0) > 0 || camp.colonists.iter().any(|c| m.cargo(c.id).get(herb.produce).copied().unwrap_or(0) > 0)));
}

#[test]
fn a_farm_keeps_four_of_each_seed_out_of_meals() {
    for (farm, have) in [(true, 6), (false, 6), (true, 4)] {
        let mut m = Mock::default();
        let mut camp = camp_with(1, &mut m);
        if farm {
            camp.add_zone(ZoneKind::Farm, [2, 63, 2], [2, 64, 2]).unwrap();
        }
        stock(&mut m, "minecraft:carrot", have);
        for _ in 0..20 {
            camp.colonists[0].hunger = 5.0;
            camp.colonists[0].saturation = 0.0;
            run(&mut camp, &mut m, 200, |_, _| false);
        }
        let left = total(&m, "minecraft:carrot");
        match (farm, have) {
            (true, 6) => assert_eq!(left, crops::SEED_RESERVE, "eats only the surplus"),
            (true, _) => assert_eq!(left, 4, "the reserve is not eaten, even when starving"),
            _ => assert!(left < crops::SEED_RESERVE, "no field, no reserve: {left} left"),
        }
    }
}

#[test]
fn a_cook_loads_only_the_seeds_above_the_reserve() {
    for (have, want) in [(4, 0), (6, 2)] {
        let mut m = Mock::default();
        let mut camp = camp_with(1, &mut m);
        camp.add_zone(ZoneKind::Farm, [2, 63, 2], [2, 64, 2]).unwrap();
        let smoker = [3, 64, 3];
        m.blocks.insert(smoker, BlockView::Block { id: "minecraft:smoker".into(), mature: false });
        m.containers.insert(smoker, Counts::new());
        stock(&mut m, "minecraft:potato", have);
        stock(&mut m, "minecraft:coal", 2);
        camp.colonists[0].hunger = crate::core::camp::FULL;
        run(&mut camp, &mut m, 600, |_, _| false);
        let loaded = m.containers[&smoker].get("minecraft:potato").copied().unwrap_or(0);
        assert_eq!(loaded, want, "{have} potatoes in stock");
        assert!(in_stock(&m, "minecraft:potato") >= crops::SEED_RESERVE);
    }
}
