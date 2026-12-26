//! The Work window: slanted job names, one row per colonist, a fixed name column beside scrolling jobs.

use super::paper::{PX, SIZE};
use super::{C, Cmd, ColumnScroll, Env, Frame, Target};
use crate::core::passions::Passion;
use crate::core::screens::{Screen, work_item};
use crate::core::ui::ids::Act;
use crate::core::ui::layout::{ARROW, BUTTON_H, INK, MUTED, OFF, TITLE, button_texture};
use crate::core::ui::list::{ListGeom, Rect, inside};
use crate::core::ui::registry::Window;
use crate::core::ui::sheet;
use crate::core::ui::view::{Txt, View};
use crate::core::ui::work::{WorkRow, WorkView};
use crate::core::{WORKS, Work};
use std::f32::consts::SQRT_2;

pub const NAME_X: f32 = PX + 24.0;
const NAME_W: f32 = 82.0;
pub const GRID_X: f32 = PX + 108.0;
pub const CELL_W: f32 = 16.0;
/// Job columns shown at once.
pub const COLUMNS: usize = 15;
const GRID_W: f32 = CELL_W * COLUMNS as f32;
/// Where a slanted job name ends, just over its icon.
pub const NAME_END_Y: f32 = 98.0;
const ICON_Y: f32 = 100.0;
pub const ROWS_Y: f32 = 116.0;
pub const ROW_H: f32 = 13.0;
const ROWS_H: f32 = ROW_H * 7.0;
const BAR_Y: f32 = 209.0;
/// The button to the day plans, left of the slanted names.
const PLANS: Rect = [NAME_X, 80.0, 72.0, BUTTON_H];
/// Priority 1 to 4: cell colour and number colour, the first the strongest.
const PRIORITY: [(u32, u32); 4] = [(0xFF7FBF6A, 0xFF0C300C), (0xFFD6C766, 0xFF3F3800), (0xB0E0A25A, 0xFF5E2A00), (0x30000000, MUTED)];
const HIGHLIGHT: u32 = 0x38B8860B;
const GOLD: u32 = 0xFFB8860B;
/// A cell for work the colonist can never do.
pub const CANT: u32 = 0xC0701C1C;

pub fn geom(w: &WorkView) -> ListGeom {
    ListGeom::fixed([NAME_X, ROWS_Y, GRID_X + GRID_W - NAME_X, ROWS_H], ROW_H, w.rows.len())
}

pub fn compose(view: &View, w: &WorkView, scroll: usize, column: usize, env: &Env) -> Frame {
    let geom = geom(w);
    let scroll = geom.clamp(scroll as i64);
    let max = WORKS - COLUMNS;
    let column = column.min(max);
    let mut c = C { env, cmds: Vec::new(), hits: Vec::new(), cuts: Vec::new(), extra_tabs: view.extra_tabs.clone(), scroll: scroll as u16 };
    c.paper_page(Some(Window::Colony), view.hidden_tabs, sheet::tab_of(Screen::Work), Act::SheetTab, &view.title);
    let rows_bottom = ROWS_Y + geom.window(scroll).len() as f32 * ROW_H;
    let over_row = geom.row_at(env.pointer, scroll);
    let over_col = c.column_under(column, rows_bottom).filter(|_| !inside(PLANS, env.pointer));
    if let Some(row) = over_row.and_then(|r| geom.row_rect(r, scroll)) {
        c.fill(row, HIGHLIGHT);
    }
    if let Some(i) = over_col {
        c.fill([GRID_X + (i - column) as f32 * CELL_W, ICON_Y - 1.0, CELL_W, rows_bottom - ICON_Y + 1.0], HIGHLIGHT);
    }
    for (slot, i) in (column..column + COLUMNS).enumerate() {
        let work = Work::ALL[i];
        let x = GRID_X + slot as f32 * CELL_W;
        let name = c.job_name(work);
        let argb = if over_col == Some(i) { TITLE } else { INK };
        c.cmds.push(Cmd::Slanted { text: name, end: [x + CELL_W / 2.0, NAME_END_Y], argb });
        c.cmds.push(Cmd::Item { item: work_item(work).to_owned(), at: [x + 2.0, ICON_Y], size: 12.0 });
        let tip = c.job_tip(work);
        c.info([x, ICON_Y - 1.0, CELL_W, 14.0], tip);
    }
    let caption = c.key("message.foundry_settlements.colonist_cap");
    c.fit(&caption, NAME_X + 2.0, ICON_Y + 3.0, 48.0, MUTED);
    c.fill([NAME_X, ROWS_Y - 2.0, geom.rect[2], 1.0], 0x40000000);
    for row in geom.window(scroll) {
        if let Some([_, y, _, _]) = geom.row_rect(row, scroll) {
            c.work_row(view.manage, w.simple, &w.rows[row], (row - scroll, y), column);
        }
    }
    if w.rows.is_empty() {
        let s = c.key("ui.foundry_settlements.citizens_empty");
        c.center(&s, NAME_X, geom.rect[2], ROWS_Y + 20.0, MUTED, false);
    }
    if w.more > 0 {
        let s = c.txt(&Txt::Key { key: "ui.foundry_settlements.sheet_more".into(), args: vec![Txt::lit(w.more.to_string())] });
        c.fit(&s, NAME_X + 2.0, BAR_Y - 1.0, NAME_W - 4.0, MUTED);
    }
    c.column_bar(column, max);
    let plans = c.key("ui.foundry_settlements.schedule_open");
    let open = Target::Send(c.id(Act::ScheduleOpen, 0));
    c.small_button(PLANS, &plans, true, open, None, false);
    c.paper_footer(true);
    let (label, tip) = if w.simple {
        ("ui.foundry_settlements.work_manual_off", "ui.foundry_settlements.work_manual_off_tip")
    } else {
        ("ui.foundry_settlements.work_manual_on", "ui.foundry_settlements.work_manual_on_tip")
    };
    let (label, tip) = (c.key(label), c.key(tip));
    let target = Target::Send(c.id(Act::WorkMode, 0));
    let bw = (c.w(&label) + 10.0).ceil().max(160.0).min(176.0);
    c.small_button([PX + (400.0 - bw) / 2.0, 216.0, bw, BUTTON_H], &label, view.manage, target, Some(tip), !w.simple);
    let list = c.scrollbar(geom, scroll);
    let tip = c.hits.iter().rev().find(|h| inside(h.rect, env.pointer)).and_then(|h| h.tip.clone()).or_else(|| over_col.filter(|_| env.pointer[1] < ICON_Y - 1.0).map(|i| c.job_tip(Work::ALL[i])));
    if let Some(tip) = tip {
        let lines = c.tip_lines(&tip);
        c.cmds.push(Cmd::Tooltip(lines));
    }
    Frame { size: SIZE, cmds: c.cmds, hits: c.hits, list, scroll, pan: Some(ColumnScroll { column, max }), cuts: c.cuts }
}

