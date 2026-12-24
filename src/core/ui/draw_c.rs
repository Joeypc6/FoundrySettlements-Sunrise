//! Lane C's drawing: the work orders and requests, rooms and research windows. A child of `compose`
//! (declared there with `#[path]`), so it draws with the same `C` helpers (buttons, bars, the scrollbar,
//! the tabs) and the kit stays as it is.
//!
//! Geometry is MineColonies' book: the left page starts 25 px into the book and the right page 201, a
//! page is 148 wide, content starts near y 48 and the book ends near y 217. A list that spans both pages
//! is 306 wide (like the prison's).

use super::*;
use crate::core::ui::orders::{Orders, Requests};
use crate::core::ui::research::{NodeState, Research, branch_title, effects, subtitle, title};
use crate::core::ui::rooms::Rooms;
use crate::core::ui::research_search::{self, Search};

/// The lists' rows and rectangles on the shared paper page.
pub(super) fn geom(view: &View) -> Option<ListGeom> {
    Some(match &view.body {
        Body::Orders(o) => ListGeom::fixed(
            [CONTENT_X, WORK_LIST_Y, CONTENT_W, 150.0],
            30.0,
            o.rows.len() + if o.damaged.is_empty() { 0 } else { 1 + o.damaged.len() },
        ),
        Body::Requests(q) => ListGeom::fixed([CONTENT_X, WORK_LIST_Y, CONTENT_W, 150.0], 30.0, q.rows.len()),
        Body::Rooms(r) => ListGeom::fixed([CONTENT_X, ROOMS_LIST_Y, CONTENT_W, 84.0], 12.0, r.rows.len()),
        _ => return None,
    })
}

const CONTENT_X: f32 = paper::PX + 26.0;
const CONTENT_W: f32 = 330.0;
const WORK_LIST_Y: f32 = 54.0;
const ROOMS_X: f32 = CONTENT_X;
const ROOMS_W: f32 = CONTENT_W;
const ROOMS_LIST_Y: f32 = 48.0;
const TREE_Y: f32 = 56.0;
const DETAIL_W: f32 = 178.0;
// The note's paper and frame take the first pixels: its text starts inside them.
const DETAIL_PAD: f32 = 6.0;
const DETAIL_TOP: f32 = TREE_Y + 5.0;
// The rows end where the button row begins.
const DETAIL_FOOT: f32 = BUTTON_H;
const ROOM_DETAIL_Y: f32 = 136.0;

pub(super) fn compose(view: &View, scroll: usize, env: &Env) -> Frame {
    compose_with_viewport(view, scroll, None, paper::SIZE, Search::default(), env)
}

pub(super) fn compose_research(view: &View, scroll: usize, viewport: research_map::Viewport, size: [f32; 2], search: Search<'_>, env: &Env) -> Frame {
    compose_with_viewport(view, scroll, Some(viewport), size, search, env)
}

