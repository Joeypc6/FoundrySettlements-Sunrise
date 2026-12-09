//! Lane C's drawing: the work orders and requests, rooms and research windows. A child of `compose`
//! (declared there with `#[path]`), so it draws with the same `C` helpers (buttons, bars, the scrollbar,
//! the tabs) and the kit stays as it is.
//!
//! Geometry is MineColonies' book: the left page starts 25 px into the book and the right page 201, a
//! page is 148 wide, content starts near y 48 and the book ends near y 217. A list that spans both pages
//! is 306 wide (like the prison's).

use super::*;
use crate::core::ui::orders::{Orders, Requests};
use crate::core::ui::research::{NodeState, Research};
use crate::core::ui::rooms::Rooms;

/// The lists' rows and rectangles. `bx` is the book's left edge.
pub(super) fn geom(view: &View, bx: f32) -> Option<ListGeom> {
    Some(match &view.body {
        Body::Orders(o) => ListGeom {
            rect: [bx + LEFT_PAGE, WORK_LIST_Y, 306.0, 150.0],
            row_h: 30.0,
            rows: o.rows.len() + if o.damaged.is_empty() { 0 } else { 1 + o.damaged.len() },
        },
        Body::Requests(q) => ListGeom { rect: [bx + LEFT_PAGE, WORK_LIST_Y, 306.0, 150.0], row_h: 30.0, rows: q.rows.len() },
        Body::Research(r) => ListGeom { rect: [bx + LEFT_PAGE, TREE_Y, 129.0, 128.0], row_h: 16.0, rows: r.nodes.len() },
        _ => return None,
    })
}

const WORK_LIST_Y: f32 = 66.0;
const ROOMS_X: f32 = paper::PX + 26.0;
const ROOMS_W: f32 = 330.0;
const ROOMS_LIST_Y: f32 = 48.0;
const TREE_Y: f32 = 60.0;
/// Where the research details must end (the buttons start below).
const DETAIL_BOTTOM: f32 = 198.0;
/// Where the rooms' detail pane starts.
const ROOM_DETAIL_Y: f32 = 136.0;

pub(super) fn rooms_geom(r: &Rooms) -> ListGeom {
    ListGeom { rect: [ROOMS_X, ROOMS_LIST_Y, ROOMS_W, 84.0], row_h: 12.0, rows: r.rows.len() }
}

pub(super) fn compose_rooms(view: &View, rooms: &Rooms, scroll: usize, env: &Env) -> Frame {
    let geom = rooms_geom(rooms);
    let scroll = geom.clamp(scroll as i64);
    let mut c = C { env, cmds: Vec::new(), hits: Vec::new(), scroll: scroll as u16, bx: paper::PX };
    let tab = crate::core::ui::sheet::tab_of(crate::core::screens::Screen::Rooms);
    c.paper_page(Some(Window::Colony), view.hidden_tabs, tab, Act::SheetTab, &Txt::key("ui.foundry_settlements.tab_rooms"));
    let list = c.rooms(rooms, geom, scroll);
    c.paper_footer(true);
    if let Some(tip) = c.hits.iter().rev().find(|h| inside(h.rect, env.pointer)).and_then(|h| h.tip.clone()) {
        c.cmds.push(Cmd::Tooltip(tip.split('\n').map(str::to_owned).collect()));
    }
    Frame { size: paper::SIZE, cmds: c.cmds, hits: c.hits, list, scroll, pan: None }
}
/// A mini button (a priority arrow).
const MINI: [f32; 2] = [14.0, 15.0];

/// The research row texture for a state (MineColonies: blue available, green running or done, grey locked).
fn node_texture(state: NodeState) -> &'static str {
    match state {
        NodeState::Available => "research_button_medium_blue",
        NodeState::Running(_) | NodeState::Done => "research_button_medium_light_green",
        NodeState::Locked => "research_button_medium_light_gray",
    }
}

/// The small icon a row shows at its right edge; a running topic has the drawn hourglass instead.
fn node_icon(state: NodeState) -> Option<&'static str> {
    match state {
        NodeState::Done => Some("icon_check"),
        NodeState::Running(_) => None,
        NodeState::Available => Some("icon_start"),
        NodeState::Locked => Some("locked_icon_light_gray"),
    }
}

fn lit(v: impl ToString) -> Txt {
    Txt::lit(v.to_string())
}

