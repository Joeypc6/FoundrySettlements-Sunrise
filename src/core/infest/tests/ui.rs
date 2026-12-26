//! I7: page rows, clicks, Jade lines.

use crate::core::camp::Camp;
use crate::core::infest::ui::{apply, hive_lines, marked_line, place, view};
use crate::core::infest::{InfestClick, Settings, Site, SiteKind, sites};
use crate::core::screens::{Click, Live, Screen};
use crate::core::ui::paper::{Row, Tone};
use crate::core::ui::paper_tests::control;
use crate::core::ui::view::{Body, Txt};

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

/// Whether the button of `click` is there to press, and whether it is the answer in force.
fn button(camp: &Camp, click: &Click) -> (bool, bool) {
    let (view, targets) = view(camp, OWNER, &Live::default(), 0).unwrap();
    let Body::Zones(paper) = view.body else { panic!("not a sheet") };
    let shown = control(&paper.rows, &targets, click).expect("a button");
    (shown.on, shown.marked)
}

#[test]
fn page_lists_sites_and_the_button_toggles_clearing() {
    let mut camp = camp();
    let id = camp.infest_sites[0].id;
    let answer = |clear| Click::Infest(InfestClick::SetClear { site: id, clear });
    // Both answers stand side by side, the one in force marked.
    assert_eq!([true, false].map(|clear| button(&camp, &answer(clear))), [(true, false), (true, true)]);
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
    assert_eq!([true, false].map(|clear| button(&camp, &answer(clear))), [(true, true), (true, false)]);
}

#[test]
fn an_auto_cleared_hive_offers_leave_and_can_be_marked_again() {
    let mut camp = camp();
    camp.infest_sites = vec![Site { id: 9, kind: SiteKind::Hive, pos: [5, 50, 5], outbreak: Some(1), ..Default::default() }];
    // Leaving is a change while clearing is in force, and the other way round.
    let offers = |camp: &Camp, clear| button(camp, &Click::Infest(InfestClick::SetClear { site: 9, clear })) == (true, false);
    assert!(offers(&camp, false));
    apply(&mut camp, Screen::Infestation, &InfestClick::SetClear { site: 9, clear: false });
    assert!(camp.infest_sites[0].left);
    assert!(offers(&camp, true));
    apply(&mut camp, Screen::Infestation, &InfestClick::SetClear { site: 9, clear: true });
    assert!(camp.infest_sites[0].clear && !camp.infest_sites[0].left);
    assert!(offers(&camp, false));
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
fn rows_show_distance_depth_and_live_insects() {
    let camp = camp();
    assert_eq!(place(&camp, [3, 54, 4]), (5, 10));
    assert_eq!(place(&camp, [0, 70, 0]), (0, -6));
    let id = camp.infest_sites[0].id;
    for (live, shown) in [
        (
            Live {
                infest: vec![(id, 3)],
                ..Default::default()
            },
            "3",
        ),
        (Live::default(), "?"),
    ] {
        let (view, _) = view(&camp, OWNER, &live, 0).unwrap();
        let Body::Zones(paper) = view.body else {
            panic!("not a sheet")
        };
        let want = Txt::from(crate::line!(
            "screen.foundry_settlements.infest_detail",
            "%s blocks away, depth %s, insects alive: %s",
            3_u32,
            62,
            shown.to_owned()
        ));
        assert!(paper.rows.iter().any(|r| matches!(r, Row::Choice { sub, tone: Tone::Muted, .. } if *sub == want)), "{:?}", paper.rows);
    }
}

#[test]
fn the_map_marks_one_place_per_outbreak_of_living_hives_for_members() {
    use crate::core::map::{self, Areas, Colony, Visited};
    let mut camp = camp();
    for (id, outbreak, pos) in [
        (10, 1, [5, 50, 5]),
        (11, 1, [7, 50, 5]),
        (12, 2, [9, 50, 5]),
    ] {
        camp.infest_sites.push(Site {
            id,
            kind: SiteKind::Hive,
            pos,
            outbreak: Some(outbreak),
            ..Default::default()
        });
    }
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
        [
            (map::INFEST_LETTER, [5, 50, 5]),
            (map::INFEST_LETTER, [9, 50, 5])
        ]
    );
    assert!(marks(99).is_empty());
}
