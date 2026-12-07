use super::camp::Camp;
use super::claims::{self, Claim};
use super::permissions::{ACTION_COUNT, Action, Permissions, Rank};

const OWNER: u128 = 1;
const OTHER: u128 = 2;

/// MineColonies' table: the lowest rank that has each action ("O" owner, "F" friend, "N" neutral, "P" officer).
fn expected(a: Action) -> &'static str {
    use Action::*;
    match a {
        AccessToggleables | MapBorder => "NFPO",
        AccessHuts | UseScanTool | TossItem | PickupItem | RightclickBlock | RightclickEntity | ThrowPotion | ShootArrow | AttackCitizen | AttackEntity | TeleportToColony => "FPO",
        PlaceHuts | BreakHuts | ManageHuts | ReceiveMessages | PlaceBlocks | BreakBlocks | FillBucket | OpenContainer | RallyGuards | MapDeaths => "PO",
        EditPermissions => "O",
        _ => "",
    }
}

#[test]
fn defaults_match_minecolonies_table() {
    assert_eq!(Action::ALL.len(), ACTION_COUNT);
    let p = Permissions::defaults();
    for (i, a) in Action::ALL.iter().enumerate() {
        assert_eq!(a.id(), i);
        let want = expected(*a);
        for (rank, tag) in [(Rank::Owner, 'O'), (Rank::Officer, 'P'), (Rank::Friend, 'F'), (Rank::Neutral, 'N')] {
            assert_eq!(p.rank_can(rank, *a), want.contains(tag), "{rank:?} {a:?}");
        }
        let hostile = matches!(a, Action::HurtCitizen | Action::HurtVisitor | Action::MapBorder);
        assert_eq!(p.rank_can(Rank::Hostile, *a), hostile, "Hostile {a:?}");
    }
}

#[test]
fn unknown_player_is_neutral() {
    let p = Permissions::defaults();
    assert_eq!(p.rank_of(OTHER, OWNER), Rank::Neutral);
    assert_eq!(p.rank_of(OWNER, OWNER), Rank::Owner);
}

#[test]
fn owner_cannot_lose_edit_permissions() {
    let mut p = Permissions::defaults();
    for a in [Action::EditPermissions, Action::AccessHuts, Action::ManageHuts] {
        assert!(p.set(Rank::Owner, a, false).is_err());
        assert!(p.rank_can(Rank::Owner, a));
    }
    assert!(p.set(Rank::Owner, Action::PlaceBlocks, false).is_ok());
    assert!(!p.set_rank(OTHER, Rank::Owner), "nobody else becomes the owner");
}

#[test]
fn hostile_has_hurt_citizen_and_flag() {
    let mut p = Permissions::defaults();
    p.set_rank(OTHER, Rank::Hostile);
    assert!(p.can(OTHER, OWNER, Action::HurtCitizen));
    assert!(!p.can(OTHER, OWNER, Action::AccessHuts));
    assert!(!p.can(OWNER, OWNER, Action::HurtCitizen));
}

#[test]
fn members_migrate_to_officer_and_keep_build_rights() {
    let mut p = Permissions::default();
    assert_eq!(p.version, 0);
    p.migrate(&[OTHER]);
    assert_eq!(p.rank_of(OTHER, OWNER), Rank::Officer);
    assert!(p.can(OTHER, OWNER, Action::PlaceBlocks) && p.can(OTHER, OWNER, Action::BreakBlocks));
    assert!(!p.can(OTHER, OWNER, Action::EditPermissions));
    // Migrating twice changes nothing.
    let before = p.clone();
    p.migrate(&[9]);
    assert_eq!(p, before);
    assert_eq!(p.managers(OWNER), vec![OWNER, OTHER]);
}

#[test]
fn may_place_and_may_break_follow_the_rank_flags() {
    let (friend, officer, neutral) = (10u128, 11u128, 12u128);
    let mut camp = Camp::new(OWNER, "Oakden", [100, 64, 100]);
    camp.permissions.set_rank(friend, Rank::Friend);
    camp.permissions.set_rank(officer, Rank::Officer);
    let list = vec![Claim::of(&camp)];
    let inside = [100, 64, 100];
    assert!(claims::may_place(&list, OWNER, inside) && claims::may_break(&list, OWNER, inside));
    assert!(claims::may_place(&list, officer, inside) && claims::may_break(&list, officer, inside));
    assert!(!claims::may_place(&list, friend, inside) && !claims::may_break(&list, friend, inside));
    assert!(!claims::may_place(&list, neutral, inside) && !claims::may_break(&list, neutral, inside));
    let outside = [100 + 16 * 20, 64, 100];
    assert!(claims::may_place(&list, neutral, outside) && claims::may_break(&list, neutral, outside));
}

