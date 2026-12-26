//! Unit tests for W1-abandoned (`specs/W1-abandoned.md`).

use super::abandon::{self, ABANDONED_OWNER_NAME, TICKS_PER_HOUR};
use super::camp::Camp;
use super::claims::Claim;
use super::permissions::{Action, Rank};
use super::rules::Rules;
use super::screens::{Click, Screen};
use super::ui::build;
use super::ui::ids::{Act, Id};
use super::Work;

const OWNER: u128 = 1001;
const OFFICER: u128 = 1002;
const STRANGER: u128 = 1003;

fn sample_camp(name: &str, pos: [i32; 3]) -> Camp {
    let mut c = Camp::new(OWNER, name, pos);
    c.owner_name = "Alice".into();
    c.hall = Some(pos);
    c
}

#[test]
fn away_counts_one_hour_per_72000_ticks_without_managers_and_resets_on_contact() {
    let mut camp = sample_camp("Oakstead", [0, 64, 0]);
    // 71 999 ticks: still 0 hours.
    assert!(abandon::tick_away(&mut camp, false, TICKS_PER_HOUR - 1).is_none());
    assert_eq!(camp.away_hours, 0);
    assert_eq!(camp.away_ticks, TICKS_PER_HOUR - 1);

    // 1 more tick crosses 72 000 -> 1 hour, 0 remainder.
    assert!(abandon::tick_away(&mut camp, false, 1).is_none());
    assert_eq!(camp.away_hours, 1);
    assert_eq!(camp.away_ticks, 0);

    // Another 2 hours + 500 ticks.
    assert!(abandon::tick_away(&mut camp, false, 2 * TICKS_PER_HOUR + 500).is_none());
    assert_eq!(camp.away_hours, 3);
    assert_eq!(camp.away_ticks, 500);

    // Manager in range resets both to 0.
    assert!(abandon::tick_away(&mut camp, true, 1).is_none());
    assert_eq!(camp.away_hours, 0);
    assert_eq!(camp.away_ticks, 0);

    // Range helper: owner within 128 blocks counts as in range; 500 blocks away does not.
    assert!(abandon::manager_in_range(&camp, &[(OWNER, [100, 64, 0])]));
    assert!(!abandon::manager_in_range(&camp, &[(OWNER, [500, 64, 0])]));
    assert!(!abandon::manager_in_range(&camp, &[(STRANGER, [0, 64, 0])]));
}

#[test]
fn off_by_default_never_abandons() {
    let mut camp = sample_camp("Oakstead", [0, 64, 0]);
    assert_eq!(camp.rt.rules.abandon_after_hours, 0);
    for _ in 0..100 {
        assert!(abandon::tick_away(&mut camp, false, TICKS_PER_HOUR).is_none());
    }
    assert_eq!(camp.away_hours, 100);
    assert!(!abandon::is_abandoned(&camp));
    assert!(!camp.fully_abandoned);
    assert_eq!(camp.owner, OWNER);
}

#[test]
fn at_the_threshold_the_owner_becomes_abandoned_and_fully_abandoned_without_officers() {
    // Without officers: becomes abandoned AND fully_abandoned.
    let mut camp = sample_camp("Brookside", [0, 64, 0]);
    camp.rt.rules.abandon_after_hours = 2;
    assert!(abandon::tick_away(&mut camp, false, TICKS_PER_HOUR).is_none());
    assert!(!abandon::is_abandoned(&camp));
    let msg = abandon::tick_away(&mut camp, false, TICKS_PER_HOUR).expect("abandons at threshold");
    assert!(msg.to_english().contains("Brookside"));
    assert!(msg.to_english().contains("2 hours"));
    assert_ne!(camp.owner, OWNER);
    assert_eq!(camp.owner_name, ABANDONED_OWNER_NAME);
    assert!(abandon::is_abandoned(&camp));
    assert!(camp.fully_abandoned);
    // Subsequent ticks do not re-announce.
    assert!(abandon::tick_away(&mut camp, false, TICKS_PER_HOUR).is_none());

    // With an Officer and abandon_clear_officers = false: abandoned, NOT fully_abandoned.
    let mut with_off = sample_camp("Riverdale", [200, 64, 0]);
    with_off.permissions.set_rank(OFFICER, Rank::Officer);
    with_off.rt.rules.abandon_after_hours = 1;
    with_off.rt.rules.abandon_clear_officers = false;
    assert!(abandon::tick_away(&mut with_off, false, TICKS_PER_HOUR).is_some());
    assert!(abandon::is_abandoned(&with_off));
    assert!(!with_off.fully_abandoned);
    assert!(with_off.can(OFFICER, Action::ManageHuts));

    // With abandon_clear_officers = true: officers cleared, becomes fully_abandoned.
    let mut cleared = sample_camp("Lakeside", [400, 64, 0]);
    cleared.permissions.set_rank(OFFICER, Rank::Officer);
    cleared.rt.rules.abandon_after_hours = 1;
    cleared.rt.rules.abandon_clear_officers = true;
    assert!(abandon::tick_away(&mut cleared, false, TICKS_PER_HOUR).is_some());
    assert!(cleared.fully_abandoned);
    assert!(!cleared.can(OFFICER, Action::ManageHuts));
}

