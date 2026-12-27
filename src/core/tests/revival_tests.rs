//! Unit tests for issue #84: revival serum, corpse snapshots, decay-scaled side effects,
//! exotic trader stock, late-tech research/config gates, and save compatibility.

use super::*;
use crate::core::body::{Damage, Kind, Rest, Rng, Side, State};
use crate::core::body_sheet;
use crate::core::camp::{Camp, decode, encode};
use crate::core::corpses;
use crate::core::people::Trait;
use crate::core::revival::{
    self, BACK_FROM_THE_DEAD, REVIVED_LOVED_ONE, RevivalSideEffect, ReviveError, SERUM_ITEM,
    SideEffectKind, SynthesisRefusal,
};
use crate::core::rules::Rules;
use crate::core::screens::{self, Click, Live, Screen};
use crate::core::traders;
use crate::core::ui::paper::Row;
use crate::core::ui::view::{Body, Txt};

#[test]
fn revival_mark_click_checks_permission_identity_and_live_marker() {
    use crate::core::permissions::{Action, Rank};
    let mut world = Mock::default();
    let mut camp = camp_with(1, &mut world);
    let owner = camp.owner;
    let friend = owner + 1;
    camp.permissions.set_rank(friend, Rank::Friend);
    let id = camp.died(camp.colonists[0].id, "fall", [3, 64, 3], 100).unwrap();
    camp.corpses[0].placed = true;
    let pos = camp.corpses[0].pos;
    world.blocks.insert(pos, BlockView::Block { id: corpses::BLOCK.into(), mature: false });
    stock_serum(&mut camp, &mut world, 1);
    assert_eq!(screens::click_needs(&Click::RevivalMark { corpse: id, pos, mark: true }), Some(Action::ManageHuts));
    assert!(!screens::set_revival_mark(&mut camp, friend, id, pos, true, &world));
    assert!(!screens::set_revival_mark(&mut camp, owner, id + 1, pos, true, &world));
    assert!(!screens::set_revival_mark(&mut camp, owner, id, [4, 64, 3], true, &world));
    assert!(screens::set_revival_mark(&mut camp, owner, id, pos, true, &world));
    world.blocks.remove(&pos);
    assert!(!screens::set_revival_mark(&mut camp, owner, id, pos, false, &world));
    assert_eq!(camp.revival_marks, vec![id]);
    world.blocks.insert(pos, BlockView::Block { id: corpses::BLOCK.into(), mature: false });
    camp.corpses[0].rot = 2.0;
    assert!(!screens::set_revival_mark(&mut camp, owner, id, pos, false, &world));
    camp.corpses[0].rot = 0.0;
    assert!(screens::set_revival_mark(&mut camp, owner, id, pos, false, &world));
    assert!(camp.revival_marks.is_empty());
}

#[test]
fn corpse_and_memorial_pages_target_the_matching_remains() {
    use crate::core::ui;
    let mut world = Mock::default();
    let mut camp = camp_with(2, &mut world);
    let first = camp.died(camp.colonists[0].id, "fall", [3, 64, 3], 100).unwrap();
    let second = camp.died(camp.colonists[0].id, "fall", [4, 64, 3], 101).unwrap();
    for corpse in &mut camp.corpses { corpse.placed = true; }
    let target = Click::RevivalMark { corpse: first, pos: [3, 64, 3], mark: true };
    let other = Click::RevivalMark { corpse: second, pos: [4, 64, 3], mark: true };
    let corpse = ui::build::view(&camp, Screen::Corpse(first), camp.owner, &Live::default(), 0).unwrap().1;
    assert!(corpse.offers(&target));
    assert!(!corpse.offers(&other));
    let memorials = ui::build::view(&camp, Screen::Memorials, camp.owner, &Live::default(), 0).unwrap().1;
    assert!(memorials.offers(&target));
    assert!(memorials.offers(&other));
    camp.revival_marks.push(first);
    let corpse = ui::build::view(&camp, Screen::Corpse(first), camp.owner, &Live::default(), 0).unwrap().1;
    assert!(corpse.offers(&Click::RevivalMark { corpse: first, pos: [3, 64, 3], mark: false }));
    camp.corpses[0].rot = 2.0;
    let (_, tip, enabled) = revival_row(&camp, Screen::Memorials, camp.owner, &Live::default(), first);
    assert!(!enabled);
    assert_eq!(tip, Some(Txt::from(ReviveError::Dessicated.line())));
}

#[test]
fn graveyard_page_targets_the_exact_corpse_and_updates_its_action() {
    use crate::core::camp::Workplace;
    use crate::core::ui;
    let mut world = Mock::default();
    let mut camp = camp_with(2, &mut world);
    let first = camp.died(camp.colonists[0].id, "fall", [3, 64, 3], 100).unwrap();
    let second = camp.died(camp.colonists[0].id, "fall", [4, 64, 3], 101).unwrap();
    for corpse in &mut camp.corpses { corpse.placed = true; }
    camp.workplaces.push(Workplace { id: 40, work: Work::Clean, tier: 1, origin: [2, 64, 12], rot: 0, station: [2, 64, 12], upgrading: None, style: None, building: "graveyard".into() });
    let screen = Screen::Hut(40);
    let targets = ui::build::view(&camp, screen, camp.owner, &Live::default(), 0).unwrap().1;
    assert!(targets.offers(&Click::RevivalMark { corpse: first, pos: [3, 64, 3], mark: true }));
    assert!(targets.offers(&Click::RevivalMark { corpse: second, pos: [4, 64, 3], mark: true }));
    camp.revival_marks.push(first);
    let targets = ui::build::view(&camp, screen, camp.owner, &Live::default(), 0).unwrap().1;
    assert!(targets.offers(&Click::RevivalMark { corpse: first, pos: [3, 64, 3], mark: false }));
    assert!(targets.offers(&Click::RevivalMark { corpse: second, pos: [4, 64, 3], mark: true }));
}

