//! #858: the colony window's Comms tab: factions, other settlements, the load desk and cargo pods.

use super::paper::{Row, RowButton, Rows, Tone};
use super::registry::{self, TabCtx, TabDef, Window};
use super::view::Txt;
use crate::core::camp::Camp;
use crate::core::caravan::{CaravanId, CaravanState, TravelMode};
use crate::core::comms::{Ask, Deal, Goods, MAX_COUNT, MAX_KINDS, Peer};
use crate::core::factions::Status;
use crate::core::permissions::Action;
use crate::core::pod_launcher::{Cost, Dest, Launch};
use crate::core::screens::{Click, Screen};
use crate::core::traders::SILVER;
use crate::core::Line;
use crate::line;

const PEERS_PER_PAGE: usize = 16;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CommsClick {
    Caravan(u8),
    Aid(u8),
    Ask(Ask),
    /// The next item of the desk; a right press steps back.
    Item,
    /// Twice the count; a right press halves it.
    Count,
    /// Adds the desk's goods to what is sent; a right press adds them to what is asked for.
    Load,
    Clear,
    Launch(Launch),
    /// A packing caravan waits for pods, or leaves on foot.
    Pods { id: CaravanId, wait: bool },
    /// The next settlements of the list; a right press goes back.
    Peers,
}

impl CommsClick {
    pub fn needs(&self) -> Action {
        match self {
            CommsClick::Caravan(_) | CommsClick::Aid(_) | CommsClick::Launch(_) | CommsClick::Pods { .. } => Action::ManageHuts,
            _ => Action::UseComms,
        }
    }
}

pub const TAB: TabDef = TabDef::rows(Window::Colony, "foundry:colony/comms", "requests", "ui.foundry_settlements.comms_tab", 1000, 17, rows).visible(shown);

fn shown(x: &TabCtx) -> bool {
    let rt = &x.camp.rt;
    x.camp.console_powered() || !rt.comms.launch_tubes.is_empty() || !x.camp.comms.is_empty()
}

pub fn screen() -> Screen {
    Screen::Tab { window: Window::Colony, target: 0, tab_id: registry::id_of(&TAB) }
}

fn key(k: &str) -> Txt {
    Txt::key(&format!("ui.foundry_settlements.{k}"))
}

fn rows(b: &mut Rows, x: &TabCtx) {
    let camp = x.camp;
    let now = camp.rt.last_tick.unwrap_or(0);
    let refusal = camp.console_refusal(x.viewer);
    if let Some(why) = &refusal {
        b.push(Row::text(Txt::from(why), Tone::Bad));
    }
    let ok = refusal.is_none();
    if camp.airship_overhead() {
        let why = camp.sky_refusal();
        let title = camp.trade.caravan.as_ref().map(|c| Txt::from(c.title()));
        b.button(title, key("comms_trade"), why.as_ref().map(Txt::from), Click::Open(Screen::Trade), why.is_none(), false);
    }
    let spend = ok && camp.can(x.viewer, Action::ManageHuts);
    factions(b, camp, now, spend);
    peers(b, camp, x.viewer, ok);
    offers(b, camp, x.viewer, ok);
    desk(b, camp, x.viewer, ok);
    pods(b, camp, spend);
}

fn factions(b: &mut Rows, camp: &Camp, now: u64, ok: bool) {
    b.push(Row::Header(key("comms_factions")));
    for f in camp.factions.list.iter().filter(|f| !f.locked()) {
        let name = || Some(Txt::lit(f.name.clone()));
        if f.status != Status::Hostile {
            b.button(name(), key("comms_caravan"), Some(key("comms_caravan_tip")), Click::Comms(CommsClick::Caravan(f.id)), ok, false);
        }
        if f.status == Status::Ally {
            let why = camp.aid_refusal(f.id, now);
            let tip = why.as_ref().map_or_else(|| key("comms_aid_tip"), Txt::from);
            b.button(name(), key("comms_aid"), Some(tip), Click::Comms(CommsClick::Aid(f.id)), ok && why.is_none(), false);
        }
    }
}

fn ask(b: &mut Rows, lead: Option<Txt>, label: &str, ask: Ask, ok: bool, marked: bool) {
    b.button(lead, key(label), None, Click::Comms(CommsClick::Ask(ask)), ok, marked);
}

