//! #858: the colony window's Comms tab: factions, other settlements, the load desk and cargo pods.

use super::paper::{Opt, Pill, Row, Rows, Tile, Tone};
use super::registry::{self, Group, TabCtx, TabDef, Window};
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
const CONSOLE: &str = crate::core::airship_trader::RADIO_TELEGRAPH;
const POD: &str = "foundry_settlements:cargo_pod";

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

pub const TAB: TabDef = TabDef::rows(Window::Colony, "foundry:colony/comms", CONSOLE, "ui.foundry_settlements.comms_tab", 1000, 17, rows).group(Group::World).visible(shown);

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

fn button(label: &str, click: CommsClick) -> Opt {
    Opt::new(key(label), Click::Comms(click))
}

fn rows(b: &mut Rows, x: &TabCtx) {
    let camp = x.camp;
    let now = camp.rt.last_tick.unwrap_or(0);
    // Why nobody can be reached at all: it greys out everything below.
    let closed = camp.console_refusal(x.viewer).as_ref().map(Txt::from);
    if let Some(why) = &closed {
        b.pills(vec![Pill::new(why.clone(), Tone::Bad)]);
    }
    if let Some(ship) = camp.trade.caravan.as_ref().filter(|_| camp.airship_overhead()) {
        let why = camp.sky_refusal().as_ref().map(Txt::from);
        let trade = Opt::new(key("comms_trade"), Click::Open(Screen::Trade)).marked(why.is_none()).unless(why);
        b.entry("minecraft:emerald", Txt::from(ship.title()), Txt::lit(ship.name.clone()), Tone::Good, None, vec![trade]);
    }
    factions(b, camp, now, &closed);
    peers(b, camp, &closed);
    offers(b, camp, &closed);
    desk(b, camp, &closed);
    pods(b, camp, &closed);
}

fn factions(b: &mut Rows, camp: &Camp, now: u64, closed: &Option<Txt>) {
    b.push(Row::Header(key("comms_factions")));
    let mut talks = false;
    for f in camp.factions.list.iter().filter(|f| !f.locked() && f.status != Status::Hostile) {
        talks = true;
        let mut calls = vec![button("comms_caravan", CommsClick::Caravan(f.id)).tip(key("comms_caravan_tip")).unless(closed.clone())];
        if f.status == Status::Ally {
            let why = || camp.aid_refusal(f.id, now).as_ref().map(Txt::from);
            calls.push(button("comms_aid", CommsClick::Aid(f.id)).tip(key("comms_aid_tip")).unless(closed.clone().or_else(why)));
        }
        b.entry("minecraft:white_banner", Txt::lit(f.name.clone()), Txt::from(f.status.title()), if f.status == Status::Ally { Tone::Good } else { Tone::Muted }, None, calls);
    }
    if !talks {
        b.empty("minecraft:white_banner", "ui.foundry_settlements.comms_no_factions", "ui.foundry_settlements.comms_no_factions_hint");
    }
}

fn ask(label: &str, ask: Ask) -> Opt {
    button(label, CommsClick::Ask(ask))
}