#[test]
fn fresh_corpse_revives_with_skills_traits_and_bonds_intact() {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    let ada_id = camp.colonists[0].id;
    let bram_id = camp.colonists[1].id;
    camp.colonists[0].name = "Ada".into();
    camp.colonists[0].xp.0[Work::Smith as usize] = 450;
    camp.colonists[0].traits = vec![Trait::Tough, Trait::Optimist];
    camp.colonists[0].bonds.colonists.insert(bram_id.0, 55);
    camp.colonists[1].bonds.colonists.insert(ada_id.0, 60);
    // Keep side effects disabled here to deterministically assert clean restoration.
    camp.rt.rules.revival_side_effects = false;

    let corpse_id = camp.died(ada_id, "stab", [2, 64, 2], 1_000).expect("corpse recorded");
    assert_eq!(camp.colonists.len(), 1);
    assert!(!camp.colonists[0].bonds.colonists.contains_key(&ada_id.0));

    // Place the corpse block in the mock world.
    camp.corpses[0].placed = true;
    m.blocks.insert(camp.corpses[0].pos, BlockView::Block { id: corpses::BLOCK.into(), mature: false });

    let out = camp.revive_corpse(corpse_id, 0xFACE_0001, 1_500, &mut m).expect("revived");
    assert_eq!(out.id, ada_id);
    assert_eq!(out.name, "Ada");
    assert_eq!(out.side_effect, None);
    assert!(camp.corpses.is_empty(), "corpse record removed on revival");
    assert_eq!(m.block(out.pos), BlockView::Air, "corpse marker block cleared");

    let ada = camp.colonists.iter().find(|c| c.id == ada_id).expect("Ada restored");
    assert_eq!(ada.uuid, 0xFACE_0001);
    assert_eq!(ada.xp.0[Work::Smith as usize], 450);
    assert_eq!(ada.traits, vec![Trait::Tough, Trait::Optimist]);
    assert_eq!(ada.bonds.colonists.get(&bram_id.0), Some(&55));
    assert!(ada.thoughts.list.iter().any(|t| t.key == BACK_FROM_THE_DEAD.key));
    // Their memory says what happened, not that a traveller was welcomed in.
    let newest = ada.memory.recent.back().map(|e| e.kind.describe().to_english());
    assert_eq!(newest.as_deref(), Some("was brought back from the dead"));

    let bram = camp.colonists.iter().find(|c| c.id == bram_id).expect("Bram present");
    assert_eq!(bram.bonds.colonists.get(&ada_id.0), Some(&60));
    assert!(bram.thoughts.list.iter().any(|t| t.key == REVIVED_LOVED_ONE.key));

    assert_eq!(camp.memorials.last().and_then(|m| m.revived), Some(1_500));
}

#[test]
fn a_newcomer_does_not_take_the_name_of_someone_who_can_be_revived() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.colonists[0].name = "Aldric".into();
    let id = camp.colonists[0].id;
    camp.died(id, "stab", [2, 64, 2], 1_000).expect("corpse recorded");
    let names = ["Aldric", "Bram"];
    assert_eq!(crate::core::captivity::pick_recruit_name(&camp, &names), "Bram");
    assert_eq!(traders::pick_name(&camp, 0), "Brenna");

    // Laid to rest, it can still be dug up and revived.
    let body = Box::new(camp.corpses.remove(0));
    camp.burials.push(corpses::Burial { name: "Aldric".into(), grave: [2, 64, 2], died: 1_000, buried: 1_100, hut: None, body: Some(body) });
    assert_eq!(crate::core::captivity::pick_recruit_name(&camp, &names), "Bram");

    // Dried out, nobody can be brought back and the name is free.
    camp.burials[0].body.as_mut().unwrap().advance(1.0, 24_000 * 6);
    assert_eq!(crate::core::captivity::pick_recruit_name(&camp, &names), "Aldric");
    assert_eq!(traders::pick_name(&camp, 0), "Aldric");
}

/// One line per path that names a newcomer, against one line per place a revivable body can be.
#[test]
fn no_path_gives_a_newcomer_the_name_of_someone_who_can_be_revived() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.colonists[0].name = "Aldric".into();
    let id = camp.colonists[0].id;
    camp.died(id, "stab", [2, 64, 2], 1_000).expect("corpse recorded");
    let body = camp.corpses.remove(0);

    type Put = fn(&mut Camp, corpses::Corpse);
    let holders: [(&str, Put); 4] = [
        ("lying", |camp, body| camp.corpses.push(body)),
        ("buried", |camp, body| camp.burials.push(corpses::Burial { name: "Aldric".into(), grave: [2, 64, 2], died: 1_000, buried: 1_100, hut: None, body: Some(Box::new(body)) })),
        ("bagged", |camp, corpse| camp.bagged.push(crate::core::net_cells::Bagged { token: 1, corpse, seen: 0 })),
        ("risen", |camp, corpse| camp.risen.push(crate::core::mobs::risen::RisenRecord { camp_owner: camp.owner, entity: 9, corpse, phase: Default::default() })),
    ];
    for (holder, put) in holders {
        camp.corpses.clear();
        camp.burials.clear();
        camp.bagged.clear();
        camp.risen.clear();
        put(&mut camp, body.clone());
        // Births, quests, rumours, the crypt, events, traders and their escorts.
        assert_eq!(traders::pick_name(&camp, 0), "Brenna", "pick_name, {holder}");
        // `/foundry recruit`.
        assert_eq!(crate::core::captivity::pick_recruit_name(&camp, &["Aldric", "Bram"]), "Bram", "recruit, {holder}");
        // The traveller.
        assert_eq!(camp.free_name(&["Aldric", "Bram"], 0), Some("Bram"), "traveller, {holder}");
        // A villager who settles, named before the colony was known.
        camp.trade.guests.clear();
        let mut strays = vec![crate::core::strays::Stray { uuid: 77, name: "Aldric".into(), what: crate::core::strays::StrayKind::Settler { skill: Work::Farm, level: 2 }, dimension: crate::core::strays::OVERWORLD.into(), named: false }];
        let at = camp.center.map(f64::from);
        m.guests.insert(77, at);
        assert_eq!(crate::core::strays::adopt(&mut strays, std::slice::from_mut(&mut camp), &mut m, 2_000), 1, "settler, {holder}");
        assert_ne!(camp.trade.guests[0].name, "Aldric", "settler, {holder}");
        // The same villager with a name a player gave it keeps that name, taken or not.
        camp.trade.guests.clear();
        let mut strays = vec![crate::core::strays::Stray { uuid: 78, name: "Aldric".into(), what: crate::core::strays::StrayKind::Settler { skill: Work::Farm, level: 2 }, dimension: crate::core::strays::OVERWORLD.into(), named: true }];
        m.guests.insert(78, at);
        assert_eq!(crate::core::strays::adopt(&mut strays, std::slice::from_mut(&mut camp), &mut m, 2_100), 1, "named settler, {holder}");
        assert_eq!(camp.trade.guests[0].name, "Aldric", "named settler, {holder}");
    }
}

