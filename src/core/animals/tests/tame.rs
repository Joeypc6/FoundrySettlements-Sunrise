use crate::core::animals::data::AnimalDef;
use crate::core::animals::tame::{
    self, FOLLOW_START_DIST, FOLLOW_TELEPORT_DIST, FollowStep, REVENGE_MAX_DIST, REVENGE_MIN_DAMAGE, Refusal,
    RevengeStep, TAME_COOLDOWN,
};
use crate::core::animals::{AnimalData, CorpseState, Flags, MasterRef, Order, Owner, Settings};
use crate::core::claims::Claim;
use crate::core::permissions::{Permissions, Rank};

fn claim(owner: u128, center: [i32; 3], perms: Permissions) -> Claim {
    Claim {
        owner,
        perms,
        name: "Ashford".into(),
        hall: Some(center),
        center,
        radius: 4,
        farming: 0,
        ores: 0,
        fully_abandoned: false,
    }
}

#[test]
fn chance_matches_formula_and_clamps_wildness() {
    let p_lvl1_cow = tame::chance(2, 0.0);
    assert!((p_lvl1_cow - 0.20).abs() < 1e-6, "got {p_lvl1_cow}");

    let p_lvl10_spider = tame::chance(20, 0.85);
    assert!((p_lvl10_spider - 0.192).abs() < 1e-6, "got {p_lvl10_spider}");

    let p_default_spider = tame::chance(8, 0.85);
    assert!((p_default_spider - 0.084).abs() < 1e-6, "got {p_default_spider}");

    assert_eq!(tame::chance(20, 1.0), 0.0);
    assert_eq!(tame::chance(8, 1.2), 0.0);
    assert_eq!(tame::chance(20, 0.0), 1.0);
}

#[test]
fn min_handling_gates_colonists_only_and_not_players() {
    let mut def = AnimalDef::default();
    def.wildness = Some(0.6);
    def.min_handling = Some(6);

    assert!(!tame::colonist_may(&def, 5));
    assert!(tame::colonist_may(&def, 6));
    assert!(tame::colonist_may(&def, 20));

    let rules = Settings::default();
    let data = AnimalData::default();
    assert!(tame::may_attempt(&def, &data, false, &rules, 100));
    assert!(tame::chance(0, def.wildness()) > 0.0);

    let mut untameable = def.clone();
    untameable.wildness = Some(1.0);
    assert!(!tame::colonist_may(&untameable, 20));
    assert!(!tame::may_attempt(&untameable, &data, false, &rules, 100));
    assert_eq!(tame::attempt_refusal(&untameable, &data, false, &rules, 100), Some(Refusal::Untameable));
}

#[test]
fn cooldown_rules_and_hostile_downed_gates() {
    let mut rules = Settings::default();
    let cow = AnimalDef { wildness: Some(0.0), ..Default::default() };
    let mut data = AnimalData::default();

    assert!(tame::may_attempt(&cow, &data, false, &rules, 500));

    data.next_tame = 500 + TAME_COOLDOWN;
    assert!(!tame::may_attempt(&cow, &data, false, &rules, 500 + TAME_COOLDOWN - 1));
    assert_eq!(tame::attempt_refusal(&cow, &data, false, &rules, 500 + TAME_COOLDOWN - 1), Some(Refusal::Cooldown));
    assert!(tame::may_attempt(&cow, &data, false, &rules, 500 + TAME_COOLDOWN));

    rules.taming = false;
    assert_eq!(tame::attempt_refusal(&cow, &data, false, &rules, 500 + TAME_COOLDOWN), Some(Refusal::Disabled));
    rules.taming = true;
    rules.animals = false;
    assert_eq!(tame::attempt_refusal(&cow, &data, false, &rules, 500 + TAME_COOLDOWN), Some(Refusal::Disabled));
    rules.animals = true;

    let mut owned = AnimalData::default();
    owned.owner = Some(Owner::Player(1));
    assert_eq!(tame::attempt_refusal(&cow, &owned, false, &rules, 100), Some(Refusal::AlreadyTamed));

    let mut corpse = AnimalData::default();
    corpse.corpse = Some(CorpseState { died: 10, rot: 0.0, last: 10, burnt: false, ..CorpseState::default() });
    assert_eq!(tame::attempt_refusal(&cow, &corpse, true, &rules, 100), Some(Refusal::Corpse));

    let hostile = AnimalDef { wildness: Some(0.85), tame_only_when_downed: Some(true), ..Default::default() };
    let clean = AnimalData::default();
    assert!(!tame::may_attempt(&hostile, &clean, false, &rules, 100));
    assert_eq!(tame::attempt_refusal(&hostile, &clean, false, &rules, 100), Some(Refusal::NeedsDowned));
    assert!(tame::may_attempt(&hostile, &clean, true, &rules, 100));
}

