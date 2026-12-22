//! Unit tests for the garment rules (AP1-AP3).

use super::body::Kind;
use super::garments::*;
use super::Recipe;

fn g(id: u32, kind: GarmentKind, m: Material, q: Quality) -> Garment {
    Garment::new(id, kind, m, q)
}
fn shirt(id: u32, q: Quality) -> Garment {
    g(id, GarmentKind::Shirt, Material::Cloth, q)
}
fn tainted(mut x: Garment) -> Garment {
    x.tainted = true;
    x
}
fn equips(s: &[Swap]) -> Vec<u32> {
    s.iter().filter_map(|x| if let Swap::Equip { item, .. } = x { Some(*item) } else { None }).collect()
}

#[test]
fn garment_derives_layer_coverage_and_hp_from_kind_material_quality() {
    let a = g(1, GarmentKind::Jacket, Material::Leather, Quality::Normal);
    assert_eq!(a.layer, Layer::Outer);
    assert_eq!(a.coverage, GarmentKind::Jacket.coverage());
    assert_eq!(a.max_hp, 144.0); // 90 * 1.6
    assert_eq!(a.hp, a.max_hp);
    let hat = g(2, GarmentKind::Hat, Material::Cloth, Quality::Normal);
    assert_eq!((hat.layer, hat.coverage), (Layer::Headgear, Coverage::HEAD));
    assert_eq!(g(3, GarmentKind::Thermals, Material::Cloth, Quality::Normal).layer, Layer::Skin);
    assert_eq!(shirt(4, Quality::Normal).layer, Layer::Middle);
}

#[test]
fn quality_scales_hit_points_and_value() {
    let mut last = 0.0;
    let mut last_v = 0.0;
    for q in Quality::ALL {
        let x = shirt(1, q);
        assert!(x.max_hp > last, "{q:?}");
        assert!(x.value() > last_v);
        last = x.max_hp;
        last_v = x.value();
    }
    assert!(shirt(1, Quality::Legendary).max_hp > 3.0 * shirt(1, Quality::Awful).max_hp);
}

#[test]
fn clash_needs_same_layer_and_shared_part() {
    let s = shirt(1, Quality::Normal);
    let t = g(2, GarmentKind::Trousers, Material::Cloth, Quality::Normal);
    let j = g(3, GarmentKind::Jacket, Material::Cloth, Quality::Normal);
    let s2 = shirt(4, Quality::Good);
    assert!(!s.clashes(&t), "shirt and trousers cover different parts");
    assert!(!s.clashes(&j), "different layers");
    assert!(s.clashes(&s2));
    let duster = g(5, GarmentKind::Duster, Material::Cloth, Quality::Normal);
    assert!(j.clashes(&duster), "duster and jacket share the outer layer and torso");
}

#[test]
fn wear_costs_a_point_a_day_and_double_at_work() {
    let mut w = vec![shirt(1, Quality::Normal)];
    let hp = w[0].hp;
    assert!(wear_tick(&mut w, DAY, false).is_empty());
    assert!((hp - w[0].hp - WEAR_PER_DAY).abs() < 1e-3);
    let mut w2 = vec![shirt(1, Quality::Normal)];
    wear_tick(&mut w2, DAY, true);
    assert!((hp - w2[0].hp - WEAR_PER_DAY * WORK_WEAR).abs() < 1e-3);
    // A partial day wears proportionally.
    let mut w3 = vec![shirt(1, Quality::Normal)];
    wear_tick(&mut w3, DAY / 4, false);
    assert!((hp - w3[0].hp - 0.25).abs() < 1e-3);
}

#[test]
fn garments_wear_through_and_are_removed() {
    let mut w = vec![shirt(1, Quality::Awful), shirt(2, Quality::Legendary)];
    w[1].layer = Layer::Outer; // keep the two distinct
    let gone = wear_tick(&mut w, DAY * 100, false);
    assert_eq!(gone.len(), 1);
    assert_eq!(gone[0].id, 1);
    assert_eq!(w.len(), 1);
    assert_eq!(w[0].id, 2);
}

