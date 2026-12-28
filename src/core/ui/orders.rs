//! The work orders window and its second tab, the requests (MineColonies' work orders page of the town
//! hall, `layoutworkorders.xml`, and its task list, `layouttasklist.xml`): the view model, its wire
//! form and the server's build of it from the camp.
//!
//! Every row is the server's own: the ids of the orders and requests stay in `Ext` on the server, a
//! button names a row, and the click that row stands for goes through `click_needs` like any other.

use super::lane_c::Ext;
use super::view::Txt;
use super::wire::{Reader, Writer};
use crate::core::camp::Camp;
use crate::core::damage::GhostBlock;
use crate::core::line::{Arg, Line};
use crate::core::modules::{Request, RequestKind, Scope};
use crate::core::screens::{Live, asker, request_status};
use crate::core::work_orders_ui as wo;
use crate::core::{Pos, short};
use crate::line;
use std::collections::BTreeMap;

/// The most rows a list sends.
pub const MAX_ROWS: usize = 200;
/// The most bytes a list's rows may take, well under the opening's [`super::view::MAX_BYTES`]: a list
/// stops there (highest priority or oldest first), and the tab's count still says how many there are.
const ROW_BUDGET: usize = 24_000;

/// One open work order.
#[derive(Clone, Debug, PartialEq)]
pub struct OrderRow {
    /// "#12 Cottage (level 2)".
    pub name: Txt,
    /// "Build - Solid".
    pub what: Txt,
    /// Blocks in place and blocks in all.
    pub placed: u32,
    pub total: u32,
    pub priority: i32,
    /// The builder's name, once the order is claimed.
    pub builder: Option<String>,
    /// A first cancel press was made: the next one confirms.
    pub armed: bool,
    /// The order is missing materials.
    pub short: bool,
    /// The tooltip: what the order still needs, or where it is.
    pub info: Txt,
}

/// One damaged building in the work orders window's Damaged section (REPAIR-RP5).
#[derive(Clone, Debug, PartialEq)]
pub struct DamagedRow {
    pub name: Txt,
    pub blocks: u32,
    pub needs: Txt,
    pub held: bool,
    pub ordered: bool,
    pub armed: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Orders {
    pub rows: Vec<OrderRow>,
    /// Damaged buildings with ghosts (REPAIR-RP5).
    pub damaged: Vec<DamagedRow>,
    /// All the open orders (the rows may stop short of them).
    pub total: u16,
    /// The requests tab's count.
    pub requests: u16,
}

/// One open request.
#[derive(Clone, Debug, PartialEq)]
pub struct RequestRow {
    /// "Wheat x4".
    pub name: Txt,
    /// "From Farmer hut #3 - Waiting for a hauler".
    pub who: Txt,
    /// Why it is asked (the tooltip; a decor ask also says where and until when, one line each).
    pub reason: Txt,
    /// A colonist's decor ask: the button orders it made instead of handing it in.
    pub decor: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Requests {
    pub rows: Vec<RequestRow>,
    /// All the open requests (the rows may stop short of them).
    pub total: u16,
    /// The orders tab's count.
    pub orders: u16,
}

impl OrderRow {
    /// The share done, 0..=100.
    pub fn percent(&self) -> u8 {
        (u64::from(self.placed.min(self.total)) * 100 / u64::from(self.total.max(1))) as u8
    }
}

impl OrderRow {
    fn write(&self, w: &mut Writer) {
        self.name.write(w);
        self.what.write(w);
        w.u32(self.placed);
        w.u32(self.total);
        w.i32(self.priority);
        match &self.builder {
            Some(b) => {
                w.bool(true);
                w.str(b);
            }
            None => w.bool(false),
        }
        w.bool(self.armed);
        w.bool(self.short);
        self.info.write(w);
    }
}

impl DamagedRow {
    fn write(&self, w: &mut Writer) {
        self.name.write(w);
        w.u32(self.blocks);
        self.needs.write(w);
        w.bool(self.held);
        w.bool(self.ordered);
        w.bool(self.armed);
    }
}

impl RequestRow {
    fn write(&self, w: &mut Writer) {
        self.name.write(w);
        self.who.write(w);
        self.reason.write(w);
        w.bool(self.decor);
    }
}

/// Adds a row's bytes to `used`; whether it still fits the budget.
fn fits(used: &mut usize, write: impl FnOnce(&mut Writer)) -> bool {
    let mut w = Writer::default();
    write(&mut w);
    *used += w.buf.len();
    *used <= ROW_BUDGET
}

fn count(n: usize) -> u16 {
    n.min(usize::from(u16::MAX)) as u16
}

impl Orders {
    pub fn write(&self, w: &mut Writer) {
        w.u16(self.requests);
        w.u16(self.total);
        w.u16(self.rows.len().min(MAX_ROWS) as u16);
        for o in self.rows.iter().take(MAX_ROWS) {
            o.write(w);
        }
        w.u16(self.damaged.len().min(MAX_ROWS) as u16);
        for d in self.damaged.iter().take(MAX_ROWS) {
            d.write(w);
        }
    }

