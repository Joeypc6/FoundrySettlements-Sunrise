use super::{AnimalClick, AnimalData, Order, Owner};
use crate::core::camp::Camp;
use crate::core::permissions::Action;
use crate::core::screens::{Click, Live, Screen};
use crate::core::ui::build::Targets;
use crate::core::ui::paper::{PaperView, Row, Rows, Tone, targets};
use crate::core::ui::registry::{TabDef, Window};
use crate::core::ui::sheet::NO_TAB;
use crate::core::ui::view::{Body, Txt, View};
use crate::line;

pub const TAB: TabDef = TabDef::opens(Window::Colony, "foundry:colony/animals", "family", "screen.foundry_settlements.animals_herd", 950, Screen::Animals(0));

#[derive(Clone, Debug)]
pub struct HerdLive {
    pub uuid: u128,
    pub baby: Option<bool>,
    pub health: Option<(f32, f32)>,
    pub data: AnimalData,
}

pub(crate) fn eligible(camp: &Camp, player: u128, uuid: u128, data: &AnimalData) -> bool {
    camp.admits(player)
        && camp.can(player, Action::ManageHuts)
        && data.owner == Some(Owner::Colony(camp.colony_id))
        && data.corpse.is_none()
        && camp.herd.iter().any(|a| a.uuid == uuid && a.data.owner == data.owner)
}

fn order_key(order: Order) -> &'static str {
    match order {
        Order::Free => "screen.foundry_settlements.animals_free",
        Order::Follow => "screen.foundry_settlements.animals_follow",
        Order::Stay => "screen.foundry_settlements.animals_stay",
    }
}

fn training_values(training: [u8; 4]) -> Txt {
    Txt::from(line!("screen.foundry_settlements.herd_training_values", "%s / %s / %s / %s", training[0], training[1], training[2], training[3]))
}

pub(crate) fn view(camp: &Camp, page: u8, player: u128, live: &Live, scroll: u16) -> Option<(View, Targets)> {
    if !camp.admits(player) || page == 1 || page == 2 { return None; }
    let mut b = Rows::new(camp, player);
    let herd: Vec<_> = camp.herd.iter().filter(|a| a.data.owner == Some(Owner::Colony(camp.colony_id))).collect();
    let start = if page == 0 { 0 } else { usize::from(page - 2) * 30 };
    if start > 0 {
        let previous = if page == 3 { 0 } else { page - 1 };
        b.button(None, Txt::key("screen.foundry_settlements.herd_previous"), None, Click::Open(Screen::Animals(previous)), true, false);
    }
    for animal in herd.iter().skip(start).take(30) {
        let current = live.herd.iter().find(|a| a.uuid == animal.uuid && a.data.owner == Some(Owner::Colony(camp.colony_id)) && a.data.corpse.is_none());
        let data = current.map_or(&animal.data, |a| &a.data);
        let kind = crate::core::short(&animal.kind).replace('_', " ");
        b.push(Row::Header(Txt::lit(format!("{} ({kind})", animal.name))));
        if current.is_none() {
            b.push(Row::text(Txt::key("screen.foundry_settlements.herd_away"), Tone::Muted));
        }
        let age = current.and_then(|a| a.baby).or(animal.baby).map_or("screen.foundry_settlements.herd_unavailable", |baby| if baby { "screen.foundry_settlements.herd_young" } else { "screen.foundry_settlements.herd_adult" });
        let health = current.and_then(|a| a.health).or(animal.health).map(|(h, m)| Txt::lit(format!("{h:.1}/{m:.1}"))).unwrap_or_else(|| Txt::key("screen.foundry_settlements.herd_unavailable"));
        b.push(Row::pair(Txt::key(age), health));
        b.push(Row::pair(Txt::key("screen.foundry_settlements.herd_food"), Txt::lit(format!("{:.1}", data.food))));
        b.push(Row::pair(Txt::key("screen.foundry_settlements.herd_training"), training_values(data.training)));
        let next = match data.order { Order::Free => Order::Follow, Order::Follow => Order::Stay, Order::Stay => Order::Free };
        b.button(Some(Txt::key(order_key(data.order))), Txt::key("screen.foundry_settlements.herd_change_order"), None, Click::Animal(AnimalClick::SetOrder { uuid: animal.uuid, order: next }), current.is_some(), false);
        let tip = data.bonded.is_some().then(|| Txt::key("screen.foundry_settlements.herd_bonded_confirm"));
        b.button(None, Txt::key("screen.foundry_settlements.animals_slaughter"), tip, Click::Animal(AnimalClick::Slaughter { uuid: animal.uuid }), current.is_some(), animal.marks.slaughter);
    }
    if start + 30 < herd.len() && page < u8::MAX {
        let next = if page == 0 { 3 } else { page + 1 };
        b.button(None, Txt::key("screen.foundry_settlements.herd_next"), None, Click::Open(Screen::Animals(next)), true, false);
    }
    if b.rows.is_empty() { b.push(Row::text(Txt::key("screen.foundry_settlements.nothing"), Tone::Muted)); }
    let title = Txt::key("screen.foundry_settlements.animals_herd");
    let paper = PaperView { offer_base: 0, tab: NO_TAB, title: title.clone(), sub: Txt::lit(""), row_h: 18, rows: b.rows, back: true };
    let view = View { title, scroll, manage: camp.can(player, Action::ManageHuts), edit_perms: camp.can(player, Action::EditPermissions), hidden_tabs: 0, body: Body::Letter(paper) };
    Some((view, targets(Screen::Animals(page), b.clicks)))
}

/// Applies a click of the tab or the window and says what to show next. Filled by U1 (rights are checked by the caller).
pub(crate) fn apply(_camp: &mut Camp, screen: Screen, _click: &AnimalClick) -> Option<Screen> {
    Some(screen)
}
