//! UI-L1 regressions for the build palette's tiles and hover card.

use super::*;
use crate::core::ui::view::BuildMaterial;

const SMALLEST: [f32; 2] = [427.0, 240.0];
const VIEWPORTS: [[f32; 2]; 5] = [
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

impl Card {
    /// The body rows in order, each once, without the scroll footer.
    fn rows(&self) -> Vec<(String, [f32; 2])> {
        let body = |page: &[Cmd]| -> Vec<(String, [f32; 2])> {
            page.iter()
                .filter_map(|cmd| match cmd {
                    Cmd::Text { text, at, .. }
                        if !(self.pages.len() > 1
                            && at[1] == self.rect[1] + self.rect[3] - 15.0) =>
                    {
                        Some((text.clone(), *at))
                    }
                    _ => None,
                })
                .collect()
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
                .map(|(text, _)| text)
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
            let tops: Vec<f32> = page
                .iter()
                .filter_map(|cmd| match cmd {
                    Cmd::Text { at, .. } => Some(at[1]),
                    _ => None,
                })
                .collect();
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
                        .filter(|(text, _)| text.split_whitespace().any(|word| word == count))
                        .count(),
                    1,
                    "{viewport:?} {name}: {count} in {rows:?}"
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
                .position(|(text, _)| text.contains(needle))
                .unwrap_or_else(|| panic!("{viewport:?}: no {needle} in {rows:?}"))
        };
        assert!(
            at("Mauer") < at("Forschung")
                && at("Forschung") < at("Stufe 2")
                && at("Stufe 2") < at("0/64"),
            "{viewport:?}: {rows:?}"
        );
    }
}

#[test]
#[ignore = "UI-L1: with a full grid at 427x240 the card holds one row, so the lock reason is hidden until scrolled"]
fn smallest_viewport_shows_the_lock_reason_without_scrolling() {
    let mut tile = entry("Mauer", Vec::new());
    tile.lock = Some(Txt::lit("Forschung nötig"));
    let shown = card(&palette(&tile, 60), 2, SMALLEST).first_page();
    assert!(shown.contains("Forschung nötig"), "{shown}");
}

#[test]
#[ignore = "UI-L1: with a full grid at 427x240 the card holds one row, so no material count shows until scrolled"]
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
#[ignore = "UI-L1: the card's scroll footer is a hardcoded English string"]
fn scroll_footer_is_translated() {
    let shown = card(
        &palette(&entry(LONG_TITLE, vec![material("Stone", 0, 64)]), 60),
        2,
        SMALLEST,
    )
    .first_page();
    assert!(!shown.contains("Scroll "), "{shown}");
}

#[test]
#[ignore = "UI-L1: a wrapped material row's continuation lines drop back under the item icon"]
fn wrapped_material_lines_keep_the_text_indent() {
    let card = card(
        &palette(&entry("Mauer", vec![material(LONG_NAME, 0, 64)]), 1),
        2,
        [960.0, 540.0],
    );
    let rows = card.rows();
    let first = rows
        .iter()
        .position(|(text, _)| text.starts_with("Glattgeschliffene"))
        .expect("material row");
    let last = rows
        .iter()
        .position(|(text, _)| text.ends_with("0/64"))
        .expect("count row");
    assert!(last > first, "the name must wrap");
    assert!(
        rows[first..=last]
            .iter()
            .all(|(_, at)| at[0] == rows[first].1[0]),
        "{rows:?}"
    );
}