#[test]
fn revenge_roll_scaling_and_steps() {
    let mut rules = Settings::default();
    let mut def = AnimalDef::default();
    def.revenge_tame = Some(0.5);
    def.revenge_harm = Some(0.4);

    assert!((tame::revenge_tame_chance(&def, &rules) - 0.5).abs() < 1e-6);
    assert!((tame::revenge_harm_chance(&def, &rules) - 0.4).abs() < 1e-6);

    rules.tame_revenge_percent = 0;
    assert_eq!(tame::revenge_tame_chance(&def, &rules), 0.0);
    assert_eq!(tame::revenge_harm_chance(&def, &rules), 0.0);

    rules.tame_revenge_percent = 250;
    assert_eq!(tame::revenge_tame_chance(&def, &rules), 1.0);
    assert!((tame::revenge_harm_chance(&def, &rules) - 1.0).abs() < 1e-6);

    rules.tame_revenge_percent = 50;
    assert!((tame::revenge_tame_chance(&def, &rules) - 0.25).abs() < 1e-6);

    assert_eq!(tame::revenge_step(100, 700, 100.0, false, false), RevengeStep::Chase);
    assert_eq!(tame::revenge_step(100, 700, 2.0, true, false), RevengeStep::Attack);
    assert_eq!(tame::revenge_step(700, 700, 2.0, true, false), RevengeStep::End);
    assert_eq!(tame::revenge_step(100, 700, (REVENGE_MAX_DIST + 1.0).powi(2), false, false), RevengeStep::End);
    assert_eq!(tame::revenge_step(100, 700, 2.0, true, true), RevengeStep::End);

    assert_eq!(tame::revenge_damage(None), REVENGE_MIN_DAMAGE);
    assert_eq!(tame::revenge_damage(Some(1.0)), REVENGE_MIN_DAMAGE);
    assert_eq!(tame::revenge_damage(Some(5.5)), 5.5);
}

#[test]
fn owner_choice_inside_and_outside_claim() {
    let owner_id = 10u128;
    let officer_id = 11u128;
    let friend_id = 12u128;
    let stranger_id = 13u128;

    let mut perms = Permissions::default();
    perms.set_rank(officer_id, Rank::Officer);
    perms.set_rank(friend_id, Rank::Friend);
    let claims = vec![(7, claim(owner_id, [0, 64, 0], perms))];

    let inside = [8, 64, 8];
    let outside = [500, 64, 500];

    assert_eq!(tame::choose_owner(owner_id, inside, &claims), Owner::Colony(7));
    assert_eq!(tame::choose_owner(officer_id, inside, &claims), Owner::Colony(7));
    assert_eq!(tame::choose_owner(friend_id, inside, &claims), Owner::Player(friend_id));
    assert_eq!(tame::choose_owner(stranger_id, inside, &claims), Owner::Player(stranger_id));
    assert_eq!(tame::choose_owner(owner_id, outside, &claims), Owner::Player(owner_id));
}

#[test]
fn permission_table_for_colony_and_player_animals() {
    let owner_id = 20u128;
    let officer_id = 21u128;
    let friend_id = 22u128;
    let hostile_id = 23u128;
    let other_id = 24u128;

    let mut perms = Permissions::default();
    perms.set_rank(officer_id, Rank::Officer);
    perms.set_rank(friend_id, Rank::Friend);
    perms.set_rank(hostile_id, Rank::Hostile);
    let claims = vec![(3, claim(owner_id, [0, 64, 0], perms))];

    let col = Owner::Colony(3);
    assert!(tame::may_manage(col, owner_id, &claims, false));
    assert!(tame::may_manage(col, officer_id, &claims, false));
    assert!(!tame::may_manage(col, friend_id, &claims, false));
    assert!(!tame::may_manage(col, hostile_id, &claims, false));
    assert!(!tame::may_manage(col, other_id, &claims, false));
    assert!(tame::may_manage(col, other_id, &claims, true));

    let personal = Owner::Player(owner_id);
    assert!(tame::may_manage(personal, owner_id, &claims, false));
    assert!(!tame::may_manage(personal, officer_id, &claims, false));
    assert!(!tame::may_manage(personal, other_id, &claims, false));
    assert!(tame::may_manage(personal, other_id, &claims, true));
}

