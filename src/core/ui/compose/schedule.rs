//! The day plan window: a name column, 24 hour cells per colonist, a colour legend and the presets.

use super::paper::{PX, SIZE};
use super::{C, Cmd, Env, Frame, Target};
use crate::core::schedule::{HOURS, HourKind, Preset};
use crate::core::screens::Screen;
use crate::core::ui::ids::Act;
use crate::core::ui::layout::{BUTTON_H, INK, MUTED};
use crate::core::ui::list::{ListGeom, inside};
use crate::core::ui::registry::Window;
use crate::core::ui::schedule::{ScheduleRow, ScheduleView};
use crate::core::ui::sheet;
use crate::core::ui::view::{Txt, View};

pub const NAME_X: f32 = PX + 24.0;
const NAME_W: f32 = 82.0;
pub const GRID_X: f32 = PX + 108.0;
pub const CELL_W: f32 = 10.0;
const GRID_W: f32 = CELL_W * HOURS as f32;
const HINT_Y: f32 = 32.0;
const LEGEND_Y: f32 = 46.0;
const HOURS_Y: f32 = 62.0;
pub const ROWS_Y: f32 = 74.0;
pub const ROW_H: f32 = 13.0;
const ROWS_H: f32 = ROW_H * 8.0;
pub const PRESET_Y: f32 = 180.0;
const BUTTONS_PER_ROW: usize = 3;
const BUTTON_W: f32 = 112.0;
const GAP: f32 = 8.0;
const HIGHLIGHT: u32 = 0x38B8860B;
const PICKED: u32 = 0x70B8860B;

/// The cell colour of a kind; `Anything` is drawn as an empty box.
pub fn colour(kind: HourKind) -> Option<u32> {
    match kind {
        HourKind::Anything => None,
        HourKind::Work => Some(0xFF7FBF6A),
        HourKind::Sleep => Some(0xFF6C7FB8),
        HourKind::Leisure => Some(0xFFD6C766),
    }
}

pub fn geom(s: &ScheduleView) -> ListGeom {
    ListGeom::fixed(
        [NAME_X, ROWS_Y, GRID_X + GRID_W - NAME_X, ROWS_H],
        ROW_H,
        s.rows.len(),
    )
}

/// The row and hour under a point of the window; past the ends of a row counts as its first or last hour.
pub fn hour_at(s: &ScheduleView, at: [f32; 2], scroll: usize, row: Option<usize>) -> Option<(usize, usize)> {
    let column = ((at[0] - GRID_X) / CELL_W).floor();
    match row {
        Some(row) => Some((row, column.clamp(0.0, (HOURS - 1) as f32) as usize)),
        None if (0.0..HOURS as f32).contains(&column) => Some((geom(s).row_at(at, scroll)?, column as usize)),
        None => None,
    }
}

fn button_rect(n: usize) -> [f32; 4] {
    let (row, column) = (n / BUTTONS_PER_ROW, n % BUTTONS_PER_ROW);
    [NAME_X + column as f32 * (BUTTON_W + GAP), PRESET_Y + row as f32 * BUTTON_H, BUTTON_W, BUTTON_H]
}

