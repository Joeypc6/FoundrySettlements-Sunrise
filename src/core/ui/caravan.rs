use crate::core::camp::{Camp, KnownState};
use crate::core::caravan::{
    AnimalId, Caravan, CaravanDraft, CaravanError, CaravanEventKind as Event, CaravanSummary, CaravanId, CaravanState, ExpeditionKind, Purpose, Terrain, TravelMode,
    animal_pack_slots, colonist_carry_capacity, eligible_colonist, eligible_pack_animal,
    pack_animal_carry_capacity, summarize_route,
};
use crate::core::caravan_rescue;
use crate::core::caravan_route::{self, Progress};
use crate::core::caravan_trade::{self, Deal, Market};
use crate::core::permissions::Action;
use crate::core::screens::{Click, Live, Screen};
use crate::core::ui::build::Targets;
use crate::core::ui::paper::{Opt, PaperView, Pill, Row, RowButton, Rows, Tile, Tone, targets};
use crate::core::ui::sheet::tab_of;
use crate::core::traders::SILVER;
use crate::core::ui::view::{Body, Txt, View};
use crate::core::{ColonistId, short};
use std::collections::BTreeSet;

const DEFAULT_SCOUT_DIST: i32 = 256;
const MAX_STOCK_ROWS: usize = 20;
/// One press of a coordinate button, in blocks.
pub const COORD_STEP: i32 = 128;
/// Goods offered for sale at a stall, or added to a sell order, per press.
const SELL_STEP: u32 = 4;
const SILVER_STEP: u32 = 10;
/// Settlements and allied colonies listed, each, so a long discovery list cannot overfill the window.
const MAX_MARKET_ROWS: usize = 20;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CaravanClick {
    ToggleMember(ColonistId),
    ToggleAnimal(AnimalId),
    CyclePurpose,
    ToggleMode,
    /// On foot, or wait at the Launch Tubes for pods.
    TogglePods,
    SelectKnown(usize),
    AdjustItem { item: String, step: u32, max: u32 },
    AdjustSilver { step: u32 },
    Form,
    Depart(CaravanId),
    Cancel(CaravanId),
    SendHome(CaravanId),
    Report(CaravanId),
    CloseReport,
    SelectMarket(Purpose),
    /// One step more (or less) of a queued trade order.
    Order { item: String, step: u32, max: u32, buy: bool },
    StallBuy { id: CaravanId, offer: usize },
    StallSell { id: CaravanId, item: String },
    StallDone(CaravanId),
    /// The next kind of expedition.
    CycleKind,
    /// An event or ruin from the list.
    Target(usize),
    /// A held colonist to bring home, by record.
    Rescue(u32),
    /// The dormant ark.
    DormantArk,
    /// The destination moves east (or south); a right press moves it back.
    Shift { east: bool },
}

pub fn default_draft(camp: &Camp) -> CaravanDraft {
    let destination = camp
        .known
        .first()
        .map_or([camp.center[0] + DEFAULT_SCOUT_DIST, camp.center[1], camp.center[2]], |k| {
            [k.pos[0], camp.center[1], k.pos[1]]
        });
    CaravanDraft {
        purpose: Purpose::Expedition { site: camp.known.first().map(|k| k.key), kind: ExpeditionKind::Scout },
        mode: TravelMode::Autonomous,
        destination,
        terrain: Terrain::Plains,
        members: Vec::new(),
        animals: Vec::new(),
        manifest: Default::default(),
        silver: 0,
        trade_orders: Vec::new(),
        by_pod: false,
    }
}

fn purpose_key(p: Purpose) -> &'static str {
    match p {
        Purpose::Trade { .. } | Purpose::AllyTrade { .. } => "screen.foundry_settlements.caravan_purpose_trade",
        Purpose::Expedition { .. } => "screen.foundry_settlements.caravan_purpose_expedition",
        Purpose::Rescue { .. } => "screen.foundry_settlements.caravan_purpose_rescue",
        Purpose::Travel { .. } => "screen.foundry_settlements.caravan_purpose_travel",
        Purpose::Delivery { .. } => "screen.foundry_settlements.caravan_purpose_delivery",
        Purpose::PeaceTalks { .. } => "screen.foundry_settlements.caravan_purpose_peace_talks",
        Purpose::DormantArk => "screen.foundry_settlements.caravan_purpose_dormant_ark",
    }
}

fn state_key(s: CaravanState) -> &'static str {
    match s {
        CaravanState::Packing => "screen.foundry_settlements.caravan_state_packing",
        CaravanState::Outbound => "screen.foundry_settlements.caravan_state_outbound",
        CaravanState::AtSite => "screen.foundry_settlements.caravan_state_at_site",
        CaravanState::Returning => "screen.foundry_settlements.caravan_state_returning",
        CaravanState::Returned => "screen.foundry_settlements.caravan_state_returned",
    }
}