#[test]
fn hits_damage_only_garments_covering_the_part() {
    let mut w = vec![shirt(1, Quality::Normal), g(2, GarmentKind::Trousers, Material::Cloth, Quality::Normal), g(3, GarmentKind::Hat, Material::Cloth, Quality::Normal)];
    let (s0, t0) = (w[0].hp, w[1].hp);
    assert!(hit(&mut w, Kind::Torso, 10.0).is_empty());
    assert!((s0 - w[0].hp - 10.0 * HIT_SHARE).abs() < 1e-3);
    assert_eq!(w[1].hp, t0);
    assert_eq!(w[2].hp, w[2].max_hp);
}

#[test]
fn a_big_hit_destroys_the_garment() {
    let mut w = vec![g(1, GarmentKind::Cap, Material::Cloth, Quality::Awful)];
    let gone = hit(&mut w, Kind::Head, 1000.0);
    assert_eq!(gone.len(), 1);
    assert!(w.is_empty());
}

#[test]
fn only_the_outermost_garment_takes_a_hit() {
    let mut w = vec![shirt(1, Quality::Normal), g(2, GarmentKind::Jacket, Material::Cloth, Quality::Normal)];
    hit(&mut w, Kind::Arm, 8.0);
    assert_eq!(w[0].hp, w[0].max_hp);
    assert!(w[1].hp < w[1].max_hp);
}

#[test]
fn worn_out_is_at_a_quarter_of_the_hit_points() {
    let mut x = shirt(1, Quality::Normal);
    assert!(!x.worn_out());
    x.hp = x.max_hp * 0.26;
    assert!(!x.worn_out());
    x.hp = x.max_hp * 0.25;
    assert!(x.worn_out());
}

#[test]
fn worn_out_clothes_cost_mood_with_a_floor() {
    assert_eq!(mood_offset(&[], 0), 0);
    assert_eq!(mood_offset(&[shirt(1, Quality::Normal)], 0), 0);
    let mut a = shirt(1, Quality::Normal);
    a.hp = 1.0;
    assert_eq!(mood_offset(&[a.clone()], 0), WORN_OUT_MOOD);
    let many = vec![a.clone(); 10];
    assert_eq!(mood_offset(&many, 0), WORN_OUT_FLOOR);
}

#[test]
fn tainted_clothes_cost_mood_with_a_floor() {
    let t = tainted(shirt(1, Quality::Normal));
    assert_eq!(mood_offset(&[t.clone()], 0), TAINTED_MOOD);
    // colony-sim wiki, doubled: 1/2/3/4+ tainted pieces -> -10/-16/-22/-28.
    assert_eq!(mood_offset(&vec![t.clone(); 2], 0), -16);
    assert_eq!(mood_offset(&vec![t.clone(); 3], 0), -22);
    assert_eq!(mood_offset(&vec![t.clone(); 4], 0), -28);
    assert_eq!(mood_offset(&vec![t; 5], 0), TAINTED_FLOOR);
}

#[test]
fn tainted_armour_counts_like_a_tainted_garment() {
    let t = tainted(shirt(1, Quality::Normal));
    assert_eq!(mood_offset(&[], 1), TAINTED_MOOD);
    assert_eq!(mood_offset(&[t.clone()], 1), mood_offset(&[t.clone(), t], 0));
    assert_eq!(mood_offset(&[], 4), TAINTED_FLOOR);
}

#[test]
fn worn_out_and_tainted_stack() {
    let mut t = tainted(shirt(1, Quality::Normal));
    t.hp = 0.5;
    assert_eq!(mood_offset(&[t], 0), WORN_OUT_MOOD + TAINTED_MOOD);
}

#[test]
fn death_taints_everything_worn() {
    let mut w = vec![shirt(1, Quality::Normal), g(2, GarmentKind::Hat, Material::Wool, Quality::Good)];
    on_death(&mut w);
    assert!(w.iter().all(|x| x.tainted));
    assert!(w[0].name().starts_with("tainted "));
    assert!(!shirt(1, Quality::Normal).name().starts_with("tainted"));
}

#[test]
fn stripping_a_corpse_returns_tainted_garments_and_leaves_nothing_to_remove() {
    let mut w = vec![shirt(1, Quality::Normal), g(2, GarmentKind::Hat, Material::Wool, Quality::Good)];
    let off = strip_corpse(&mut w);
    assert_eq!(off.len(), 2);
    assert!(off.iter().all(|x| x.tainted));
    assert!(w.is_empty());
}