#[test]
fn a_revived_colonist_can_die_again() {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    camp.rt.rules.revival_side_effects = false;
    let id = camp.colonists[0].id;
    let at = |camp: &Camp| camp.colonists.iter().position(|c| c.id == id).unwrap();

    let i = at(&camp);
    camp.colonists[i].body.slay();
    camp.sync_body(i, &mut m, 1_000);
    assert!(camp.rt.body_dead.contains(&id), "the first death is on its way");
    let corpse_id = camp.died(id, "stab", [2, 64, 2], 1_000).expect("corpse recorded");
    camp.revive_corpse(corpse_id, 0xFACE_0002, 1_500, &mut m).expect("revived");
    assert!(!camp.rt.body_dead.contains(&id), "a living colonist is not marked dead");

    let i = at(&camp);
    camp.colonists[i].body.slay();
    camp.sync_body(i, &mut m, 2_000);
    assert!(camp.rt.body_dead.contains(&id), "the second death goes through as the first did");
}

#[test]
fn deep_chest_serum_loot_is_rare_table_specific_and_switchable() {
    let enabled = Rules::default().revival_serum_loot;
    for table in revival::DEEP_CHEST_LOOT_TABLES {
        let mut rng = Rng::new(0);
        assert!((0..10_000).any(|_| revival::roll_deep_chest_serum(table, enabled, &mut rng)), "{table}");
    }
    let mut rng = Rng::new(0);
    assert!(!revival::roll_deep_chest_serum("minecraft:chests/simple_dungeon", enabled, &mut rng));
    assert!(!revival::roll_deep_chest_serum("minecraft:chests/ancient_city", false, &mut rng));
}

#[test]
fn dessicated_corpse_refuses_serum_and_consumes_nothing() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let ada_id = camp.colonists[0].id;
    let corpse_id = camp.died(ada_id, "fall", [1, 64, 1], 100).expect("corpse recorded");
    camp.corpses[0].placed = true;
    let pos = camp.corpses[0].pos;
    m.blocks.insert(pos, BlockView::Block { id: corpses::BLOCK.into(), mature: false });

    // Advance rot past 2.0 (dessicated): snapshot is stripped and revival is refused.
    camp.corpses[0].advance(1.0, 24_000 * 6);
    assert!(camp.corpses[0].rot >= 2.0);
    assert!(camp.corpses[0].snapshot.is_none(), "snapshot stripped when dessicated");

    let err = camp.revive_corpse(corpse_id, 0xBEEF, 200_000, &mut m).unwrap_err();
    assert_eq!(err, ReviveError::Dessicated);
    assert_eq!(camp.corpses.len(), 1, "corpse stays on refusal");
    assert_eq!(m.block(pos).id(), Some(corpses::BLOCK));
    assert!(camp.colonists.is_empty());
}

#[test]
fn revival_heals_lethal_wound_and_applies_revival_sickness() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.rt.rules.revival_side_effects = false;
    let ada_id = camp.colonists[0].id;

    // Destroy heart (vital) and left arm (non-vital limb) before death.
    let heart = camp.colonists[0].body.find(Kind::Heart, Side::Center).unwrap();
    let arm = camp.colonists[0].body.find(Kind::Arm, Side::Left).unwrap();
    camp.colonists[0].body.parts[arm].state = State::Missing;
    let blow = camp.colonists[0].body.hurt(heart, 100.0, Damage::Stab);
    assert!(blow.death.is_some());
    assert!(camp.colonists[0].body.is_dead());

    let corpse_id = camp.died(ada_id, "heart", [0, 64, 0], 500).expect("corpse");
    let out = camp.revive_corpse(corpse_id, 0x1234, 600, &mut m).expect("revived");
    assert_eq!(out.id, ada_id);

    let ada = &mut camp.colonists[0];
    assert!(!ada.body.is_dead(), "lethal wound healed");
    assert_eq!(ada.body.parts[heart].state, State::Natural, "vital heart regenerated");
    assert_eq!(ada.body.parts[arm].state, State::Missing, "missing non-vital arm stays missing");
    assert!((ada.body.blood - revival::RECOVERY_BLOOD).abs() < 1e-4);
    assert!(ada.body.revival_sickness.is_some(), "revival sickness applied");

    // Initially downed/weak from revival sickness, recovers after ~2.5 game days.
    let initial_caps = ada.body.capacities();
    assert!(initial_caps.consciousness < crate::core::body::DOWNED_BELOW);
    let mut rng = Rng::new(7);
    ada.body.tick(&mut rng, revival::SICKNESS_HOURS + 1.0, Rest::Bed);
    assert!(ada.body.revival_sickness.is_none(), "sickness clears after 2.5 days");
    assert!(ada.body.capacities().consciousness > 0.9);
}

#[test]
fn decay_raises_side_effect_probability_monotonically() {
    let samples = [0.0_f32, 0.05, 0.14, 0.15, 0.4, 0.8, 0.99, 1.0, 1.3, 1.6, 1.99];
    for pair in samples.windows(2) {
        let a = revival::side_effect_chance(pair[0]);
        let b = revival::side_effect_chance(pair[1]);
        assert!(b > a, "expected chance({})={} > chance({})={}", pair[1], b, pair[0], a);
    }
    assert!(revival::side_effect_chance(0.0) <= 0.03);
    assert!(revival::side_effect_chance(1.0) >= 0.24 && revival::side_effect_chance(1.0) <= 0.26);
    assert!(revival::side_effect_chance(1.99) >= 0.79);

    // Monte Carlo sanity: rotting corpses roll far more side effects than very fresh ones.
    let mut rng_fresh = Rng::new(42);
    let mut rng_rotting = Rng::new(42);
    let fresh_hits = (0..1000).filter(|_| revival::roll_side_effect(0.05, &mut rng_fresh).is_some()).count();
    let rotting_hits = (0..1000).filter(|_| revival::roll_side_effect(1.8, &mut rng_rotting).is_some()).count();
    assert!(fresh_hits < 60, "fresh hits too high: {fresh_hits}");
    assert!(rotting_hits > 600, "rotting hits too low: {rotting_hits}");
}