pub(crate) fn view(camp: &Camp, viewer: u128, live: &Live, scroll: u16) -> Option<(View, Targets)> {
    let now = camp.rt.last_tick.unwrap_or(0);
    if let Some(done) = camp.caravan_report.get(&viewer).and_then(|&id| camp.caravan(id)) {
        return Some(report(camp, viewer, done, scroll));
    }
    let mut b = Rows::new(camp, viewer);
    let manage = camp.can(viewer, Action::ManageHuts);
    let draft = camp.caravan_draft.clone().unwrap_or_else(|| default_draft(camp));
    let summary = summarize_route(camp, &draft, &live.caravan_route, None);
    let active: Vec<_> = camp.active_caravans().collect();
    let max_active = camp.rt.rules.max_active_caravans_per_camp.max(1) as usize;

    // An open stall comes first: the leader is standing in front of it.
    for c in active.iter().filter(|c| camp.at_stall(viewer, c.id).is_some()) {
        stall_rows(&mut b, camp, c, manage);
    }

    b.push(Row::Header(Txt::key("screen.foundry_settlements.caravan_active")));
    if active.is_empty() {
        b.empty("minecraft:chest_minecart", "screen.foundry_settlements.caravan_none", "screen.foundry_settlements.caravan_none_hint");
    } else {
        for c in &active {
            let hours = (c.travel_ticks as f32 / crate::core::caravan::TICKS_PER_HOUR).max(0.5);
            let title = row_title(c);
            let sub = Txt::Key {
                key: "screen.foundry_settlements.caravan_row_sub".into(),
                args: vec![
                    Txt::lit(c.members.len().to_string()),
                    Txt::lit(c.animals.len().to_string()),
                    Txt::lit(format!("{hours:.1}")),
                ],
            };
            let press = |label: &str, click: CaravanClick| Opt::new(Txt::key(&format!("screen.foundry_settlements.{label}")), Click::Caravan(click));
            let mut orders = Vec::new();
            if c.state.is_away() && matches!(c.mode, TravelMode::PlayerLed { .. }) {
                orders.push(press("caravan_send_home", CaravanClick::SendHome(c.id)).ok_or(!c.trip.recall, Txt::key("screen.foundry_settlements.caravan_progress_home")));
            }
            if c.state == CaravanState::Packing {
                if c.is_packed() {
                    orders.push(press("caravan_depart", CaravanClick::Depart(c.id)).marked(true));
                }
                orders.push(press("caravan_cancel", CaravanClick::Cancel(c.id)));
            }
            b.entry("minecraft:chest_minecart", title, sub, Tone::Muted, None, orders);
            progress_rows(&mut b, &caravan_route::progress(camp, c, now), c.state);
        }
    }

    let done: Vec<_> = camp.caravans.iter().filter(|c| c.state == CaravanState::Returned && !c.cancelled()).rev().collect();
    if !done.is_empty() {
        b.push(Row::Header(Txt::key("screen.foundry_settlements.caravan_reports")));
        for c in done {
            let read = Opt::new(Txt::key("screen.foundry_settlements.caravan_read"), Click::Caravan(CaravanClick::Report(c.id)));
            b.entry("minecraft:written_book", row_title(c), Txt::lit(""), Tone::Muted, None, vec![read]);
        }
    }

    b.push(Row::Header(Txt::key("screen.foundry_settlements.caravan_form")));
    // What the plan comes to, and the button that sends it off, before the choices that change it.
    let trading = draft.purpose.is_trade();
    let market = caravan_trade::market(camp, draft.purpose);
    launch_rows(&mut b, camp, &draft, &summary, trading && market.is_none(), active.len(), max_active, now);

    let cycle = |label: &str, now: &str, click: CaravanClick| {
        let next = Opt::new(Txt::key(now), Click::Caravan(click)).tip(Txt::key("screen.foundry_settlements.caravan_next_choice"));
        (Txt::key(&format!("screen.foundry_settlements.{label}")), vec![next])
    };
    let (title, options) = cycle("caravan_purpose", purpose_key(draft.purpose), CaravanClick::CyclePurpose);
    b.choice(title, None, options);
    let mode_key = match draft.mode {
        TravelMode::Autonomous => "screen.foundry_settlements.caravan_mode_alone",
        TravelMode::PlayerLed { .. } => "screen.foundry_settlements.caravan_mode_follow",
    };
    let (title, options) = cycle("caravan_mode", mode_key, CaravanClick::ToggleMode);
    b.choice(title, None, options);
    if draft.mode == TravelMode::Autonomous && camp.rt.rules.pods_enabled && !camp.rt.comms.launch_tubes.is_empty() {
        let (title, options) = cycle("caravan_leaves", if draft.by_pod { "screen.foundry_settlements.caravan_by_pod" } else { "screen.foundry_settlements.caravan_on_foot" }, CaravanClick::TogglePods);
        b.choice(title, None, options);
    }
    let kind = match draft.purpose {
        Purpose::Expedition { kind, .. } => Some(kind),
        _ => None,
    };
    if let Some(kind) = kind {
        let (title, options) = cycle("caravan_kind", kind_key(kind), CaravanClick::CycleKind);
        b.choice(title, None, options);
    }
    let terrain = if live.caravan_route.is_empty() {
        Txt::lit("-")
    } else {
        Txt::key(caravan_route::terrain_key(caravan_route::main_terrain(&live.caravan_route)))
    };
    b.tiles(2, vec![
        (Tile::new("minecraft:compass", Txt::key("screen.foundry_settlements.caravan_destination"), Txt::lit(format!("{}, {}", draft.destination[0], draft.destination[2]))), Click::Nothing),
        (Tile::new("minecraft:grass_block", Txt::key("screen.foundry_settlements.caravan_terrain"), terrain), Click::Nothing),
    ]);
    if matches!(draft.purpose, Purpose::Expedition { .. } | Purpose::Travel { .. }) {
        for (east, key, at) in [
            (true, "screen.foundry_settlements.caravan_coord_x", draft.destination[0]),
            (false, "screen.foundry_settlements.caravan_coord_z", draft.destination[2]),
        ] {
            let row = Row::Goods {
                icon: "minecraft:compass".to_owned(),
                title: Txt::key(key),
                sub: Txt::lit(String::new()),
                value: Txt::lit(at.to_string()),
                tone: Tone::Ink,
                tip: None,
                buttons: vec![
                    press(Txt::lit(format!("+{COORD_STEP}")), false, manage),
                    press(Txt::lit(format!("-{COORD_STEP}")), true, manage),
                ],
            };
            b.act(row, Click::Caravan(CaravanClick::Shift { east }));
        }
    }
    let places = if kind.is_some() { caravan_route::targets(camp, now) } else { Vec::new() };
    let here = |at: [i32; 2]| draft.destination[0] == at[0] && draft.destination[2] == at[1];
    let spots = places.iter().enumerate().map(|(idx, t)| pick(t.name.txt(), CaravanClick::Target(idx), kind == Some(t.kind) && here(t.pos)));
    places_row(&mut b, "minecraft:filled_map", "caravan_targets", spots.collect());
    let held = caravan_rescue::captives(camp);
    let captives = held.into_iter().map(|c| pick(Txt::lit(c.name), CaravanClick::Rescue(c.record), draft.purpose == (Purpose::Rescue { captive_id: c.record })));
    places_row(&mut b, "minecraft:iron_bars", "caravan_captives", captives.collect());
    if camp.endgame.vessel.is_some() {
        let selected = draft.purpose == Purpose::DormantArk;
        let board = pick(Txt::key(if selected { "screen.foundry_settlements.caravan_selected" } else { "screen.foundry_settlements.caravan_pick" }), CaravanClick::DormantArk, selected);
        let board = board.tip(Txt::key("screen.foundry_settlements.caravan_dormant_ark_note")).ok_or(camp.can(viewer, Action::StartReactor), Txt::from(CaravanError::OwnerOnly.line()));
        b.entry("foundry_settlements:helm_console", Txt::key("screen.foundry_settlements.caravan_dormant_ark"), Txt::key("screen.foundry_settlements.caravan_dormant_ark_note"), Tone::Muted, None, vec![board]);
    }
    let markets: Vec<Market> = if trading { caravan_trade::markets(camp) } else { Vec::new() };
    let settlements = markets.iter().filter(|m| m.faction.is_some()).take(MAX_MARKET_ROWS);
    let colonies = markets.iter().filter(|m| m.faction.is_none()).take(MAX_MARKET_ROWS);
    let markets = settlements.chain(colonies).map(|m| pick(Txt::lit(m.name.clone()), CaravanClick::SelectMarket(m.purpose), m.purpose == draft.purpose));
    places_row(&mut b, "minecraft:emerald", "caravan_markets", markets.collect());
    let known = camp.known.iter().take(if trading { 0 } else { 6 }).enumerate();
    let known = known.map(|(idx, site)| pick(Txt::lit(site.name.clone()), CaravanClick::SelectKnown(idx), here(site.pos)));
    places_row(&mut b, "minecraft:filled_map", "caravan_known", known.collect());

    b.push(Row::Header(Txt::key("screen.foundry_settlements.caravan_party")));
    // Everyone who may go, by name with what they carry: a press picks them or leaves them at home.
    let party: Vec<Opt> = camp
        .colonists
        .iter()
        .filter(|c| eligible_colonist(camp, c, now))
        .map(|c| pick(Txt::lit(format!("{} ({} kg)", c.name, colonist_carry_capacity(c).round() as u32)), CaravanClick::ToggleMember(c.id), draft.members.contains(&c.id)))
        .collect();
    if party.is_empty() {
        b.empty("workers", "screen.foundry_settlements.caravan_no_colonists", "screen.foundry_settlements.caravan_no_colonists_hint");
    } else {
        b.choice(Txt::lit(""), None, party);
    }

    b.push(Row::Header(Txt::key("screen.foundry_settlements.caravan_animals")));
    let animals: Vec<Opt> = camp
        .herd
        .iter()
        .filter(|a| eligible_pack_animal(camp, a, None))
        .map(|animal| {
            let cap = pack_animal_carry_capacity(&animal.kind, animal_pack_slots(animal, None)).round() as u32;
            let label = if animal.name.is_empty() { Txt::entity(&animal.kind) } else { Txt::lit(animal.name.clone()) };
            let label = Txt::Template { en: "%s (+%s kg)".into(), args: vec![label, Txt::lit(cap.to_string())] };
            pick(label, CaravanClick::ToggleAnimal(animal.uuid), draft.animals.contains(&animal.uuid))
        })
        .collect();
    if animals.is_empty() {
        b.empty("minecraft:lead", "screen.foundry_settlements.caravan_no_animals", "screen.foundry_settlements.caravan_no_animals_hint");
    } else {
        b.choice(Txt::lit(""), None, animals);
    }

    if let Some(m) = &market {
        order_rows(&mut b, camp, &draft, m, live, manage, now);
    }

    b.push(Row::Header(Txt::key("screen.foundry_settlements.caravan_supplies")));
    // With a market picked, silver is loaded in the trade section above.
    let listed = |item: &String| market.is_none() || item != SILVER;
    for (item, &avail) in live.stock.iter().filter(|(item, n)| **n > 0 && listed(item)).take(MAX_STOCK_ROWS) {
        let picked = draft.manifest.get(item).copied().unwrap_or(0);
        let add_btn = RowButton {
            label: Txt::lit("+4"),
            tip: None,
            right: false,
            enabled: manage && picked < avail,
            marked: false,
        };
        let sub_btn = RowButton {
            label: Txt::lit("-4"),
            tip: None,
            right: true,
            enabled: manage && picked > 0,
            marked: false,
        };
        let row = Row::Goods {
            icon: item.clone(),
            title: Txt::lit(short(item).replace('_', " ")),
            sub: Txt::lit(String::new()),
            value: Txt::lit(format!("{picked}/{avail}")),
            tone: Tone::Ink,
            tip: None,
            buttons: vec![add_btn, sub_btn],
        };
        b.act(row, Click::Caravan(CaravanClick::AdjustItem { item: item.clone(), step: 4, max: avail }));
    }

    let sub = Txt::Key {
        key: "screen.foundry_settlements.caravan_sub".into(),
        args: vec![Txt::lit(active.len().to_string()), Txt::lit(max_active.to_string())],
    };
    Some(page(camp, viewer, sub, b, scroll))
}