#[test]
fn underwear_is_not_a_garment() {
    for id in ["foundry_settlements:underwear", "foundry_settlements:undershirt", "foundry_settlements:shorts", "minecraft:leather_helmet", "foundry_settlements:cloth_underwear"] {
        assert_eq!(parse_item_id(id), None, "{id}");
    }
    // No layer or kind can name it.
    assert!(GarmentKind::ALL.iter().all(|k| !k.id().contains("under") && k.id() != "shorts"));
    assert_eq!(parse_item_id("foundry_settlements:leather_jacket"), Some((GarmentKind::Jacket, Material::Leather)));
}

#[test]
fn item_ids_round_trip() {
    for k in GarmentKind::ALL {
        for m in Material::ALL {
            assert_eq!(parse_item_id(&k.item_id(m)), Some((k, m)));
        }
    }
}

#[test]
fn naked_colonist_puts_on_what_covers_each_part() {
    let stock = vec![shirt(1, Quality::Normal), g(2, GarmentKind::Trousers, Material::Cloth, Quality::Normal), g(3, GarmentKind::Hat, Material::Cloth, Quality::Normal)];
    let s = choose_outfit(&[], &stock, &Policy::anything());
    let mut e = equips(&s);
    e.sort();
    assert_eq!(e, vec![1, 2, 3]);
}

#[test]
fn one_item_per_layer_and_part() {
    let stock = vec![shirt(1, Quality::Poor), shirt(2, Quality::Good), shirt(3, Quality::Normal)];
    let s = choose_outfit(&[], &stock, &Policy::anything());
    assert_eq!(equips(&s), vec![2], "only the best shirt");
}

#[test]
fn layers_stack_a_jacket_over_a_shirt() {
    let stock = vec![shirt(1, Quality::Normal), g(2, GarmentKind::Jacket, Material::Cloth, Quality::Normal), g(3, GarmentKind::Thermals, Material::Cloth, Quality::Normal)];
    let s = choose_outfit(&[], &stock, &Policy::anything());
    let mut e = equips(&s);
    e.sort();
    assert_eq!(e, vec![1, 2, 3]);
}

#[test]
fn untainted_beats_tainted_even_at_lower_quality() {
    let worn = vec![tainted(shirt(1, Quality::Legendary))];
    let stock = vec![shirt(2, Quality::Poor)];
    let s = choose_outfit(&worn, &stock, &Policy::anything());
    assert_eq!(s, vec![Swap::Equip { item: 2, replaces: vec![1] }]);
}

#[test]
fn tainted_is_worn_when_nothing_better_exists() {
    let worn = vec![tainted(shirt(1, Quality::Normal))];
    assert!(choose_outfit(&worn, &[], &Policy::anything()).is_empty(), "no strip: it would go bare");
    // And a tainted spare fills an empty layer for a policy that allows it.
    let s = choose_outfit(&[], &[tainted(shirt(2, Quality::Normal))], &Policy::anything());
    assert_eq!(equips(&s), vec![2]);
}

#[test]
fn tainted_stock_is_ignored_when_the_policy_forbids_it() {
    let s = choose_outfit(&[], &[tainted(shirt(2, Quality::Normal))], &Policy::soldier());
    assert!(s.is_empty());
}

#[test]
fn a_worn_tainted_piece_is_stripped_by_a_policy_that_forbids_taint() {
    let worn = vec![tainted(shirt(1, Quality::Good))];
    let s = choose_outfit(&worn, &[], &Policy::soldier());
    assert_eq!(s, vec![Swap::Strip { item: 1 }]);
}

#[test]
fn better_quality_replaces_worn_and_the_old_comes_off() {
    let worn = vec![shirt(1, Quality::Poor)];
    let stock = vec![shirt(2, Quality::Excellent)];
    assert_eq!(choose_outfit(&worn, &stock, &Policy::anything()), vec![Swap::Equip { item: 2, replaces: vec![1] }]);
}

#[test]
fn equal_or_worse_does_not_swap() {
    let worn = vec![shirt(1, Quality::Good)];
    assert!(choose_outfit(&worn, &[shirt(2, Quality::Good), shirt(3, Quality::Poor)], &Policy::anything()).is_empty());
}

