//! UI-L1 regressions for the build palette's tiles and hover card.

use super::*;
use crate::core::build_menu::Category;
use crate::core::ui::no_cut_tests::mc_measure;

const SMALLEST: [f32; 2] = [427.0, 240.0];
const VIEWPORTS: [[f32; 2]; 6] = [
    [320.0, 240.0],
    SMALLEST,
    [480.0, 270.0],
    [640.0, 360.0],
    [746.0, 420.0],
    [960.0, 540.0],
];
const TILE_BROWN: u32 = 0xFF6E4A2D;
const LONG_TITLE: &str = "Außerordentlich verstärkte Verteidigungsanlagenerweiterungsplattform mit Fackelhaltern und Beobachtungsposten";
const LONG_NAME: &str =
    "Glattgeschliffene Schwarzsteinziegeltreppenverbundbauteile aus Tiefenschiefer";

fn measure(s: &str) -> f32 {
    s.chars().count() as f32 * 6.0
}

fn tr(key: &str) -> Option<String> {
    Some(
        match key {
            "ui.foundry_settlements.build_size" => "Größe",
            "ui.foundry_settlements.build_work_spot" => "Arbeitsplatz",
            "ui.foundry_settlements.build_card_scroll" => "Scrollen %s/%s",
            _ => "Kategorie",
        }
        .into(),
    )
}

fn env(pointer: [f32; 2]) -> Env<'static> {
    Env {
        measure: &measure,
        tr: &tr,
        pointer,
        pressed: None,
    }
}

fn material(name: &str, have: u32, need: u32) -> BuildMaterial {
    BuildMaterial {
        item: format!("test:{need}"),
        name: Txt::lit(name),
        have,
        need,
    }
}

fn entry(title: &str, materials: Vec<BuildMaterial>) -> BuildTile {
    BuildTile {
        kind: BuildTileKind::Entry,
        icon: "minecraft:stone".into(),
        title: Txt::lit(title),
        cost: Txt::lit(""),
        lock: None,
        tip: None,
        purpose: None,
        materials,
        size: Some([3, 3, 3]),
        work_spot: true,
        has_materials: false,
        enabled: true,
    }
}

/// Cancel and Deconstruct followed by `entries` copies of `tile`.
fn palette(tile: &BuildTile, entries: usize) -> BuildPalette {
    let mut tiles = vec![tile.clone(); entries + 2];
    tiles[0].kind = BuildTileKind::Cancel;
    tiles[1].kind = BuildTileKind::Deconstruct;
    BuildPalette { category: 0, tiles }
}

fn tile_hits(frame: &Frame) -> Vec<(usize, Rect, Target)> {
    frame
        .hits
        .iter()
        .filter_map(|h| match h.target {
            Target::Send(id) if id.act == Act::PaperRow => {
                Some((usize::from(id.row), h.rect, h.target))
            }
            _ => None,
        })
        .collect()
}

fn overlaps(a: Rect, b: Rect) -> bool {
    a[0] < b[0] + b[2] && b[0] < a[0] + a[2] && a[1] < b[1] + b[3] && b[1] < a[1] + a[3]
}

struct Card {
    rect: Rect,
    /// The card's own commands at every scroll offset, the unscrolled page first.
    pages: Vec<Vec<Cmd>>,
}

struct CardText {
    text: String,
    at: [f32; 2],
    count: Option<String>,
}

impl Card {
    /// The body rows in order, each once, without the scroll footer.
    fn rows(&self) -> Vec<CardText> {
        let body = |page: &[Cmd]| {
            let mut rows: Vec<CardText> = Vec::new();
            for cmd in page {
                let Cmd::Text { text, at, .. } = cmd else {
                    continue;
                };
                if self.pages.len() > 1 && at[1] == self.rect[1] + self.rect[3] - 19.0 {
                    continue;
                }
                match rows.last_mut() {
                    Some(row) if row.at[1] == at[1] => row.count = Some(text.clone()),
                    _ => rows.push(CardText {
                        text: text.clone(),
                        at: *at,
                        count: None,
                    }),
                }
            }
            rows
        };
        let mut rows = body(&self.pages[0]);
        for page in &self.pages[1..] {
            rows.extend(body(page).pop());
        }
        rows
    }