/// A place, person or animal that a press picks for the plan or takes back out of it.
fn pick(label: Txt, click: CaravanClick, picked: bool) -> Opt {
    let tip = if picked { "screen.foundry_settlements.caravan_selected" } else { "screen.foundry_settlements.caravan_pick" };
    Opt::new(label, Click::Caravan(click)).tip(Txt::key(tip)).marked(picked)
}

/// A kind of destination with a button per place; nothing without places.
fn places_row(b: &mut Rows, icon: &str, title: &str, places: Vec<Opt>) {
    if !places.is_empty() {
        b.entry(icon, Txt::key(&format!("screen.foundry_settlements.{title}")), Txt::lit(""), Tone::Muted, None, places);
    }
}

/// The plan at a glance (load, way, food) and "Form and pack", greyed out with the first thing in its way.
#[allow(clippy::too_many_arguments)]
fn launch_rows(b: &mut Rows, camp: &Camp, draft: &CaravanDraft, summary: &CaravanSummary, no_market: bool, active: usize, max_active: usize, now: u64) {
    let load = if summary.capacity > 0.0 {
        ((summary.load / summary.capacity) * 100.0).round().clamp(0.0, 100.0) as u8
    } else if summary.load > 0.0 {
        100
    } else {
        0
    };
    let hours = (summary.travel_ticks as f32 / crate::core::caravan::TICKS_PER_HOUR).max(0.5);
    let (have, need) = (summary.rations.food_days, summary.rations.required_days);
    let food = if need > 0.0 { (have / need * 100.0).round().clamp(0.0, 100.0) as u8 } else { 100 };
    let say = |key: &str, args: Vec<String>| Txt::Key { key: format!("screen.foundry_settlements.{key}"), args: args.into_iter().map(Txt::lit).collect() };
    let mut rations = Tile::new("minecraft:bread", Txt::key("screen.foundry_settlements.caravan_rations"), say("caravan_days_ratio", vec![format!("{have:.1}"), format!("{need:.1}")]));
    rations = rations.tone(if summary.rations.low_food { Tone::Bad } else { Tone::Good }).bar(food);
    b.tiles(3, vec![
        (Tile::new("minecraft:chest", Txt::key("screen.foundry_settlements.caravan_load"), Txt::lit(format!("{:.0} / {:.0} kg", summary.load, summary.capacity + 0.0))).tone(if summary.overweight { Tone::Bad } else { Tone::Good }).bar(load), Click::Nothing),
        (Tile::new("minecraft:clock", Txt::key("screen.foundry_settlements.caravan_eta"), say("caravan_hours_each_way", vec![format!("{hours:.1}")])), Click::Nothing),
        (rations, Click::Nothing),
    ]);
    if summary.rations.spoilage_warning {
        b.pills(vec![Pill::new(Txt::key("screen.foundry_settlements.caravan_spoil_warn"), Tone::Bad)]);
    }
    let refused = caravan_route::check_draft(camp, draft, now)
        .err()
        .or_else(|| (draft.purpose == Purpose::DormantArk && !camp.can(b.viewer, Action::StartReactor)).then_some(CaravanError::OwnerOnly));
    let why = if draft.members.is_empty() {
        Some(Txt::key("error.foundry_settlements.caravan_no_members"))
    } else if summary.overweight {
        Some(Txt::key("error.foundry_settlements.caravan_overweight"))
    } else if active >= max_active {
        Some(Txt::Key { key: "error.foundry_settlements.caravan_cap".into(), args: vec![Txt::lit(max_active.to_string())] })
    } else if no_market {
        Some(Txt::key("error.foundry_settlements.caravan_no_market"))
    } else {
        refused.map(|e| Txt::from(e.line()))
    };
    let state = why.clone().unwrap_or_else(|| Txt::key("screen.foundry_settlements.caravan_ready"));
    let tone = if why.is_some() { Tone::Bad } else { Tone::Good };
    let go = Opt::new(Txt::key("screen.foundry_settlements.caravan_launch"), Click::Caravan(CaravanClick::Form)).marked(why.is_none());
    b.entry("minecraft:chest_minecart", state, Txt::lit(""), tone, None, vec![go.ok_or(why.is_none(), why.unwrap_or_else(|| Txt::lit("")))]);
}