#[test]
fn set_permission_changes_all_players_of_that_rank() {
    let mut p = Permissions::defaults();
    p.set_rank(10, Rank::Friend);
    p.set_rank(11, Rank::Friend);
    assert!(!p.can(10, OWNER, Action::PlaceBlocks));
    p.set(Rank::Friend, Action::PlaceBlocks, true).unwrap();
    assert!(p.can(10, OWNER, Action::PlaceBlocks) && p.can(11, OWNER, Action::PlaceBlocks));
    assert!(!p.can(12, OWNER, Action::PlaceBlocks), "neutral unchanged");
}

#[test]
fn op_bypass_only_covers_the_op_rank_actions() {
    let p = Permissions::defaults();
    assert!(p.can_with_bypass(OTHER, OWNER, Action::PlaceBlocks, true));
    assert!(!p.can_with_bypass(OTHER, OWNER, Action::PlaceBlocks, false));
    assert!(!p.can_with_bypass(OTHER, OWNER, Action::EditPermissions, true), "edit-permissions is not in the op rank");
}

#[test]
fn save_round_trip_and_legacy_load() {
    let mut camp = Camp::new(OWNER, "Oakden", [0, 64, 0]);
    camp.permissions.set_rank(OTHER, Rank::Friend);
    camp.permissions.set(Rank::Friend, Action::PlaceBlocks, true).unwrap();
    let back = super::camp::decode(&super::camp::encode(&camp)).unwrap();
    assert_eq!(back.permissions, camp.permissions);
    // A save from before permissions: no field, a member.
    let mut json: serde_json::Value = serde_json::from_str(&super::camp::encode(&camp)).unwrap();
    let obj = json.as_object_mut().unwrap();
    obj.remove("permissions");
    obj.insert("members".into(), serde_json::json!([OTHER.to_string().parse::<u64>().unwrap()]));
    let mut old = super::camp::decode_all(&format!("[{json}]")).unwrap().remove(0);
    assert_eq!(old.permissions.rank_of(OTHER, OWNER), Rank::Officer);
    assert!(old.members.is_empty());
    assert!(old.can(OTHER, Action::PlaceBlocks));
    old.permissions.set_rank(OTHER, Rank::Neutral);
    assert!(!old.admits(OTHER));
}

#[test]
fn op_bypass_needs_creative_and_the_level() {
    use super::permissions::op_bypasses;
    assert!(op_bypasses(2, 2, true));
    assert!(op_bypasses(4, 2, true));
    assert!(!op_bypasses(2, 2, false), "an op in survival is a player like any other");
    assert!(!op_bypasses(1, 2, true), "creative without the level is not an op");
    assert!(op_bypasses(0, 0, true));
    // The bypass then opens the op rank's actions only.
    let p = Permissions::defaults();
    assert!(p.can_with_bypass(OTHER, OWNER, Action::OpenContainer, op_bypasses(2, 2, true)));
    assert!(!p.can_with_bypass(OTHER, OWNER, Action::OpenContainer, op_bypasses(2, 2, false)));
}

#[test]
fn right_click_rules_split_blocks_huts_and_container_menus() {
    use super::permissions::{click_requires, is_container_menu};
    assert_eq!(click_requires(true), &[] as &[Action], "huts and the hall keep ACCESS_HUTS");
    assert_eq!(click_requires(false), &[Action::RightclickBlock]);
    for kind in ["minecraft:generic_9x3", "minecraft:generic_9x6", "minecraft:generic_3x3", "minecraft:hopper", "minecraft:furnace", "minecraft:blast_furnace", "minecraft:smoker", "minecraft:brewing_stand", "minecraft:shulker_box"] {
        assert!(is_container_menu(kind), "{kind}");
    }
    for kind in ["minecraft:crafting", "minecraft:anvil", "minecraft:lectern", "minecraft:merchant", "minecraft:horse_inventory", "foundry_settlements:screen"] {
        assert!(!is_container_menu(kind), "{kind}");
    }
    assert!(Action::RightclickBlock.enforced() && Action::OpenContainer.enforced());
}

#[test]
fn a_friend_may_click_blocks_but_not_open_containers_and_a_neutral_neither() {
    use super::permissions::click_requires;
    let mut camp = Camp::new(OWNER, "Oakden", [0, 64, 0]);
    camp.permissions.set_rank(10, Rank::Friend);
    let click = |camp: &Camp, who: u128| click_requires(false).iter().all(|a| camp.can(who, *a));
    assert!(click(&camp, OWNER) && click(&camp, 10), "a friend uses doors and levers");
    assert!(!click(&camp, OTHER), "a stranger clicks nothing on the claim");
    assert!(camp.can(OWNER, Action::OpenContainer));
    assert!(!camp.can(10, Action::OpenContainer), "a chest needs the officer's OPEN_CONTAINER");
    camp.permissions.set(Rank::Friend, Action::OpenContainer, true).unwrap();
    assert!(camp.can(10, Action::OpenContainer), "the owner can lift it");
    camp.permissions.set(Rank::Friend, Action::RightclickBlock, false).unwrap();
    assert!(!click(&camp, 10));
    assert!(click(&camp, OWNER), "the owner still fuels the fireplace and uses every block of the claim");
}