pub fn compose(view: &View, s: &ScheduleView, scroll: usize, env: &Env) -> Frame {
    let geom = geom(s);
    let scroll = geom.clamp(scroll as i64);
    let mut c = C {
        env,
        cmds: Vec::new(),
        hits: Vec::new(),
        cuts: Vec::new(),
        extra_tabs: view.extra_tabs.clone(),
        scroll: scroll as u16,
    };
    c.paper_page(
        Some(Window::Colony),
        view.hidden_tabs,
        sheet::tab_of(Screen::SCHEDULE),
        Act::SheetTab,
        &view.title,
    );
    let hint = c.key(if s.copying {
        "ui.foundry_settlements.schedule_hint_copy"
    } else if s.brush.is_some() {
        "ui.foundry_settlements.schedule_hint_brush"
    } else {
        "ui.foundry_settlements.schedule_hint"
    });
    c.center(&hint, NAME_X, 352.0, HINT_Y, MUTED, false);
    for (n, kind) in HourKind::ALL.into_iter().enumerate() {
        let x = NAME_X + n as f32 * 88.0;
        c.hour_cell([x, LEGEND_Y, CELL_W - 1.0, ROW_H - 2.0], kind);
        let label = c.txt(&Txt::from(kind.line()));
        c.fit(&label, x + CELL_W + 3.0, LEGEND_Y + 2.0, 72.0, INK);
        let area = [x - 2.0, LEGEND_Y - 2.0, 86.0, ROW_H + 1.0];
        if s.brush == Some(kind) {
            c.frame(area, 0xFFB8860B);
        }
        let tip = c.key(if view.manage { "ui.foundry_settlements.schedule_brush_tip" } else { "ui.foundry_settlements.no_rights" });
        let target = Target::Send(c.id(Act::ScheduleBrush, n as u16));
        c.hit(area, target, view.manage, Some(tip));
    }
    for hour in (0..HOURS).step_by(4) {
        c.center(
            &hour.to_string(),
            GRID_X + hour as f32 * CELL_W - CELL_W,
            3.0 * CELL_W,
            HOURS_Y,
            MUTED,
            false,
        );
    }
    c.fill([NAME_X, ROWS_Y - 2.0, geom.rect[2], 1.0], 0x40000000);
    let over = geom.row_at(env.pointer, scroll);
    for row in geom.window(scroll) {
        if let Some([x, y, w, h]) = geom.row_rect(row, scroll) {
            if s.picked.is_some_and(|p| usize::from(p) == row) {
                c.fill([x, y, w, h], PICKED);
            } else if over == Some(row) {
                c.fill([x, y, w, h], HIGHLIGHT);
            }
            c.schedule_row(view.manage, s, &s.rows[row], (row - scroll, y));
        }
    }
    if s.rows.is_empty() {
        let text = c.key("ui.foundry_settlements.citizens_empty");
        c.center(&text, NAME_X, geom.rect[2], ROWS_Y + 20.0, MUTED, false);
    }
    if s.picked.is_some() {
        for (n, preset) in Preset::ALL.into_iter().enumerate() {
            let label = c.txt(&Txt::from(preset.line()));
            let target = Target::Send(c.id(Act::SchedulePreset, n as u16));
            c.small_button(
                button_rect(n),
                &label,
                view.manage,
                target,
                None,
                false,
            );
        }
        let label = c.key("ui.foundry_settlements.schedule_copy");
        let tip = c.key("ui.foundry_settlements.schedule_copy_tip");
        let target = Target::Send(c.id(Act::ScheduleCopy, 0));
        c.small_button(
            button_rect(Preset::ALL.len()),
            &label,
            view.manage,
            target,
            view.manage.then_some(tip),
            s.copying,
        );
    } else if s.more > 0 {
        let text = c.txt(&Txt::Key {
            key: "ui.foundry_settlements.sheet_more".into(),
            args: vec![Txt::lit(s.more.to_string())],
        });
        c.fit(&text, NAME_X + 2.0, PRESET_Y + 4.0, 352.0, MUTED);
    }
    c.paper_footer(true);
    let list = c.scrollbar(geom, scroll);
    let tip = c
        .hits
        .iter()
        .rev()
        .find(|h| inside(h.rect, env.pointer))
        .and_then(|h| h.tip.clone());
    if let Some(tip) = tip {
        let lines = c.tip_lines(&tip);
        c.cmds.push(Cmd::Tooltip(lines));
    }
    Frame {
        size: SIZE,
        cmds: c.cmds,
        hits: c.hits,
        list,
        scroll,
        pan: None,
        cuts: c.cuts,
    }
}

impl C<'_> {
    fn hour_cell(&mut self, r: [f32; 4], kind: HourKind) {
        match colour(kind) {
            Some(argb) => self.fill(r, argb),
            None => self.frame(r, 0x60000000),
        }
    }

    fn schedule_row(
        &mut self,
        manage: bool,
        s: &ScheduleView,
        p: &ScheduleRow,
        (shown, y): (usize, f32),
    ) {
        self.table_cell(&p.name, NAME_X + 2.0, y + 3.0, NAME_W - 4.0, INK);
        let name_area = [NAME_X, y, NAME_W, ROW_H];
        let tip = self.hovered(name_area).then(|| {
            let help = if s.copying {
                "ui.foundry_settlements.schedule_name_copy"
            } else {
                "ui.foundry_settlements.schedule_name_pick"
            };
            format!("{}\n{}", p.name, self.key(help))
        });
        let target = Target::Send(self.id(Act::ScheduleName, shown as u16));
        self.hit(name_area, target, true, tip);
        for (hour, kind) in p.plan.0.into_iter().enumerate() {
            let x = GRID_X + hour as f32 * CELL_W;
            let area = [x, y, CELL_W, ROW_H];
            self.hour_cell([x, y + 1.0, CELL_W - 1.0, ROW_H - 2.0], kind);
            let target = Target::Send(self.id(Act::ScheduleCell, (shown * HOURS + hour) as u16));
            let tip = self.hovered(area).then(|| {
                let at = format!("{hour:02}:00");
                let mut lines = vec![
                    p.name.clone(),
                    format!("{at} - {}", self.txt(&Txt::from(kind.line()))),
                ];
                lines.push(self.key(if manage && s.brush.is_some() {
                    "ui.foundry_settlements.schedule_hint_brush"
                } else if manage {
                    "ui.foundry_settlements.schedule_click"
                } else {
                    "ui.foundry_settlements.no_rights"
                }));
                lines.join("\n")
            });
            self.hit(area, target, manage, tip);
        }
    }
}