fn compose_with_viewport(view: &View, scroll: usize, viewport: Option<research_map::Viewport>, size: [f32; 2], search: Search<'_>, env: &Env) -> Frame {
    let geom = geom(view).unwrap_or_else(empty_geom);
    let scroll = geom.clamp(scroll as i64);
    let mut c = C { env, cmds: Vec::new(), hits: Vec::new(), cuts: Vec::new(), extra_tabs: view.extra_tabs.clone(), scroll: scroll as u16 };
    let list = match &view.body {
        Body::Orders(o) => {
            let tab = crate::core::ui::sheet::tab_of(crate::core::screens::Screen::Requests);
            c.paper_page(Some(Window::Colony), view.hidden_tabs, tab, Act::SheetTab, &Txt::key("ui.foundry_settlements.tab_work_orders"));
            c.orders(view, o, geom, scroll)
        }
        Body::Requests(q) => {
            let tab = crate::core::ui::sheet::tab_of(crate::core::screens::Screen::Requests);
            c.paper_page(Some(Window::Colony), view.hidden_tabs, tab, Act::SheetTab, &Txt::key("ui.foundry_settlements.tab_requests"));
            c.requests(view, q, geom, scroll)
        }
        Body::Rooms(r) => {
            let tab = crate::core::ui::sheet::tab_of(crate::core::screens::Screen::Rooms);
            c.paper_page(Some(Window::Colony), view.hidden_tabs, tab, Act::SheetTab, &Txt::key("ui.foundry_settlements.tab_rooms"));
            c.rooms(r, geom, scroll)
        }
        Body::Research(r) => {
            let tab = crate::core::ui::sheet::tab_of(crate::core::screens::Screen::Research);
            let page = Page { size };
            c.paper_page_on(page, Some(Window::Colony), view.hidden_tabs, tab, Act::SheetTab, &view.title);
            let title = c.txt(&view.title);
            let strip_w = page.page_w() - 54.0;
            if c.w(&title) > strip_w {
                c.info([paper::PX + 30.0, 16.0, strip_w, 8.0], title);
            }
            c.research(view, r, viewport.expect("research viewport"), size, search)
        }
        _ => None,
    };
    if matches!(&view.body, Body::Research(_)) {
        let y = size[1] - 28.0;
        let back = c.key("screen.foundry_settlements.back");
        let close = c.key("screen.foundry_settlements.close");
        let back_target = Target::Send(c.id(Act::Back, 0));
        let close_target = Target::Send(c.id(Act::Close, 0));
        let jump = c.key("ui.foundry_settlements.research_jump_running");
        let running = matches!(&view.body, Body::Research(r) if r.graph.nodes.iter().any(|n| matches!(n.state, NodeState::Running(_))));
        // Below 400 wide the full-size buttons collide, so Back and Close shrink to their labels.
        let (back_w, close_w) = if size[0] >= 400.0 { (86.0, 86.0) } else { ((c.w(&back) + 8.0).ceil(), (c.w(&close) + 8.0).ceil()) };
        let (left, close_x) = (44.0 + back_w + 4.0, size[0] - 24.0 - close_w);
        let jump_w = 140.0_f32.min(close_x - 4.0 - left).floor();
        let jump_x = ((size[0] - jump_w) / 2.0).max(left).min(close_x - 4.0 - jump_w);
        // Jumping only moves the viewer's map, so it is never refused for lack of rights.
        let jump_tip = if !running {
            Some(c.key("ui.foundry_settlements.research_jump_none"))
        } else {
            (c.w(&jump) > jump_w - 4.0).then(|| jump.clone())
        };
        c.small_button([jump_x, y, jump_w, BUTTON_H], &jump, running, Target::ResearchJumpRunning, jump_tip, false);
        c.small_button([44.0, y, back_w, BUTTON_H], &back, true, back_target, None, false);
        c.small_button([close_x, y, close_w, BUTTON_H], &close, true, close_target, None, false);
    } else { c.paper_footer(true); }
    if let Some(tip) = c.hits.iter().rev().find(|h| inside(h.rect, env.pointer)).and_then(|h| h.tip.clone()) {
        let lines = c.tip_lines(&tip);
        c.cmds.push(Cmd::Tooltip(lines));
    }
    Frame { size: if viewport.is_some() { size } else { paper::SIZE }, cmds: c.cmds, hits: c.hits, list, scroll, pan: None, cuts: c.cuts }
}
/// A mini button (a priority arrow).
const MINI: [f32; 2] = [14.0, 15.0];

fn lit(v: impl ToString) -> Txt {
    Txt::lit(v.to_string())
}

