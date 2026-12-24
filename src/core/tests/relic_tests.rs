//! BN1-relic (bought, never made), the body-part research chain's costs and the prosthetics' tooltip
//! lines (a child of `tests`, so it shares its mock).

use super::*;
use crate::core::bionics::{self, RELIC, Tier};
use crate::core::body::{Body as Person, Damage, Kind, PartItem, Rng, Side, State};
use crate::core::body_look::{self, LimbState};
use crate::core::fabrication::Refusal as Order;
use crate::core::gore::GoreMode;
use crate::core::operations::BillError;
use crate::core::part_items;
use crate::core::research_tree as rt;
use crate::core::surgery::{self, OpKind, PartRef, Setting};
use crate::core::traders::{self, RELIC_PARTS};

const ARM: &str = "foundry_settlements:relic_arm";

fn fit(b: &mut Person, kind: Kind, side: Side, item: &str) -> usize {
    let i = b.find(kind, side).unwrap();
    let efficiency = bionics::efficiency_of(item).unwrap();
    b.parts[i].state = State::Fitted { item: item.to_owned(), efficiency };
    i
}

#[test]
fn relic_parts_are_the_top_tier_and_nobody_makes_them() {
    assert!(Tier::Relic > Tier::Advanced);
    for id in RELIC_PARTS {
        let d = bionics::def(id).unwrap_or_else(|| panic!("{id}"));
        assert_eq!((d.tier, bionics::efficiency_of(d.id)), (Tier::Relic, Some(1.5)), "{id}");
        assert!(d.ingredients.is_empty() && !d.is_craftable(), "{id}");
        assert!(bionics::craftable(&|_| true, 10).iter().all(|c| c.id != id));
    }
    assert_eq!(bionics::efficiency_of("foundry_settlements:advanced_bionic_arm"), Some(1.35));
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.research.grant(RELIC);
    assert_eq!(camp.order_part("relic_arm", 1), Err(Order::NotCraftable));
    assert!(camp.fabrication.is_empty());
    assert_eq!(Order::NotCraftable.line().to_english(), "Nobody can make that; traders sometimes sell it.");
}

#[test]
fn relic_arms_follow_the_reference_pairing() {
    let manipulation = |other: &dyn Fn(&mut Person)| {
        let mut b = Person::new();
        fit(&mut b, Kind::Arm, Side::Right, ARM);
        other(&mut b);
        b.capacities().manipulation
    };
    assert!((manipulation(&|_| {}) - 1.25).abs() < 1e-4);
    assert!((manipulation(&|b| {
        fit(b, Kind::Arm, Side::Left, ARM);
    }) - 1.5).abs() < 1e-4);
    let missing = manipulation(&|b| {
        let i = b.find(Kind::Arm, Side::Left).unwrap();
        b.parts[i].state = State::Missing;
    });
    assert!((missing - 0.75).abs() < 1e-4, "{missing}");
}

#[test]
fn fitting_one_asks_skill_five_two_medicine_and_the_research() {
    assert_eq!(surgery::required_skill(OpKind::Install, Some(ARM)), 5);
    assert_eq!(surgery::medicine_needed(OpKind::Install, Some(ARM)), 2);
    assert_eq!(surgery::medicine_needed(OpKind::Install, Some("foundry_settlements:bionic_arm")), 1);
    assert_eq!(surgery::work_secs(OpKind::Install, Some(ARM)), 42);
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let id = camp.colonists[0].id;
    let part = |camp: &Camp, kind: Kind| {
        let body = &camp.colonists[0].body;
        PartRef::of(body, body.find(kind, Side::Left).unwrap()).unwrap()
    };
    let (arm, eye) = (part(&camp, Kind::Arm), part(&camp, Kind::Eye));
    assert_eq!(camp.add_bill(id, arm, OpKind::Install, Some(ARM.into())), Err(BillError::NeedsResearch(RELIC)));
    // A part for another slot is still just the wrong slot.
    assert!(matches!(camp.add_bill(id, eye, OpKind::Install, Some(ARM.into())), Err(BillError::Refused(_))));
    camp.research.grant(RELIC);
    assert!(camp.add_bill(id, arm, OpKind::Install, Some(ARM.into())).is_ok());
}

#[test]
fn a_failed_install_uses_the_relic_part_up() {
    let b = Person::new();
    let arm = b.find(Kind::Arm, Side::Left).unwrap();
    let item = PartItem::artificial(ARM, 1.0);
    let failed = (0..500u64).find_map(|seed| {
        let mut probe = b.clone();
        surgery::install(&mut probe, &mut Rng::new(seed), arm, &item, &Setting::good(1)).ok().filter(|r| !r.success)
    });
    assert!(failed.expect("a poor doctor fails sometimes").consumed);
}

#[test]
fn a_fitted_relic_part_repairs_itself() {
    let left = |item: &str| {
        let mut b = Person::new();
        let arm = fit(&mut b, Kind::Arm, Side::Left, item);
        b.hurt(arm, 20.0, Damage::Blunt);
        b.tick(&mut Rng::new(1), 2.0, crate::core::body::Rest::Active);
        b.parts[arm].injuries.iter().map(|i| i.hp).sum::<f32>()
    };
    let (plain, relic) = (left("foundry_settlements:bionic_arm"), left(ARM));
    assert!((plain - relic - 2.0 * crate::core::body::RELIC_REPAIR_PER_HOUR).abs() < 1e-3, "{plain} {relic}");
}