fn peers(b: &mut Rows, camp: &Camp, viewer: u128, ok: bool) {
    let list = &camp.rt.comms.peers;
    b.push(Row::Header(key("comms_peers")));
    if list.is_empty() {
        b.push(Row::text(key("comms_no_peers"), Tone::Muted));
    }
    let may = |deal: &Deal| ok && camp.can(viewer, deal.needs());
    let desk = &camp.rt.comms.desk;
    let pages = list.len().div_ceil(PEERS_PER_PAGE).max(1);
    let page = desk.page % pages;
    if pages > 1 {
        let title = Txt::lit(format!("{} / {pages}", page + 1));
        let row = Row::Goods { icon: "minecraft:paper".to_owned(), title: key("comms_more_peers"), sub: Txt::lit(String::new()), value: title, tone: Tone::Ink, buttons: vec![press(Txt::lit(">"), false, ok), press(Txt::lit("<"), true, ok)], tip: None };
        b.act(row, Click::Comms(CommsClick::Peers));
    }
    for p in list.iter().skip(page * PEERS_PER_PAGE).take(PEERS_PER_PAGE) {
        b.push(Row::Pair { left: Txt::lit(p.name.clone()), right: key(state_key(p)), tone: if p.listening { Tone::Good } else { Tone::Muted } });
        let to = p.colony;
        if p.allied {
            ask(b, None, "comms_break_alliance", Ask::BreakAlliance { with: to }, may(&Deal::Alliance), false);
        } else {
            ask(b, None, "comms_offer_alliance", Ask::Propose { to, deal: Deal::Alliance }, may(&Deal::Alliance) && p.listening, false);
        }
        if p.pact && !p.ending {
            ask(b, None, "comms_break_pact", Ask::BreakPact { with: to }, may(&Deal::Pact), false);
        } else {
            ask(b, None, "comms_offer_pact", Ask::Propose { to, deal: Deal::Pact }, may(&Deal::Pact) && p.listening, false);
        }
        if !(desk.give.is_empty() && desk.want.is_empty()) {
            let deal = Deal::Trade { give: desk.give.clone(), want: desk.want.clone() };
            let fine = may(&deal) && p.listening;
            ask(b, None, "comms_offer_trade", Ask::Propose { to, deal }, fine, true);
        }
    }
}

fn state_key(p: &Peer) -> &'static str {
    match (p.allied, p.pact, p.ending) {
        (true, ..) => "comms_state_allied",
        (_, true, true) => "comms_state_ending",
        (_, true, false) => "comms_state_pact",
        _ if p.listening => "comms_state_listening",
        _ => "comms_state_silent",
    }
}

fn goods_rows(b: &mut Rows, label: &str, goods: &Goods) {
    if goods.is_empty() {
        return;
    }
    b.push(Row::text(key(label), Tone::Muted));
    for (item, n) in goods {
        b.push(Row::pair(Txt::item(item), Txt::lit(n.to_string())));
    }
}

fn deal_title(deal: &Deal) -> Txt {
    match deal {
        Deal::Trade { .. } => key("comms_trade"),
        other => Txt::from(other.title()),
    }
}

fn offers(b: &mut Rows, camp: &Camp, viewer: u128, ok: bool) {
    if !camp.rt.comms.inbox.is_empty() {
        b.push(Row::Header(key("comms_inbox")));
    }
    for p in &camp.rt.comms.inbox {
        b.push(Row::Pair { left: Txt::lit(p.name.clone()), right: deal_title(&p.deal), tone: Tone::Good });
        if let Deal::Trade { give, want } = &p.deal {
            goods_rows(b, "comms_you_get", give);
            goods_rows(b, "comms_you_pay", want);
        }
        let paying = camp.rt.comms.pay.iter().any(|x| (x.0, x.1) == (p.from, p.id)) || camp.comms.payments.iter().any(|x| (x.to, x.id) == (p.from, p.id));
        ask(b, None, "comms_accept", Ask::Answer { from: p.from, id: p.id, accept: true }, ok && !paying && camp.can(viewer, p.deal.needs()), true);
        ask(b, None, "comms_decline", Ask::Answer { from: p.from, id: p.id, accept: false }, ok && !paying && camp.can(viewer, p.deal.needs()), false);
    }
    if !camp.comms.proposals.is_empty() {
        b.push(Row::Header(key("comms_open")));
    }
    for p in &camp.comms.proposals {
        let to = camp.rt.comms.peers.iter().find(|x| x.colony == p.to).map(|x| x.name.clone()).unwrap_or_default();
        b.push(Row::pair(Txt::lit(to), deal_title(&p.deal)));
        ask(b, None, "comms_withdraw", Ask::Withdraw { id: p.id }, ok && camp.can(viewer, p.deal.needs()), false);
    }
}