impl C<'_> {
    pub(super) fn fmt(&self, key: &str, args: Vec<Txt>) -> String {
        self.txt(&Txt::Key { key: key.to_owned(), args })
    }

    /// A button that can't be pressed and isn't a question of rank: its look and label, no hit.
    fn inert(&mut self, rect: Rect, label: &str) {
        let (tex, _) = button_texture(rect[2], false);
        self.sprite(tex, rect);
        self.center(label, rect[0] + 2.0, rect[2] - 4.0, rect[1] + (rect[3] - 8.0) / 2.0 - 1.0, OFF_LABEL, false);
    }

    /// A fitted table cell; when it had to be cut, the whole of it is the tooltip.
    fn fit_tip(&mut self, s: &str, x: f32, y: f32, max_w: f32, argb: u32) {
        if self.table_cell(s, x, y, max_w, argb) {
            self.info([x, y - 1.0, max_w, 10.0], s.to_owned());
        }
    }

    /// A 7x11 hourglass: two caps, and sand narrowing to the waist and widening again.
    fn hourglass(&mut self, x: f32, y: f32) {
        self.fill([x, y, 7.0, 1.0], INK);
        for (i, w) in [5.0, 5.0, 3.0, 3.0, 1.0, 3.0, 3.0, 5.0, 5.0].into_iter().enumerate() {
            self.fill([x + (7.0 - w) / 2.0, y + 1.0 + i as f32, w, 1.0], 0xFF3A6EA5);
        }
        self.fill([x, y + 10.0, 7.0, 1.0], INK);
    }

    /// A comma list wrapped between its entries, so an amount stays with its item; an entry wider than the
    /// line wraps by words.
    fn wrap_list(&self, s: &str, w: f32) -> Vec<String> {
        let mut lines: Vec<String> = Vec::new();
        for entry in s.split_inclusive(", ").map(str::trim_end) {
            match lines.last_mut() {
                Some(last) if self.w(&format!("{last} {entry}")) <= w => {
                    last.push(' ');
                    last.push_str(entry);
                }
                _ => lines.extend(self.wrap(entry, w)),
            }
        }
        lines
    }

    /// The two tabs of the work orders page: the orders and the requests.
    fn work_tabs(&mut self, current: usize, orders: usize, requests: usize) {
        let mut x = CONTENT_X;
        for (i, (key, n)) in [("ui.foundry_settlements.work_tab_orders", orders), ("ui.foundry_settlements.work_tab_requests", requests)].into_iter().enumerate() {
            let label = self.fmt(key, vec![lit(n)]);
            let w = (self.w(&label) + 10.0).ceil().max(104.0);
            let target = Target::Send(self.id(Act::WorkTab, i as u16));
            self.button([x, 34.0, w, 15.0], &label, true, target, None, i == current);
            x += w + 4.0;
        }
    }

    // ------------------------------------------------------------------ work orders

    fn orders(&mut self, view: &View, o: &Orders, geom: ListGeom, scroll: usize) -> Option<ListInfo> {
        self.work_tabs(0, usize::from(o.total), usize::from(o.requests));
        let manage = view.manage;
        for row in geom.window(scroll) {
            let Some(r) = geom.row_rect(row, scroll) else { continue };
            let [x, y, w, _] = r;
            if row < o.rows.len() {
                let q = &o.rows[row];
                self.fill([x, y + 29.0, w, 1.0], 0x30000000);
                let name = self.txt(&q.name);
                let name_w = if q.short { 124.0 } else { 142.0 };
                self.table_cell(&name, x, y + 3.0, name_w, TITLE);
                let what = self.txt(&q.what);
                self.table_cell(&what, x, y + 16.0, name_w, MUTED);
                let bxr = x + 146.0;
                let tip = format!("{name}\n{what}\n{}", self.txt(&q.info));
                self.info([x, y + 1.0, 224.0, 27.0], tip.clone());
                if q.short {
                    let hint = Some(self.key("ui.foundry_settlements.make_hint"));
                    let target = Target::Send(self.id(Act::OrderRecipe, row as u16));
                    self.button([x + 126.0, y + 7.0, 16.0, 16.0], "?", true, target, hint, false);
                }
                match &q.builder {
                    Some(who) => {
                        let target = Target::Send(self.id(Act::OrderBuilder, row as u16));
                        self.button([bxr, y + 1.0, 78.0, 15.0], who, true, target, Some(tip), false);
                    }
                    None => {
                        let waiting = self.key("ui.foundry_settlements.wo_waiting_short");
                        self.inert([bxr, y + 1.0, 78.0, 15.0], &waiting);
                    }
                }
                self.bar([bxr, y + 19.0, 52.0, 7.0], f32::from(q.percent()) / 100.0, 0xFF3A6EA5);
                self.text(&format!("{}%", q.percent()), bxr + 56.0, y + 19.0, INK, false);
                let (down_tip, up_tip) = (Some(self.key("ui.foundry_settlements.wo_prio_down")), Some(self.key("ui.foundry_settlements.wo_prio_up")));
                let target = Target::Send(self.id(Act::OrderStep, (row * 2) as u16));
                self.button([x + 230.0, y + 7.0, MINI[0], MINI[1]], "-", manage, target, down_tip, false);
                self.center(&q.priority.to_string(), x + 244.0, 26.0, y + 11.0, INK, false);
                let target = Target::Send(self.id(Act::OrderStep, (row * 2 + 1) as u16));
                self.button([x + 270.0, y + 7.0, MINI[0], MINI[1]], "+", manage, target, up_tip, false);
                let (label, tip) = if q.armed {
                    ("ui.foundry_settlements.wo_sure", "screen.foundry_settlements.wo_cancel_again")
                } else {
                    ("ui.foundry_settlements.wo_cancel_short", "screen.foundry_settlements.wo_cancel_lore")
                };
                let (label, tip) = (self.key(label), Some(self.key(tip)));
                let target = Target::Send(self.id(Act::OrderCancel, row as u16));
                self.button([x + 288.0, y + 7.0, 42.0, 16.0], &label, manage, target, tip, q.armed);
            } else if row == o.rows.len() {
                let heading = self.key("ui.foundry_settlements.damage_section");
                self.text(&heading, x, y + 12.0, TITLE, false);
                self.fill([x, y + 24.0, w, 1.0], 0x50000000);
            } else {
                let di = row - o.rows.len() - 1;
                let d = &o.damaged[di];
                self.fill([x, y + 29.0, w, 1.0], 0x30000000);
                let title = self.fmt("ui.foundry_settlements.damage_row", vec![d.name.clone(), lit(d.blocks)]);
                self.table_cell(&title, x, y + 3.0, 260.0, TITLE);
                let needs = self.txt(&d.needs);
                let (sub, sub_col) = if d.held {
                    (self.key("message.foundry_settlements.repair_held"), BAD)
                } else {
                    (needs.clone(), MUTED)
                };
                self.table_cell(&sub, x, y + 16.0, 260.0, sub_col);
                let tip = if d.held { format!("{title}\n{sub}\n{needs}") } else { format!("{title}\n{needs}") };
                self.info([x, y + 1.0, 260.0, 27.0], tip);
                let repair_label = self.key("ui.foundry_settlements.damage_repair");
                let refused = [
                    (!manage, "ui.foundry_settlements.no_rights"),
                    (d.held, "message.foundry_settlements.repair_held"),
                    (d.ordered, "ui.foundry_settlements.damage_ordered_tip"),
                ];
                let refused = refused.into_iter().find_map(|(no, key)| no.then(|| self.key(key)));
                let repair_tip = self.key("ui.foundry_settlements.damage_repair_tip");
                let target = Target::Send(self.id(Act::DamageRepair, di as u16));
                self.button_unless([x + 266.0, y + 7.0, 64.0, 16.0], &repair_label, refused, target, Some(repair_tip), false);
            }
        }
        if o.rows.is_empty() && o.damaged.is_empty() {
            let s = self.key("message.foundry_settlements.wo_none");
            self.center(&s, CONTENT_X, CONTENT_W, 110.0, INK, false);
        }
        self.scrollbar(geom, scroll)
    }

    fn requests(&mut self, view: &View, q: &Requests, geom: ListGeom, scroll: usize) -> Option<ListInfo> {
        self.work_tabs(1, usize::from(q.orders), usize::from(q.total));
        let manage = view.manage;
        for row in geom.window(scroll) {
            let Some(r) = geom.row_rect(row, scroll) else { continue };
            let item = &q.rows[row];
            let [x, y, w, _] = r;
            self.fill([x, y + 29.0, w, 1.0], 0x30000000);
            let name = self.txt(&item.name);
            self.table_cell(&name, x, y + 3.0, 176.0, TITLE);
            let who = self.txt(&item.who);
            self.table_cell(&who, x, y + 16.0, 176.0, MUTED);
            self.info([x, y + 1.0, 176.0, 27.0], format!("{name}\n{who}"));
            let hint = Some(self.key("ui.foundry_settlements.make_hint"));
            let target = Target::Send(self.id(Act::RequestRecipe, row as u16));
            self.button([x + 179.0, y + 7.0, 16.0, 16.0], "?", true, target, hint, false);
            let reason = self.txt(&item.reason);
            let (hand_in, tip) = if item.decor {
                (self.key("ui.foundry_settlements.req_order_it"), format!("{}\n{reason}", self.key("ui.foundry_settlements.req_order_it_tip")))
            } else {
                (self.key("ui.foundry_settlements.req_hand_in"), reason)
            };
            let target = Target::Send(self.id(Act::RequestHandIn, row as u16));
            self.button([x + 198.0, y + 7.0, 64.0, 16.0], &hand_in, manage, target, Some(tip), false);
            let withdraw = self.key("ui.foundry_settlements.req_withdraw");
            let tip = self.key("ui.foundry_settlements.req_withdraw_tip");
            let target = Target::Send(self.id(Act::RequestWithdraw, row as u16));
            self.button([x + 266.0, y + 7.0, 64.0, 16.0], &withdraw, manage, target, Some(tip), false);
        }
        if q.rows.is_empty() {
            let s = self.key("screen.foundry_settlements.no_requests");
            self.center(&s, CONTENT_X, CONTENT_W, 104.0, INK, false);
            let s = self.key("screen.foundry_settlements.no_requests_lore");
            self.center(&s, CONTENT_X, CONTENT_W, 118.0, MUTED, false);
        }
        self.scrollbar(geom, scroll)
    }

    // ------------------------------------------------------------------ rooms

    fn rooms(&mut self, rooms: &Rooms, geom: ListGeom, scroll: usize) -> Option<ListInfo> {
        let x0 = ROOMS_X;
        // The table: the role, then impressiveness, beauty, cleanliness, space, wealth and the filth count.
        let cols: [(&str, Option<&str>, Option<&str>, f32); 6] = [
            ("ui.foundry_settlements.rooms_col_imp", Some("room_stat_impressiveness"), Some("ui.foundry_settlements.rooms_col_imp_tip"), 134.0),
            ("ui.foundry_settlements.rooms_col_beauty", Some("room_stat_beauty"), None, 177.0),
            ("ui.foundry_settlements.rooms_col_clean", Some("room_stat_clean"), None, 217.0),
            ("ui.foundry_settlements.rooms_col_space", Some("room_stat_space"), None, 257.0),
            ("ui.foundry_settlements.rooms_col_wealth", None, None, 293.0),
            ("ui.foundry_settlements.rooms_col_filth", None, None, 328.0),
        ];
        let name_col = self.key("ui.foundry_settlements.rooms_col_room");
        self.text(&name_col, x0 + 2.0, 36.0, MUTED, false);
        for (key, icon, tip_key, right) in cols {
            let s = self.key(key);
            let tx = x0 + right - (self.env.measure)(&s);
            self.text(&s, tx, 36.0, MUTED, false);
            let left = if let Some(tex) = icon {
                let ix = tx - 9.0;
                self.sprite(tex, [ix, 36.0, 8.0, 8.0]);
                ix
            } else {
                tx
            };
            if let Some(tk) = tip_key {
                let tip = self.key(tk);
                self.info([left, 35.0, x0 + right - left, 10.0], tip);
            }
        }
        self.fill([x0, 46.0, ROOMS_W, 1.0], 0x40000000);
        for row in geom.window(scroll) {
            let Some(r) = geom.row_rect(row, scroll) else { continue };
            let room = &rooms.rows[row];
            let [x, y, w, h] = r;
            let chosen = rooms.selected.is_some_and(|s| usize::from(s) == row);
            if chosen {
                self.fill([x, y, w, h - 1.0], 0x50B8860B);
            } else if self.hovered(r) {
                self.fill([x, y, w, h - 1.0], 0x30FFFFFF);
            }
            let name = self.txt(&room.name);
            let cut = self.table_cell(&name, x + 2.0, y + 2.0, 108.0, if chosen { TITLE } else { INK });
            let cells = [room.imp.to_string(), format!("{:.1}", f64::from(room.beauty) / 10.0), format!("{:.2}", f64::from(room.clean) / 100.0), room.space.to_string(), room.wealth.to_string(), room.filth.to_string()];
            for ((_, _, _, right), cell) in cols.iter().zip(cells) {
                let colour = if cell.starts_with('-') { BAD } else { INK };
                let cell = self.txt(&Txt::signed(&cell));
                self.right(&cell, x + right, y + 2.0, colour);
            }
            let target = Target::Send(self.id(Act::RoomSelect, row as u16));
            self.hit([x, y, w, h - 1.0], target, true, cut.then_some(name));
        }
        let info = self.scrollbar(geom, scroll);
        if rooms.rows.is_empty() {
            let s = self.key("room.foundry_settlements.none");
            self.center(&s, x0, ROOMS_W, 76.0, INK, false);
            let s = self.key("room.foundry_settlements.none_lore");
            for (i, line) in self.wrap(&s, 300.0).into_iter().enumerate() {
                self.center(&line, x0, ROOMS_W, 90.0 + 11.0 * i as f32, MUTED, false);
            }
            return info;
        }
        self.fill([x0, ROOM_DETAIL_Y - 4.0, ROOMS_W, 1.0], 0x40000000);
        match (&rooms.detail, rooms.selected.and_then(|s| rooms.rows.get(usize::from(s)))) {
            (Some(d), Some(row)) => self.room_detail(d, row, x0),
            _ => {
                let s = self.key("ui.foundry_settlements.rooms_hint");
                for (i, line) in self.wrap(&s, 320.0).into_iter().enumerate() {
                    self.text(&line, x0, ROOM_DETAIL_Y + 8.0 + 11.0 * i as f32, MUTED, false);
                }
            }
        }
        info
    }

    fn room_detail(&mut self, d: &crate::core::ui::rooms::RoomDetail, row: &crate::core::ui::rooms::RoomRow, x0: f32) {
        let y0 = ROOM_DETAIL_Y;
        let step = 10.5;
        let title = self.txt(&d.title);
        self.fit_tip(&title, x0, y0, 150.0, TITLE);
        let area = self.fmt("ui.foundry_settlements.room_area", vec![lit(d.area), lit(d.doors)]);
        self.fit_tip(&area, x0, y0 + step, 150.0, MUTED);
        let imp = self.fmt("ui.foundry_settlements.room_imp", vec![d.imp_name.clone(), Txt::signed(&format!("{:.1}", f64::from(d.imp) / 10.0))]);
        self.sprite("room_stat_impressiveness", [x0, y0 + 2.0 * step, 8.0, 8.0]);
        self.fit_tip(&imp, x0 + 10.0, y0 + 2.0 * step, 140.0, INK);
        // The mood it gives; who feels it is in the tooltip.
        let mood = self.txt(&d.mood);
        self.fit(&mood, x0, y0 + 3.0 * step, 150.0, INK);
        if let Some(f) = &d.feels {
            let feels = self.txt(f);
            self.info([x0, y0 + 3.0 * step - 1.0, 150.0, 10.0], format!("{mood}\n{feels}"));
        }
        let beauty = self.fmt("ui.foundry_settlements.room_beauty", vec![d.beauty_word.clone(), Txt::signed(&format!("{:.1}", f64::from(row.beauty) / 10.0))]);
        self.sprite("room_stat_beauty", [x0, y0 + 4.0 * step, 8.0, 8.0]);
        self.fit_tip(&beauty, x0 + 10.0, y0 + 4.0 * step, 140.0, INK);
        let space = self.fmt("ui.foundry_settlements.room_space", vec![d.space_word.clone(), lit(row.space)]);
        self.sprite("room_stat_space", [x0, y0 + 5.0 * step, 8.0, 8.0]);
        self.fit_tip(&space, x0 + 10.0, y0 + 5.0 * step, 140.0, INK);
        let clean = self.fmt("ui.foundry_settlements.room_clean", vec![d.clean_word.clone(), Txt::signed(&format!("{:.2}", f64::from(row.clean) / 100.0)), lit(row.filth)]);
        self.sprite("room_stat_clean", [x0, y0 + 6.0 * step, 8.0, 8.0]);
        self.fit_tip(&clean, x0 + 10.0, y0 + 6.0 * step, 140.0, if row.filth > 0 { BAD } else { INK });
        // The right column: the temperature, the building, what stands in it and the sleepers.
        let rx = x0 + 162.0;
        let rw = 144.0;
        if let Some((t, word)) = &d.temp {
            let word = self.txt(word);
            let s = format!("{:.1} C - {word}", f64::from(*t) / 10.0);
            self.fit_tip(&s, rx, y0, rw, INK);
        }
        let building = self.txt(&d.building);
        self.fit_tip(&building, rx, y0 + step, rw, MUTED);
        let labels = ["f_beds", "f_tables", "f_chairs", "f_rec", "f_cooking", "f_work", "f_shelves"];
        let have: Vec<String> = labels.iter().zip(d.counts).filter(|(_, n)| *n > 0).map(|(label, n)| format!("{} {n}", self.key(&format!("room.foundry_settlements.{label}")))).collect();
        for (i, line) in self.wrap(&have.join(", "), rw).into_iter().take(3).enumerate() {
            self.fit(&line, rx, y0 + 2.0 * step + 10.0 * i as f32, rw, INK);
        }
        for (i, who) in d.owners.iter().take(3).enumerate() {
            let target = Target::Send(self.id(Act::RoomOwner, i as u16));
            let tip = Some(format!("{who}\n{}", self.key("room.foundry_settlements.owner_lore")));
            self.button([rx + i as f32 * 49.0, y0 + 57.0, 47.0, 15.0], who, true, target, tip, false);
        }
    }

    // ------------------------------------------------------------------ research

    fn research(&mut self, view: &View, r: &Research, viewport: research_map::Viewport, size: [f32; 2], search: Search<'_>) -> Option<ListInfo> {
        let x0 = CONTENT_X;
        let manage = view.manage;
        let names: Vec<String> = r.branches.iter().map(|b| self.txt(&branch_title(&b.id))).collect();
        let full: Vec<String> = names.iter().zip(&r.branches).map(|(n, b)| format!("{n} {}/{}", b.done, b.total)).collect();
        let gap = 4.0;
        let width = size[0] - 72.0;
        let needs = |c: &Self, row: &[String]| row.iter().map(|l| (c.w(l) + 8.0).ceil()).collect::<Vec<f32>>();
        let fits = |c: &Self, labels: &[String], per: usize| labels.chunks(per).all(|row| needs(c, row).iter().sum::<f32>() <= width - gap * (row.len() - 1) as f32);
        // Names that do not fit side by side take a second row above the map.
        let all = names.len().max(1);
        let per = if fits(self, &names, all) { all } else { all.div_ceil(2) };
        // Too narrow for the counts: the tabs keep the names and the counts move to the tip.
        let counted = fits(self, &full, per);
        let labels = if counted { &full } else { &names };
        let (top, h) = if per < all { (29.0, 12.0) } else { (34.0, 16.0) };
        for (line, row) in labels.chunks(per).enumerate() {
            let avail = width - gap * (row.len() - 1) as f32;
            let needs = needs(self, row);
            let sum_need: f32 = needs.iter().sum::<f32>().max(1.0);
            let extra = ((avail - sum_need).max(0.0) / row.len() as f32).floor();
            let mut bx = x0;
            for (col, (label, need)) in row.iter().zip(needs).enumerate() {
                let i = line * per + col;
                let w = if sum_need <= avail { need + extra } else { (avail * need / sum_need).floor() };
                let target = Target::Send(self.id(Act::ResearchTab, i as u16));
                let tip = (!counted || self.w(label) > w - 4.0).then(|| full[i].clone());
                self.button([bx, top + line as f32 * (h + 2.0), w, h], label, true, target, tip, usize::from(r.branch) == i);
                bx += w + gap;
            }
        }
        let map = research_map_bounds(size);
        let first_card = self.hits.len();
        let tr = self.env.tr;
        let found = (!search.query.trim().is_empty()).then(|| research_search::matches(&r.graph, search.query, tr));
        let marks = research_map::Marks { strong: found.as_deref(), current: search.current };
        research_map::draw_marked(r, map, viewport, self.env, self.scroll, marks, &mut self.cmds, &mut self.hits);
        let free = if r.detail.is_some() { research_note_bounds(size)[0] - map[0] } else { map[2] };
        let covered = self.research_strip(r, [map[0], map[1], free, map[3]], manage, search);
        let under = |a: Rect, b: &Rect| a[0] < b[0] + b[2] && b[0] < a[0] + a[2] && a[1] < b[1] + b[3] && b[1] < a[1] + a[3];
        self.hits = self.hits.drain(..).enumerate().filter_map(|(i, hit)| {
            let card = i >= first_card && matches!(hit.target, Target::Send(id) if id.act == Act::ResearchSelect);
            (!card || !covered.iter().any(|c| under(hit.rect, c))).then_some(hit)
        }).collect();
        if let Some(d) = &r.detail {
            let note = research_note_bounds(size);
            self.hits = self.hits.drain(..).enumerate().filter_map(|(i, hit)| (i < first_card || hit.rect[0] + hit.rect[2] <= note[0]).then_some(hit)).collect();
            // The paper picture is see-through at its edges, and the map would show behind the text.
            self.cmds.push(Cmd::Fill { rect: note, argb: 0xFFFDF6E3 });
            self.sprite("builder_paper_wide2", note);
            let edge = [note[0], note[1] - 1.0, note[2], note[3] + 1.0];
            research_map::border(&mut self.cmds, edge, 0xFF422D1D, edge);
            self.research_detail(d, r.note.as_ref(), note[0] + DETAIL_PAD, manage, note[1] + note[3] - 2.0);
        }
        None
    }

    fn research_detail(&mut self, d: &crate::core::ui::research::NodeDetail, note: Option<&Txt>, rx: f32, manage: bool, bottom: f32) {
        let mut rows: Vec<Option<(String, u32)>> = Vec::new();
        let mut icons: Vec<(usize, String)> = Vec::new();
        let mut cost_tips: Vec<(std::ops::Range<usize>, String)> = Vec::new();
        let add = |rows: &mut Vec<Option<(String, u32)>>, lines: Vec<String>, argb: u32| rows.extend(lines.into_iter().map(|l| Some((l, argb))));
        add(&mut rows, self.wrap(&self.txt(&title(&d.id)), DETAIL_W), TITLE);
        add(&mut rows, self.wrap(&self.txt(&subtitle(&d.id)), DETAIL_W), MUTED);
        let colour = match d.state {
            NodeState::Done => GOOD,
            NodeState::Locked => BAD,
            _ => INK,
        };
        add(&mut rows, self.wrap(&self.txt(&d.status), DETAIL_W), colour);
        if matches!(d.state, NodeState::Running(_)) {
            rows.push(None);
        }
        if let Some(note) = note.filter(|_| d.state == NodeState::Available) {
            add(&mut rows, self.wrap(&self.txt(note), DETAIL_W), BAD);
        }
        if !d.materials.is_empty() {
            for material in &d.materials {
                let name = self.txt(&material.name);
                let label = if material.item.is_empty() { format!("{name} {}/{}", material.have, material.need) } else { format!("{}/{}", material.have, material.need) };
                let start = rows.len();
                add(&mut rows, self.wrap(&label, if material.item.is_empty() { DETAIL_W } else { DETAIL_W - 12.0 }), if material.have >= material.need { GOOD } else { BAD });
                if !material.item.is_empty() { icons.push((start, material.item.clone())); }
                cost_tips.push((start..rows.len(), format!("{name} {}/{}", material.have, material.need)));
            }
        } else if !d.cost.is_empty() {
            let s = self.fmt("screen.foundry_settlements.research_cost_line", vec![lit(&d.cost)]);
            add(&mut rows, self.wrap_list(&s, DETAIL_W), INK);
        }
        let mut tips = cost_tips;
        if !d.hours.is_empty() {
            let from = rows.len();
            add(&mut rows, self.wrap(&self.fmt("ui.foundry_settlements.research_hours", vec![lit(&d.hours)]), DETAIL_W), INK);
            tips.push((from..rows.len(), self.fmt("screen.foundry_settlements.research_time", vec![lit(&d.hours)])));
        }
        for (effect, works) in effects(&d.id) {
            let s = if works { self.txt(&effect) } else { self.fmt("ui.foundry_settlements.research_effect_pending", vec![effect]) };
            let from = rows.len();
            add(&mut rows, self.wrap(&s, DETAIL_W), if works { INK } else { MUTED });
            tips.push((from..rows.len(), s));
        }
        let whole = rows.iter().enumerate().filter_map(|(i, r)| r.as_ref().map(|r| tips.iter().find(|t| t.0.start == i && icons.iter().any(|icon| icon.0 == i)).map_or(r.0.as_str(), |t| t.1.as_str()))).collect::<Vec<_>>().join("\n");
        // The longest topics move their lines together a little, so that the last one stays in the note.
        let room = bottom - DETAIL_FOOT - 8.0 - DETAIL_TOP;
        let pitch = (room / rows.len().saturating_sub(1).max(1) as f32).clamp(8.5, 9.0);
        let mut y = DETAIL_TOP;
        for (i, row) in rows.iter().enumerate() {
            if y + 8.0 > bottom - DETAIL_FOOT + 0.01 {
                self.info([rx, DETAIL_TOP, DETAIL_W, bottom - DETAIL_FOOT - DETAIL_TOP], whole);
                break;
            }
            match row {
                Some((line, argb)) => {
                    if let Some((_, item)) = icons.iter().find(|icon| icon.0 == i) {
                        self.cmds.push(Cmd::Item { item: item.clone(), at: [rx, y], size: 9.0 });
                        self.text(line, rx + 12.0, y, *argb, false);
                    } else { self.text(line, rx, y, *argb, false); }
                },
                None => {
                    let NodeState::Running(p) = d.state else { continue };
                    self.bar([rx, y, DETAIL_W, 7.0], f32::from(p) / 100.0, 0xFF3A6EA5);
                }
            }
            if let Some((_, tip)) = tips.iter().find(|t| t.0.contains(&i)) {
                self.info([rx, y - 0.5, DETAIL_W, pitch], tip.clone());
            }
            y += pitch;
        }
        let close = self.key("screen.foundry_settlements.close");
        self.small_button([rx + DETAIL_W - 20.0, bottom - BUTTON_H, 20.0, BUTTON_H], "X", true, Target::ResearchCloseNote, Some(close), false);
        let rect = [rx, bottom - BUTTON_H, DETAIL_W - 24.0, BUTTON_H];
        match d.state {
            NodeState::Available => {
                let label = self.key("ui.foundry_settlements.research_start_button");
                let target = Target::Send(self.id(Act::ResearchStart, 0));
                self.button(rect, &label, manage, target, None, false);
            }
            NodeState::Running(_) => {
                let label = self.key("ui.foundry_settlements.research_cancel_button");
                let target = Target::Send(self.id(Act::ResearchCancel, 0));
                self.button(rect, &label, manage, target, None, false);
            }
            NodeState::Done | NodeState::Locked => {
                let label = self.key(if d.state == NodeState::Done { "screen.foundry_settlements.researched" } else { "ui.foundry_settlements.research_locked_button" });
                self.inert(rect, &label);
            }
        }
    }
}