#[test]
fn exotic_trader_stocks_revival_serum_rarely_at_high_price() {
    let mut exotic_with_serum = 0usize;
    let total = 240u64;
    for seed in 1..=total {
        let offers = traders::make_offers(traders::Kind::Exotic, seed);
        let serums: Vec<_> = offers.iter().filter(|o| o.item == SERUM_ITEM).collect();
        assert!(serums.len() <= 1, "at most 1 revival serum per exotic caravan");
        if let Some(o) = serums.first() {
            assert_eq!(o.lot, 1);
            assert_eq!(o.left, 1);
            exotic_with_serum += 1;
        }
        // Non-exotic caravans never stock revival serum.
        for kind in [traders::Kind::Bulk, traders::Kind::Combat, traders::Kind::Slaver] {
            let other = traders::make_offers(kind, seed);
            assert!(!other.iter().any(|o| o.item == SERUM_ITEM));
        }
    }
    assert!(exotic_with_serum > 0, "exotic trader should occasionally stock revival serum");
    assert!(exotic_with_serum < 60, "revival serum should be very rare (got {exotic_with_serum}/{total})");

    let price = traders::buy_price(SERUM_ITEM, 1, 1).expect("serum has a buy price");
    let relic_price = traders::buy_price(traders::RELIC_PARTS[0], 1, 1).expect("relic has a buy price");
    assert_eq!(price, 1400, "serum price in silver");
    assert!(price > relic_price, "revival serum ({price}) must cost more than a relic part ({relic_price})");
}

#[test]
fn revival_serum_not_craftable_early_and_respects_config_gate() {
    let mut camp = Camp::new(1, "Ashford", [0, 64, 0]);
    let mut rules = Rules::default();
    assert!(!rules.revival_serum_craftable, "disabled by default");
    assert_eq!(revival::can_synthesize(&camp, &rules), Err(SynthesisRefusal::Disabled));

    // Even when the config toggle is enabled, early colonies without end-of-tree research are refused.
    rules.revival_serum_craftable = true;
    assert_eq!(revival::can_synthesize(&camp, &rules), Err(SynthesisRefusal::NeedsResearch(revival::RESEARCH)));

    // Verify research node sits at the end of the tree under foundry/relic at University level 5.
    let node = crate::core::research_tree::tree().node(revival::RESEARCH).expect("revival_serum research node");
    assert_eq!(node.parent.as_deref(), Some("foundry/relic"));
    assert!(node.building_reqs.iter().any(|b| b.buildings.iter().any(|n| n == "university") && b.level == 5));

    // Granting the end-of-tree research unlocks synthesis when the rule is enabled.
    camp.research.done.insert(revival::RESEARCH.to_owned());
    assert_eq!(revival::can_synthesize(&camp, &rules), Ok(()));
}

#[test]
fn old_save_without_corpse_snapshot_loads_cleanly() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let ada_id = camp.colonists[0].id;
    let corpse_id = camp.died(ada_id, "fall", [3, 64, 3], 100).expect("corpse");
    let raw = encode(&camp);

    // Strip snapshot from corpse JSON and revival fields from body/memorial to simulate an older save.
    let mut val: serde_json::Value = serde_json::from_str(&raw).unwrap();
    for c in val["corpses"].as_array_mut().unwrap() {
        c.as_object_mut().unwrap().remove("snapshot");
    }
    for mem in val["memorials"].as_array_mut().unwrap() {
        mem.as_object_mut().unwrap().remove("revived");
    }
    let legacy = serde_json::to_string(&val).unwrap();
    let mut loaded = decode(&legacy).expect("old save loads cleanly");
    assert_eq!(loaded.corpses.len(), 1);
    assert!(loaded.corpses[0].snapshot.is_none());

    let err = loaded.revive_corpse(corpse_id, 0x9999, 200, &mut m).unwrap_err();
    assert_eq!(err, ReviveError::NoSnapshot);
    assert_eq!(err.line().to_english(), "These remains cannot be revived.");
}

#[test]
fn side_effects_affect_capacities_psychosis_progresses_and_sheet_displays_them() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let base_caps = camp.colonists[0].body.capacities();

    camp.colonists[0].body.revival_sickness = Some(revival::RevivalSickness::new());
    camp.colonists[0].body.revival_effects.push(RevivalSideEffect { kind: SideEffectKind::Blindness, severity: 0.8 });
    camp.colonists[0].body.revival_effects.push(RevivalSideEffect { kind: SideEffectKind::CognitiveImpairment, severity: 0.6 });
    camp.colonists[0].body.revival_effects.push(RevivalSideEffect { kind: SideEffectKind::RevivalPsychosis, severity: 0.2 });

    let impaired = camp.colonists[0].body.capacities();
    assert!(impaired.sight < base_caps.sight * 0.5, "blindness degrades sight");
    assert!(impaired.consciousness < base_caps.consciousness, "cognitive impairment + sickness reduce consciousness");
    assert!(camp.colonists[0].body.learning_mult() < 1.0, "cognitive impairment lowers learning rate");

    let lines: Vec<String> = body_sheet::lines(&camp, &camp.colonists[0]).iter().map(|l| l.to_english()).collect();
    assert!(lines.iter().any(|l| l.contains("Revival sickness")), "body sheet shows sickness: {lines:?}");
    assert!(lines.iter().any(|l| l.contains("Revival blindness")), "body sheet shows blindness: {lines:?}");
    assert!(lines.iter().any(|l| l.contains("Cognitive impairment")), "body sheet shows cognitive impairment: {lines:?}");
    assert!(lines.iter().any(|l| l.contains("Revival psychosis")), "body sheet shows psychosis: {lines:?}");

    // Untreated revival psychosis progresses over several days and eventually kills.
    let mut rng = Rng::new(99);
    camp.colonists[0].body.tick(&mut rng, revival::PSYCHOSIS_DAYS_TO_FATAL * 24.0, Rest::Active);
    assert!(camp.colonists[0].body.is_dead(), "untreated revival psychosis reaches fatal severity");
}