fn kind_key(kind: ExpeditionKind) -> &'static str {
    match kind {
        ExpeditionKind::Event => "screen.foundry_settlements.caravan_kind_event",
        ExpeditionKind::Ruins => "screen.foundry_settlements.caravan_kind_ruins",
        ExpeditionKind::Resource => "screen.foundry_settlements.caravan_kind_resource",
        ExpeditionKind::Scout => "screen.foundry_settlements.caravan_kind_scout",
    }
}

fn hours(ticks: u64) -> Txt {
    Txt::Key {
        key: "screen.foundry_settlements.caravan_hours_left".into(),
        args: vec![Txt::lit(format!("{:.1}", ticks as f32 / crate::core::caravan::TICKS_PER_HOUR))],
    }
}

/// A bar for the leg the party is on, with what is left of it and of the way home.
fn progress_rows(b: &mut Rows, p: &Progress, state: CaravanState) {
    let label = match state {
        CaravanState::Packing => "screen.foundry_settlements.caravan_progress_packing",
        CaravanState::Outbound => "screen.foundry_settlements.caravan_progress_out",
        CaravanState::AtSite => "screen.foundry_settlements.caravan_progress_site",
        CaravanState::Returning | CaravanState::Returned => "screen.foundry_settlements.caravan_progress_home",
    };
    let value = match (p.arrive, p.blocks) {
        (Some(ticks), _) => hours(ticks),
        (None, Some(blocks)) => Txt::Key {
            key: "screen.foundry_settlements.caravan_blocks_left".into(),
            args: vec![Txt::lit(blocks.to_string())],
        },
        (None, None) => Txt::lit(format!("{}%", p.pct)),
    };
    b.push(Row::Meter { label: Txt::key(label), value, pct: p.pct, tone: Tone::Good });
    if let Some(ticks) = p.home.filter(|_| state != CaravanState::Returning) {
        b.push(Row::pair(Txt::key("screen.foundry_settlements.caravan_home_in"), hours(ticks)));
    }
}