impl C<'_> {
    fn job_name(&self, work: Work) -> String {
        self.txt(&Txt::from(work.title_line()))
    }

    fn job_tip(&self, work: Work) -> String {
        let desc = self.key(&format!("work_desc.foundry_settlements.{}", work.name()));
        std::iter::once(self.job_name(work)).chain(self.wrap(&desc, 180.0)).collect::<Vec<_>>().join("\n")
    }

    /// The job column under the pointer: on a cell, an icon, or along a slanted name.
    fn column_under(&self, column: usize, rows_bottom: f32) -> Option<usize> {
        let [px, py] = self.env.pointer;
        let on_name = py < ICON_Y - 1.0;
        if py < 27.0 || py >= rows_bottom.max(ICON_Y + 13.0) {
            return None;
        }
        let across = px - GRID_X + if on_name { NAME_END_Y - py } else { 0.0 };
        if !(0.0..GRID_W).contains(&across) {
            return None;
        }
        let i = column + (across / CELL_W) as usize;
        (!on_name || (NAME_END_Y - py) * SQRT_2 <= self.w(&self.job_name(Work::ALL[i])) + 6.0).then_some(i)
    }

    fn work_row(&mut self, manage: bool, simple: bool, p: &WorkRow, (shown, y): (usize, f32), column: usize) {
        self.table_cell(&p.name, NAME_X + 2.0, y + 3.0, NAME_W - 4.0, if p.child { OFF } else { INK });
        let who = match (p.child, p.hired) {
            (true, _) => format!("{}\n{}", p.name, self.key("ui.foundry_settlements.work_child")),
            (false, Some(w)) => {
                let job = Txt::from(Work::ALL[usize::from(w)].title_line());
                let hired = Txt::Key { key: "ui.foundry_settlements.work_hired_as".into(), args: vec![job] };
                format!("{}\n{}", p.name, self.txt(&hired))
            }
            (false, None) => p.name.clone(),
        };
        self.info([NAME_X, y, NAME_W, ROW_H], who);
        for (slot, i) in (column..column + COLUMNS).enumerate() {
            let x = GRID_X + slot as f32 * CELL_W;
            let area = [x, y, CELL_W, ROW_H];
            let hired = p.hired == Some(i as u8);
            self.work_cell([x + 1.0, y + 1.0, CELL_W - 2.0, ROW_H - 2.0], p.prio[i], simple, p.child, p.cant(i), hired);
            // A flame at the cell's left edge for a passion, a second at its right when it burns.
            let flames: &[f32] = match p.passion[i] {
                Passion::None => &[],
                Passion::Interested => &[0.0],
                Passion::Burning => &[0.0, 9.0],
            };
            if !p.child && !p.cant(i) {
                for dx in flames {
                    self.sprite("flame_small", [x + 1.5 + dx, y + 1.5, 4.0, 6.0]);
                }
            }
            let enabled = manage && !p.child && !hired && !p.cant(i);
            let target = Target::Send(self.id(Act::WorkCell, (shown * WORKS + i) as u16));
            let tip = self.hovered(area).then(|| self.cell_tip(manage, simple, p, i));
            self.hit(area, target, enabled, tip);
        }
    }

    fn work_cell(&mut self, r: Rect, prio: u8, simple: bool, child: bool, cant: bool, hired: bool) {
        let [x, y, w, _] = r;
        if child {
            self.fill(r, 0x70000000);
            self.center("x", x, w, y + 1.0, INK, false);
            return;
        }
        if cant {
            self.fill(r, CANT);
            self.center("-", x, w, y + 2.0, 0xFFFFE0E0, false);
        } else if prio == 0 {
            self.frame(r, 0x60000000);
        } else if simple {
            self.frame(r, 0x90000000);
            self.sprite("icon_check", [x + 2.0, y + 0.5, 10.0, 10.0]);
        } else {
            let (back, ink) = PRIORITY[usize::from(prio.min(4)) - 1];
            self.fill(r, back);
            self.center(&prio.to_string(), x, w, y + 2.0, ink, false);
        }
        if hired {
            self.frame(r, GOLD);
        }
    }

    fn cell_tip(&self, manage: bool, simple: bool, p: &WorkRow, i: usize) -> String {
        let key = |key: &str, args: Vec<Txt>| self.txt(&Txt::Key { key: format!("ui.foundry_settlements.{key}"), args });
        let skill = key("work_skill", vec![Txt::lit(p.name.clone()), Txt::lit(p.skill[i].to_string())]);
        let passion = key("work_passion", vec![Txt::from(p.passion[i].label())]);
        let state = if p.child {
            key("work_child", Vec::new())
        } else if let Some(title) = p.story(i) {
            key("work_cant_story", vec![title.clone()])
        } else if p.cant(i) {
            key(if Work::ALL[i] == Work::Firefight { "work_cant_fire" } else { "work_cant_hands" }, Vec::new())
        } else if p.hired == Some(i as u8) {
            key("work_hired", Vec::new())
        } else if p.prio[i] == 0 {
            self.key("screen.foundry_settlements.priority_off")
        } else {
            key("body_prio", vec![Txt::lit(p.prio[i].to_string())])
        };
        let mut lines = vec![self.job_tip(Work::ALL[i]), skill, passion, state];
        if !manage {
            lines.push(self.key("ui.foundry_settlements.no_rights"));
        } else if !p.child && p.hired != Some(i as u8) && !p.cant(i) {
            lines.push(key(if simple { "work_click_simple" } else { "work_click" }, Vec::new()));
        }
        lines.join("\n")
    }

    /// Arrows beside the icons and a bar under the grid, for the job columns that don't fit.
    fn column_bar(&mut self, column: usize, max: usize) {
        for (x, dir) in [(NAME_X + NAME_W - 30.0, -1i64), (NAME_X + NAME_W - 15.0, 1)] {
            let rect = [x, ICON_Y - 1.0, ARROW[0], ARROW[1]];
            let live = if dir < 0 { column > 0 } else { column < max };
            self.sprite(button_texture(ARROW[0], live).0, rect);
            if live && self.hovered(rect) {
                self.fill(rect, 0x30FFFFFF);
            }
            let (cx, cy) = (x + ARROW[0] / 2.0, rect[1] + ARROW[1] / 2.0);
            for k in 0..3 {
                let half = if dir < 0 { k } else { 2 - k } as f32;
                self.fill([cx - 3.0 + k as f32 * 2.0, cy - half - 0.5, 2.0, 2.0 * half + 1.0], if live { INK } else { OFF });
            }
            self.hit(rect, Target::Pan(dir), live, None);
        }
        let thumb_w = GRID_W * COLUMNS as f32 / WORKS as f32;
        let thumb_x = GRID_X + (GRID_W - thumb_w) * column as f32 / max as f32;
        self.fill([GRID_X, BAR_Y, GRID_W, 5.0], 0x40000000);
        self.fill([thumb_x, BAR_Y, thumb_w, 5.0], 0xFF6E1B1B);
        self.hit([GRID_X, BAR_Y, thumb_x - GRID_X, 5.0], Target::Pan(-(COLUMNS as i64)), true, None);
        self.hit([thumb_x + thumb_w, BAR_Y, GRID_X + GRID_W - thumb_x - thumb_w, 5.0], Target::Pan(COLUMNS as i64), true, None);
    }
}
