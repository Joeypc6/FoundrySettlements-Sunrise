//! RES3: the search box and the queue's notes over the top of the research map.

use super::*;
use crate::core::ui::research::{Research, title};
use crate::core::ui::research_search::Search;

pub const STRIP_H: f32 = 13.0;
const NOTE_MIN: f32 = 24.0;
const NOTE_MAX: f32 = 64.0;
const MORE_W: f32 = 18.0;

impl C<'_> {
    /// Draws the strip (`area` is the free part of the map) and returns the rectangles that cover cards.
    pub(super) fn research_strip(
        &mut self,
        r: &Research,
        area: Rect,
        manage: bool,
        search: Search<'_>,
    ) -> Vec<Rect> {
        let strip = [area[0], area[1], area[2], STRIP_H];
        self.fill(strip, 0xFFD6C08A);
        let box_w = 100.0_f32.min((area[2] * 0.45).floor());
        let input = [
            area[0] + area[2] - box_w,
            area[1] + 1.0,
            box_w,
            STRIP_H - 2.0,
        ];
        self.fill(input, 0xFFFDF6E3);
        research_map::border(
            &mut self.cmds,
            input,
            if search.focused {
                0xFF9C4D22
            } else {
                0xFF765B3D
            },
            input,
        );
        let mut shown = if search.query.is_empty() && !search.focused {
            self.key("ui.foundry_settlements.stock_search")
        } else {
            search.query.to_owned()
        };
        while !shown.is_empty() && self.w(&shown) > box_w - 8.0 {
            shown.remove(0);
        }
        if search.focused {
            shown.push('_');
        }
        self.text(&shown, input[0] + 3.0, input[1] + 2.0, INK, false);
        self.hit(input, Target::ResearchSearch, true, None);

        let avail = (area[2] - box_w - 4.0).max(0.0);
        if r.queue.is_empty() {
            let tip = self.key("ui.foundry_settlements.research_queue_hint");
            self.info([area[0], area[1], avail, STRIP_H], tip);
        }
        let fit = (avail / (NOTE_MIN + 2.0)).floor() as usize;
        let shown = if r.queue.len() <= fit {
            r.queue.len()
        } else {
            ((avail - MORE_W) / (NOTE_MIN + 2.0)).max(0.0).floor() as usize
        };
        let room = if shown < r.queue.len() {
            avail - MORE_W
        } else {
            avail
        };
        let note_w = NOTE_MAX.min((room / shown.max(1) as f32 - 2.0).floor());
        for (i, id) in r.queue.iter().take(shown).enumerate() {
            let note = [
                area[0] + 1.0 + i as f32 * (note_w + 2.0),
                area[1] + 1.0,
                note_w,
                STRIP_H - 2.0,
            ];
            let name = self.txt(&title(id));
            self.fill(note, 0xFFFDF6E3);
            research_map::border(&mut self.cmds, note, 0xFF422D1D, note);
            let label = ellipsize(&format!("{} {name}", i + 1), note_w - 4.0, self.env.measure);
            self.text(&label, note[0] + 2.0, note[1] + 2.0, INK, false);
            let tip = if manage {
                format!(
                    "{name}\n{}",
                    self.key("ui.foundry_settlements.research_queue_remove")
                )
            } else {
                name
            };
            let target = Target::Send(self.id(Act::ResearchUnqueue, i as u16));
            self.hit(note, target, manage, Some(tip));
        }
        if shown < r.queue.len() {
            let rest = [
                area[0] + 1.0 + shown as f32 * (note_w.max(0.0) + 2.0),
                area[1] + 1.0,
                MORE_W,
                STRIP_H - 2.0,
            ];
            let names = r
                .queue
                .iter()
                .skip(shown)
                .map(|id| self.txt(&title(id)))
                .collect::<Vec<_>>()
                .join("\n");
            self.text(
                &format!("+{}", r.queue.len() - shown),
                rest[0] + 1.0,
                rest[1] + 2.0,
                INK,
                false,
            );
            self.info(rest, names);
        }

        let mut covered = vec![strip];
        if let Some(why) = &r.waiting {
            let why = self.txt(why);
            let text = self.fmt(
                "ui.foundry_settlements.research_queue_waits",
                vec![Txt::lit(why)],
            );
            let lines = self.wrap(&text, area[2] - 6.0);
            let h = lines.len() as f32 * 9.0 + 3.0;
            let banner = [area[0], area[1] + area[3] - h, area[2], h];
            self.fill(banner, 0xFFFDF6E3);
            for (i, line) in lines.iter().enumerate() {
                self.text(
                    line,
                    banner[0] + 3.0,
                    banner[1] + 2.0 + 9.0 * i as f32,
                    BAD,
                    false,
                );
            }
            covered.push(banner);
        }
        covered
    }
}