#[test]
fn offspring_owner_and_born_tag_round_trip() {
    let p1 = Owner::Colony(4);
    let p2 = Owner::Player(99);
    assert_eq!(tame::offspring_owner(Some(p1), Some(p2)), Some(p1));
    assert_eq!(tame::offspring_owner(None, Some(p2)), Some(p2));
    assert_eq!(tame::offspring_owner(Some(p1), None), Some(p1));
    assert_eq!(tame::offspring_owner(None, None), None);

    assert_eq!(tame::decode_born_tag(&tame::encode_born_tag(p1)), Some(p1));
    assert_eq!(tame::decode_born_tag(&tame::encode_born_tag(p2)), Some(p2));
    assert_eq!(tame::decode_born_tag("foundry.tamed"), None);
}

#[test]
fn a_tamed_animal_near_a_player_never_counts_as_idle() {
    let tamed = Flags { tamed: true, ..Default::default() };
    let at = [0.5, 64.0, 0.5];
    assert!(tame::stays_awake(tamed, at, &[[200.0, 64.0, 0.5], [31.5, 64.0, 0.5]]));
    assert!(!tame::stays_awake(tamed, at, &[[32.5, 64.0, 0.5]]), "as far as vanilla looks");
    assert!(!tame::stays_awake(tamed, at, &[]));
    assert!(!tame::stays_awake(Flags::default(), at, &[at]), "vanilla's own check runs for a wild one");
}

#[test]
fn conversion_mooshroom_shear_and_despawn_vetoes() {
    let wild = Flags::default();
    let tamed = Flags { tamed: true, ..Default::default() };
    let downed = Flags { downed: true, ..Default::default() };
    let corpse = Flags { corpse: true, ..Default::default() };

    assert!(!tame::veto_conversion(wild));
    assert!(tame::veto_conversion(tamed));
    assert!(tame::veto_conversion(downed));
    assert!(tame::veto_conversion(corpse));

    assert!(!tame::veto_mooshroom_shear("minecraft:mooshroom", "minecraft:shears", wild));
    assert!(tame::veto_mooshroom_shear("minecraft:mooshroom", "minecraft:shears", tamed));
    assert!(tame::veto_mooshroom_shear("minecraft:mooshroom", "minecraft:shears", downed));
    assert!(tame::veto_mooshroom_shear("minecraft:mooshroom", "minecraft:shears", corpse));
    assert!(!tame::veto_mooshroom_shear("minecraft:sheep", "minecraft:shears", tamed));
    assert!(!tame::veto_mooshroom_shear("minecraft:mooshroom", "minecraft:bowl", tamed));

    assert!(!tame::keep_from_despawn(wild));
    assert!(tame::keep_from_despawn(tamed));
    assert!(tame::keep_from_despawn(downed));
    assert!(tame::keep_from_despawn(corpse));
}