fn words(item: &str) -> Txt {
    Txt::lit(short(item).replace('_', " "))
}

fn press(label: Txt, right: bool, enabled: bool) -> RowButton {
    RowButton { label, tip: None, right, enabled, marked: false }
}

fn lot_price(lot: u32, price: Option<u32>) -> Txt {
    match price {
        Some(price) => Txt::Key {
            key: "screen.foundry_settlements.caravan_offer".into(),
            args: vec![Txt::lit(lot.to_string()), Txt::lit(price.to_string())],
        },
        None => Txt::lit(String::new()),
    }
}

fn goods(item: &str, sub: Txt, value: String, buttons: Vec<RowButton>) -> Row {
    Row::Goods {
        icon: item.to_owned(),
        title: words(item),
        sub,
        value: Txt::lit(value),
        tone: Tone::Ink,
        tip: None,
        buttons,
    }
}

/// The stall in front of a led trading party.
fn stall_rows(b: &mut Rows, camp: &Camp, c: &Caravan, manage: bool) {
    let Some(stall) = &c.trip.stall else { return };
    let terms = caravan_trade::caravan_terms(camp, c);
    b.push(Row::Header(Txt::Key {
        key: "screen.foundry_settlements.caravan_stall".into(),
        args: vec![Txt::lit(c.id.to_string())],
    }));
    let card = |icon: &str, key: &str, n: u32| (Tile::new(icon, Txt::key(key), Txt::lit(n.to_string())), Click::Nothing);
    b.tiles(2, vec![
        card(SILVER, "screen.foundry_settlements.caravan_stall_silver", c.cargo.get(SILVER).copied().unwrap_or(0)),
        card("minecraft:gold_nugget", "screen.foundry_settlements.caravan_stall_purse", stall.purse),
    ]);
    for (offer, ware) in stall.offers.iter().enumerate() {
        let price = caravan_trade::price_to_buy(camp, stall.faction, &ware.item, ware.lot, terms);
        if price.is_none() {
            continue;
        }
        let buy = press(Txt::key("screen.foundry_settlements.caravan_buy"), false, manage && ware.left > 0);
        let row = goods(&ware.item, lot_price(ware.lot, price), ware.left.to_string(), vec![buy]);
        b.act(row, Click::Caravan(CaravanClick::StallBuy { id: c.id, offer }));
    }
    for (item, &have) in c.cargo.iter().filter(|(item, _)| *item != SILVER && stall.kind.accepts_item(item)) {
        let n = have.min(SELL_STEP);
        let price = caravan_trade::price_to_sell(camp, stall.faction, item, n, terms);
        let sell = press(Txt::key("screen.foundry_settlements.caravan_sell"), false, manage);
        let row = goods(item, lot_price(n, price), have.to_string(), vec![sell]);
        b.act(row, Click::Caravan(CaravanClick::StallSell { id: c.id, item: item.clone() }));
    }
    let done = Opt::new(Txt::key("screen.foundry_settlements.caravan_stall_done"), Click::Caravan(CaravanClick::StallDone(c.id))).marked(true);
    b.choice(Txt::lit(""), None, vec![done]);
}