#[test]
fn fully_abandoned_grants_all_but_the_managers_actions() {
    let mut camp = sample_camp("Frostwood", [0, 64, 0]);
    camp.rt.rules.abandon_after_hours = 1;
    abandon::tick_away(&mut camp, false, TICKS_PER_HOUR);
    assert!(camp.fully_abandoned);

    let claim = Claim::of(&camp);
    assert!(claim.fully_abandoned);

    let denied = [
        Action::EditPermissions,
        Action::ManageHuts,
        Action::TeleportToColony,
        Action::Explode,
        Action::RallyGuards,
        Action::ManageSchedules,
        Action::ManageBills,
        Action::ManageDrugs,
        Action::ManageAreas,
        Action::ManageDefences,
        Action::UseComms,
        Action::StartReactor,
    ];
    for action in Action::ALL {
        let expect = !denied.contains(&action);
        assert_eq!(
            camp.can(STRANGER, action),
            expect,
            "camp.can(STRANGER, {action:?}) should be {expect}"
        );
        assert_eq!(
            claim.can(STRANGER, action),
            expect,
            "claim.can(STRANGER, {action:?}) should be {expect}"
        );
    }
    // Ex-owner has no special rights either.
    assert!(!camp.can(OWNER, Action::ManageHuts));
    assert!(!camp.can(OWNER, Action::EditPermissions));
    assert!(camp.can(OWNER, Action::BreakBlocks));
}

#[test]
fn takeover_transfers_the_owner_keeps_huts_and_colonists_and_respects_max_sites() {
    let mut camp = sample_camp("Silvervale", [0, 64, 0]);
    camp.recruit(2001, "Ada", 0).unwrap();
    camp.workplaces.push(super::camp::Workplace {
        id: 1,
        work: Work::Farm,
        tier: 1,
        origin: [5, 64, 5],
        rot: 0,
        station: [5, 64, 5],
        upgrading: None,
        style: None,
        building: String::new(),
    });
    let old_colonists = camp.colonists.len();
    let old_workplaces = camp.workplaces.len();

    abandon::abandon(&mut camp, true);
    assert!(camp.fully_abandoned);

    let mut rules = Rules::default();
    rules.max_sites_per_owner = 1;

    // Stranger already owns 1 colony elsewhere -> blocked by max_sites_per_owner.
    let mut other = Camp::new(STRANGER, "Existing", [1000, 64, 1000]);
    other.hall = Some([1000, 64, 1000]);
    let mut camps = vec![camp.clone(), other];
    let err = abandon::takeover(&mut camps, 0, STRANGER, "Bob", &rules).unwrap_err();
    assert!(err.to_english().contains("1 colonies already"), "unexpected err: {}", err.to_english());

    // Raise cap to 2 -> takeover succeeds, preserves name, huts, colonists; ex-owner stays Neutral.
    rules.max_sites_per_owner = 2;
    let ok = abandon::takeover(&mut camps, 0, STRANGER, "Bob", &rules).unwrap();
    assert!(ok.to_english().contains("Silvervale"));
    let taken = &camps[0];
    assert_eq!(taken.owner, STRANGER);
    assert_eq!(taken.owner_name, "Bob");
    assert_eq!(taken.name, "Silvervale");
    assert!(!taken.fully_abandoned);
    assert_eq!(taken.away_hours, 0);
    assert_eq!(taken.colonists.len(), old_colonists);
    assert_eq!(taken.workplaces.len(), old_workplaces);
    assert_eq!(taken.permissions.rank_of(OWNER, taken.owner), Rank::Neutral);
    assert!(!taken.can(OWNER, Action::ManageHuts));
    assert!(taken.can(STRANGER, Action::EditPermissions));
}