#[test]
fn follow_orders_release_and_exclusions() {
    assert_eq!(tame::follow_step(FOLLOW_START_DIST * FOLLOW_START_DIST), FollowStep::Idle);
    assert_eq!(tame::follow_step((FOLLOW_START_DIST + 1.0).powi(2)), FollowStep::Walk);
    assert_eq!(tame::follow_step(FOLLOW_TELEPORT_DIST * FOLLOW_TELEPORT_DIST), FollowStep::Walk);
    assert_eq!(tame::follow_step((FOLLOW_TELEPORT_DIST + 1.0).powi(2)), FollowStep::Teleport);

    let mut data = AnimalData::default();
    tame::apply_tame(&mut data, Owner::Player(5), Some(MasterRef::Player(5)), 200, 2.4);
    assert_eq!(tame::owner_of(&data), Some(Owner::Player(5)));
    assert_eq!(data.food, 2.4);
    assert_eq!(data.fed_at, 200);
    data.order = Order::Follow;
    data.training = [3, 2, 0, 0];
    data.bonded = Some(MasterRef::Player(5));

    tame::apply_give_to_colony(&mut data, 9);
    assert_eq!(tame::owner_of(&data), Some(Owner::Colony(9)));
    assert_eq!(data.order, Order::Free);
    assert_eq!(data.master, None);

    tame::apply_release(&mut data);
    assert_eq!(tame::owner_of(&data), None);
    assert_eq!(data.order, Order::Free);
    assert_eq!(data.bonded, None);
    assert_eq!(data.training, [0; 4]);

    assert!(tame::forbidden_kind("minecraft:player"));
    assert!(tame::forbidden_kind("foundry_settlements:colonist"));
    assert!(tame::forbidden_kind("foundry_settlements:barbarian"));
    assert!(tame::forbidden_kind("minecraft:wither"));
    assert!(tame::forbidden_kind("minecraft:warden"));
    assert!(tame::forbidden_kind("minecraft:ender_dragon"));
    assert!(!tame::forbidden_kind("minecraft:cow"));

    assert!(tame::forbidden_tag("foundry_raid"));
    assert!(tame::forbidden_tag("foundry.risen"));
    assert!(tame::forbidden_tag("foundry.visitor"));
    assert!(tame::forbidden_tag("foundry.hive_locked"));
    assert!(!tame::forbidden_tag("foundry.tamed"));

    assert!(tame::needs_vanilla_tame_flag("minecraft:horse"));
    assert!(tame::needs_vanilla_tame_flag("minecraft:camel"));
    assert!(tame::needs_vanilla_tame_flag("minecraft:trader_llama"));
    assert!(!tame::needs_vanilla_tame_flag("minecraft:cow"));
    assert!(!tame::needs_vanilla_tame_flag("minecraft:wolf"));
}

#[test]
fn only_tamed_hostile_kinds_lose_griefing_and_regain_despawn_on_release() {
    let hostile = AnimalDef { tame_only_when_downed: Some(true), ..Default::default() };
    let sheep = AnimalDef::default();
    assert!(tame::blocks_griefing(true, Some(&hostile)));
    assert!(!tame::blocks_griefing(true, Some(&sheep)));
    assert!(!tame::blocks_griefing(false, Some(&hostile)));
    assert!(!tame::blocks_griefing(true, None));

    let mut data = AnimalData { made_persistent: true, ..Default::default() };
    assert!(tame::may_despawn_again(Some(&hostile), &data, false, false));
    assert!(!tame::may_despawn_again(Some(&hostile), &data, true, false));
    assert!(!tame::may_despawn_again(Some(&hostile), &data, false, true));
    assert!(!tame::may_despawn_again(Some(&sheep), &data, false, false));
    tame::apply_release(&mut data);
    assert!(!data.made_persistent);
    assert!(!tame::may_despawn_again(Some(&hostile), &data, false, false));
}

#[test]
fn an_owner_the_animals_own_mod_saved_is_taken_over_once() {
    use crate::core::animals::data::OwnTaming;
    let own = AnimalDef { own_taming: Some(OwnTaming { attachment: "creature:friend".into(), key: "Friend".into() }), tameable: Some(false), ..Default::default() };
    assert!(tame::own_tame_due(&own, None));
    assert!(!tame::own_tame_due(&AnimalDef::default(), None), "only kinds their own mod tames");
    let old: AnimalData = serde_json::from_str("{}").unwrap();
    assert!(tame::own_tame_due(&own, Some(&old)), "data saved before this can still be taken over");
    let mut data = AnimalData { own_tamed: true, ..Default::default() };
    assert!(!tame::own_tame_due(&own, Some(&data)));
    tame::apply_release(&mut data);
    assert!(!tame::own_tame_due(&own, Some(&data)), "a release stays released");
}