/// The queued orders of the caravan being formed, against the market's wares of today.
fn order_rows(b: &mut Rows, camp: &Camp, draft: &CaravanDraft, market: &Market, live: &Live, manage: bool, now: u64) {
    let Some((kind, _, offers)) = caravan_trade::wares(camp, market, now) else { return };
    // The price the drafted party would get, as at the market.
    let party: Vec<usize> = draft.members.iter().filter_map(|&m| camp.index(m)).collect();
    let terms = caravan_trade::party_terms(camp, &party);
    let ordered = |item: &str, buy: bool| {
        draft.trade_orders.iter().find(|o| o.item == item && o.buy == buy).map_or(0, |o| o.count)
    };
    b.push(Row::Header(Txt::Key {
        key: "screen.foundry_settlements.caravan_orders".into(),
        args: vec![Txt::lit(market.name.clone())],
    }));
    let picked = draft.manifest.get(SILVER).copied().unwrap_or(0);
    let avail = live.stock.get(SILVER).copied().unwrap_or(0);
    let row = goods(
        SILVER,
        Txt::key("screen.foundry_settlements.caravan_silver"),
        format!("{picked}/{avail}"),
        vec![
            press(Txt::lit(format!("+{SILVER_STEP}")), false, manage && picked < avail),
            press(Txt::lit(format!("-{SILVER_STEP}")), true, manage && picked > 0),
        ],
    );
    b.act(row, Click::Caravan(CaravanClick::AdjustItem { item: SILVER.to_owned(), step: SILVER_STEP, max: avail }));

    b.push(Row::Header(Txt::key("screen.foundry_settlements.caravan_order_buy")));
    let mut wanted: Vec<(&str, u32)> = offers.iter().map(|o| (o.item.as_str(), o.lot)).collect();
    wanted.extend(draft.trade_orders.iter().filter(|o| o.buy).map(|o| (o.item.as_str(), 1)));
    let mut seen = BTreeSet::new();
    for (item, lot) in wanted {
        if !seen.insert(item) {
            continue;
        }
        let count = ordered(item, true);
        let price = caravan_trade::price_to_buy(camp, market.faction, item, lot, terms);
        let row = goods(
            item,
            lot_price(lot, price),
            count.to_string(),
            vec![
                press(Txt::lit(format!("+{lot}")), false, manage),
                press(Txt::lit(format!("-{lot}")), true, manage && count > 0),
            ],
        );
        b.act(row, Click::Caravan(CaravanClick::Order { item: item.to_owned(), step: lot, max: u32::MAX, buy: true }));
    }

    b.push(Row::Header(Txt::key("screen.foundry_settlements.caravan_order_sell")));
    let sellable = live.stock.iter().filter(|(item, n)| **n > 0 && *item != SILVER && kind.accepts_item(item));
    for (item, &avail) in sellable.take(MAX_STOCK_ROWS) {
        let count = ordered(item, false);
        let n = avail.min(SELL_STEP);
        let price = caravan_trade::price_to_sell(camp, market.faction, item, n, terms);
        let row = goods(
            item,
            lot_price(n, price),
            format!("{count}/{avail}"),
            vec![
                press(Txt::lit(format!("+{SELL_STEP}")), false, manage && count < avail),
                press(Txt::lit(format!("-{SELL_STEP}")), true, manage && count > 0),
            ],
        );
        b.act(row, Click::Caravan(CaravanClick::Order { item: item.clone(), step: SELL_STEP, max: avail, buy: false }));
    }
    b.push(Row::text(Txt::key("screen.foundry_settlements.caravan_order_note"), Tone::Muted));
}

fn page(camp: &Camp, viewer: u128, sub: Txt, b: Rows, scroll: u16) -> (View, Targets) {
    let title = Txt::key("screen.foundry_settlements.caravan_title");
    let paper = PaperView {
        offer_base: 0,
        tab: tab_of(Screen::Caravans),
        title: title.clone(),
        sub,
        row_h: 18,
        rows: b.rows,
        back: true,
    };
    let view = View {
        title,
        scroll,
        manage: camp.can(viewer, Action::ManageHuts),
        edit_perms: camp.can(viewer, Action::EditPermissions),
        hidden_tabs: 0, extra_tabs: Vec::new(),
        body: Body::Letter(paper),
    };
    (view, targets(Screen::Caravans, b.clicks))
}

fn row_title(c: &Caravan) -> Txt {
    Txt::Key {
        key: "screen.foundry_settlements.caravan_row".into(),
        args: vec![Txt::lit(c.id.to_string()), Txt::key(purpose_key(c.purpose)), Txt::key(if c.trip.ambush.is_some() { "screen.foundry_settlements.caravan_state_ambushed" } else { state_key(c.state) })],
    }
}

fn event_key(kind: Event) -> &'static str {
    match kind {
        Event::Formed => "screen.foundry_settlements.caravan_log_formed",
        Event::Packed => "screen.foundry_settlements.caravan_log_packed",
        Event::Departed => "screen.foundry_settlements.caravan_log_departed",
        Event::Arrived => "screen.foundry_settlements.caravan_log_arrived",
        Event::Returned => "screen.foundry_settlements.caravan_log_returned",
        Event::Cancelled => "screen.foundry_settlements.caravan_log_cancelled",
        Event::Note => "screen.foundry_settlements.caravan_log_note",
        Event::Ambush => "screen.foundry_settlements.caravan_log_ambush",
        Event::Delay => "screen.foundry_settlements.caravan_log_delay",
        Event::Injury => "screen.foundry_settlements.caravan_log_injury",
        Event::Trader => "screen.foundry_settlements.caravan_log_trader",
        Event::Spoiled => "screen.foundry_settlements.caravan_log_spoiled",
        Event::Hungry => "screen.foundry_settlements.caravan_log_hungry",
        Event::Visited => "screen.foundry_settlements.caravan_log_visited",
        Event::Repelled => "screen.foundry_settlements.caravan_log_repelled",
        Event::Loot => "screen.foundry_settlements.caravan_log_loot",
        Event::SentHome => "screen.foundry_settlements.caravan_log_sent_home",
        Event::AmbushWon => "screen.foundry_settlements.caravan_log_ambush_won",
        Event::Bought => "screen.foundry_settlements.caravan_log_bought",
        Event::Sold => "screen.foundry_settlements.caravan_log_sold",
        Event::NoDeal => "screen.foundry_settlements.caravan_log_no_deal",
        Event::Rescued => "screen.foundry_settlements.caravan_log_rescued",
        Event::Missed => "screen.foundry_settlements.caravan_log_missed",
        Event::Boarded => "screen.foundry_settlements.caravan_log_boarded",
    }
}