    fn first_page(&self) -> String {
        self.pages[0]
            .iter()
            .filter_map(|cmd| match cmd {
                Cmd::Text { text, .. } => Some(text.as_str()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
}

/// Hovers tile `index` and pages its card to the end.
fn card(p: &BuildPalette, index: usize, viewport: [f32; 2]) -> Card {
    let base = compose(p, 0, 0, viewport, &env([-1.0, -1.0]));
    let tile = tile_hits(&base)
        .into_iter()
        .find(|(row, ..)| *row == index)
        .expect("tile is on screen")
        .1;
    let pointer = [tile[0] + tile[2] / 2.0, tile[1] + tile[3] / 2.0];
    let mut state = HoverScroll::default();
    let mut pages = Vec::new();
    loop {
        let frame = compose_with_hover(p, 0, 0, viewport, &env(pointer), &mut state);
        assert_eq!(state.tile, Some(index), "no card for tile {index}");
        let start = frame
            .cmds
            .iter()
            .rposition(|cmd| matches!(cmd, Cmd::Fill { rect, .. } if *rect == state.card_rect))
            .expect("card background");
        pages.push(frame.cmds[start..].to_vec());
        if state.offset == state.max {
            break;
        }
        state.scroll(1);
    }
    Card {
        rect: state.card_rect,
        pages,
    }
}

fn squashed(s: &str) -> String {
    s.split_whitespace().collect()
}

#[test]
fn tile_hit_rects_are_the_drawn_rects() {
    let p = palette(
        &entry("Steinmauer mit Zinnen", vec![material("Stone", 0, 64)]),
        60,
    );
    for viewport in VIEWPORTS {
        for scroll in [0, 1, usize::MAX] {
            let frame = compose(&p, 0, scroll, viewport, &env([-1.0, -1.0]));
            let hits = tile_hits(&frame);
            let drawn: Vec<Rect> = frame
                .cmds
                .iter()
                .filter_map(|cmd| match cmd {
                    // The first brown fill is the category panel, not a tile.
                    Cmd::Fill {
                        rect,
                        argb: TILE_BROWN,
                    } => Some(*rect),
                    _ => None,
                })
                .skip(1)
                .collect();
            assert_eq!(
                drawn,
                hits.iter().map(|(_, rect, _)| *rect).collect::<Vec<_>>(),
                "{viewport:?} scroll {scroll}"
            );
            for &(index, rect, target) in &hits {
                for corner in [
                    [rect[0] + 0.5, rect[1] + 0.5],
                    [rect[0] + rect[2] - 0.5, rect[1] + rect[3] - 0.5],
                ] {
                    assert_eq!(
                        frame.hit_at(corner).map(|h| h.target),
                        Some(target),
                        "{viewport:?} tile {index}"
                    );
                }
                assert!(
                    rect[0] >= 0.0
                        && rect[1] >= 0.0
                        && rect[0] + rect[2] <= viewport[0]
                        && rect[1] + rect[3] <= viewport[1],
                    "{viewport:?} tile {index}"
                );
                assert!(
                    hits.iter()
                        .all(|&(other, o, _)| other == index || !overlaps(rect, o)),
                    "{viewport:?} tile {index}"
                );
            }
        }
    }
}

#[test]
fn hover_card_covers_neither_its_tile_nor_another_click_target() {
    let tile = entry(LONG_TITLE, vec![material(LONG_NAME, 0, 64); 6]);
    for viewport in VIEWPORTS {
        for entries in [1, 2, 3, 7, 60] {
            let p = palette(&tile, entries);
            let base = compose(&p, 0, 0, viewport, &env([-1.0, -1.0]));
            for (index, rect, _) in tile_hits(&base)
                .into_iter()
                .filter(|(index, ..)| *index >= 2)
            {
                let card = card(&p, index, viewport).rect;
                assert!(
                    !overlaps(card, rect),
                    "{viewport:?} {entries} entries: card {card:?} covers tile {index}"
                );
                for hit in &base.hits {
                    assert!(
                        !overlaps(card, hit.rect),
                        "{viewport:?} {entries} entries: card {card:?} covers {hit:?}"
                    );
                }
                assert!(
                    card[0] >= 0.0
                        && card[1] >= 0.0
                        && card[0] + card[2] <= viewport[0]
                        && card[1] + card[3] <= viewport[1]
                );
            }
        }
    }
}

#[test]
fn wrapped_card_lines_fit_the_card_and_lose_no_text() {
    let p = palette(&entry(LONG_TITLE, vec![material(LONG_NAME, 999, 1000)]), 60);
    for viewport in VIEWPORTS {
        let card = card(&p, 2, viewport);
        for page in &card.pages {
            for cmd in page {
                let Cmd::Text {
                    text, at, scale, ..
                } = cmd
                else {
                    continue;
                };
                assert_eq!(*scale, 1.0);
                assert!(
                    at[0] >= card.rect[0] + 6.0
                        && at[0] + measure(text) <= card.rect[0] + card.rect[2] - 6.0,
                    "{viewport:?}: {text}"
                );
            }
        }
        let shown = squashed(
            &card
                .rows()
                .into_iter()
                .map(|row| row.text)
                .collect::<Vec<_>>()
                .join(" "),
        );
        for full in [LONG_TITLE, LONG_NAME] {
            assert!(shown.contains(&squashed(full)), "{viewport:?}: {shown}");
        }
    }
}

#[test]
fn card_rows_never_overlap() {
    let p = palette(
        &entry(
            LONG_TITLE,
            vec![material(LONG_NAME, 0, 64), material("Stone", 999, 1000)],
        ),
        60,
    );
    for viewport in VIEWPORTS {
        let card = card(&p, 2, viewport);
        for page in &card.pages {
            let mut tops: Vec<f32> = page
                .iter()
                .filter_map(|cmd| match cmd {
                    Cmd::Text { at, .. } => Some(at[1]),
                    _ => None,
                })
                .collect();
            tops.dedup();
            assert!(
                tops.windows(2).all(|pair| pair[1] >= pair[0] + 9.0),
                "{viewport:?}: {tops:?}"
            );
            assert!(
                tops.iter().all(|top| *top >= card.rect[1] + 6.0
                    && top + 9.0 <= card.rect[1] + card.rect[3] - 6.0),
                "{viewport:?}: {tops:?}"
            );
            for cmd in page {
                let Cmd::Item { at, size, .. } = cmd else {
                    continue;
                };
                assert!(
                    tops.contains(&at[1]) && *size <= 10.0,
                    "{viewport:?}: icon at {at:?} is off its row"
                );
            }
        }
    }
}

#[test]
fn counts_are_shown_whole() {
    for name in ["Stone", LONG_NAME] {
        let p = palette(
            &entry(
                "Mauer",
                vec![material(name, 0, 64), material(name, 999, 1000)],
            ),
            60,
        );
        for viewport in VIEWPORTS {
            let rows = card(&p, 2, viewport).rows();
            for count in ["0/64", "999/1000"] {
                assert_eq!(
                    rows.iter()
                        .filter(|row| row.count.as_deref() == Some(count))
                        .count(),
                    1,
                    "{viewport:?} {name}: {count}"
                );
            }
        }
    }
}

#[test]
fn lock_reason_and_tip_come_before_materials() {
    let mut tile = entry("Mauer", vec![material("Stone", 0, 64)]);
    tile.lock = Some(Txt::lit("Forschung nötig"));
    tile.tip = Some(Txt::lit("Stufe 2"));
    tile.enabled = false;
    let p = palette(&tile, 60);
    for viewport in VIEWPORTS {
        let rows = card(&p, 2, viewport).rows();
        let at = |needle: &str| {
            rows.iter()
                .position(|row| row.text.contains(needle) || row.count.as_deref() == Some(needle))
                .unwrap_or_else(|| panic!("{viewport:?}: no {needle}"))
        };
        assert!(
            at("Mauer") < at("Forschung")
                && at("Forschung") < at("Stufe 2")
                && at("Stufe 2") < at("0/64"),
            "{viewport:?}"
        );
    }
}

#[test]

fn smallest_viewport_shows_the_lock_reason_without_scrolling() {
    let mut tile = entry("Mauer", Vec::new());
    tile.lock = Some(Txt::lit("Forschung nötig"));
    let shown = card(&palette(&tile, 60), 2, SMALLEST).first_page();
    assert!(shown.contains("Forschung nötig"), "{shown}");
}

#[test]

fn smallest_viewport_shows_a_material_count_without_scrolling() {
    let shown = card(
        &palette(&entry("Mauer", vec![material("Stone", 0, 64)]), 60),
        2,
        SMALLEST,
    )
    .first_page();
    assert!(shown.contains("0/64"), "{shown}");
}

#[test]
fn scroll_footer_is_translated() {
    let shown = card(
        &palette(&entry(LONG_TITLE, vec![material("Stone", 0, 64)]), 60),
        2,
        SMALLEST,
    )
    .first_page();
    assert!(
        shown.lines().any(|line| line.starts_with("Scrollen 1/")),
        "{shown}"
    );
}

#[test]
fn wrapped_material_lines_keep_the_text_indent() {
    let card = card(
        &palette(&entry("Mauer", vec![material(LONG_NAME, 0, 64)]), 1),
        2,
        [960.0, 540.0],
    );
    let rows = card.rows();
    let first = rows
        .iter()
        .position(|row| row.text.starts_with("Glattgeschliffene"))
        .expect("material row");
    let last = rows
        .iter()
        .position(|row| row.text.ends_with("Tiefenschiefer"))
        .expect("name end");
    assert!(last > first, "the name must wrap");
    assert_eq!(rows[first].count.as_deref(), Some("0/64"));
    assert!(rows[first..=last]
        .iter()
        .all(|row| row.at[0] == rows[first].at[0]));
}

#[test]
fn counts_share_a_right_aligned_column_and_missing_materials_come_first() {
    let tile = entry(
        "Mauer",
        vec![material("Stone", 70, 64), material("Glass", 0, 1000)],
    );
    let card = card(&palette(&tile, 60), 2, SMALLEST);
    let rows = card.rows();
    let counted: Vec<_> = rows
        .iter()
        .filter_map(|row| row.count.as_deref().map(|count| (row.text.as_str(), count)))
        .collect();
    assert_eq!(counted, [("Glass", "0/1000"), ("Stone", "70/64")]);
    for page in &card.pages {
        for cmd in page {
            let Cmd::Text { text, at, .. } = cmd else {
                continue;
            };
            if counted.iter().any(|(_, count)| count == text) {
                assert_eq!(at[0] + measure(text), card.rect[0] + card.rect[2] - 10.0);
            }
        }
    }
}

fn german(key: &str) -> Option<String> {
    let lang: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../assets/foundry_settlements/lang/de_de.json"
    ))
    .unwrap();
    lang.get(key)
        .and_then(|value| value.as_str())
        .map(str::to_owned)
}

#[test]
fn german_scale_four_uses_a_sixth_column() {
    let viewport = [560.0, 420.0];
    let p = palette(&entry("Mauer", Vec::new()), 40);
    let frame = compose(
        &p,
        0,
        0,
        viewport,
        &Env {
            measure: &mc_measure,
            tr: &german,
            pointer: [-1.0, -1.0],
            pressed: None,
        },
    );
    let hits = tile_hits(&frame);
    let bottom: Vec<_> = hits
        .iter()
        .filter(|(_, rect, _)| rect[1] == hits[0].1[1])
        .collect();
    assert_eq!(bottom.len(), 6);
    assert!(bottom
        .iter()
        .all(|(_, rect, _)| rect[0] + rect[2] <= viewport[0] - 2.0));
}

#[test]
fn wheel_rect_is_the_drawn_grid() {
    let p = palette(&entry("Mauer", Vec::new()), 80);
    for viewport in VIEWPORTS {
        let frame = compose(&p, 0, 0, viewport, &env([-1.0, -1.0]));
        let rect = frame.list.as_ref().expect("a scrolling grid").geom.rect;
        let hits = tile_hits(&frame);
        let top = hits
            .iter()
            .map(|(_, tile, _)| tile[1])
            .fold(f32::INFINITY, f32::min);
        let left = hits
            .iter()
            .map(|(_, tile, _)| tile[0])
            .fold(f32::INFINITY, f32::min);
        let right = hits
            .iter()
            .map(|(_, tile, _)| tile[0] + tile[2])
            .fold(0.0, f32::max);
        assert_eq!(
            [rect[0], rect[1], rect[0] + rect[2]],
            [left, top, right],
            "{viewport:?}"
        );
        assert!(hits
            .iter()
            .all(|(_, tile, _)| tile[1] + tile[3] <= rect[1] + rect[3]));
    }
}

#[test]
fn hidden_category_leaves_no_blank_slot() {
    let p = palette(&entry("Mauer", Vec::new()), 4);
    let hidden = 1 << Category::Structure as u8;
    let frame = compose(&p, hidden, 0, SMALLEST, &env([-1.0, -1.0]));
    let tabs: Vec<(u16, Rect)> = frame
        .hits
        .iter()
        .filter_map(|h| match h.target {
            Target::Send(id) if id.act == Act::PaperTab => Some((id.row, h.rect)),
            _ => None,
        })
        .collect();
    let shown: Vec<u16> = registry::shown(Window::Build, hidden)
        .map(|(slot, _)| u16::from(slot))
        .collect();
    assert_eq!(tabs.iter().map(|(row, _)| *row).collect::<Vec<_>>(), shown);
    assert_eq!(shown.len(), 7);
    for (at, (_, rect)) in tabs.iter().enumerate() {
        assert_eq!(rect[0], tabs[at % 2].1[0]);
        assert_eq!(rect[1], tabs[at - at % 2].1[1]);
    }
    let last = tabs[6].1;
    assert_eq!(last[0] + last[2], tabs[1].1[0] + tabs[1].1[2]);
    let Cmd::Fill { rect: panel, .. } = frame.cmds[0] else {
        panic!("expected panel")
    };
    assert_eq!(tabs[0].1[1] - panel[1], 3.0);
}

/// (icon top, icon size, caption top) of the tile at `rect`.
fn icon_and_caption(frame: &Frame, rect: Rect) -> (f32, f32, f32) {
    let inner = |at: [f32; 2]| inside(rect, at);
    let caption = frame
        .cmds
        .iter()
        .filter_map(|cmd| match cmd {
            Cmd::Text { at, .. } if inner(*at) => Some(at[1]),
            _ => None,
        })
        .fold(f32::INFINITY, f32::min);
    let icon = frame.cmds.iter().find_map(|cmd| match cmd {
        Cmd::Item { at, size, .. } if inner(*at) => Some((at[1], *size)),
        _ => None,
    });
    let (top, size) = icon.unwrap_or_else(|| {
        let bar = frame
            .cmds
            .iter()
            .find_map(|cmd| match cmd {
                Cmd::Fill { rect, argb: INK } if inner([rect[0], rect[1]]) => Some(*rect),
                _ => None,
            })
            .expect("glyph");
        (bar[1] - bar[3], bar[3] * 14.0)
    });
    (top, size, caption)
}

#[test]
fn a_row_shares_one_icon_band() {
    let mut p = palette(&entry("Mauer", Vec::new()), 8);
    p.tiles[2].title = Txt::lit("Sehr lange Mauer mit hohen Zinnen und Toren");
    p.tiles[3].kind = BuildTileKind::RemoveZone;
    p.tiles[3].icon.clear();
    let frame = compose(&p, 0, 0, [960.0, 540.0], &env([-1.0, -1.0]));
    let hits = tile_hits(&frame);
    let first_row: Vec<_> = hits
        .iter()
        .filter(|(_, rect, _)| rect[1] == hits[0].1[1])
        .map(|(_, rect, _)| (*rect, icon_and_caption(&frame, *rect)))
        .collect();
    assert!(first_row.len() > 3);
    let (top, size, _) = first_row[0].1;
    assert!(
        first_row
            .iter()
            .all(|(_, (t, s, _))| (t - top).abs() < 0.01 && (s - size).abs() < 0.01),
        "{first_row:?}"
    );
    let tallest = first_row
        .iter()
        .map(|(_, (.., caption))| *caption)
        .fold(f32::INFINITY, f32::min);
    assert!(
        first_row
            .iter()
            .any(|(_, (.., caption))| *caption > tallest),
        "captions must differ"
    );
    let rect = first_row[0].0;
    assert!(
        ((top - rect[1]) - (tallest - top - size)).abs() < 0.01,
        "{top} {size} {tallest}"
    );
    assert!(size <= 28.0);
}

#[test]
fn title_and_blocker_stay_while_the_card_scrolls() {
    let mut tile = entry(
        "Mauer",
        (0..30)
            .map(|i| material(&format!("Material{i}"), 0, i + 1))
            .collect(),
    );
    tile.lock = Some(Txt::lit("Forschung"));
    let p = palette(&tile, 60);
    for viewport in VIEWPORTS {
        let card = card(&p, 2, viewport);
        assert!(card.pages.len() > 1);
        for page in &card.pages {
            let texts: Vec<_> = page
                .iter()
                .filter_map(|cmd| match cmd {
                    Cmd::Text { text, at, .. } => Some((text.as_str(), at[1])),
                    _ => None,
                })
                .collect();
            assert_eq!(texts[0], ("Mauer", card.rect[1] + 6.0), "{viewport:?}");
            assert_eq!(texts[1], ("Forschung", card.rect[1] + 16.0), "{viewport:?}");
        }
        assert_eq!(
            card.rows().iter().filter(|row| row.count.is_some()).count(),
            30,
            "{viewport:?}"
        );
    }
}

#[test]
fn the_scroll_footer_shows_only_for_overflowing_content() {
    // 427x240 has room for eight rows: title, size, work spot and five materials.
    for (materials, overflows) in [(5, false), (6, true)] {
        let tile = entry(
            "Mauer",
            (0..materials)
                .map(|i| material("Stone", 0, i + 1))
                .collect(),
        );
        let card = card(&palette(&tile, 60), 2, SMALLEST);
        assert_eq!(
            card.first_page().contains("Scroll"),
            overflows,
            "{materials}: {}",
            card.first_page()
        );
        assert_eq!(card.pages.len() > 1, overflows);
    }
}

#[test]
fn only_entries_with_materials_get_a_badge() {
    let mut p = palette(&entry("Mauer", vec![material("Stone", 0, 64)]), 3);
    p.tiles[2].kind = BuildTileKind::RemoveZone;
    for tool in &mut p.tiles[..4] {
        tool.materials.clear();
    }
    let frame = compose(&p, 0, 0, [960.0, 540.0], &env([-1.0, -1.0]));
    let badges: Vec<Rect> = frame
        .cmds
        .iter()
        .filter_map(|cmd| match cmd {
            Cmd::Fill { rect, .. } if rect[2] == 4.0 && rect[3] == 4.0 => Some(*rect),
            _ => None,
        })
        .collect();
    let tile = tile_hits(&frame)[4].1;
    assert_eq!(badges, [[tile[0] + 2.0, tile[1] + 2.0, 4.0, 4.0]]);
}

fn arrows(frame: &Frame) -> Vec<(i64, Rect)> {
    frame
        .hits
        .iter()
        .filter_map(|h| match h.target {
            Target::Scroll(rows) => Some((rows, h.rect)),
            _ => None,
        })
        .collect()
}

#[test]
fn every_entry_is_reachable_and_arrows_show_where_more_is() {
    let long = entry(
        "Sehr lange Mauer mit hohen Zinnen, breiten Toren und Fackelhaltern",
        Vec::new(),
    );
    for tile in [entry("Mauer", Vec::new()), long] {
        for entries in [1, 2, 3, 4, 5, 17, 40] {
            let p = palette(&tile, entries);
            for viewport in [[320.0, 240.0], SMALLEST] {
                let env = Env {
                    measure: &mc_measure,
                    tr: &german,
                    pointer: [-1.0, -1.0],
                    pressed: None,
                };
                let max = compose(&p, 0, usize::MAX, viewport, &env).scroll;
                let mut seen = std::collections::BTreeSet::new();
                for scroll in 0..=max {
                    let frame = compose(&p, 0, scroll, viewport, &env);
                    seen.extend(tile_hits(&frame).into_iter().map(|(index, ..)| index));
                    let shown: Vec<i64> =
                        arrows(&frame).into_iter().map(|(rows, _)| rows).collect();
                    assert_eq!(
                        shown.contains(&1),
                        scroll < max,
                        "{viewport:?} {entries} at {scroll}"
                    );
                    assert_eq!(
                        shown.contains(&-1),
                        scroll > 0,
                        "{viewport:?} {entries} at {scroll}"
                    );
                    for (rows, rect) in arrows(&frame) {
                        assert_eq!(
                            frame
                                .hit_at([rect[0] + 5.0, rect[1] + 4.0])
                                .map(|h| h.target),
                            Some(Target::Scroll(rows))
                        );
                        assert!(tile_hits(&frame).iter().any(|(_, t, _)| inside(
                            *t,
                            [rect[0], rect[1]]
                        ) && inside(
                            *t,
                            [rect[0] + rect[2] - 1.0, rect[1] + rect[3] - 1.0]
                        )));
                    }
                }
                assert_eq!(
                    seen.into_iter().collect::<Vec<_>>(),
                    (0..entries + 2).collect::<Vec<_>>(),
                    "{viewport:?}"
                );
                let last = compose(&p, 0, max, viewport, &env);
                assert!(
                    tile_hits(&last)
                        .iter()
                        .any(|(index, ..)| *index == entries + 1),
                    "{viewport:?} {entries}"
                );
            }
        }
    }
}

#[test]
fn scroll_arrows_stay_off_the_pinned_tools() {
    let p = palette(&entry("Mauer", Vec::new()), 9);
    for viewport in [[320.0, 240.0], DEFAULT_VIEWPORT] {
        let max = compose(&p, 0, usize::MAX, viewport, &env([-1.0, -1.0])).scroll;
        assert!(max > 0, "{viewport:?}");
        for scroll in 0..=max {
            let frame = compose(&p, 0, scroll, viewport, &env([-1.0, -1.0]));
            let pinned: Vec<_> = tile_hits(&frame)
                .into_iter()
                .filter(|(index, ..)| *index < 2)
                .collect();
            assert_eq!(pinned.len(), 2);
            let shown = arrows(&frame);
            assert_eq!(
                shown.len(),
                usize::from(scroll > 0) + usize::from(scroll < max)
            );
            for &(rows, rect) in &shown {
                assert!(
                    pinned.iter().all(|(_, tile, _)| !overlaps(rect, *tile)),
                    "{viewport:?} {scroll}: {rect:?}"
                );
                assert!(
                    shown
                        .iter()
                        .all(|&(other, o)| other == rows || !overlaps(rect, o)),
                    "{viewport:?} {scroll}"
                );
                let middle = [rect[0] + rect[2] / 2.0, rect[1] + rect[3] / 2.0];
                assert_eq!(
                    frame.hit_at(middle).map(|h| h.target),
                    Some(Target::Scroll(rows))
                );
            }
            let (_, rect, target) = pinned[1];
            for x in 0..rect[2] as usize {
                for y in 0..rect[3] as usize {
                    let at = [rect[0] + x as f32 + 0.5, rect[1] + y as f32 + 0.5];
                    assert_eq!(
                        frame.hit_at(at).map(|h| h.target),
                        Some(target),
                        "{viewport:?} {scroll}: {at:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn wheel_areas_split_between_card_and_grid() {
    let p = palette(
        &entry(
            "Mauer",
            (0..30).map(|i| material("Stone", 0, i + 1)).collect(),
        ),
        200,
    );
    for viewport in VIEWPORTS {
        let base = compose(&p, 0, 0, viewport, &env([-1.0, -1.0]));
        let tiles = tile_hits(&base);
        let middle = |r: Rect| [r[0] + r[2] / 2.0, r[1] + r[3] / 2.0];
        let mut state = HoverScroll::default();
        let frame = compose_with_hover(&p, 0, 0, viewport, &env(middle(tiles[2].1)), &mut state);
        let grid = frame.list.expect("a scrolling grid").geom.rect;
        assert!(
            state.contains(middle(state.card_rect)) && !inside(grid, middle(state.card_rect)),
            "{viewport:?}"
        );
        assert!(state.contains(middle(tiles[2].1)), "{viewport:?}");
        for &(index, rect, _) in &tiles {
            assert!(inside(grid, middle(rect)), "{viewport:?}");
            assert_eq!(
                state.contains(middle(rect)),
                index == 2,
                "{viewport:?} tile {index}"
            );
        }
    }
}

#[test]
fn captions_keep_suffixes_whole_and_balance_two_lines() {
    for measure in [mc_measure as fn(&str) -> f32, measure] {
        for title in [
            "Battery Buffer ULV (1 slot)",
            "Battery buffer ulv 1",
            "Battery buffer lv 1",
            "Battery Buffer HV (16 slots)",
            "Warehouse 2",
        ] {
            let (scale, wrapped) = tile_lines(title, 60.0, &measure);
            assert!(
                wrapped.iter().all(|line| measure(line) * scale <= 60.0),
                "{title}: {wrapped:?}"
            );
            for line in &wrapped {
                assert!(
                    !line.chars().all(|ch| ch.is_ascii_digit()),
                    "{title}: {wrapped:?}"
                );
                assert_eq!(
                    line.matches('(').count(),
                    line.matches(')').count(),
                    "{title}: {wrapped:?}"
                );
            }
        }
    }
    assert_eq!(
        tile_lines("aaaa bb cccc", 48.0, &measure).1,
        ["aaaa", "bb cccc"]
    );
    assert_eq!(
        tile_lines("Iron block of", 60.0, &measure).1,
        ["Iron", "block of"]
    );
}

#[test]
fn locked_captions_use_the_muted_ink() {
    let mut tile = entry("Mauer", Vec::new());
    tile.lock = Some(Txt::lit("Forschung"));
    let frame = compose(&palette(&tile, 1), 0, 0, SMALLEST, &env([-1.0, -1.0]));
    let colour = frame.cmds.iter().find_map(|cmd| match cmd {
        Cmd::Text { text, argb, .. } if text == "Mauer" => Some(*argb),
        _ => None,
    });
    assert_eq!(colour, Some(MUTED));
}

#[test]
fn translated_catalogue_names_reach_caption_and_card() {
    let translated = |key: &str| match key {
        "block.minecraft.oak_planks" => Some("Eichenbretter".to_owned()),
        "block.minecraft.oak_log" => Some("Eichenstamm".to_owned()),
        other => tr(other),
    };
    let mut tile = entry("Mauer", vec![material("Stone", 0, 64)]);
    tile.title = Txt::key("block.minecraft.oak_planks");
    tile.materials[0].name = Txt::key("block.minecraft.oak_log");
    let mut p = palette(&tile, 1);
    // The tool tiles must not carry the entry's title, or their captions would
    // satisfy the "outside the tile" check without any hover card.
    p.tiles[0].title = Txt::key("test.cancel");
    p.tiles[1].title = Txt::key("test.deconstruct");
    let quiet = Env {
        measure: &measure,
        tr: &translated,
        pointer: [-1.0, -1.0],
        pressed: None,
    };
    let still = compose(&p, 0, 0, [960.0, 540.0], &quiet);
    let at = tile_hits(&still)[2].1;
    assert!(!still
        .cmds
        .iter()
        .any(|cmd| matches!(cmd, Cmd::Text { text, at: place, .. }
        if text == "Eichenbretter" && !inside(at, *place))));
    let hovered = Env {
        pointer: [at[0] + 1.0, at[1] + 1.0],
        ..quiet
    };
    let frame = compose(&p, 0, 0, [960.0, 540.0], &hovered);
    let texts: Vec<_> = frame
        .cmds
        .iter()
        .filter_map(|cmd| match cmd {
            Cmd::Text {
                text, at: place, ..
            } => Some((text.as_str(), *place)),
            _ => None,
        })
        .collect();
    assert!(
        texts
            .iter()
            .any(|(text, place)| *text == "Eichenbretter" && inside(at, *place)),
        "{texts:?}"
    );
    assert!(
        texts
            .iter()
            .any(|(text, place)| *text == "Eichenbretter" && !inside(at, *place)),
        "{texts:?}"
    );
    assert!(
        texts.iter().any(|(text, _)| *text == "Eichenstamm"),
        "{texts:?}"
    );
}

#[test]
fn card_text_and_icons_stay_clear_of_the_paper_border() {
    // The paper texture draws its border inside the card, up to about 8 px in.
    const SIDE: f32 = 10.0;
    const BOTTOM: f32 = 10.0;
    let materials = (0..30)
        .map(|i| material(&format!("{LONG_NAME} {i}"), 0, 999 + i))
        .collect();
    let p = palette(&entry("Mauer", materials), 60);
    for lang in ["en_us", "de_de"] {
        let path = format!(
            "{}/assets/foundry_settlements/lang/{lang}.json",
            env!("CARGO_MANIFEST_DIR")
        );
        let dict: std::collections::HashMap<String, String> =
            serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let tr = |key: &str| dict.get(key).cloned();
        let size_label = tr("ui.foundry_settlements.build_size").unwrap();
        for viewport in [[321.0, 241.0], [420.0, 244.0]] {
            let quiet = Env {
                measure: &mc_measure,
                tr: &tr,
                pointer: [-1.0, -1.0],
                pressed: None,
            };
            let tile = tile_hits(&compose(&p, 0, 0, viewport, &quiet))
                .into_iter()
                .find(|(index, ..)| *index == 2)
                .expect("tile is on screen")
                .1;
            let hovered = Env {
                pointer: [tile[0] + tile[2] / 2.0, tile[1] + tile[3] / 2.0],
                ..quiet
            };
            let mut state = HoverScroll::default();
            let mut size_seen = false;
            loop {
                let frame = compose_with_hover(&p, 0, 0, viewport, &hovered, &mut state);
                let [x, y, width, height] = state.card_rect;
                let start = frame
                    .cmds
                    .iter()
                    .rposition(
                        |cmd| matches!(cmd, Cmd::Fill { rect, .. } if *rect == state.card_rect),
                    )
                    .expect("card background");
                for cmd in &frame.cmds[start..] {
                    let (what, at, extent) = match cmd {
                        Cmd::Text { text, at, .. } => (text, at, [mc_measure(text), 9.0]),
                        Cmd::Item { item, at, size } => (item, at, [*size, *size]),
                        _ => continue,
                    };
                    size_seen |= what.starts_with(&size_label);
                    assert!(
                        at[0] >= x + SIDE
                            && at[0] + extent[0] <= x + width - SIDE
                            && at[1] + extent[1] <= y + height - BOTTOM,
                        "{lang} {viewport:?}: {what} at {at:?} in {:?}",
                        state.card_rect
                    );
                }
                if state.offset == state.max {
                    break;
                }
                state.scroll(1);
            }
            assert!(size_seen, "{lang} {viewport:?}: no size line");
        }
    }
}

fn shipped(lang: &str) -> std::collections::HashMap<String, String> {
    let path = format!(
        "{}/assets/foundry_settlements/lang/{lang}.json",
        env!("CARGO_MANIFEST_DIR")
    );
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

#[test]
fn tool_tiles_show_a_card_that_covers_no_tile() {
    let mut p = palette(&entry("Mauer", Vec::new()), 40);
    for (at, kind) in [
        BuildTileKind::Cancel,
        BuildTileKind::Deconstruct,
        BuildTileKind::RemoveZone,
    ]
    .into_iter()
    .enumerate()
    {
        p.tiles[at] = entry(["Abbrechen", "Abreißen", "Zone entfernen"][at], Vec::new());
        p.tiles[at].kind = kind;
        p.tiles[at].tip = Some(Txt::lit("Klicke auf Bauwerke, um sie abzureißen"));
        p.tiles[at].size = None;
        p.tiles[at].work_spot = false;
    }
    for viewport in [[321.0, 241.0], [420.0, 244.0]] {
        let base = compose(&p, 0, 0, viewport, &env([-1.0, -1.0]));
        for (index, rect, _) in tile_hits(&base).into_iter().filter(|(i, ..)| *i < 3) {
            let pointer = [rect[0] + rect[2] / 2.0, rect[1] + rect[3] / 2.0];
            let mut state = HoverScroll::default();
            let frame = compose_with_hover(&p, 0, 0, viewport, &env(pointer), &mut state);
            assert!(
                !frame.cmds.iter().any(|cmd| matches!(cmd, Cmd::Tooltip(_))),
                "{viewport:?} tile {index}: tooltip over the pointer"
            );
            let [x, y, width, height] = state.card_rect;
            assert!(
                width > 0.0
                    && x >= 0.0
                    && y >= 0.0
                    && x + width <= viewport[0]
                    && y + height <= viewport[1],
                "{viewport:?} tile {index}: {:?}",
                state.card_rect
            );
            assert!(
                base.hits
                    .iter()
                    .all(|hit| !overlaps(state.card_rect, hit.rect)),
                "{viewport:?} tile {index}: card covers a click target"
            );
            assert!(
                frame
                    .cmds
                    .iter()
                    .any(|cmd| matches!(cmd, Cmd::Text { text, .. } if text.starts_with("Klicke"))),
                "{viewport:?} tile {index}: tip missing"
            );
        }
    }
}

#[test]
fn every_caption_keeps_the_tile_bottom_padding() {
    // The tile's paper border reaches about 4 px up from the tile's bottom edge.
    const BOTTOM: f32 = 5.0;
    for lang in ["en_us", "de_de"] {
        let dict = shipped(lang);
        let tr = |key: &str| dict.get(key).cloned();
        let mut keys: Vec<_> = dict
            .keys()
            .filter(|key| key.starts_with("block.foundry_settlements."))
            .collect();
        keys.sort();
        assert!(keys.iter().any(|key| key.ends_with(".hut_warden")));
        let mut p = palette(&entry("Mauer", Vec::new()), keys.len());
        for (tile, key) in p.tiles[2..].iter_mut().zip(keys) {
            tile.title = Txt::key(key.as_str());
        }
        for viewport in [[321.0, 241.0], [420.0, 244.0], [642.0, 482.0]] {
            let quiet = Env {
                measure: &mc_measure,
                tr: &tr,
                pointer: [-1.0, -1.0],
                pressed: None,
            };
            let max = compose(&p, 0, usize::MAX, viewport, &quiet).scroll;
            for scroll in 0..=max {
                let frame = compose(&p, 0, scroll, viewport, &quiet);
                for (index, rect, _) in tile_hits(&frame) {
                    let captions: Vec<_> = frame
                        .cmds
                        .iter()
                        .filter_map(|cmd| match cmd {
                            Cmd::Text {
                                text, at, scale, ..
                            } if inside(rect, *at) => Some((text, at, *scale)),
                            _ => None,
                        })
                        .collect();
                    assert!(!captions.is_empty(), "{lang} {viewport:?} tile {index}");
                    for (text, at, scale) in captions {
                        assert!(
                            at[0] >= rect[0]
                                && at[0] + mc_measure(text) * scale <= rect[0] + rect[2]
                                && at[1] + 9.0 * scale <= rect[1] + rect[3] - BOTTOM + 0.01,
                            "{lang} {viewport:?} tile {index}: {text} at {at:?} in {rect:?}"
                        );
                    }
                }
            }
        }
    }
}