#[test]
fn story_pick_is_deterministic_per_position_and_biome_tag_with_a_default() {
    let table = abandon::stories();
    let seed = abandon::pos_seed([128, 64, -256]);
    let wet1 = abandon::pick_story(table, "abandoned_name", &["minecraft:is_river"], seed).unwrap();
    let wet2 = abandon::pick_story(table, "abandoned_name", &["minecraft:is_river"], seed).unwrap();
    assert_eq!(wet1, wet2);
    assert!(["Clearwater", "Riverdale", "Lakeside", "Brookside", "Willow Creek", "Serenity Springs"].contains(&wet1.as_str()));

    let cold = abandon::pick_story(table, "abandoned_name", &["c:is_cold"], seed).unwrap();
    assert!(["Silvervale", "Frostfield", "Misty Hollow", "Frostwood"].contains(&cold.as_str()));

    let desert = abandon::pick_story(table, "abandoned_name", &["c:is_desert"], seed).unwrap();
    assert!(["Goldenridge", "Ashford"].contains(&desert.as_str()));

    // Unknown biome tag falls back to untagged default list.
    let fallback = abandon::pick_story(table, "abandoned_name", &["example:unknown_biome"], seed).unwrap();
    assert!(["Oakstead", "Alderbrook", "Briarhaven", "Stoneford", "Hearthglen", "Millhaven"].contains(&fallback.as_str()));

    // reactivate_proposal keeps existing name when taking over.
    let (kept, story) = abandon::reactivate_proposal([128, 64, -256], &["c:is_cold"], Some("Ironhold"));
    assert_eq!(kept, "Ironhold");
    assert!(story.starts_with("story.foundry_settlements.abandoned_"));
}

#[test]
fn stories_json_has_the_four_types_and_the_known_names() {
    let table = abandon::stories();
    for kind in ["abandoned_name", "abandoned", "camp", "ship"] {
        assert!(
            table.entries.iter().any(|g| g.kind == kind && !g.strings.is_empty()),
            "stories.json missing type {kind}"
        );
    }
    let all_names: Vec<&str> = table
        .entries
        .iter()
        .filter(|g| g.kind == "abandoned_name")
        .flat_map(|g| g.strings.iter().map(String::as_str))
        .collect();
    for known in ["Clearwater", "Silvervale", "Goldenridge"] {
        assert!(all_names.contains(&known), "stories.json missing known name {known}");
    }
}

#[test]
fn explicit_abandon_matches_the_timer_path() {
    let mut timer_camp = sample_camp("Ashford", [0, 64, 0]);
    timer_camp.rt.rules.abandon_after_hours = 1;
    abandon::tick_away(&mut timer_camp, false, TICKS_PER_HOUR);

    let mut explicit_camp = sample_camp("Ashford", [0, 64, 0]);
    abandon::abandon(&mut explicit_camp, false);

    assert_eq!(timer_camp.owner_name, explicit_camp.owner_name);
    assert_eq!(timer_camp.fully_abandoned, explicit_camp.fully_abandoned);
    assert_eq!(abandon::is_abandoned(&timer_camp), abandon::is_abandoned(&explicit_camp));
    assert_ne!(explicit_camp.owner, OWNER);
}

#[test]
fn reactivate_view_builds_and_resolves_create_and_cancel_and_takeover_warning() {
    let pos = [16, 64, -32];
    assert!(build::is_window(Screen::Reactivate { pos }));
    let (view, targets) = build::reactivate_view(pos, "Clearwater", "story.foundry_settlements.abandoned_1", true, 0);
    // Wire round trip succeeds.
    let bytes = view.encode();
    let decoded = super::ui::view::View::decode(&bytes).expect("reactivate view decodes");
    assert_eq!(decoded, view);
    // Row 3 is Create (0=header, 1=story, 2=takeover warn, 3=Create, 4=Cancel).
    let create_id = Id { act: Act::SheetRow, row: 3, right: false, scroll: 0 };
    let cancel_id = Id { act: Act::SheetRow, row: 4, right: false, scroll: 0 };
    assert_eq!(build::resolve(&targets, create_id), Some(Click::ReactivateCreate { pos }));
    assert_eq!(build::resolve(&targets, cancel_id), Some(Click::Close));
}