#[test]
fn doctor_revival_contract_requires_mark_research_serum_and_intact_placed_corpse() {
    let mut world = Mock::default();
    let mut camp = camp_with(1, &mut world);
    let colonist = camp.colonists[0].id;
    let id = camp.died(colonist, "fall", [3, 64, 3], 100).unwrap();
    camp.corpses[0].placed = true;
    let pos = camp.corpses[0].pos;
    world.blocks.insert(pos, BlockView::Block { id: corpses::BLOCK.into(), mature: false });
    assert!(camp.revival_job(id, true, 1, &world).is_none());
    camp.research.done.insert(revival::RESEARCH.to_owned());
    assert!(camp.revival_job(id, false, 1, &world).is_none());
    assert!(camp.revival_job(id, true, 0, &world).is_none());
    assert_eq!(camp.revival_job(id, true, 1, &world), Some(crate::core::jobs::JobKey::Revive { corpse: id }));
    assert_eq!(crate::core::jobs::JobKey::Revive { corpse: id }.work(), Work::Doctor);
    let key = crate::core::jobs::JobKey::Revive { corpse: id };
    assert_eq!(serde_json::from_str::<crate::core::jobs::JobKey>(&serde_json::to_string(&key).unwrap()).unwrap(), key);
    camp.corpses[0].human = false;
    assert!(camp.revival_job(id, true, 1, &world).is_none());
    camp.corpses[0].human = true;
    camp.corpses[0].rot = 2.0;
    assert!(camp.revival_job(id, true, 1, &world).is_none());
    camp.corpses[0].rot = 0.0;
    camp.corpses[0].snapshot = None;
    assert!(camp.revival_job(id, true, 1, &world).is_none());
    assert_eq!(camp.corpses.len(), 1);
}

#[test]
fn doctor_revival_contract_rejects_missing_or_carried_marker() {
    let mut world = Mock::default();
    let mut camp = camp_with(1, &mut world);
    let colonist = camp.colonists[0].id;
    let id = camp.died(colonist, "fall", [3, 64, 3], 100).unwrap();
    camp.research.done.insert(revival::RESEARCH.to_owned());
    assert!(camp.revival_job(id + 1, true, 1, &world).is_none());
    assert!(camp.revival_job(id, true, 1, &world).is_none());
    camp.corpses[0].placed = true;
    let pos = camp.corpses[0].pos;
    world.blocks.insert(pos, BlockView::Block { id: corpses::GRAVE.into(), mature: false });
    assert!(camp.revival_job(id, true, 1, &world).is_none());
    world.blocks.insert(pos, BlockView::Block { id: corpses::BLOCK.into(), mature: false });
    camp.corpses[0].held_by = Some(5);
    assert!(camp.revival_job(id, true, 1, &world).is_none());
}

#[test]
fn revival_marks_survive_saves_and_plan_from_current_stock() {
    let mut world = Mock::default();
    let mut camp = camp_with(1, &mut world);
    let id = camp.died(camp.colonists[0].id, "fall", [3, 64, 3], 100).unwrap();
    camp.corpses[0].placed = true;
    let pos = camp.corpses[0].pos;
    world.blocks.insert(pos, BlockView::Block { id: corpses::BLOCK.into(), mature: false });
    assert!(!camp.mark_for_revival(id + 1, &world));
    assert!(camp.mark_for_revival(id, &world));
    assert!(camp.mark_for_revival(id, &world));
    let mut camp = decode(&encode(&camp)).unwrap();
    assert_eq!(camp.revival_marks, vec![id]);
    camp.research.done.insert(revival::RESEARCH.to_owned());
    let stock = [0, 64, 0];
    camp.rt.stockpiles.push(stock);
    world.containers.insert(stock, [(SERUM_ITEM.to_owned(), 1)].into_iter().collect());
    let mut board = Vec::new();
    camp.plan_revivals(&world, &mut board);
    camp.plan_revivals(&world, &mut board);
    assert_eq!(board.len(), 1);
    assert_eq!(board[0].at, pos);
    assert_eq!(board[0].key, JobKey::Revive { corpse: id });
    camp.reserve(stock, SERUM_ITEM, 1);
    board.clear();
    camp.plan_revivals(&world, &mut board);
    assert!(board.is_empty());
    assert_eq!(camp.corpses.len(), 1);
    camp.corpses[0].rot = 2.0;
    camp.plan_revivals(&world, &mut board);
    assert!(camp.revival_marks.is_empty());
    assert_eq!(camp.corpses.len(), 1);
}

#[test]
fn doctor_revival_stages_reserved_serum_and_timed_action() {
    use crate::core::jobs::{Action, Detail, Job};
    let mut world = Mock::default();
    let mut camp = camp_with(2, &mut world);
    camp.colonists[0].priorities.set(Work::Doctor, 1);
    let corpse = camp.died(camp.colonists[1].id, "fall", [3, 64, 3], 100).unwrap();
    let pos = camp.corpses[0].pos;
    camp.corpses[0].placed = true;
    world.blocks.insert(pos, BlockView::Block { id: corpses::BLOCK.into(), mature: false });
    camp.research.done.insert(revival::RESEARCH.to_owned());
    assert!(camp.mark_for_revival(corpse, &world));
    let stock = [0, 64, 0];
    camp.rt.stockpiles.push(stock);
    world.containers.insert(stock, [(SERUM_ITEM.to_owned(), 1)].into_iter().collect());
    let job = Job { key: JobKey::Revive { corpse }, at: pos, urgent: false, detail: Detail::Revive };
    let task = camp.stage_job(0, &job, &world, 100).unwrap();
    assert_eq!(task.reserved, vec![(stock, SERUM_ITEM.to_owned(), 1)]);
    assert!(matches!(&task.stages[0].action, Action::Take { item, count: 1, .. } if item == SERUM_ITEM));
    assert!(matches!(task.stages[1].action, Action::Revive { corpse: id, pos: p } if id == corpse && p == pos));
    assert_eq!(task.stages[1].dwell, 100);
    camp.corpses[0].rot = 2.0;
    assert!(camp.stage_job(0, &job, &world, 100).is_err());
    assert_eq!(camp.revival_marks, vec![corpse]);
}