impl C<'_> {
    fn fmt(&self, key: &str, args: Vec<Txt>) -> String {
        self.txt(&Txt::Key { key: key.to_owned(), args })
    }

    /// A page title across the whole book (the pages that use both).
    fn book_title(&mut self, s: &str) {
        self.center(s, self.bx, BOOK_SIZE[0], TITLE_Y - 2.0, TITLE, false);
    }

    /// A button that can't be pressed and isn't a question of rank: its look and label, no hit.
    fn inert(&mut self, rect: Rect, label: &str) {
        let (tex, _) = button_texture(rect[2], false);
        self.sprite(tex, rect);
        self.center(label, rect[0] + 2.0, rect[2] - 4.0, rect[1] + (rect[3] - 8.0) / 2.0 - 1.0, OFF_LABEL, false);
    }

    /// A fitted line; when it had to be cut, the whole of it is the tooltip.
    fn fit_tip(&mut self, s: &str, x: f32, y: f32, max_w: f32, argb: u32) {
        if self.fit(s, x, y, max_w, argb) != s {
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
        let x = self.bx + LEFT_PAGE;
        for (i, (key, n)) in [("ui.foundry_settlements.work_tab_orders", orders), ("ui.foundry_settlements.work_tab_requests", requests)].into_iter().enumerate() {
            let label = self.fmt(key, vec![lit(n)]);
            let target = Target::Send(self.id(Act::WorkTab, i as u16));
            self.button([x + i as f32 * 104.0, 44.0, 100.0, 15.0], &label, true, target, None, i == current);
        }
    }

    // ------------------------------------------------------------------ work orders

    pub(super) fn orders(&mut self, view: &View, o: &Orders, geom: ListGeom, scroll: usize) -> Option<ListInfo> {
        let title = self.key("ui.foundry_settlements.tab_work_orders");
        self.book_title(&title);
        self.work_tabs(0, usize::from(o.total), usize::from(o.requests));
        let manage = view.manage;
        for row in geom.window(scroll) {
            let Some(r) = geom.row_rect(row, scroll) else { continue };
            let [x, y, w, _] = r;
            if row < o.rows.len() {
                let q = &o.rows[row];
                self.fill([x, y + 29.0, w, 1.0], 0x30000000);
                // The name and what it is.
                let name = self.txt(&q.name);
                self.fit(&name, x, y + 3.0, 126.0, TITLE);
                let what = self.txt(&q.what);
                self.fit(&what, x, y + 16.0, 126.0, MUTED);
                // The builder (opens their body sheet) and the progress.
                let bxr = x + 130.0;
                let tip = format!("{name}\n{}", self.txt(&q.info));
                self.info([x, y + 1.0, 208.0, 27.0], tip.clone());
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
                // The priority: down, the number, up.
                let (down_tip, up_tip) = (Some(self.key("ui.foundry_settlements.wo_prio_down")), Some(self.key("ui.foundry_settlements.wo_prio_up")));
                let target = Target::Send(self.id(Act::OrderStep, (row * 2) as u16));
                self.button([x + 212.0, y + 7.0, MINI[0], MINI[1]], "-", manage, target, down_tip, false);
                self.center(&q.priority.to_string(), x + 226.0, 26.0, y + 11.0, INK, false);
                let target = Target::Send(self.id(Act::OrderStep, (row * 2 + 1) as u16));
                self.button([x + 252.0, y + 7.0, MINI[0], MINI[1]], "+", manage, target, up_tip, false);
                // Cancel: the first press asks again.
                let (label, tip) = if q.armed {
                    ("ui.foundry_settlements.wo_sure", "screen.foundry_settlements.wo_cancel_again")
                } else {
                    ("ui.foundry_settlements.wo_cancel_short", "screen.foundry_settlements.wo_cancel_lore")
                };
                let (label, tip) = (self.key(label), Some(self.key(tip)));
                let target = Target::Send(self.id(Act::OrderCancel, row as u16));
                self.button([x + 270.0, y + 7.0, 36.0, 16.0], &label, manage, target, tip, q.armed);
            } else if row == o.rows.len() {
                // REPAIR-RP5: Damaged section header.
                let heading = self.key("ui.foundry_settlements.damage_section");
                self.text(&heading, x, y + 12.0, TITLE, false);
                self.fill([x, y + 24.0, w, 1.0], 0x50000000);
            } else {
                // REPAIR-RP5: One damaged building row with Repair and Clear.
                let di = row - o.rows.len() - 1;
                let d = &o.damaged[di];
                self.fill([x, y + 29.0, w, 1.0], 0x30000000);
                let title = self.fmt("ui.foundry_settlements.damage_row", vec![d.name.clone(), lit(d.blocks)]);
                self.fit(&title, x, y + 3.0, 174.0, TITLE);
                let needs = self.txt(&d.needs);
                let (sub, sub_col) = if d.held {
                    (self.key("message.foundry_settlements.repair_held"), BAD)
                } else {
                    (needs.clone(), MUTED)
                };
                self.fit(&sub, x, y + 16.0, 174.0, sub_col);
                let tip = if d.held { format!("{title}\n{sub}\n{needs}") } else { format!("{title}\n{needs}") };
                self.info([x, y + 1.0, 174.0, 27.0], tip);
                let repair_label = self.key("ui.foundry_settlements.damage_repair");
                let repair_tip = self.key(if d.held {
                    "message.foundry_settlements.repair_held"
                } else if d.ordered {
                    "ui.foundry_settlements.damage_ordered_tip"
                } else {
                    "ui.foundry_settlements.damage_repair_tip"
                });
                let target = Target::Send(self.id(Act::DamageRepair, di as u16));
                self.button([x + 178.0, y + 7.0, 62.0, 16.0], &repair_label, manage && !d.held && !d.ordered, target, Some(repair_tip), false);
                let (clear_label, clear_tip) = if d.armed {
                    ("ui.foundry_settlements.wo_sure", "ui.foundry_settlements.damage_clear_again")
                } else {
                    ("ui.foundry_settlements.damage_clear_short", "ui.foundry_settlements.damage_clear_tip")
                };
                let (clear_label, clear_tip) = (self.key(clear_label), Some(self.key(clear_tip)));
                let target = Target::Send(self.id(Act::DamageClear, di as u16));
                self.button([x + 244.0, y + 7.0, 62.0, 16.0], &clear_label, manage, target, clear_tip, d.armed);
            }
        }
        if o.rows.is_empty() && o.damaged.is_empty() {
            let s = self.key("message.foundry_settlements.wo_none");
            self.center(&s, self.bx + LEFT_PAGE, 306.0, 110.0, INK, false);
        }
        self.scrollbar(geom, scroll)
    }

    pub(super) fn requests(&mut self, view: &View, q: &Requests, geom: ListGeom, scroll: usize) -> Option<ListInfo> {
        let title = self.key("ui.foundry_settlements.tab_requests");
        self.book_title(&title);
        self.work_tabs(1, usize::from(q.orders), usize::from(q.total));
        let manage = view.manage;
        for row in geom.window(scroll) {
            let Some(r) = geom.row_rect(row, scroll) else { continue };
            let item = &q.rows[row];
            let [x, y, w, _] = r;
            self.fill([x, y + 29.0, w, 1.0], 0x30000000);
            let name = self.txt(&item.name);
            self.fit(&name, x, y + 3.0, 170.0, TITLE);
            let who = self.txt(&item.who);
            self.fit(&who, x, y + 16.0, 170.0, MUTED);
            self.info([x, y + 1.0, 170.0, 27.0], format!("{name}\n{who}"));
            let reason = self.txt(&item.reason);
            let (hand_in, tip) = if item.decor {
                (self.key("ui.foundry_settlements.req_order_it"), format!("{}\n{reason}", self.key("ui.foundry_settlements.req_order_it_tip")))
            } else {
                (self.key("ui.foundry_settlements.req_hand_in"), reason)
            };
            let target = Target::Send(self.id(Act::RequestHandIn, row as u16));
            self.button([x + 174.0, y + 7.0, 64.0, 16.0], &hand_in, manage, target, Some(tip), false);
            let withdraw = self.key("ui.foundry_settlements.req_withdraw");
            let tip = self.key("ui.foundry_settlements.req_withdraw_tip");
            let target = Target::Send(self.id(Act::RequestWithdraw, row as u16));
            self.button([x + 242.0, y + 7.0, 64.0, 16.0], &withdraw, manage, target, Some(tip), false);
        }
        if q.rows.is_empty() {
            let s = self.key("screen.foundry_settlements.no_requests");
            self.center(&s, self.bx + LEFT_PAGE, 306.0, 104.0, INK, false);
            let s = self.key("screen.foundry_settlements.no_requests_lore");
            self.center(&s, self.bx + LEFT_PAGE, 306.0, 118.0, MUTED, false);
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
            let cut = self.fit(&name, x + 2.0, y + 2.0, 108.0, if chosen { TITLE } else { INK }) != name;
            let cells = [room.imp.to_string(), format!("{:.1}", f64::from(room.beauty) / 10.0), format!("{:.2}", f64::from(room.clean) / 100.0), room.space.to_string(), room.wealth.to_string(), room.filth.to_string()];
            for ((_, _, _, right), cell) in cols.iter().zip(cells) {
                let colour = if cell.starts_with('-') { BAD } else { INK };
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
        let imp = self.fmt("ui.foundry_settlements.room_imp", vec![d.imp_name.clone(), lit(format!("{:.1}", f64::from(d.imp) / 10.0))]);
        self.sprite("room_stat_impressiveness", [x0, y0 + 2.0 * step, 8.0, 8.0]);
        self.fit_tip(&imp, x0 + 10.0, y0 + 2.0 * step, 140.0, INK);
        // The mood it gives; who feels it is in the tooltip.
        let mood = self.txt(&d.mood);
        self.fit(&mood, x0, y0 + 3.0 * step, 150.0, INK);
        if let Some(f) = &d.feels {
            let feels = self.txt(f);
            self.info([x0, y0 + 3.0 * step - 1.0, 150.0, 10.0], format!("{mood}\n{feels}"));
        }
        let beauty = self.fmt("ui.foundry_settlements.room_beauty", vec![d.beauty_word.clone(), lit(format!("{:.1}", f64::from(row.beauty) / 10.0))]);
        self.sprite("room_stat_beauty", [x0, y0 + 4.0 * step, 8.0, 8.0]);
        self.fit_tip(&beauty, x0 + 10.0, y0 + 4.0 * step, 140.0, INK);
        let space = self.fmt("ui.foundry_settlements.room_space", vec![d.space_word.clone(), lit(row.space)]);
        self.sprite("room_stat_space", [x0, y0 + 5.0 * step, 8.0, 8.0]);
        self.fit_tip(&space, x0 + 10.0, y0 + 5.0 * step, 140.0, INK);
        let clean = self.fmt("ui.foundry_settlements.room_clean", vec![d.clean_word.clone(), lit(format!("{:.2}", f64::from(row.clean) / 100.0)), lit(row.filth)]);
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

    pub(super) fn research(&mut self, view: &View, r: &Research, geom: ListGeom, scroll: usize) -> Option<ListInfo> {
        let x0 = self.bx + LEFT_PAGE;
        let manage = view.manage;
        let title = self.txt(&view.title);
        self.book_title(&title);
        // The branches: the tabs.
        let n = r.branches.len().max(1) as f32;
        let w = ((306.0 - 4.0 * (n - 1.0)) / n).floor();
        for (i, b) in r.branches.iter().enumerate() {
            let label = format!("{} {}/{}", b.name, b.done, b.total);
            let target = Target::Send(self.id(Act::ResearchTab, i as u16));
            self.button([x0 + i as f32 * (w + 4.0), 38.0, w, 16.0], &label, true, target, None, usize::from(r.branch) == i);
        }
        // The tree: one row per topic, indented by its tier.
        for row in geom.window(scroll) {
            let Some(rect) = geom.row_rect(row, scroll) else { continue };
            let node = &r.nodes[row];
            let indent = f32::from(node.depth) * 6.0;
            let [x, y, rw, _] = rect;
            let (nx, nw) = (x + indent, rw - indent);
            self.sprite(node_texture(node.state), [nx, y, nw, 15.0]);
            let chosen = r.selected.is_some_and(|s| usize::from(s) == row);
            if self.hovered([x, y, rw, 15.0]) && !chosen {
                self.fill([nx, y, nw, 15.0], 0x30FFFFFF);
            }
            if let NodeState::Running(p) = node.state {
                self.fill([nx + 1.0, y + 12.0, ((nw - 2.0) * f32::from(p) / 100.0).round(), 2.0], 0xFF3A6EA5);
            }
            let colour = if node.state == NodeState::Locked { OFF_LABEL } else { INK };
            // Centred in the bar as a button's label is.
            self.fit(&node.name, nx + 3.0, y + (15.0 - 8.0) / 2.0 - 1.0, nw - 20.0, colour);
            match node_icon(node.state) {
                Some(icon) => self.sprite(icon, [x + rw - 14.0, y + 2.0, 11.0, 11.0]),
                None => self.hourglass(x + rw - 12.0, y + 2.0),
            }
            if chosen {
                self.frame([nx, y, nw, 15.0], 0xFFB8860B);
            }
            let target = Target::Send(self.id(Act::ResearchSelect, row as u16));
            self.hit([x, y, rw, 15.0], target, true, None);
        }
        let info = self.scrollbar(geom, scroll);
        // The details of the chosen topic.
        let rx = self.bx + RIGHT_PAGE;
        match &r.detail {
            Some(d) => self.research_detail(d, r.note.as_ref(), rx, manage),
            None => {
                let s = self.key("ui.foundry_settlements.research_hint");
                for (i, line) in self.wrap(&s, PAGE_W).into_iter().enumerate() {
                    self.text(&line, rx, TREE_Y + 4.0 + 11.0 * i as f32, MUTED, false);
                }
            }
        }
        let back = self.key("screen.foundry_settlements.back");
        let target = Target::Send(self.id(Act::Back, 0));
        self.button([x0, 200.0, 86.0, BUTTON_H], &back, true, target, None, false);
        info
    }

    fn research_detail(&mut self, d: &crate::core::ui::research::NodeDetail, note: Option<&Txt>, rx: f32, manage: bool) {
        // The page from top to bottom: every text wrapped whole, `None` for the progress bar.
        let mut rows: Vec<Option<(String, u32)>> = Vec::new();
        let add = |rows: &mut Vec<Option<(String, u32)>>, lines: Vec<String>, argb: u32| rows.extend(lines.into_iter().map(|l| Some((l, argb))));
        add(&mut rows, self.wrap(&d.name, PAGE_W), TITLE);
        add(&mut rows, self.wrap(&d.subtitle, PAGE_W), MUTED);
        let colour = match d.state {
            NodeState::Done => GOOD,
            NodeState::Locked => BAD,
            _ => INK,
        };
        add(&mut rows, self.wrap(&self.txt(&d.status), PAGE_W), colour);
        if matches!(d.state, NodeState::Running(_)) {
            rows.push(None);
        }
        // Why the last start failed: only for a topic that can be started and hasn't (a locked one's status
        // already says why).
        if let Some(note) = note.filter(|_| d.state == NodeState::Available) {
            add(&mut rows, self.wrap(&self.txt(note), PAGE_W), BAD);
        }
        if !d.cost.is_empty() {
            let s = self.fmt("screen.foundry_settlements.research_cost_line", vec![lit(&d.cost)]);
            add(&mut rows, self.wrap_list(&s, PAGE_W), INK);
        }
        let mut tips: Vec<(std::ops::Range<usize>, String)> = Vec::new();
        if !d.hours.is_empty() {
            let from = rows.len();
            add(&mut rows, self.wrap(&self.fmt("ui.foundry_settlements.research_hours", vec![lit(&d.hours)]), PAGE_W), INK);
            tips.push((from..rows.len(), self.fmt("screen.foundry_settlements.research_time", vec![lit(&d.hours)])));
        }
        for (name, works) in &d.effects {
            let s = if *works { name.clone() } else { self.fmt("ui.foundry_settlements.research_effect_pending", vec![lit(name)]) };
            let from = rows.len();
            add(&mut rows, self.wrap(&s, PAGE_W), if *works { INK } else { MUTED });
            tips.push((from..rows.len(), s));
        }
        let whole = rows.iter().flatten().map(|r| r.0.as_str()).collect::<Vec<_>>().join("\n");
        let mut y = TREE_Y;
        for (i, row) in rows.iter().enumerate() {
            // Every topic of the tree fits; should a translation not, the page's tooltip has it all.
            if y + 8.0 > DETAIL_BOTTOM {
                self.info([rx, TREE_Y, PAGE_W, DETAIL_BOTTOM - TREE_Y], whole);
                break;
            }
            match row {
                Some((line, argb)) => self.text(line, rx, y, *argb, false),
                None => {
                    let NodeState::Running(p) = d.state else { continue };
                    self.bar([rx, y, PAGE_W, 7.0], f32::from(p) / 100.0, 0xFF3A6EA5);
                }
            }
            if let Some((_, tip)) = tips.iter().find(|t| t.0.contains(&i)) {
                self.info([rx, y - 0.5, PAGE_W, 9.0], tip.clone());
            }
            y += 9.0;
        }
        // Start or cancel (only the rank that manages huts may; a finished or locked topic offers neither).
        let rect = [rx + 4.0, 200.0, PAGE_W - 8.0, BUTTON_H];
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