#[test]
fn abandoned_fields_survive_save_round_trip_and_old_saves_load() {
    let mut camp = sample_camp("Willow Creek", [0, 64, 0]);
    camp.away_hours = 5;
    camp.away_ticks = 1234;
    abandon::abandon(&mut camp, true);
    let json = serde_json::to_string(&camp).unwrap();
    let loaded: Camp = serde_json::from_str(&json).unwrap();
    assert_eq!(loaded.owner_name, ABANDONED_OWNER_NAME);
    assert_eq!(loaded.away_hours, 5);
    assert_eq!(loaded.away_ticks, 1234);
    assert!(loaded.fully_abandoned);

    // Strip the new fields to simulate an old save (use a u64-range owner so serde_json::Value keeps it integer).
    let mut val: serde_json::Value = serde_json::from_str(&json).unwrap();
    let obj = val.as_object_mut().unwrap();
    obj.insert("owner".into(), serde_json::json!(OWNER as u64));
    for k in ["owner_name", "away_hours", "away_ticks", "fully_abandoned"] {
        obj.remove(k);
    }
    let old: Camp = serde_json::from_value(val).unwrap();
    assert_eq!(old.owner_name, "");
    assert_eq!(old.away_hours, 0);
    assert_eq!(old.away_ticks, 0);
    assert!(!old.fully_abandoned);
}

#[test]
fn known_biome_tags_cover_vanilla_and_mod_tags_without_duplicates() {
    let tags = abandon::known_biome_tags();
    for expected in [
        "minecraft:is_river",
        "minecraft:has_structure/village_plains",
        "foundry_settlements:humidbiomes",
        "minecraft:is_taiga",
        "foundry_settlements:coldbiomes",
        "minecraft:is_badlands",
        "minecraft:is_savanna",
        "minecraft:has_structure/desert_pyramid",
        "foundry_settlements:drybiomes",
    ] {
        assert!(tags.contains(&expected), "missing biome tag {expected}");
    }
    let mut uniq = tags.clone();
    uniq.sort_unstable();
    uniq.dedup();
    assert_eq!(uniq.len(), tags.len(), "known_biome_tags must not contain duplicates");

    let seed = [64, 64, -64];
    let (humid, _) = abandon::reactivate_proposal(seed, &["foundry_settlements:humidbiomes"], None);
    assert!(["Clearwater", "Riverdale", "Lakeside", "Brookside", "Willow Creek", "Serenity Springs"].contains(&humid.as_str()));
    let (cold, _) = abandon::reactivate_proposal(seed, &["foundry_settlements:coldbiomes"], None);
    assert!(["Silvervale", "Frostfield", "Misty Hollow", "Frostwood"].contains(&cold.as_str()));
    let (dry, _) = abandon::reactivate_proposal(seed, &["foundry_settlements:drybiomes"], None);
    assert!(["Goldenridge", "Ashford"].contains(&dry.as_str()));
}

#[test]
fn demoting_last_officer_of_abandoned_colony_makes_it_fully_abandoned() {
    let mut camp = sample_camp("Riverdale", [0, 64, 0]);
    camp.permissions.set_rank(OFFICER, Rank::Officer);
    abandon::abandon(&mut camp, false);
    assert!(abandon::is_abandoned(&camp));
    assert!(!camp.fully_abandoned);
    assert!(!Claim::of(&camp).fully_abandoned);

    camp.permissions.set_rank(OFFICER, Rank::Neutral);
    camp.fully_abandoned = abandon::is_fully(&camp);
    assert!(camp.fully_abandoned);
    assert!(Claim::of(&camp).fully_abandoned);
    assert!(Claim::of(&camp).can(STRANGER, Action::BreakBlocks));
    assert!(!Claim::of(&camp).can(STRANGER, Action::ManageHuts));
}