fn press(label: Txt, right: bool, enabled: bool) -> RowButton {
    RowButton { label, tip: None, right, enabled, marked: false }
}

/// What the desk steps through: the stock, silver, and what is already asked for or loaded.
fn choices(camp: &Camp) -> Vec<String> {
    let desk = &camp.rt.comms.desk;
    let mut list: Vec<String> = camp.rt.comms.stock.keys().chain(desk.give.keys()).chain(desk.want.keys()).cloned().collect();
    list.extend([SILVER.to_owned(), desk.item.clone()]);
    list.sort();
    list.dedup();
    list
}

fn desk(b: &mut Rows, camp: &Camp, viewer: u128, ok: bool) {
    let desk = &camp.rt.comms.desk;
    let ok = ok && camp.can(viewer, Action::UseComms);
    b.push(Row::Header(key("comms_desk")));
    let have = camp.rt.comms.stock.get(&desk.item).copied().unwrap_or(0);
    let row = |title: Txt, sub: Txt, value: Txt, buttons: Vec<RowButton>| Row::Goods { icon: desk.item.clone(), title, sub, value, tone: Tone::Ink, buttons, tip: None };
    let sub = Txt::from(line!("ui.foundry_settlements.comms_have", "In stock: %s", have));
    b.act(row(Txt::item(&desk.item), sub, Txt::lit(String::new()), vec![press(Txt::lit(">"), false, ok), press(Txt::lit("<"), true, ok)]), Click::Comms(CommsClick::Item));
    b.act(row(key("comms_count"), Txt::lit(String::new()), Txt::lit(desk.count.to_string()), vec![press(Txt::lit("x2"), false, ok), press(Txt::lit("/2"), true, ok)]), Click::Comms(CommsClick::Count));
    b.act(row(key("comms_add"), Txt::lit(String::new()), Txt::lit(String::new()), vec![press(key("comms_add_give"), false, ok), press(key("comms_add_want"), true, ok)]), Click::Comms(CommsClick::Load));
    goods_rows(b, "comms_sending", &desk.give);
    goods_rows(b, "comms_asking", &desk.want);
    if !(desk.give.is_empty() && desk.want.is_empty()) {
        b.button(None, key("comms_clear"), None, Click::Comms(CommsClick::Clear), ok, false);
    }
}

fn launch(b: &mut Rows, lead: Txt, label: &str, cost: Result<Cost, Line>, what: Launch, ok: bool) {
    let fine = ok && cost.is_ok();
    let tip = match cost {
        Ok(c) => Txt::from(line!("ui.foundry_settlements.pod_cost", "Uses %s Cargo Pods and %s volatile oil", c.pods, c.fuel)),
        Err(why) => Txt::from(why),
    };
    b.button(Some(lead), key(label), Some(tip), Click::Comms(CommsClick::Launch(what)), fine, false);
}

