//! #676: the colonist window's "Next tasks" rows: what a builder has lined up, with a button to move a task to the front and one to drop it.

use super::body::OVERVIEW;
use super::paper::{Opt, Rows, Tone};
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
    for (index, line) in b.camp.queue_lines(id) {
        let front = Opt::new(Txt::key("ui.foundry_settlements.queue_front"), Click::QueueFront { id, index });
        b.entry("", Txt::from(line), Txt::lit(""), Tone::Muted, None, vec![
            front.ok_or(index > 0, Txt::key("ui.foundry_settlements.queue_is_first")),
            Opt::new(Txt::key("ui.foundry_settlements.queue_remove"), Click::QueueRemove { id, index }),
        ]);
    }
}
