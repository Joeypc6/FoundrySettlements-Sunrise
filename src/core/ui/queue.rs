//! #676: the colonist window's "Next tasks" rows: what a builder has lined up, with a button to move a task to the front and one to drop it.

use super::body::OVERVIEW;
use super::paper::{Row, Rows, Tone};
use super::registry::{SectionDef, TabCtx};
use super::view::Txt;
use crate::core::screens::Click;

pub const QUEUE: SectionDef = SectionDef {
    tab: OVERVIEW.id,
    order: 90,
    header: Some("ui.foundry_settlements.queue_header"),
    visible: |x: &TabCtx| {
        x.colonist()
            .is_some_and(|c| c.prisoner.is_none() && !c.queue.is_empty())
    },
    build: |b, x| {
        if let Some(c) = x.colonist() {
            rows(b, c.id)
        }
    },
};

fn rows(b: &mut Rows, id: crate::core::ColonistId) {
    let lines = b.camp.queue_lines(id);
    let last = lines.len().saturating_sub(1);
    for (index, line) in lines {
        b.push(Row::text(Txt::from(line), Tone::Muted));
        b.button(
            None,
            Txt::key("ui.foundry_settlements.queue_front"),
            None,
            Click::QueueFront { id, index },
            index > 0,
            false,
        );
        b.button(
            None,
            Txt::key("ui.foundry_settlements.queue_remove"),
            None,
            Click::QueueRemove { id, index },
            index <= last,
            false,
        );
    }
}