fn report(camp: &Camp, viewer: u128, c: &Caravan, scroll: u16) -> (View, Targets) {
    let hour = crate::core::caravan_travel::HOUR;
    let mut b = Rows::new(camp, viewer);
    b.choice(Txt::lit(""), None, vec![Opt::new(Txt::key("screen.foundry_settlements.caravan_close_report"), Click::Caravan(CaravanClick::CloseReport))]);
    // Also before the first try: no store of the colony is loaded or powered yet.
    if c.trip.waiting || c.trip.unload {
        b.push(Row::text(Txt::from(crate::core::caravan_travel::waits_line(c)), Tone::Bad));
    }
    let card = |icon: &str, key: &str, value: String, bad: bool| {
        let tile = Tile::new(icon, Txt::key(&format!("screen.foundry_settlements.{key}")), Txt::lit(if value.is_empty() { "-".to_owned() } else { value }));
        (tile.tone(if bad { Tone::Bad } else { Tone::Ink }), Click::Nothing)
    };
    b.tiles(3, vec![
        card("minecraft:clock", "caravan_hours_away", (c.trip.returned_tick.saturating_sub(c.departed_tick) / hour).to_string(), false),
        card("minecraft:bread", "caravan_eaten", c.trip.eaten.to_string(), false),
        card("minecraft:rotten_flesh", "caravan_spoiled", c.trip.spoiled.to_string(), c.trip.spoiled > 0),
        card("minecraft:paper", "caravan_injured", c.trip.injured.join(", "), !c.trip.injured.is_empty()),
        card("minecraft:skeleton_skull", "caravan_dead", c.trip.dead.join(", "), !c.trip.dead.is_empty()),
    ]);
    if !c.trip.loot.is_empty() {
        b.push(Row::Header(Txt::key("screen.foundry_settlements.caravan_found")));
        b.tiles(3, c.trip.loot.iter().map(|(item, n)| (Tile::new(item, words(item), Txt::lit(format!("x{n}"))), Click::Nothing)).collect());
    }
    b.push(Row::Header(Txt::key("screen.foundry_settlements.caravan_journal")));
    for e in &c.log {
        let args = vec![Txt::lit((e.tick.saturating_sub(c.departed_tick) / hour).to_string()), Txt::lit(short(&e.detail).replace('_', " "))];
        b.push(Row::text(Txt::Key { key: event_key(e.kind).into(), args }, Tone::Ink));
    }
    page(camp, viewer, row_title(c), b, scroll)
}

fn draft_mut(camp: &mut Camp) -> &mut CaravanDraft {
    if camp.caravan_draft.is_none() {
        camp.caravan_draft = Some(default_draft(camp));
    }
    camp.caravan_draft.as_mut().expect("draft initialized above")
}