#[test]
fn an_adopted_animal_that_leaves_no_body_takes_no_slaughter_order() {
    use crate::core::animals::data::OwnTaming;
    use crate::core::animals::{HerdAnimal, Marks, herd};
    let mut camp = crate::core::camp::Camp::new(1, "Ashford", [0, 64, 0]);
    camp.colony_id = 1;
    let data = AnimalData { owner: Some(Owner::Colony(camp.colony_id)), never_butcher: true, ..Default::default() };
    camp.herd.push(HerdAnimal { uuid: 7, kind: "fairies:fairy".into(), data: data.clone(), ..Default::default() });
    assert_eq!(herd::mark(&mut camp, 7, Marks { slaughter: true, ..Default::default() }), herd::Marked::Refused);
    assert!(!camp.herd[0].marks.slaughter);
    assert_eq!(herd::mark(&mut camp, 7, Marks { release: true, ..Default::default() }), herd::Marked::Set, "other marks still work");
    let mine = AnimalData { owner: Some(Owner::Player(1)), ..data };
    assert!(!crate::core::animals::ui_animal::may_order_slaughter(&camp, 1, true, &mine, None));
    assert!(crate::core::animals::ui_animal::may_order_slaughter(&camp, 1, true, &AnimalData { never_butcher: false, ..mine.clone() }, None));
    // An older save without the flag: the kind's own row decides.
    let fairy = AnimalDef { own_taming: Some(OwnTaming { attachment: "creature:friend".into(), key: "Friend".into() }), corpse: Some(false), ..Default::default() };
    let old = AnimalData { never_butcher: false, ..mine };
    assert!(!crate::core::animals::ui_animal::may_order_slaughter(&camp, 1, true, &old, Some(&fairy)));
}

#[test]
fn the_wild_page_writes_no_row_for_an_animal_that_is_never_slaughtered() {
    use crate::core::animals::ui_tab::{WildTarget, mark_wild};
    let mut camp = crate::core::camp::Camp::new(7, "Ashford", [0, 64, 0]);
    camp.rt.animal_rules.animals = true;
    let target = || WildTarget { kind: "fairies:fairy".into(), name: "fairy".into(), pos: [1, 64, 1], refused: false, huntable: true };
    let click = crate::core::animals::AnimalClick::Slaughter { uuid: 9 };
    let released = AnimalData { never_butcher: true, ..Default::default() };
    assert!(!mark_wild(&mut camp, 7, &click, target(), &released));
    assert!(camp.herd.is_empty());
    assert!(mark_wild(&mut camp, 7, &click, target(), &AnimalData::default()), "control: the same click marks another animal");
    assert!(camp.herd[0].marks.slaughter);
}

#[test]
fn the_adoption_pass_queues_each_animal_once_and_takes_a_few_a_tick() {
    use crate::core::camp::Camp;
    use std::collections::HashSet;
    let (a, b) = (Camp::new(1, "A", [0, 64, 0]), Camp::new(2, "B", [8, 64, 0]));
    let claims = [(1, Claim::of(&a)), (2, Claim::of(&b))];
    let mut pass = tame::Adoption::default();

    let mut walked = 0;
    pass.scan(&HashSet::new(), &claims, |_, found| {
        walked += 1;
        found(1, "elephant:elephant");
    });
    assert_eq!(walked, 0, "without a creature mod no claim is walked");
    assert!(pass.take(4).is_empty());

    let kinds = HashSet::from(["elephant:elephant".to_owned()]);
    pass.scan(&kinds, &claims, |_, found| {
        walked += 1;
        (1..=6).for_each(|id| found(id, "elephant:elephant"));
        found(7, "minecraft:cow");
    });
    assert_eq!(walked, 2, "both claims are walked");
    assert_eq!(pass.take(4), [1, 2, 3, 4]);
    assert_eq!(pass.take(4), [5, 6], "each once although both claims hold them; no cow");
    assert!(pass.take(4).is_empty());

    pass.scan(&kinds, &claims[..1], |_, found| found(1, "elephant:elephant"));
    assert_eq!(pass.take(4), [1], "a taken animal is looked at again on the next pass");
}

#[test]
fn a_wild_ravager_is_a_beast_while_the_raiders_stay_refused() {
    let ravager = "minecraft:ravager";
    assert!(!tame::forbidden_kind(ravager));
    assert!(!crate::core::animals::data::is_refused_kind(ravager));
    for people in ["minecraft:pillager", "minecraft:vindicator", "foundry_settlements:barbarian"] {
        assert!(tame::forbidden_kind(people), "{people}");
        assert!(crate::core::animals::data::is_refused_kind(people), "{people}");
    }
    assert!(tame::forbidden_tag("foundry_raid"), "a raid's ravager stays refused by its tag");
}