#[test]
fn only_an_exotic_merchant_rarely_brings_one_and_dearly() {
    let carries = |kind: traders::Kind, seed: u64| traders::make_offers(kind, seed).into_iter().filter(|o| RELIC_PARTS.contains(&o.item.as_str())).collect::<Vec<_>>();
    let mut with = 0;
    let mut seen = std::collections::BTreeSet::new();
    for k in 0..800u64 {
        let seed = k.wrapping_mul(0x9E37_79B9_7F4A_7C15);
        let parts = carries(traders::Kind::Exotic, seed);
        assert!(parts.len() <= 1 && parts.iter().all(|o| o.lot == 1 && o.left == 1));
        with += parts.len();
        seen.extend(parts.into_iter().map(|o| o.item));
        for kind in [traders::Kind::Bulk, traders::Kind::Combat, traders::Kind::Slaver] {
            assert!(carries(kind, seed).is_empty(), "{kind:?}");
        }
    }
    assert!((40..=160).contains(&with), "about one visit in eight of 800: {with}");
    assert_eq!(seen.len(), 3, "arm, leg and eye all turn up");
    for id in RELIC_PARTS {
        assert_eq!(traders::buy_price(id, 1, 1), Some(896), "{id}");
        assert!(traders::sell_price(id, 1, 10).unwrap() < 896);
    }
}

#[test]
fn the_body_part_research_is_priced_and_tiered_by_depth() {
    let t = rt::tree();
    for (id, depth, university, costs) in [
        (bionics::PROSTHETICS, 3, 3, vec![("minecraft:iron_ingot", 32), ("minecraft:leather", 32)]),
        (bionics::BIONICS, 4, 4, vec![("minecraft:gold_ingot", 64), ("minecraft:redstone", 512)]),
        (bionics::ADVANCED, 5, 5, vec![("minecraft:diamond", 64)]),
        (RELIC, 6, 5, vec![("minecraft:netherite_ingot", 5), ("minecraft:nether_star", 1)]),
    ] {
        let n = t.node(id).unwrap_or_else(|| panic!("{id}"));
        assert_eq!(n.depth, depth, "{id}");
        assert!(n.building_reqs.iter().any(|r| r.buildings == ["university"] && r.level == university), "{id}");
        let got: Vec<(&str, u32)> = n.costs.iter().map(|c| (c.item.as_deref().unwrap(), c.count)).collect();
        assert_eq!(got, costs, "{id}");
    }
    assert_eq!(t.node(RELIC).unwrap().parent.as_deref(), Some(bionics::ADVANCED));
}

#[test]
fn prosthetic_tooltips_say_efficiency_and_slot() {
    let text = |item: &str| part_items::bionic_lines(&format!("foundry_settlements:{item}")).iter().map(|l| l.to_english().replace("%%", "%")).collect::<Vec<_>>();
    assert_eq!(text("peg_leg"), ["Efficiency: 60%", "Fits: leg"]);
    assert_eq!(text("bionic_heart"), ["Efficiency: 125%", "Fits: heart"]);
    assert_eq!(text("advanced_bionic_eye"), ["Efficiency: 135%", "Fits: eye"]);
    assert_eq!(text("relic_arm"), ["Efficiency: 150%", "Fits: arm", "Cannot be crafted"]);
    assert!(text("part_arm").is_empty() && part_items::bionic_lines("minecraft:stick").is_empty());
    for d in &bionics::DEFS {
        assert!(part_items::bionic_lines(d.id).len() >= 2, "{}", d.id);
    }
}

#[test]
fn relic_parts_show_on_the_model_and_have_their_files() {
    let mut b = Person::new();
    fit(&mut b, Kind::Arm, Side::Right, ARM);
    fit(&mut b, Kind::Leg, Side::Left, "foundry_settlements:relic_leg");
    fit(&mut b, Kind::Eye, Side::Left, "foundry_settlements:relic_eye");
    let sig = body_look::limb_states(&b);
    assert_eq!(body_look::decode(&body_look::encode(&sig)), sig);
    assert!(sig.0.contains(&LimbState::Fitted(Tier::Relic)));
    let mut ids = body_look::overlay_ids(&sig, GoreMode::Off);
    ids.sort_unstable();
    assert_eq!(ids, ["eye_relic_l", "plate_arm_relic_r", "plate_leg_relic_l"]);

    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let read = |p: &str| std::fs::read_to_string(root.join(p)).unwrap_or_else(|e| panic!("{p}: {e}"));
    let tab = read("data/foundry_settlements/sunrise/creative_tab/main.json");
    for id in RELIC_PARTS {
        let short = crate::core::short(id);
        assert!(tab.contains(id), "{id}");
        read(&format!("data/foundry_settlements/sunrise/item/{short}.json"));
        for lang in ["en_us", "de_de"] {
            let l: serde_json::Value = serde_json::from_str(&read(&format!("assets/foundry_settlements/lang/{lang}.json"))).unwrap();
            for key in [format!("item.foundry_settlements.{short}"), "tooltip.foundry_settlements.efficiency".into(), "tooltip.foundry_settlements.fits".into(), "tooltip.foundry_settlements.not_craftable".into()] {
                assert!(l.get(&key).is_some(), "{lang} {key}");
            }
        }
    }
}