fn peers(b: &mut Rows, camp: &Camp, closed: &Option<Txt>) {
    let list = &camp.rt.comms.peers;
    b.push(Row::Header(key("comms_peers")));
    if list.is_empty() {
        b.empty(CONSOLE, "ui.foundry_settlements.comms_no_peers", "ui.foundry_settlements.comms_no_peers_hint");
    }
    let desk = &camp.rt.comms.desk;
    let pages = list.len().div_ceil(PEERS_PER_PAGE).max(1);
    let page = desk.page % pages;
    if pages > 1 {
        let step = |label: &str| Opt::new(Txt::lit(label), Click::Comms(CommsClick::Peers)).unless(closed.clone());
        b.entry("minecraft:paper", key("comms_more_peers"), Txt::ratio(page + 1, pages), Tone::Muted, None, vec![step("<").right(), step(">")]);
    }
    for p in list.iter().skip(page * PEERS_PER_PAGE).take(PEERS_PER_PAGE) {
        let to = p.colony;
        let silent = || (!p.listening).then(|| Txt::from(line!("message.foundry_settlements.comms_silent", "%s does not answer: nobody is at a powered console.", p.name.clone())));
        let may = |deal: &Deal| closed.clone().or_else(|| b.needs(deal.needs()));
        let offer = |label: &str, deal: Deal| {
            let why = may(&deal).or_else(silent);
            ask(label, Ask::Propose { to, deal }).unless(why)
        };
        let mut deals = vec![
            if p.allied { ask("comms_break_alliance", Ask::BreakAlliance { with: to }).unless(may(&Deal::Alliance)) } else { offer("comms_offer_alliance", Deal::Alliance) },
            if p.pact && !p.ending { ask("comms_break_pact", Ask::BreakPact { with: to }).unless(may(&Deal::Pact)) } else { offer("comms_offer_pact", Deal::Pact) },
        ];
        if !(desk.give.is_empty() && desk.want.is_empty()) {
            deals.push(offer("comms_offer_trade", Deal::Trade { give: desk.give.clone(), want: desk.want.clone() }));
        }
        b.entry(CONSOLE, Txt::lit(p.name.clone()), key(state_key(p)), if p.listening { Tone::Good } else { Tone::Muted }, None, deals);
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

/// The goods that come in and those that go out, a card each that says which.
fn goods_cards(b: &mut Rows, (gets, incoming): (&str, &Goods), (gives, outgoing): (&str, &Goods)) {
    let card = |label: &str, (item, n): (&String, &u32), tone: Tone| {
        let what = Txt::Template { en: "%s x%s".into(), args: vec![Txt::item(item), Txt::lit(n.to_string())] };
        (Tile::new(item, key(label), what).tone(tone), Click::Nothing)
    };
    let cards = incoming.iter().map(|g| card(gets, g, Tone::Good)).chain(outgoing.iter().map(|g| card(gives, g, Tone::Ink)));
    b.tiles(2, cards.collect());
}

fn deal_title(deal: &Deal) -> Txt {
    match deal {
        Deal::Trade { .. } => key("comms_trade"),
        other => Txt::from(other.title()),
    }
}

fn offers(b: &mut Rows, camp: &Camp, closed: &Option<Txt>) {
    if !camp.rt.comms.inbox.is_empty() {
        b.push(Row::Header(key("comms_inbox")));
    }
    for p in &camp.rt.comms.inbox {
        let paying = camp.rt.comms.pay.iter().any(|x| (x.0, x.1) == (p.from, p.id)) || camp.comms.payments.iter().any(|x| (x.to, x.id) == (p.from, p.id));
        let loading = || paying.then(|| Txt::from(line!("message.foundry_settlements.comms_paying", "The goods for %s are being loaded.", p.name.clone())));
        let why = closed.clone().or_else(|| b.needs(p.deal.needs())).or_else(loading);
        let answer = |label: &str, accept: bool| ask(label, Ask::Answer { from: p.from, id: p.id, accept }).unless(why.clone());
        b.entry(CONSOLE, Txt::lit(p.name.clone()), deal_title(&p.deal), Tone::Good, None, vec![answer("comms_accept", true).marked(why.is_none()), answer("comms_decline", false)]);
        if let Deal::Trade { give, want } = &p.deal {
            goods_cards(b, ("comms_you_get", give), ("comms_you_pay", want));
        }
    }
    if !camp.comms.proposals.is_empty() {
        b.push(Row::Header(key("comms_open")));
    }
    for p in &camp.comms.proposals {
        let to = camp.rt.comms.peers.iter().find(|x| x.colony == p.to).map(|x| x.name.clone()).unwrap_or_default();
        let back = ask("comms_withdraw", Ask::Withdraw { id: p.id }).unless(closed.clone().or_else(|| b.needs(p.deal.needs())));
        b.entry(CONSOLE, Txt::lit(to), deal_title(&p.deal), Tone::Muted, None, vec![back]);
    }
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

fn desk(b: &mut Rows, camp: &Camp, closed: &Option<Txt>) {
    let desk = &camp.rt.comms.desk;
    b.push(Row::Header(key("comms_desk")));
    let have = camp.rt.comms.stock.get(&desk.item).copied().unwrap_or(0);
    let step = |label: Txt, click: CommsClick| Opt::new(label, Click::Comms(click)).unless(closed.clone());
    let sign = |label: &str, click: CommsClick| step(Txt::lit(label), click);
    let have = Txt::from(line!("ui.foundry_settlements.comms_have", "In stock: %s", have));
    b.entry(&desk.item, Txt::item(&desk.item), have, Tone::Muted, None, vec![sign("<", CommsClick::Item).right(), sign(">", CommsClick::Item)]);
    b.entry("", key("comms_count"), Txt::lit(desk.count.to_string()), Tone::Ink, None, vec![sign("/2", CommsClick::Count).right(), sign("x2", CommsClick::Count)]);
    b.choice(key("comms_add"), None, vec![step(key("comms_add_give"), CommsClick::Load), step(key("comms_add_want"), CommsClick::Load).right()]);
    goods_cards(b, ("comms_asking", &desk.want), ("comms_sending", &desk.give));
    if !(desk.give.is_empty() && desk.want.is_empty()) {
        b.choice(Txt::lit(""), None, vec![step(key("comms_clear"), CommsClick::Clear)]);
    }
}

/// A way to send something off by pod: what it costs, or why it can't go.
fn launch(label: &str, cost: Result<Cost, Line>, what: Launch, closed: &Option<Txt>) -> Opt {
    let go = button(label, CommsClick::Launch(what));
    match cost {
        Ok(c) => go.tip(Txt::from(line!("ui.foundry_settlements.pod_cost", "Uses %s Cargo Pods and %s volatile oil", c.pods, c.fuel))).unless(closed.clone()),
        Err(why) => go.unless(closed.clone().or(Some(Txt::from(why)))),
    }
}

fn pods(b: &mut Rows, camp: &Camp, closed: &Option<Txt>) {
    if !camp.rt.rules.pods_enabled || camp.rt.comms.launch_tubes.is_empty() {
        return;
    }
    b.push(Row::Header(key("pod_header")));
    let mut cards = vec![(Tile::new("foundry_settlements:launch_tube", key("pod_tubes"), Txt::lit(camp.rt.comms.launch_tubes.len().to_string())), Click::Nothing)];
    for f in &camp.comms.flights {
        let left = f.lands.saturating_sub(camp.rt.last_tick.unwrap_or(0)) / 20;
        cards.push((Tile::new(POD, key("pod_flying"), Txt::from(line!("ui.foundry_settlements.pod_seconds", "%s s", left))), Click::Nothing));
    }
    b.tiles(3, cards);
    let goods = &camp.rt.comms.desk.give;
    if goods.is_empty() {
        b.push(Row::text(key("pod_load_first"), Tone::Muted));
    } else {
        let send = |dest: Dest, label: &str| vec![launch(label, camp.pod_cost(dest, goods), Launch::Goods { dest, goods: goods.clone() }, closed)];
        for f in &camp.rt.caravan.friends {
            b.entry(POD, Txt::lit(f.name.clone()), Txt::lit(""), Tone::Muted, None, send(Dest::Colony(f.colony), "pod_send"));
        }
        for f in camp.factions.list.iter().filter(|f| !f.locked() && camp.faction_base(f.id).is_some()) {
            b.entry(POD, Txt::lit(f.name.clone()), Txt::from(f.status.title()), Tone::Muted, None, send(Dest::Faction(f.id), "pod_gift"));
        }
    }
    for c in camp.active_caravans().filter(|c| c.state == CaravanState::Packing && c.mode == TravelMode::Autonomous) {
        let party = Txt::from(line!("ui.foundry_settlements.pod_party", "Caravan (%s people)", c.members.len() as u32));
        let wait = |label: &str, wait: bool| button(label, CommsClick::Pods { id: c.id, wait }).unless(closed.clone());
        let ways = if c.trip.by_pod {
            vec![launch("pod_fly", camp.party_cost(c.id), Launch::Caravan(c.id), closed), wait("pod_walk", false)]
        } else {
            vec![wait("pod_hold", true).tip(key("pod_hold_tip")).unless(closed.clone())]
        };
        b.entry("minecraft:chest_minecart", party, Txt::lit(""), Tone::Muted, None, ways);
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