#[test]
fn a_worn_out_piece_is_replaced_by_a_sound_one_of_the_same_quality() {
    let mut old = shirt(1, Quality::Normal);
    old.hp = 1.0;
    let s = choose_outfit(&[old], &[shirt(2, Quality::Normal)], &Policy::anything());
    assert_eq!(s, vec![Swap::Equip { item: 2, replaces: vec![1] }]);
}

#[test]
fn a_replacement_must_cover_everything_the_old_piece_did() {
    // Wearing a duster (torso, arms, legs); a better jacket covers less and must not replace it.
    let worn = vec![g(1, GarmentKind::Duster, Material::Cloth, Quality::Poor)];
    let stock = vec![g(2, GarmentKind::Jacket, Material::Cloth, Quality::Legendary)];
    assert!(choose_outfit(&worn, &stock, &Policy::anything()).is_empty());
    // A better duster does replace it.
    let stock = vec![g(3, GarmentKind::Duster, Material::Cloth, Quality::Good)];
    assert_eq!(choose_outfit(&worn, &stock, &Policy::anything()), vec![Swap::Equip { item: 3, replaces: vec![1] }]);
}

#[test]
fn a_wider_piece_replaces_the_narrower_pieces_it_covers() {
    // Parka covers torso, arms, legs: it can replace a jacket alone (outer layer).
    let worn = vec![g(1, GarmentKind::Jacket, Material::Cloth, Quality::Poor)];
    let stock = vec![g(2, GarmentKind::Parka, Material::Leather, Quality::Excellent)];
    assert_eq!(choose_outfit(&worn, &stock, &Policy::anything()), vec![Swap::Equip { item: 2, replaces: vec![1] }]);
}

#[test]
fn the_same_stock_piece_is_never_used_twice() {
    let stock = vec![shirt(1, Quality::Good)];
    let s = choose_outfit(&[], &stock, &Policy::anything());
    assert_eq!(s.len(), 1);
}

#[test]
fn swaps_only_name_known_garments() {
    let worn = vec![shirt(1, Quality::Poor), tainted(g(2, GarmentKind::Hat, Material::Cloth, Quality::Normal))];
    let stock = vec![shirt(3, Quality::Good), g(4, GarmentKind::Hat, Material::Wool, Quality::Poor)];
    for s in choose_outfit(&worn, &stock, &Policy::anything()) {
        match s {
            Swap::Equip { item, replaces } => {
                assert!(stock.iter().any(|x| x.id == item));
                assert!(replaces.iter().all(|r| worn.iter().any(|x| x.id == *r)));
            }
            Swap::Strip { item } => assert!(worn.iter().any(|x| x.id == item)),
        }
    }
}

#[test]
fn worker_policy_skips_heavy_coats() {
    let p = Policy::worker();
    let stock = vec![g(1, GarmentKind::Duster, Material::Cloth, Quality::Legendary), g(2, GarmentKind::Jacket, Material::Cloth, Quality::Normal)];
    assert_eq!(equips(&choose_outfit(&[], &stock, &p)), vec![2]);
}

#[test]
fn soldier_policy_prefers_leather_and_refuses_poor_quality() {
    let p = Policy::soldier();
    let stock = vec![shirt(1, Quality::Normal), g(2, GarmentKind::Shirt, Material::Leather, Quality::Normal), shirt(3, Quality::Awful), shirt(4, Quality::Poor)];
    assert_eq!(equips(&choose_outfit(&[], &stock, &p)), vec![2]);
    assert!(choose_outfit(&[], &[shirt(3, Quality::Awful)], &p).is_empty(), "below the minimum quality");
}

#[test]
fn soldier_wears_no_hat_only_a_cap() {
    let stock = vec![g(1, GarmentKind::Hat, Material::Cloth, Quality::Normal), g(2, GarmentKind::Cap, Material::Cloth, Quality::Normal)];
    assert_eq!(equips(&choose_outfit(&[], &stock, &Policy::soldier())), vec![2]);
}

#[test]
fn anything_policy_allows_every_kind() {
    let p = Policy::anything();
    for k in GarmentKind::ALL {
        assert!(p.allows(&g(1, k, Material::Cloth, Quality::Awful)), "{k:?}");
    }
}