    pub fn read(r: &mut Reader) -> Option<Orders> {
        let requests = r.u16()?;
        let total = r.u16()?;
        let n = r.count(20)?;
        let mut rows = Vec::with_capacity(n);
        for _ in 0..n {
            rows.push(OrderRow {
                name: Txt::read(r, 0)?,
                what: Txt::read(r, 0)?,
                placed: r.u32()?,
                total: r.u32()?,
                priority: r.i32()?,
                builder: if r.bool()? { Some(r.str()?) } else { None },
                armed: r.bool()?,
                short: r.bool()?,
                info: Txt::read(r, 0)?,
            });
        }
        let m = r.count(8)?;
        let mut damaged = Vec::with_capacity(m);
        for _ in 0..m {
            damaged.push(DamagedRow {
                name: Txt::read(r, 0)?,
                blocks: r.u32()?,
                needs: Txt::read(r, 0)?,
                held: r.bool()?,
                ordered: r.bool()?,
                armed: r.bool()?,
            });
        }
        Some(Orders { rows, damaged, total, requests })
    }
}

impl Requests {
    pub fn write(&self, w: &mut Writer) {
        w.u16(self.orders);
        w.u16(self.total);
        w.u16(self.rows.len().min(MAX_ROWS) as u16);
        for q in self.rows.iter().take(MAX_ROWS) {
            q.write(w);
        }
    }