pub(crate) fn apply(camp: &mut Camp, player: u128, screen: Screen, click: &CaravanClick, right: bool) -> Option<Screen> {
    let now = camp.rt.last_tick.unwrap_or(0);
    match click {
        CaravanClick::ToggleMember(id) => {
            let draft = draft_mut(camp);
            if let Some(pos) = draft.members.iter().position(|m| m == id) {
                draft.members.remove(pos);
            } else {
                draft.members.push(*id);
            }
        }
        CaravanClick::ToggleAnimal(uuid) => {
            let draft = draft_mut(camp);
            if let Some(pos) = draft.animals.iter().position(|a| a == uuid) {
                draft.animals.remove(pos);
            } else {
                draft.animals.push(*uuid);
            }
        }
        CaravanClick::CyclePurpose => {
            let markets = caravan_trade::markets(camp);
            let center_y = camp.center[1];
            let draft = draft_mut(camp);
            match draft.purpose {
                Purpose::Expedition { site, .. } => {
                    let here = [draft.destination[0], draft.destination[2]];
                    match markets.iter().find(|m| m.pos == here).or(markets.first()) {
                        Some(m) => {
                            draft.purpose = m.purpose;
                            draft.destination = [m.pos[0], center_y, m.pos[1]];
                        }
                        None => draft.purpose = Purpose::Trade { site, faction: 0 },
                    }
                }
                Purpose::Trade { .. } | Purpose::AllyTrade { .. } => {
                    draft.purpose = Purpose::Travel { target: draft.destination };
                }
                Purpose::Travel { .. } | Purpose::Rescue { .. } | Purpose::PeaceTalks { .. } | Purpose::Delivery { .. } | Purpose::DormantArk => {
                    draft.purpose = Purpose::Expedition { site: None, kind: ExpeditionKind::Scout };
                }
            }
        }
        CaravanClick::ToggleMode => {
            let draft = draft_mut(camp);
            draft.mode = match draft.mode {
                TravelMode::Autonomous => TravelMode::PlayerLed { player_uuid: player },
                TravelMode::PlayerLed { .. } => TravelMode::Autonomous,
            };
        }
        CaravanClick::TogglePods => {
            let draft = draft_mut(camp);
            draft.by_pod = !draft.by_pod;
        }
        CaravanClick::SelectKnown(index) => {
            if let Some(site) = camp.known.get(*index).cloned() {
                let dest = [site.pos[0], camp.center[1], site.pos[1]];
                let draft = draft_mut(camp);
                draft.destination = dest;
                let ruin = matches!(site.state, KnownState::Ruined | KnownState::Abandoned);
                draft.purpose = match draft.purpose {
                    Purpose::Trade { .. } => Purpose::Trade { site: Some(site.key), faction: site.faction },
                    Purpose::Expedition { kind, .. } => {
                        let kind = match kind {
                            _ if ruin => ExpeditionKind::Ruins,
                            ExpeditionKind::Event | ExpeditionKind::Ruins => ExpeditionKind::Scout,
                            other => other,
                        };
                        Purpose::Expedition { site: Some(site.key), kind }
                    }
                    Purpose::Travel { .. } => Purpose::Travel { target: dest },
                    Purpose::Rescue { .. } => Purpose::Expedition {
                        site: Some(site.key),
                        kind: if ruin { ExpeditionKind::Ruins } else { ExpeditionKind::Scout },
                    },
                    other => other,
                };
            }
        }
        CaravanClick::AdjustItem { item, step, max } => {
            let draft = draft_mut(camp);
            let entry = draft.manifest.entry(item.clone()).or_insert(0);
            if right {
                *entry = entry.saturating_sub(*step);
                if *entry == 0 {
                    draft.manifest.remove(item);
                }
            } else {
                *entry = entry.saturating_add(*step).min((*max).max(*entry));
            }
        }
        CaravanClick::AdjustSilver { step } => {
            let draft = draft_mut(camp);
            if right {
                draft.silver = draft.silver.saturating_sub(*step);
            } else {
                draft.silver = draft.silver.saturating_add(*step);
            }
        }
        CaravanClick::Form => {
            let draft = camp.caravan_draft.clone().unwrap_or_else(|| default_draft(camp));
            if camp.dispatch_caravan_by(player, draft, now).is_ok() {
                camp.caravan_draft = None;
            }
        }
        CaravanClick::Depart(id) => {
            let _ = camp.depart_caravan(*id, None, now);
        }
        CaravanClick::Cancel(id) => {
            let _ = camp.cancel_caravan(*id, now);
        }
        CaravanClick::SendHome(id) => {
            let _ = camp.recall_caravan(*id);
        }
        CaravanClick::Report(id) => {
            if camp.caravan(*id).is_some_and(|c| c.state == CaravanState::Returned) {
                camp.caravan_report.insert(player, *id);
            }
        }
        CaravanClick::CloseReport => {
            camp.caravan_report.remove(&player);
        }
        CaravanClick::SelectMarket(purpose) => {
            if let Some(m) = caravan_trade::market(camp, *purpose) {
                let dest = [m.pos[0], camp.center[1], m.pos[1]];
                let draft = draft_mut(camp);
                draft.purpose = m.purpose;
                draft.destination = dest;
            }
        }
        CaravanClick::Order { item, step, max, buy } => {
            let draft = draft_mut(camp);
            if draft.purpose.is_trade() {
                let have = draft.trade_orders.iter().find(|o| o.item == *item && o.buy == *buy).map_or(0, |o| o.count);
                let count = if right { have.saturating_sub(*step) } else { have.saturating_add(*step).min((*max).max(have)) };
                caravan_trade::set_order(draft, item, count, *buy);
            }
        }
        CaravanClick::StallBuy { id, offer } => {
            camp.stall_deal(player, *id, &Deal::Buy(*offer));
        }
        CaravanClick::StallSell { id, item } => {
            camp.stall_deal(player, *id, &Deal::Sell { item: item.clone(), count: SELL_STEP });
        }
        CaravanClick::StallDone(id) => {
            camp.close_stall(player, *id);
        }
        CaravanClick::CycleKind => {
            let purpose = draft_mut(camp).purpose;
            if let Purpose::Expedition { kind, .. } = purpose {
                let next = caravan_route::next_kind(camp, kind, now);
                let _ = caravan_route::set_kind(camp, next, now);
            }
        }
        CaravanClick::Target(index) => {
            caravan_route::pick_target(camp, *index, now);
        }
        CaravanClick::DormantArk => {
            if let Some(at) = camp.endgame.vessel {
                let draft = draft_mut(camp);
                draft.purpose = Purpose::DormantArk;
                draft.destination = at;
            }
        }
        CaravanClick::Rescue(record) => {
            caravan_rescue::pick(camp, *record);
        }
        CaravanClick::Shift { east } => {
            let step = if right { -COORD_STEP } else { COORD_STEP };
            let at = draft_mut(camp).destination;
            let (dx, dz) = if *east { (step, 0) } else { (0, step) };
            // A press that would end inside a colony or out of reach jumps on past it.
            for k in 1..=16 {
                if caravan_route::set_destination(camp, at[0].saturating_add(dx * k), at[2].saturating_add(dz * k)).is_ok() {
                    break;
                }
            }
        }
    }
    Some(screen)
}
