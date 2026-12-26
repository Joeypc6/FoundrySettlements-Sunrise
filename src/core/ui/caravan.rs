use crate::core::camp::{Camp, KnownState};
use crate::core::caravan::{
    AnimalId, Caravan, CaravanDraft, CaravanEventKind as Event, CaravanId, CaravanState, ExpeditionKind, Purpose, Terrain, TravelMode,
    animal_pack_slots, colonist_carry_capacity, eligible_colonist, eligible_pack_animal,
    pack_animal_carry_capacity, summarize_route,
};
use crate::core::caravan_rescue;
use crate::core::caravan_route::{self, Progress};
use crate::core::caravan_trade::{self, Deal, Market};
use crate::core::permissions::Action;
use crate::core::screens::{Click, Live, Screen};
use crate::core::ui::build::Targets;
use crate::core::ui::paper::{PaperView, Row, RowButton, Rows, Tone, targets};
use crate::core::ui::sheet::NO_TAB;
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
    if let Some(done) = camp.caravan_report.and_then(|id| camp.caravan(id)) {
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
        b.push(Row::text(Txt::key("screen.foundry_settlements.caravan_none"), Tone::Muted));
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
            b.push(Row::Item { title, sub, tone: Tone::Ink, act: false });
            progress_rows(&mut b, &caravan_route::progress(camp, c, now), c.state);
            if c.state.is_away() && matches!(c.mode, TravelMode::PlayerLed { .. }) {
                b.button(
                    None,
                    Txt::key("screen.foundry_settlements.caravan_send_home"),
                    None,
                    Click::Caravan(CaravanClick::SendHome(c.id)),
                    manage && !c.trip.recall,
                    false,
                );
            }
            if c.state == CaravanState::Packing {
                if c.is_packed() {
                    b.button(
                        None,
                        Txt::key("screen.foundry_settlements.caravan_depart"),
                        None,
                        Click::Caravan(CaravanClick::Depart(c.id)),
                        true,
                        true,
                    );
                }
                b.button(
                    None,
                    Txt::key("screen.foundry_settlements.caravan_cancel"),
                    None,
                    Click::Caravan(CaravanClick::Cancel(c.id)),
                    true,
                    false,
                );
            }
        }
    }

    let done: Vec<_> = camp.caravans.iter().filter(|c| c.state == CaravanState::Returned && !c.cancelled()).rev().collect();
    if !done.is_empty() {
        b.push(Row::Header(Txt::key("screen.foundry_settlements.caravan_reports")));
        for c in done {
            b.button(
                Some(row_title(c)),
                Txt::key("screen.foundry_settlements.caravan_read"),
                None,
                Click::Caravan(CaravanClick::Report(c.id)),
                true,
                false,
            );
        }
    }

    b.push(Row::Header(Txt::key("screen.foundry_settlements.caravan_form")));
    b.button(
        Some(Txt::key("screen.foundry_settlements.caravan_purpose")),
        Txt::key(purpose_key(draft.purpose)),
        None,
        Click::Caravan(CaravanClick::CyclePurpose),
        true,
        false,
    );
    let mode_key = match draft.mode {
        TravelMode::Autonomous => "screen.foundry_settlements.caravan_mode_alone",
        TravelMode::PlayerLed { .. } => "screen.foundry_settlements.caravan_mode_follow",
    };
    b.button(
        Some(Txt::key("screen.foundry_settlements.caravan_mode")),
        Txt::key(mode_key),
        None,
        Click::Caravan(CaravanClick::ToggleMode),
        true,
        false,
    );
    if draft.mode == TravelMode::Autonomous && camp.rt.rules.pods_enabled && !camp.rt.comms.launch_tubes.is_empty() {
        b.button(
            Some(Txt::key("screen.foundry_settlements.caravan_leaves")),
            Txt::key(if draft.by_pod { "screen.foundry_settlements.caravan_by_pod" } else { "screen.foundry_settlements.caravan_on_foot" }),
            None,
            Click::Caravan(CaravanClick::TogglePods),
            true,
            false,
        );
    }
    let kind = match draft.purpose {
        Purpose::Expedition { kind, .. } => Some(kind),
        _ => None,
    };
    if let Some(kind) = kind {
        b.button(
            Some(Txt::key("screen.foundry_settlements.caravan_kind")),
            Txt::key(kind_key(kind)),
            None,
            Click::Caravan(CaravanClick::CycleKind),
            true,
            false,
        );
    }
    b.push(Row::pair(
        Txt::key("screen.foundry_settlements.caravan_destination"),
        Txt::lit(format!("{}, {}", draft.destination[0], draft.destination[2])),
    ));
    let terrain = if live.caravan_route.is_empty() {
        Txt::lit("-")
    } else {
        Txt::key(caravan_route::terrain_key(caravan_route::main_terrain(&live.caravan_route)))
    };
    b.push(Row::pair(Txt::key("screen.foundry_settlements.caravan_terrain"), terrain));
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
    if !places.is_empty() {
        b.push(Row::Header(Txt::key("screen.foundry_settlements.caravan_targets")));
        for (idx, target) in places.iter().enumerate() {
            let selected = kind == Some(target.kind) && draft.destination[0] == target.pos[0] && draft.destination[2] == target.pos[1];
            b.button(
                Some(target.name.txt()),
                Txt::key(if selected { "screen.foundry_settlements.caravan_selected" } else { "screen.foundry_settlements.caravan_pick" }),
                None,
                Click::Caravan(CaravanClick::Target(idx)),
                true,
                selected,
            );
        }
    }
    let held = caravan_rescue::captives(camp);
    if !held.is_empty() {
        b.push(Row::Header(Txt::key("screen.foundry_settlements.caravan_captives")));
        for captive in held {
            let selected = draft.purpose == (Purpose::Rescue { captive_id: captive.record });
            b.button(
                Some(Txt::lit(captive.name)),
                Txt::key(if selected { "screen.foundry_settlements.caravan_selected" } else { "screen.foundry_settlements.caravan_pick" }),
                None,
                Click::Caravan(CaravanClick::Rescue(captive.record)),
                true,
                selected,
            );
        }
    }
    if camp.endgame.vessel.is_some() {
        b.push(Row::Header(Txt::key("screen.foundry_settlements.caravan_dormant_ark")));
        let selected = draft.purpose == Purpose::DormantArk;
        b.button(
            Some(Txt::key("screen.foundry_settlements.caravan_dormant_ark_note")),
            Txt::key(if selected { "screen.foundry_settlements.caravan_selected" } else { "screen.foundry_settlements.caravan_pick" }),
            None,
            Click::Caravan(CaravanClick::DormantArk),
            camp.can(viewer, Action::StartReactor),
            selected,
        );
    }
    let trading = draft.purpose.is_trade();
    let markets: Vec<Market> = if trading { caravan_trade::markets(camp) } else { Vec::new() };
    let settlements = markets.iter().filter(|m| m.faction.is_some()).take(MAX_MARKET_ROWS);
    let colonies = markets.iter().filter(|m| m.faction.is_none()).take(MAX_MARKET_ROWS);
    for m in settlements.chain(colonies) {
        let selected = m.purpose == draft.purpose;
        b.button(
            Some(Txt::lit(m.name.clone())),
            Txt::key(if selected { "screen.foundry_settlements.caravan_selected" } else { "screen.foundry_settlements.caravan_pick" }),
            None,
            Click::Caravan(CaravanClick::SelectMarket(m.purpose)),
            true,
            selected,
        );
    }
    for (idx, site) in camp.known.iter().take(if trading { 0 } else { 6 }).enumerate() {
        let selected = draft.destination[0] == site.pos[0] && draft.destination[2] == site.pos[1];
        b.button(
            Some(Txt::lit(site.name.clone())),
            Txt::key(if selected { "screen.foundry_settlements.caravan_selected" } else { "screen.foundry_settlements.caravan_pick" }),
            None,
            Click::Caravan(CaravanClick::SelectKnown(idx)),
            true,
            selected,
        );
    }

    b.push(Row::Header(Txt::key("screen.foundry_settlements.caravan_party")));
    let mut any_member = false;
    for c in camp.colonists.iter().filter(|c| eligible_colonist(camp, c, now)) {
        any_member = true;
        let selected = draft.members.contains(&c.id);
        let cap = colonist_carry_capacity(c).round() as u32;
        b.button(
            Some(Txt::lit(format!("{} ({cap} kg)", c.name))),
            Txt::key(if selected { "screen.foundry_settlements.caravan_remove" } else { "screen.foundry_settlements.caravan_add" }),
            None,
            Click::Caravan(CaravanClick::ToggleMember(c.id)),
            true,
            selected,
        );
    }
    if !any_member {
        b.push(Row::text(Txt::key("screen.foundry_settlements.caravan_no_colonists"), Tone::Muted));
    }

    b.push(Row::Header(Txt::key("screen.foundry_settlements.caravan_animals")));
    let mut any_animal = false;
    for animal in camp.herd.iter().filter(|a| eligible_pack_animal(camp, a, None)) {
        any_animal = true;
        let selected = draft.animals.contains(&animal.uuid);
        let slots = animal_pack_slots(animal, None);
        let cap = pack_animal_carry_capacity(&animal.kind, slots).round() as u32;
        let label = if animal.name.is_empty() { Txt::entity(&animal.kind) } else { Txt::lit(animal.name.clone()) };
        b.button(
            Some(Txt::Template { en: "%s (+%s kg)".into(), args: vec![label, Txt::lit(cap.to_string())] }),
            Txt::key(if selected { "screen.foundry_settlements.caravan_remove" } else { "screen.foundry_settlements.caravan_add" }),
            None,
            Click::Caravan(CaravanClick::ToggleAnimal(animal.uuid)),
            true,
            selected,
        );
    }
    if !any_animal {
        b.push(Row::text(Txt::key("screen.foundry_settlements.caravan_no_animals"), Tone::Muted));
    }

    let market = caravan_trade::market(camp, draft.purpose);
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

    b.push(Row::Header(Txt::key("screen.foundry_settlements.caravan_summary")));
    let pct = if summary.capacity > 0.0 {
        ((summary.load / summary.capacity) * 100.0).round().clamp(0.0, 100.0) as u8
    } else if summary.load > 0.0 {
        100
    } else {
        0
    };
    b.push(Row::Meter {
        label: Txt::key("screen.foundry_settlements.caravan_load"),
        value: Txt::lit(format!("{:.1}/{:.1} kg", summary.load, summary.capacity)),
        pct,
        tone: if summary.overweight { Tone::Bad } else { Tone::Good },
    });
    let hours = (summary.travel_ticks as f32 / crate::core::caravan::TICKS_PER_HOUR).max(0.5);
    b.push(Row::pair(
        Txt::key("screen.foundry_settlements.caravan_eta"),
        Txt::Key {
            key: "screen.foundry_settlements.caravan_hours_each_way".into(),
            args: vec![Txt::lit(format!("{hours:.1}"))],
        },
    ));
    b.push(Row::Pair {
        left: Txt::key("screen.foundry_settlements.caravan_rations"),
        right: Txt::Key {
            key: "screen.foundry_settlements.caravan_days_ratio".into(),
            args: vec![
                Txt::lit(format!("{:.1}", summary.rations.food_days)),
                Txt::lit(format!("{:.1}", summary.rations.required_days)),
            ],
        },
        tone: if summary.rations.low_food { Tone::Bad } else { Tone::Good },
    });
    if summary.rations.spoilage_warning {
        b.push(Row::text(Txt::key("screen.foundry_settlements.caravan_spoil_warn"), Tone::Bad));
    }

    let no_market = trading && market.is_none();
    let refused = caravan_route::check_draft(camp, &draft, now)
        .err()
        .or_else(|| (draft.purpose == Purpose::DormantArk && !camp.can(viewer, Action::StartReactor)).then_some(crate::core::caravan::CaravanError::OwnerOnly));
    let can_form = !draft.members.is_empty() && !summary.overweight && active.len() < max_active && !no_market && refused.is_none();
    let tip = if draft.members.is_empty() {
        Some(Txt::key("error.foundry_settlements.caravan_no_members"))
    } else if summary.overweight {
        Some(Txt::key("error.foundry_settlements.caravan_overweight"))
    } else if active.len() >= max_active {
        Some(Txt::Key {
            key: "error.foundry_settlements.caravan_cap".into(),
            args: vec![Txt::lit(max_active.to_string())],
        })
    } else if no_market {
        Some(Txt::key("error.foundry_settlements.caravan_no_market"))
    } else {
        refused.map(|e| Txt::from(e.line()))
    };
    b.button(
        None,
        Txt::key("screen.foundry_settlements.caravan_launch"),
        tip,
        Click::Caravan(CaravanClick::Form),
        can_form,
        can_form,
    );

    let sub = Txt::Key {
        key: "screen.foundry_settlements.caravan_sub".into(),
        args: vec![Txt::lit(active.len().to_string()), Txt::lit(max_active.to_string())],
    };
    Some(page(camp, viewer, sub, b, scroll))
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
    b.push(Row::pair(
        Txt::key("screen.foundry_settlements.caravan_stall_silver"),
        Txt::lit(c.cargo.get(SILVER).copied().unwrap_or(0).to_string()),
    ));
    b.push(Row::pair(
        Txt::key("screen.foundry_settlements.caravan_stall_purse"),
        Txt::lit(stall.purse.to_string()),
    ));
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
    b.button(
        None,
        Txt::key("screen.foundry_settlements.caravan_stall_done"),
        None,
        Click::Caravan(CaravanClick::StallDone(c.id)),
        true,
        true,
    );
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
        tab: NO_TAB,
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
    b.button(None, Txt::key("screen.foundry_settlements.caravan_close_report"), None, Click::Caravan(CaravanClick::CloseReport), true, false);
    for (key, value) in [
        ("screen.foundry_settlements.caravan_hours_away", (c.trip.returned_tick.saturating_sub(c.departed_tick) / hour).to_string()),
        ("screen.foundry_settlements.caravan_eaten", c.trip.eaten.to_string()),
        ("screen.foundry_settlements.caravan_spoiled", c.trip.spoiled.to_string()),
        ("screen.foundry_settlements.caravan_injured", c.trip.injured.join(", ")),
        ("screen.foundry_settlements.caravan_dead", c.trip.dead.join(", ")),
    ] {
        let value = if value.is_empty() { "-".to_owned() } else { value };
        b.push(Row::pair(Txt::key(key), Txt::lit(value)));
    }
    if c.trip.waiting {
        b.push(Row::text(Txt::from(crate::core::caravan_travel::waits_line(c)), Tone::Bad));
    }
    if !c.trip.loot.is_empty() {
        b.push(Row::Header(Txt::key("screen.foundry_settlements.caravan_found")));
        for (item, n) in &c.trip.loot {
            b.push(Row::pair(Txt::lit(short(item).replace('_', " ")), Txt::lit(n.to_string())));
        }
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
            camp.caravan_report = camp.caravan(*id).filter(|c| c.state == CaravanState::Returned).map(|c| c.id);
        }
        CaravanClick::CloseReport => camp.caravan_report = None,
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
