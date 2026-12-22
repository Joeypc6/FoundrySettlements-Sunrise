use super::build::Targets;
use super::paper::{PaperView, Row, Rows, Tone, targets};
use super::sheet::NO_TAB;
use super::view::{Body, Txt, View};
use crate::core::camp::Camp;
use crate::core::screens::Screen;

pub fn view(camp: &Camp, uuid: u128, viewer: u128, scroll: u16) -> Option<(View, Targets)> {
    let (name, role) = if let Some(guest) = camp.trade.guests.iter().find(|guest| guest.uuid == uuid) {
        (guest.name.clone(), if guest.caravan { "ui.foundry_settlements.person_caravan_visitor" } else { "ui.foundry_settlements.person_colony_visitor" })
    } else if let Some(colonist) = camp.colonists.iter().find(|colonist| colonist.uuid == uuid) {
        (colonist.name.clone(), if colonist.prisoner.is_some() { "ui.foundry_settlements.person_prisoner" } else { "ui.foundry_settlements.person_colonist" })
    } else if let Some(caravan) = camp.trade.caravan.as_ref().filter(|caravan| caravan.uuid == uuid) {
        (caravan.name.clone(), if caravan.departing { "ui.foundry_settlements.person_departing_trader" } else { "ui.foundry_settlements.person_caravan_trader" })
    } else {
        return None;
    };

    let mut rows = Rows::new(camp, viewer);
    rows.push(Row::text(Txt::key(role), Tone::Muted));
    let title = Txt::lit(name);
    let paper = PaperView { offer_base: 0, tab: NO_TAB, title: title.clone(), sub: Txt::key("ui.foundry_settlements.person_subtitle"), row_h: 16, rows: rows.rows, back: false };
    let view = View { title, scroll, manage: camp.can(viewer, crate::core::permissions::Action::ManageHuts), edit_perms: camp.can(viewer, crate::core::permissions::Action::EditPermissions), hidden_tabs: 0, extra_tabs: Vec::new(), body: Body::Person(paper) };
    Some((view, targets(Screen::Person(uuid), rows.clicks)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::events::{Guest, Role};

    #[test]
    fn guest_card_is_read_only_and_round_trips() {
        let mut camp = super::super::tests::camp();
        camp.trade.guests.push(Guest { uuid: 0xBEEF, name: "Mira".into(), role: Role::Hireable { skill: crate::core::Work::Farm, level: 3, fee: 10, tavern: true }, ..Guest::default() });
        let (view, targets) = view(&camp, 0xBEEF, camp.owner, 0).unwrap();
        assert!(matches!(view.body, Body::Person(_)));
        assert_eq!(View::decode(&view.encode()), Some(view));
        assert_eq!(targets.rows, vec![crate::core::screens::Click::Nothing; 1]);
    }

    #[test]
    fn stale_people_have_no_card() {
        let camp = super::super::tests::camp();
        assert!(view(&camp, 0xDEAD, camp.owner, 0).is_none());
    }
}