#[test]
fn custom_policy_limits_kind_quality_and_taint() {
    let p = Policy::custom(vec![GarmentKind::Trousers], Quality::Good, false);
    assert!(!p.allows(&shirt(1, Quality::Legendary)));
    assert!(!p.allows(&g(2, GarmentKind::Trousers, Material::Cloth, Quality::Normal)));
    assert!(!p.allows(&tainted(g(3, GarmentKind::Trousers, Material::Cloth, Quality::Good))));
    assert!(p.allows(&g(4, GarmentKind::Trousers, Material::Cloth, Quality::Good)));
}

#[test]
fn a_policy_switch_strips_what_is_no_longer_allowed() {
    let worn = vec![shirt(1, Quality::Normal), g(2, GarmentKind::Parka, Material::Wool, Quality::Normal)];
    let s = choose_outfit(&worn, &[], &Policy::worker());
    assert_eq!(s, vec![Swap::Strip { item: 2 }]);
}

#[test]
fn choice_is_deterministic_for_ties() {
    let stock = vec![shirt(7, Quality::Normal), shirt(5, Quality::Normal), shirt(6, Quality::Normal)];
    assert_eq!(equips(&choose_outfit(&[], &stock, &Policy::anything())), vec![5]);
}

#[test]
fn craft_quality_rises_with_skill() {
    let mid = 50; // no nudge
    assert_eq!(craft_quality(0, mid), Quality::Poor);
    assert_eq!(craft_quality(5, mid), Quality::Normal);
    assert_eq!(craft_quality(10, mid), Quality::Good);
    assert_eq!(craft_quality(15, mid), Quality::Excellent);
    assert_eq!(craft_quality(20, mid), Quality::Masterwork);
    let mut last = Quality::Awful;
    for s in 0..=20 {
        let q = craft_quality(s, mid);
        assert!(q >= last);
        last = q;
    }
}

#[test]
fn craft_roll_nudges_quality_and_masterwork_needs_skill() {
    assert_eq!(craft_quality(0, 0), Quality::Awful, "a bad roll at skill 0");
    assert_eq!(craft_quality(5, 90), Quality::Good);
    assert_eq!(craft_quality(5, 99), Quality::Excellent);
    // Skill 9: a lucky roll still cannot pass excellent; skill 14 not past masterwork.
    assert!(craft_quality(9, 99) <= Quality::Excellent);
    assert!(craft_quality(14, 99) <= Quality::Masterwork);
    assert_eq!(craft_quality(20, 99), Quality::Legendary);
    assert_eq!(craft_quality(15, 99), Quality::Legendary);
    assert!(craft_quality(99, 99) <= Quality::Legendary, "skill is clamped");
}

#[test]
fn every_kind_in_every_material_has_one_tailor_recipe() {
    let r = tailor_recipes();
    assert_eq!(r.len(), GarmentKind::ALL.len() * Material::ALL.len());
    for k in GarmentKind::ALL {
        for m in Material::ALL {
            let n = r.iter().filter(|x| x.output == k.item_id(m)).count();
            assert_eq!(n, 1, "{k:?} {m:?}");
        }
    }
}

#[test]
fn recipes_use_string_wool_and_leather_and_are_valid() {
    for x in tailor_recipes() {
        assert_eq!((x.inputs.len(), x.count), (1, 1));
        assert!(x.inputs[0].1 > 0);
        let (_, m) = parse_item_id(&x.output).expect("a garment id");
        let want = match m {
            Material::Cloth => "minecraft:string",
            Material::Wool => "minecraft:white_wool",
            Material::Leather => "minecraft:leather",
        };
        assert_eq!(x.inputs[0].0, want);
    }
    // Bigger garments cost more.
    let cost = |k: GarmentKind| tailor_recipes().iter().find(|r: &&Recipe| r.output == k.item_id(Material::Leather)).unwrap().inputs[0].1;
    assert!(cost(GarmentKind::Parka) > cost(GarmentKind::Hat));
    assert!(cost(GarmentKind::Parka) > cost(GarmentKind::Trousers));
}

#[test]
fn garments_survive_a_save() {
    let mut x = g(9, GarmentKind::Parka, Material::Wool, Quality::Masterwork);
    x.tainted = true;
    x.hp = 12.5;
    let back: Garment = serde_json::from_str(&serde_json::to_string(&x).unwrap()).unwrap();
    assert_eq!(back, x);
    let p = Policy::soldier();
    let pb: Policy = serde_json::from_str(&serde_json::to_string(&p).unwrap()).unwrap();
    assert_eq!(pb, p);
}