#[test]
fn revival_record_clears_active_doctor_task_and_prevents_duplicate() {
    use crate::core::jobs::{Detail, Job};
    let mut world = Mock::default();
    let mut camp = camp_with(2, &mut world);
    camp.colonists[0].priorities.set(Work::Doctor, 1);
    let corpse = camp.died(camp.colonists[1].id, "fall", [3, 64, 3], 100).unwrap();
    let pos = camp.corpses[0].pos;
    camp.corpses[0].placed = true;
    world.blocks.insert(pos, BlockView::Block { id: corpses::BLOCK.into(), mature: false });
    camp.research.done.insert(revival::RESEARCH.to_owned());
    assert!(camp.mark_for_revival(corpse, &world));
    let stock = [0, 64, 0];
    camp.rt.stockpiles.push(stock);
    world.containers.insert(stock, [(SERUM_ITEM.to_owned(), 1)].into_iter().collect());
    let job = Job { key: JobKey::Revive { corpse }, at: pos, urgent: false, detail: Detail::Revive };
    camp.colonists[0].task = Some(camp.stage_job(0, &job, &world, 100).unwrap());
    assert!(camp.revive_corpse_record(corpse, 0xFACE, 200).is_ok());
    assert!(camp.colonists[0].task.is_none());
    assert!(camp.revival_marks.is_empty());
    assert!(camp.revive_corpse_record(corpse, 0xFADE, 201).is_err());
    assert_eq!(camp.colonists.len(), 2);
}

#[test]
fn unsupported_doctor_backend_preserves_corpse_mark_and_serum() {
    let mut world = Mock::default();
    let mut camp = camp_with(2, &mut world);
    let doctor = camp.colonists[0].id;
    let corpse = camp.died(camp.colonists[1].id, "fall", [3, 64, 3], 100).unwrap();
    let pos = camp.corpses[0].pos;
    camp.revival_marks.push(corpse);
    world.cargo.entry(doctor).or_default().insert(SERUM_ITEM.into(), 1);
    assert!(world.revive_doctor(&mut camp, doctor, corpse, pos, 100).is_err());
    assert_eq!(world.cargo[&doctor].get(SERUM_ITEM), Some(&1));
    assert_eq!(camp.revival_marks, vec![corpse]);
    assert_eq!(camp.corpses[0].id, corpse);
}

#[test]
fn revival_mark_keeps_body_when_marker_is_temporarily_unavailable() {
    let mut world = Mock::default();
    let mut camp = camp_with(1, &mut world);
    let id = camp.died(camp.colonists[0].id, "fall", [3, 64, 3], 100).unwrap();
    camp.corpses[0].placed = true;
    let pos = camp.corpses[0].pos;
    world.blocks.insert(pos, BlockView::Block { id: corpses::BLOCK.into(), mature: false });
    assert!(camp.mark_for_revival(id, &world));
    world.blocks.remove(&pos);
    let mut board = Vec::new();
    camp.plan_revivals(&world, &mut board);
    assert!(board.is_empty());
    assert_eq!(camp.revival_marks, vec![id]);
    assert_eq!(camp.corpses.len(), 1);
    camp.unmark_revival(id);
    assert!(camp.revival_marks.is_empty());
}

const SERUM_STOCK: Pos = [0, 64, 0];

fn stock_serum(camp: &mut Camp, world: &mut Mock, n: u32) {
    if !camp.rt.stockpiles.contains(&SERUM_STOCK) {
        camp.rt.stockpiles.push(SERUM_STOCK);
    }
    world.containers.insert(SERUM_STOCK, [(SERUM_ITEM.to_owned(), n)].into_iter().collect());
}

fn fallen(serum: u32) -> (Camp, Mock, u32, Pos) {
    let mut world = Mock::default();
    let mut camp = camp_with(1, &mut world);
    let id = camp.died(camp.colonists[0].id, "fall", [3, 64, 3], 100).unwrap();
    camp.corpses[0].placed = true;
    let pos = camp.corpses[0].pos;
    world.blocks.insert(pos, BlockView::Block { id: corpses::BLOCK.into(), mature: false });
    stock_serum(&mut camp, &mut world, serum);
    (camp, world, id, pos)
}

fn serum_live(camp: &Camp, world: &Mock) -> Live {
    Live { stock: [(SERUM_ITEM.to_owned(), camp.stock(world, SERUM_ITEM))].into_iter().collect(), ..Default::default() }
}

/// The entry of a corpse: its title and the line below, the button's tooltip and whether it can be pressed.
fn revival_row(camp: &Camp, screen: Screen, viewer: u128, live: &Live, id: u32) -> ([Txt; 2], Option<Txt>, bool) {
    let (view, targets) = crate::core::ui::build::view(camp, screen, viewer, live, 0).unwrap();
    let (Body::Bench(paper) | Body::Hut(paper)) = view.body else { panic!("not a paper window") };
    let is = |c: &Click| matches!(c, Click::RevivalMark { corpse, .. } if *corpse == id);
    let (at, cell, _) = crate::core::ui::paper::placed(&targets.rows).find(|(_, _, c)| is(c)).expect("a revival button");
    match (&paper.rows[at], cell) {
        (Row::Choice { title, sub, options, .. }, Some(k)) => ([title.clone(), sub.clone()], options[k].tip.clone(), options[k].enabled),
        row => panic!("not a button: {row:?}"),
    }
}

#[test]
fn fresh_corpse_with_serum_shows_risk_and_marks() {
    let (mut camp, mut world, id, pos) = fallen(1);
    camp.corpses[0].rot = 0.5;
    let live = serum_live(&camp, &world);
    let pct = (revival::side_effect_chance(0.5) * 100.0).round() as u32;
    for screen in [Screen::Corpse(id), Screen::Memorials] {
        let (about, tip, enabled) = revival_row(&camp, screen, camp.owner, &live, id);
        assert!(enabled);
        assert_eq!(tip, None);
        let name = Txt::lit(camp.corpses[0].name.clone());
        assert_eq!(about, [name, Txt::Key { key: "ui.foundry_settlements.revival_risk_short".into(), args: vec![Txt::lit(pct.to_string())] }]);
    }
    let owner = camp.owner;
    assert!(screens::set_revival_mark(&mut camp, owner, id, pos, true, &world));
    assert!(!screens::set_revival_mark(&mut camp, owner, id, pos, true, &world));
    assert_eq!(camp.revival_marks, vec![id]);
    stock_serum(&mut camp, &mut world, 0);
    let live = serum_live(&camp, &world);
    let (_, tip, enabled) = revival_row(&camp, Screen::Corpse(id), owner, &live, id);
    assert!(enabled, "cancel stays available without serum");
    assert_eq!(tip, None);
    assert!(screens::set_revival_mark(&mut camp, owner, id, pos, false, &world));
    assert!(camp.revival_marks.is_empty());
}