fn pods(b: &mut Rows, camp: &Camp, ok: bool) {
    if !camp.rt.rules.pods_enabled || camp.rt.comms.launch_tubes.is_empty() {
        return;
    }
    b.push(Row::Header(key("pod_header")));
    b.push(Row::pair(key("pod_tubes"), Txt::lit(camp.rt.comms.launch_tubes.len().to_string())));
    for f in &camp.comms.flights {
        let left = f.lands.saturating_sub(camp.rt.last_tick.unwrap_or(0)) / 20;
        b.push(Row::pair(key("pod_flying"), Txt::from(line!("ui.foundry_settlements.pod_seconds", "%s s", left))));
    }
    let goods = &camp.rt.comms.desk.give;
    if goods.is_empty() {
        b.push(Row::text(key("pod_load_first"), Tone::Muted));
    } else {
        for f in &camp.rt.caravan.friends {
            let dest = Dest::Colony(f.colony);
            launch(b, Txt::lit(f.name.clone()), "pod_send", camp.pod_cost(dest, goods), Launch::Goods { dest, goods: goods.clone() }, ok);
        }
        for f in camp.factions.list.iter().filter(|f| !f.locked() && camp.faction_base(f.id).is_some()) {
            let dest = Dest::Faction(f.id);
            launch(b, Txt::lit(f.name.clone()), "pod_gift", camp.pod_cost(dest, goods), Launch::Goods { dest, goods: goods.clone() }, ok);
        }
    }
    for c in camp.active_caravans().filter(|c| c.state == CaravanState::Packing && c.mode == TravelMode::Autonomous) {
        let lead = Txt::from(line!("ui.foundry_settlements.pod_party", "Caravan (%s people)", c.members.len() as u32));
        if c.trip.by_pod {
            launch(b, lead, "pod_fly", camp.party_cost(c.id), Launch::Caravan(c.id), ok);
            b.button(None, key("pod_walk"), None, Click::Comms(CommsClick::Pods { id: c.id, wait: false }), ok, false);
        } else {
            b.button(Some(lead), key("pod_hold"), Some(key("pod_hold_tip")), Click::Comms(CommsClick::Pods { id: c.id, wait: true }), ok, false);
        }
    }
}

pub(crate) fn apply(camp: &mut Camp, player: u128, screen: Screen, click: &CommsClick, right: bool) -> Option<Screen> {
    let now = camp.rt.last_tick.unwrap_or(0);
    let said = match click {
        CommsClick::Caravan(id) => camp.hail_caravan(player, *id, now).map(Some),
        CommsClick::Aid(id) => camp.call_aid(player, *id, now).map(Some),
        CommsClick::Ask(ask) => camp.comms_ask(player, ask.clone()).map(|()| None),
        CommsClick::Launch(what) => camp.ask_launch(player, what.clone()).map(Some),
        CommsClick::Pods { id, wait } => camp.hold_for_pods(player, *id, *wait).map(Some),
        CommsClick::Item | CommsClick::Count | CommsClick::Load | CommsClick::Clear | CommsClick::Peers => camp.console_refusal(player).map_or_else(
            || {
                edit(camp, click, right);
                Ok(None)
            },
            Err,
        ),
    };
    if let Some(line) = said.unwrap_or_else(Some) {
        camp.note(line);
    }
    Some(screen)
}

fn edit(camp: &mut Camp, click: &CommsClick, right: bool) {
    let list = choices(camp);
    let pages = camp.rt.comms.peers.len().div_ceil(PEERS_PER_PAGE).max(1);
    let desk = &mut camp.rt.comms.desk;
    match click {
        CommsClick::Peers => desk.page = (desk.page % pages + if right { pages - 1 } else { 1 }) % pages,
        CommsClick::Item => {
            let at = list.iter().position(|i| *i == desk.item).unwrap_or(0);
            let step = if right { list.len() - 1 } else { 1 };
            desk.item = list[(at + step) % list.len()].clone();
        }
        CommsClick::Count => desk.count = if right { (desk.count / 2).max(1) } else { (desk.count * 2).min(MAX_COUNT) },
        CommsClick::Load => {
            let (item, n) = (desk.item.clone(), desk.count);
            desk.add(&item, n, right);
        }
        _ => {
            desk.give.clear();
            desk.want.clear();
        }
    }
}

impl crate::core::comms::Desk {
    /// Adds `n` of `item` to the load (or to what is asked for); false when the list is full.
    pub fn add(&mut self, item: &str, n: u32, want: bool) -> bool {
        let list = if want { &mut self.want } else { &mut self.give };
        if !list.contains_key(item) && list.len() >= MAX_KINDS {
            return false;
        }
        let have = list.entry(item.to_owned()).or_default();
        *have = have.saturating_add(n).min(MAX_COUNT);
        true
    }
}
