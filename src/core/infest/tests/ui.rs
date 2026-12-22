//! I7: page rows, clicks, Jade lines.

use crate::core::camp::Camp;
use crate::core::infest::ui::{apply, hive_lines, marked_line, view};
use crate::core::infest::{InfestClick, Settings, SiteKind, sites};
use crate::core::screens::{Click, Live, Screen};

const OWNER: u128 = 1;

fn camp() -> Camp {
    let mut camp = Camp::new(OWNER, "Mine", [0, 64, 0]);
    sites::register_spawner(
        &mut camp,
        [1, 2, 3],
        super::super::INSECTS[0],
        &Settings::default(),
    )
    .unwrap();
    camp
}

#[test]
fn page_lists_sites_and_the_button_toggles_clearing() {
    let mut camp = camp();
    let id = camp.infest_sites[0].id;
    let (_, targets) = view(&camp, OWNER, &Live::default(), 0).unwrap();
    let click = Click::Infest(InfestClick::SetClear {
        site: id,
        clear: true,
    });
    assert!(targets.rows.contains(&click));
    assert_eq!(
        apply(
            &mut camp,
            Screen::Infestation,
            &InfestClick::SetClear {
                site: id,
                clear: true
            }
        ),
        Some(Screen::Infestation)
    );
    assert!(camp.infest_sites[0].clear);
    let (_, targets) = view(&camp, OWNER, &Live::default(), 0).unwrap();
    assert!(targets.rows.contains(&Click::Infest(InfestClick::SetClear {
        site: id,
        clear: false
    })));
}

#[test]
fn a_click_from_another_screen_or_for_a_gone_site_changes_nothing() {
    let mut camp = camp();
    let id = camp.infest_sites[0].id;
    apply(
        &mut camp,
        Screen::Camp,
        &InfestClick::SetClear {
            site: id,
            clear: true,
        },
    );
    apply(
        &mut camp,
        Screen::Infestation,
        &InfestClick::SetClear {
            site: id + 1,
            clear: true,
        },
    );
    assert!(!camp.infest_sites[0].clear);
}

#[test]
fn a_stranger_may_not_mark_a_site() {
    let camp = camp();
    let click = Click::Infest(InfestClick::SetClear {
        site: 1,
        clear: true,
    });
    let need = crate::core::screens::click_needs(&click).unwrap();
    assert!(!camp.can(99, need));
}

#[test]
fn an_empty_page_still_opens() {
    let camp = Camp::new(OWNER, "Mine", [0, 64, 0]);
    assert!(view(&camp, OWNER, &Live::default(), 0).is_some());
}

#[test]
fn jade_lines_for_hives_and_marks() {
    assert_eq!(
        hive_lines(2, Some(48_000), false).to_english(),
        "Insects 2, next hive in 40:00"
    );
    assert_eq!(
        hive_lines(0, None, false).to_english(),
        "Insects 0, next hive in -"
    );
    assert_eq!(
        hive_lines(2, Some(1), true).to_english(),
        "Dormant (too cold)"
    );
    let mut camp = camp();
    assert!(marked_line(&camp, [1, 2, 3]).is_none());
    camp.infest_sites[0].clear = true;
    assert_eq!(
        marked_line(&camp, [1, 2, 3]).unwrap().to_english(),
        "Marked for clearing"
    );
    assert_eq!(camp.infest_sites[0].kind, SiteKind::Spawner);
}

#[test]
fn known_sites_are_marked_on_the_map_for_members() {
    use crate::core::map::{self, Areas, Colony, Visited};
    let camp = camp();
    let colonies = [Colony::of(&camp)];
    let mut areas: Option<Areas> = None;
    map::refresh(
        &mut areas,
        colonies.iter().map(|c| c.claim.clone()).collect(),
    );
    let marks = |player| {
        map::view(
            areas.as_ref().unwrap(),
            &colonies,
            &Visited::new(),
            &crate::core::diplomacy::Roster::new(1),
            player,
            [0, 64, 0],
        )
        .marks
    };
    assert_eq!(
        marks(OWNER)
            .iter()
            .map(|m| (m.letter, m.pos))
            .collect::<Vec<_>>(),
        [(map::INFEST_LETTER, [1, 2, 3])]
    );
    assert!(marks(99).is_empty());
}
