//! I7: town hall Infestation page view and click handling (specs/INFESTATION.md 6, 8).

use super::{InfestClick, Site, clear};
use crate::core::camp::Camp;
use crate::core::screens::{Click, Live, Screen};
use crate::core::ui::build::Targets;
use crate::core::ui::paper::{Row, Rows, Tone};
use crate::core::ui::sheet::{self, Sheet};
use crate::core::ui::view::{Body, Txt, View};
use crate::core::{Line, Pos};
use crate::line;

/// Horizontal blocks from the town hall, and blocks below it (negative: above).
pub fn place(camp: &Camp, pos: Pos) -> (u32, i32) {
    let hall = camp.hall.unwrap_or(camp.center);
    (
        crate::core::markers::distance_blocks(hall, pos),
        hall[1].saturating_sub(pos[1]),
    )
}

fn detail_line(camp: &Camp, live: &Live, site: &Site) -> Txt {
    let (distance, depth) = place(camp, site.pos);
    let insects = live
        .infest
        .iter()
        .find(|i| i.0 == site.id)
        .map_or_else(|| "?".to_owned(), |i| i.1.to_string());
    Txt::from(line!(
        "screen.foundry_settlements.infest_detail",
        "%s blocks away, depth %s, insects alive: %s",
        distance,
        depth,
        insects
    ))
}

fn row_line(site: &Site) -> Txt {
    let at = crate::core::line::coords(site.pos);
    Txt::from(line!(
        "screen.foundry_settlements.infest_row",
        "%s at %s",
        site.kind.line(),
        at
    ))
}

pub(crate) fn view(camp: &Camp, viewer: u128, live: &Live, scroll: u16) -> Option<(View, Targets)> {
    let screen = Screen::Infestation;
    let mut b = Rows::new(camp, viewer);
    if camp.infest_sites.is_empty() {
        b.push(Row::text(
            Txt::key("message.foundry_settlements.infest_none"),
            Tone::Muted,
        ));
    }
    for site in &camp.infest_sites {
        let wanted = clear::wanted(site, &camp.rt.infest_rules);
        let (label, clear) = if wanted {
            ("screen.foundry_settlements.infest_leave", false)
        } else {
            ("screen.foundry_settlements.infest_clear", true)
        };
        let click = Click::Infest(InfestClick::SetClear {
            site: site.id,
            clear,
        });
        b.button(
            Some(row_line(site)),
            Txt::key(label),
            None,
            click,
            true,
            wanted,
        );
        b.push(Row::text(detail_line(camp, live, site), Tone::Muted));
        if !site.left && clear::auto_clear(site.kind, &camp.rt.infest_rules) {
            b.push(Row::text(
                Txt::key("screen.foundry_settlements.infest_auto"),
                Tone::Muted,
            ));
        }
    }
    let sheet = Sheet {
        rows: b,
        title: Txt::key("screen.foundry_settlements.infest_title"),
        sub: Txt::lit(camp.name.clone()),
        tab: sheet::tab_of(screen),
        row_h: 20,
        back: Screen::Camp,
        body: Body::Zones,
    };
    Some(sheet::finish(camp, screen, viewer, scroll, sheet))
}

/// Rank is checked by the caller (`click_needs`).
pub(crate) fn apply(camp: &mut Camp, screen: Screen, click: &InfestClick) -> Option<Screen> {
    let InfestClick::SetClear { site, clear } = *click;
    if screen == Screen::Infestation {
        if let Some(s) = camp.infest_sites.iter_mut().find(|s| s.id == site) {
            s.clear = clear;
            s.left = !clear;
        }
    }
    Some(screen)
}

pub fn marked_line(camp: &Camp, pos: Pos) -> Option<Line> {
    camp.infest_sites
        .iter()
        .any(|s| s.clear && (s.pos == pos || s.cells.contains(&pos)))
        .then(|| {
            line!(
                "message.foundry_settlements.jade_marked_clearing",
                "Marked for clearing"
            )
        })
}

/// `until_spread` is `None` when the hive will not spread.
pub fn hive_lines(insects: usize, until_spread: Option<u64>, dormant: bool) -> Line {
    if dormant {
        return line!(
            "message.foundry_settlements.jade_hive_dormant",
            "Dormant (too cold)"
        );
    }
    let next = until_spread.map_or_else(
        || "-".to_owned(),
        |t| {
            let secs = t.div_ceil(20);
            format!("{}:{:02}", secs / 60, secs % 60)
        },
    );
    line!(
        "message.foundry_settlements.jade_hive",
        "Insects %s, next hive in %s",
        insects,
        next
    )
}