    pub fn read(r: &mut Reader) -> Option<Requests> {
        let orders = r.u16()?;
        let total = r.u16()?;
        let n = r.count(8)?;
        let mut rows = Vec::with_capacity(n);
        for _ in 0..n {
            rows.push(RequestRow { name: Txt::read(r, 0)?, who: Txt::read(r, 0)?, reason: Txt::read(r, 0)?, decor: r.bool()? });
        }
        Some(Requests { rows, total, orders })
    }
}

fn open_orders(camp: &Camp) -> usize {
    camp.orders.iter().filter(|o| !o.done).count()
}

/// The work orders tab: the open orders, highest priority first.
pub fn orders(camp: &Camp, live: &Live, t: &mut Ext) -> Orders {
    let mut rows = Vec::new();
    let mut used = 0;
    for o in wo::sorted(camp).into_iter().take(MAX_ROWS) {
        let builder = wo::builder(camp, o);
        let builder_id = builder.as_ref().map(|b| b.0);
        let (placed, total) = live.orders.iter().find(|x| x.0 == o.id).map_or((0, o.blueprint.parts.len() as u32), |x| (x.1, x.2));
        let info = match crate::core::build_supply::needs_line(camp.order_missing(o.id)) {
            Some(needs) => needs,
            None => match wo::first_missing(camp, o) {
                Some((item, n)) => line!("screen.foundry_settlements.wo_needs", "Needs %s %s", n, short(&item)),
                None => line!("screen.foundry_settlements.wo_kind_at", "%s at %s", o.kind.title(), crate::core::line::coords(o.origin)),
            },
        };
        let row = OrderRow {
            name: Txt::from(wo::title(o)),
            what: Txt::Key { key: "ui.foundry_settlements.wo_what".into(), args: vec![Txt::from(o.kind.title()), Txt::from(o.stage.title())] },
            placed,
            total,
            priority: o.priority,
            builder: builder.map(|b| b.1),
            armed: wo::armed(camp, o.id),
            short: !camp.order_missing(o.id).is_empty(),
            info: Txt::from(info),
        };
        if !fits(&mut used, |w| row.write(w)) {
            break;
        }
        t.orders.push(o.id);
        t.builders.push(builder_id);
        rows.push(row);
    }
    // REPAIR-RP5: Damaged section, covering huts, residences and the town hall.
    let mut by_building: BTreeMap<Pos, Vec<&GhostBlock>> = BTreeMap::new();
    for g in camp.damage.ghosts() {
        by_building.entry(g.building).or_default().push(g);
    }
    let mut damaged = Vec::new();
    for (building, ghosts) in by_building.into_iter().take(MAX_ROWS) {
        let name = match camp.damaged_building_name(building) {
            Arg::Str(s) => Txt::lit(s),
            Arg::Line(l) => Txt::from(l),
            Arg::Item(id) => Txt::item(&id),
            Arg::Entity(id) => Txt::entity(&id),
        };
        let mut items: BTreeMap<String, u32> = BTreeMap::new();
        for g in &ghosts {
            if let Some(item) = g.item.as_ref().filter(|_| !g.turned) {
                *items.entry(item.clone()).or_default() += 1;
            }
        }
        let needs = if items.is_empty() {
            Txt::key("ui.foundry_settlements.damage_no_items")
        } else {
            let mut list: Vec<(String, u32)> = items.into_iter().collect();
            list.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
            Txt::from(Line::joined(
                list.into_iter()
                    .map(|(item, n)| Line { key: "", en: "%s %s".into(), args: vec![n.to_string().into(), Arg::item(item)] })
                    .collect(),
                ", ",
            ))
        };
        let ordered = camp.ghost_order(building).is_some() || camp.orders.iter().any(|o| !o.done && !o.ghosts && o.origin == building);
        let row = DamagedRow {
            name,
            blocks: ghosts.len() as u32,
            needs,
            held: camp.repair_held(building),
            ordered,
            armed: camp.clear_armed(building),
        };
        if !fits(&mut used, |w| row.write(w)) {
            break;
        }
        t.damaged.push(building);
        damaged.push(row);
    }
    Orders { rows, damaged, total: count(open_orders(camp)), requests: count(camp.modules.board.list(Scope::Open).len()) }
}

/// What a request asks for, by its name in the viewer's language.
pub(super) fn asked_item(r: &Request) -> Arg {
    let phrase = (r.kind == RequestKind::Decor).then(|| crate::core::decor::Kind::parse(&r.item)).flatten().map(|k| k.phrase());
    phrase.map_or_else(|| Arg::item(&r.item), Arg::Line)
}

/// The requests tab: what the huts and colonists ask for.
pub fn requests(camp: &Camp, t: &mut Ext) -> Requests {
    let mut rows = Vec::new();
    let mut used = 0;
    let open = camp.modules.board.list(Scope::Open);
    for r in open.iter().take(MAX_ROWS) {
        let who = Txt::Template { en: "%s - %s".into(), args: vec![Txt::from(asker(camp, r.from)), Txt::from(request_status(r, camp))] };
        let decor = r.kind == RequestKind::Decor;
        let mut why = vec![Txt::from(r.reason.line())];
        if decor {
            // The chest page's mouse hint has no place on a window with two buttons.
            why.extend(crate::core::decor::lore(camp, r).iter().filter(|l| l.key != "screen.foundry_settlements.decor_click").take(7).map(Txt::from));
        }
        let reason = Txt::Template { en: vec!["%s"; why.len()].join("\n"), args: why };
        let row = RequestRow {
            name: Txt::from(line!("screen.foundry_settlements.req_name", "%s x%s", asked_item(r), r.qty)),
            who,
            reason,
            decor,
        };
        if !fits(&mut used, |w| row.write(w)) {
            break;
        }
        t.requests.push(r.id);
        rows.push(row);
    }
    Requests { rows, total: count(open.len()), orders: count(open_orders(camp)) }
}