#[test]
fn missing_or_reserved_serum_disables_and_refuses() {
    for (serum, reserved) in [(0, 0), (1, 1)] {
        let (mut camp, world, id, pos) = fallen(serum);
        camp.reserve(SERUM_STOCK, SERUM_ITEM, reserved);
        let live = serum_live(&camp, &world);
        let (_, tip, enabled) = revival_row(&camp, Screen::Corpse(id), camp.owner, &live, id);
        assert!(!enabled);
        assert_eq!(tip, Some(Txt::key("ui.foundry_settlements.revival_no_serum")));
        let owner = camp.owner;
        assert!(!screens::set_revival_mark(&mut camp, owner, id, pos, true, &world));
        assert!(camp.revival_marks.is_empty());
    }
}

#[test]
fn stale_clicks_after_serum_or_freshness_is_gone_are_refused() {
    let (mut camp, mut world, id, pos) = fallen(1);
    let owner = camp.owner;
    let live = serum_live(&camp, &world);
    assert!(revival_row(&camp, Screen::Corpse(id), owner, &live, id).2);
    stock_serum(&mut camp, &mut world, 0);
    assert!(!screens::set_revival_mark(&mut camp, owner, id, pos, true, &world));
    stock_serum(&mut camp, &mut world, 1);
    camp.corpses[0].rot = 2.0;
    assert!(!screens::set_revival_mark(&mut camp, owner, id, pos, true, &world));
    assert!(camp.revival_marks.is_empty());
    let (_, tip, enabled) = revival_row(&camp, Screen::Corpse(id), owner, &serum_live(&camp, &world), id);
    assert!(!enabled);
    assert_eq!(tip, Some(Txt::from(ReviveError::Dessicated.line())));
}

#[test]
fn missing_rights_is_the_first_refusal() {
    use crate::core::permissions::Rank;
    for (serum, rot) in [(1, 0.0), (0, 0.0), (0, 2.0)] {
        let (mut camp, world, id, pos) = fallen(serum);
        let need = screens::click_needs(&Click::RevivalMark { corpse: id, pos, mark: true }).expect("a right");
        let refused = Txt::Key { key: "ui.foundry_settlements.needs_permission".into(), args: vec![Txt::key(&format!("perm.action.{}", need.key()))] };
        camp.corpses[0].rot = rot;
        let friend = camp.owner + 1;
        camp.permissions.set_rank(friend, Rank::Friend);
        let live = serum_live(&camp, &world);
        let (_, tip, enabled) = revival_row(&camp, Screen::Corpse(id), friend, &live, id);
        assert!(!enabled);
        assert_eq!(tip, Some(refused));
        assert!(!screens::set_revival_mark(&mut camp, friend, id, pos, true, &world));
        assert!(camp.revival_marks.is_empty());
    }
}

#[test]
fn save_without_revival_marks_loads_and_offers_revival() {
    let (camp, world, id, _) = fallen(1);
    let mut val: serde_json::Value = serde_json::from_str(&encode(&camp)).unwrap();
    val.as_object_mut().unwrap().remove("revival_marks");
    let mut loaded = decode(&val.to_string()).expect("old save loads");
    assert!(loaded.revival_marks.is_empty());
    loaded.rt.stockpiles.push(SERUM_STOCK);
    let live = serum_live(&loaded, &world);
    assert!(revival_row(&loaded, Screen::Corpse(id), loaded.owner, &live, id).2);
}

#[test]
fn revival_button_text_is_in_both_languages() {
    for lang in [include_str!("../../../assets/foundry_settlements/lang/en_us.json"), include_str!("../../../assets/foundry_settlements/lang/de_de.json")] {
        let lang: serde_json::Value = serde_json::from_str(lang).unwrap();
        for key in ["ui.foundry_settlements.revival_risk_short", "ui.foundry_settlements.revival_no_serum"] {
            assert!(lang.get(key).is_some(), "{key}");
        }
    }
}

#[test]
fn only_a_dried_out_colonist_shows_the_disabled_button() {
    use crate::core::camp::Workplace;
    let (mut camp, mut world, colonist, _) = fallen(1);
    camp.raider_died("Skarn", None, [4, 64, 3], 101);
    let raider = camp.corpses[1].id;
    let pos = camp.corpses[1].pos;
    for corpse in &mut camp.corpses {
        corpse.placed = true;
        corpse.advance(1.0, 24_000 * 6);
        assert!(corpse.snapshot.is_none() && corpse.rot >= 2.0);
    }
    world.blocks.insert(pos, BlockView::Block { id: corpses::BLOCK.into(), mature: false });
    camp.workplaces.push(Workplace { id: 40, work: Work::Clean, tier: 1, origin: [2, 64, 12], rot: 0, station: [2, 64, 12], upgrading: None, style: None, building: "graveyard".into() });
    let live = serum_live(&camp, &world);
    let owner = camp.owner;
    for screen in [Screen::Corpse(raider), Screen::Hut(40)] {
        let targets = crate::core::ui::build::view(&camp, screen, owner, &live, 0).unwrap().1;
        assert!(!targets.clicks().any(|c| matches!(c, Click::RevivalMark { corpse, .. } if *corpse == raider)), "{screen:?}");
    }
    for screen in [Screen::Corpse(colonist), Screen::Hut(40)] {
        let (_, tip, enabled) = revival_row(&camp, screen, owner, &live, colonist);
        assert!(!enabled);
        assert_eq!(tip, Some(Txt::from(ReviveError::Dessicated.line())));
    }
    assert!(!screens::set_revival_mark(&mut camp, owner, raider, pos, true, &world));
    assert!(camp.revival_marks.is_empty());
}

