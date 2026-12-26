//! What the server counts as done (#667): button presses the rank allows, opened windows, and guide pages.

use super::{clicked, colony_of, opened};
use crate::core::Work;
use crate::core::camp::Camp;
use crate::core::permissions::Rank;
use crate::core::screens::{Click, Screen};
use crate::core::tutorial::{Book, Mods};
use crate::core::ui::tutorial as tab;
use crate::engine::state::State;

const OWNER: u128 = 1;
const FRIEND: u128 = 2;
const STRANGER: u128 = 3;

fn state() -> (State, (u128, String)) {
    let mut camp = Camp::new(OWNER, "Test", [0, 64, 0]);
    camp.permissions.set_rank(FRIEND, Rank::Friend);
    camp.recruit(10, "Ann", 0).unwrap();
    let key = (OWNER, camp.name.clone());
    let mut s = State::default();
    s.camps.push(camp);
    (s, key)
}

fn deeds(s: &State, player: u128) -> Vec<String> {
    s.tutorial
        .get(&player)
        .map(|p| p.deeds.iter().cloned().collect())
        .unwrap_or_default()
}

#[test]
fn a_press_counts_only_with_the_rank_for_it() {
    let (mut s, key) = state();
    let click = Click::Priority {
        id: s.camps[0].colonists[0].id,
        work: Work::Cook,
    };
    clicked(&mut s, FRIEND, &key, &click);
    clicked(&mut s, STRANGER, &key, &click);
    assert!(deeds(&s, FRIEND).is_empty() && deeds(&s, STRANGER).is_empty());
    clicked(&mut s, OWNER, &key, &click);
    assert_eq!(deeds(&s, OWNER), ["did:ChangePriority"]);
    let research = Click::ResearchView { tab: 0, page: 1 };
    clicked(&mut s, STRANGER, &key, &research);
    assert!(deeds(&s, STRANGER).is_empty());
    clicked(&mut s, FRIEND, &key, &research);
    assert_eq!(deeds(&s, FRIEND), ["did:ViewResearch"]);
}

#[test]
fn opening_a_window_is_remembered_and_the_tutorial_tab_is_no_visit() {
    let (mut s, _) = state();
    opened(&mut s, OWNER, tab::screen());
    assert_eq!(deeds(&s, OWNER), [format!("tab:{}", tab::ID)]);
    opened(&mut s, FRIEND, Screen::Camp);
    assert!(deeds(&s, FRIEND).iter().any(|d| d == "did:OpenColony"));
    opened(&mut s, STRANGER, Screen::Build(1));
    assert!(deeds(&s, STRANGER).iter().any(|d| d == "did:OpenBuild"));
}

#[test]
fn opening_the_factions_window_is_remembered() {
    let (mut s, _) = state();
    opened(&mut s, OWNER, Screen::Camp);
    assert!(!deeds(&s, OWNER).iter().any(|d| d == "did:ViewFactions"));
    opened(
        &mut s,
        FRIEND,
        Screen::Factions {
            faction: 0,
            pane: 0,
        },
    );
    // It is one of the town hall's pages.
    assert_eq!(deeds(&s, FRIEND), ["did:OpenColony", "did:ViewFactions", "tab:foundry:colony/factions"]);
}

#[test]
fn the_nearest_colony_the_player_manages_counts() {
    let (mut s, _) = state();
    s.camps.push(Camp::new(OWNER, "Far", [1000, 64, 0]));
    assert_eq!(colony_of(&s, OWNER, Some([990.0, 64.0, 0.0])), Some(1));
    assert_eq!(colony_of(&s, OWNER, Some([5.0, 64.0, 0.0])), Some(0));
    assert_eq!(colony_of(&s, FRIEND, None), None);
}

#[test]
fn shipped_chapters_link_to_guide_pages_that_exist() {
    let files = [
        include_str!("../../data/foundry_settlements/foundry_tutorial/first_steps.json"),
        include_str!("../../data/foundry_settlements/foundry_tutorial/food_beds_stock.json"),
        include_str!("../../data/foundry_settlements/foundry_tutorial/jobs.json"),
        include_str!("../../data/foundry_settlements/foundry_tutorial/building.json"),
        include_str!("../../data/foundry_settlements/foundry_tutorial/research.json"),
        include_str!("../../data/foundry_settlements/foundry_tutorial/health_mood.json"),
        include_str!("../../data/foundry_settlements/foundry_tutorial/defence.json"),
        include_str!("../../data/foundry_settlements/foundry_tutorial/materials_power.json"),
        include_str!("../../data/foundry_settlements/foundry_tutorial/wider_world.json"),
        include_str!("../../data/foundry_settlements/foundry_tutorial/other_mods.json"),
    ];
    let (book, errors) = Book::load(
        files
            .iter()
            .enumerate()
            .map(|(i, json)| (i.to_string(), (*json).to_owned()))
            .collect(),
    );
    assert!(errors.is_empty(), "{errors:?}");
    for entry in book.steps(&Mods::new()) {
        if let Some(page) = &entry.step.guide {
            assert!(
                crate::engine::guide_pages::PAGES
                    .iter()
                    .any(|p| p.0 == page),
                "{page}"
            );
        }
    }
}