#[test]
fn the_bench_brews_the_serum_only_with_the_rule_and_the_research() {
    use crate::core::fabrication::{self, Refusal};
    let mut world = Mock::default();
    let mut camp = camp_with(1, &mut world);
    for c in &mut camp.colonists {
        for w in Work::ALL {
            c.priorities.set(w, 0);
        }
        c.priorities.set(Work::Smith, 1);
        c.set_skill(Work::Smith, i64::from(revival::SYNTHESIS_SKILL));
    }
    world.blocks.insert([3, 64, 3], BlockView::Block { id: crate::core::bionics::BENCH.into(), mature: false });
    for (item, n) in revival::SYNTHESIS_INGREDIENTS {
        stock(&mut world, item, *n);
    }
    let index = fabrication::products().position(|p| p.id == SERUM_ITEM).expect("a bench product") as u8;
    let click = Click::Fabricate { def: index };
    let shown = |camp: &Camp| crate::core::ui::build::view(camp, Screen::Bench, camp.owner, &Live::default(), 0).unwrap().1.offers(&click);

    camp.research.grant(revival::RESEARCH);
    assert!(!shown(&camp), "hidden while the rule is off");
    assert_eq!(camp.order_part("revival_serum", 1), Err(Refusal::NotCraftable));
    camp.rt.rules.revival_serum_craftable = true;
    camp.research.done.remove(revival::RESEARCH);
    assert!(shown(&camp));
    assert_eq!(camp.order_part("revival_serum", 1), Err(Refusal::NeedsResearch(revival::RESEARCH)));
    camp.research.grant(revival::RESEARCH);
    camp.order_part("revival_serum", 1).unwrap();

    let mut made = false;
    for _ in 0..40 {
        camp.colonists[0].hunger = crate::core::camp::FULL;
        camp.colonists[0].rest = crate::core::camp::FULL;
        camp.colonists[0].recreation.level = crate::core::recreation::FULL;
        if run(&mut camp, &mut world, 1000, |_, m| in_stock(m, SERUM_ITEM) == 1) {
            made = true;
            break;
        }
    }
    assert!(made, "{} / {:?}", camp.colonists[0].status, world.containers[&STOCK]);
    for (item, _) in revival::SYNTHESIS_INGREDIENTS {
        assert_eq!(total(&world, item), 0, "{item} was used up");
    }
    assert!(camp.fabrication.is_empty());
}

#[test]
fn a_revival_bursts_once_where_the_body_lay_and_a_refused_one_shows_nothing() {
    let (mut camp, mut world, id, pos) = fallen(0);
    assert!(camp.revive_corpse(id + 1, 0xA, 200, &mut world).is_err());
    camp.corpse_pass(&mut world);
    assert!(world.bursts.is_empty(), "a refused revival shows nothing");
    camp.revive_corpse(id, 0xB, 200, &mut world).expect("revived");
    camp.corpse_pass(&mut world);
    camp.corpse_pass(&mut world);
    assert_eq!(world.bursts, vec![pos]);
}

#[test]
fn a_lover_is_cheered_whatever_their_score_and_the_couple_stands_again() {
    use crate::core::kinship::{self, Relation, Tie, TieKind};
    for score in [Some(-40), Some(0), None] {
        let mut world = Mock::default();
        let mut camp = camp_with(3, &mut world);
        camp.kin.clear();
        camp.rt.rules.revival_side_effects = false;
        let (ada, bram, cole) = (camp.colonists[0].id, camp.colonists[1].id, camp.colonists[2].id);
        camp.kin.push(Tie { a: ada, b: bram, kind: TieKind::Lover });
        for other in &mut camp.colonists[1..] {
            other.bonds.colonists.remove(&ada.0);
            if let Some(score) = score {
                other.bonds.colonists.insert(ada.0, score);
            }
        }
        let corpse = camp.died(ada, "fall", [3, 64, 3], 100).unwrap();
        camp.revive_corpse(corpse, 0xC, 200, &mut world).expect("revived");
        let cheered = |id: ColonistId| camp.colonists.iter().find(|c| c.id == id).unwrap().thoughts.list.iter().any(|t| t.key == REVIVED_LOVED_ONE.key);
        assert!(cheered(bram), "the lover, score {score:?}");
        assert!(!cheered(cole), "no friend, score {score:?}");
        assert_eq!(kinship::relation(&camp.kin, ada, bram), Some(Relation::Lover));
    }
}

#[test]
fn a_snapshot_saved_without_a_lover_field_loads() {
    use crate::core::kinship::{Tie, TieKind};
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    camp.kin.clear();
    let (ada, bram) = (camp.colonists[0].id, camp.colonists[1].id);
    camp.kin.push(Tie { a: ada, b: bram, kind: TieKind::Lover });
    camp.died(ada, "fall", [3, 64, 3], 100).unwrap();
    let mut val: serde_json::Value = serde_json::from_str(&encode(&camp)).unwrap();
    let snap = val["corpses"][0]["snapshot"].as_object_mut().expect("snapshot");
    assert!(snap.remove("lover").is_some(), "the lover is saved");
    let loaded = decode(&val.to_string()).expect("old save loads");
    assert_eq!(loaded.corpses[0].snapshot.as_ref().unwrap().lover, None);
}

#[test]
fn a_revived_mind_learns_more_slowly() {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    camp.colonists[1].body.revival_effects.push(RevivalSideEffect { kind: SideEffectKind::CognitiveImpairment, severity: 0.6 });
    for i in 0..2 {
        camp.gain(i, Work::Smith, 1000, 100);
    }
    let healthy = camp.colonists[0].xp.0[Work::Smith.index()];
    let impaired = camp.colonists[1].xp.0[Work::Smith.index()];
    let mult = camp.colonists[1].body.learning_mult();
    assert!(mult < 1.0, "{mult}");
    assert!((impaired as f32 - healthy as f32 * mult).abs() <= 1.0, "{impaired} of {healthy} at {mult}");
}

#[test]
fn a_revived_colonist_who_cannot_stand_is_down_at_the_next_tick() {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    let id = camp.colonists[0].id;
    m.health.insert(id, (20.0, 20.0));
    camp.rt.rules.revival_side_effects = false;
    camp.tick(&mut m);
    for side in [Side::Left, Side::Right] {
        let body = &mut camp.colonists[0].body;
        let at = body.find(Kind::Leg, side).unwrap();
        body.parts[at].state = State::Missing;
    }
    let corpse = camp.died(id, "stab", [2, 64, 2], 1_000).expect("corpse recorded");
    camp.corpses[0].placed = true;
    m.blocks.insert(camp.corpses[0].pos, BlockView::Block { id: corpses::BLOCK.into(), mature: false });
    camp.revive_corpse(corpse, 0xFACE_0003, 1_500, &mut m).expect("revived");
    m.time += 1;
    camp.tick(&mut m);
    assert!(camp.colonist_downed(id), "down at once, not an hour later");
    let revived = camp.colonists.iter().find(|c| c.id == id).unwrap();
    assert!(revived.task.is_none(), "takes no job");
}
