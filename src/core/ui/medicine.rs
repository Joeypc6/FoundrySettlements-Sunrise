//! MED: the medicine rule rows of the Health tab and the colony's defaults in the town hall window.

use super::paper::{Row, Rows, Tone};
use super::registry::SectionDef;
use super::view::Txt;
use crate::core::camp::Colonist;
use crate::core::disease_outbreak::{DOSE_HOURS, DOSE_RESERVE};
use crate::core::medical_policy::MedGroup;
use crate::core::screens::Click;
use crate::line;

fn hint() -> Option<Txt> {
    Some(Txt::from(line!("screen.foundry_settlements.click_hint", "Left click: next, right click: back")))
}

/// The colonist's rule, and whether it is the colony default or its own.
pub(super) fn colonist_rows(b: &mut Rows, c: &Colonist) {
    let policy = b.camp.medicine_policy_of(c).label();
    let click = Click::MedicineRule { id: c.id };
    b.button(Some(Txt::key("ui.foundry_settlements.medicine_rule")), Txt::from(policy), hint(), click, true, !c.medicine_follows);
    let source = if c.medicine_follows { "ui.foundry_settlements.medicine_rule_default" } else { "ui.foundry_settlements.medicine_rule_own" };
    b.push(Row::text(Txt::key(source), Tone::Muted));
}

pub const DEFAULTS: SectionDef = SectionDef {
    tab: super::sheet::ORDERS.id,
    order: 910,
    header: Some("ui.foundry_settlements.medicine_defaults"),
    visible: |_| true,
    build: |b, _| {
        for group in MedGroup::ALL {
            let policy = b.camp.medicine_default(group).label();
            b.button(Some(Txt::from(group.label())), Txt::from(policy), hint(), Click::MedicineDefault { group }, true, false);
        }
        let on = b.camp.preventive_doses;
        let state = if on { "screen.foundry_settlements.val_on" } else { "screen.foundry_settlements.val_off" };
        let tip = line!(
            "ui.foundry_settlements.preventive_doses_tip",
            "Every healthy colonist takes one herbal medicine or medicine every %s days and catches no illness while it lasts. %s stay in the stockpile for the sick.",
            (DOSE_HOURS / 24.0).to_string(),
            DOSE_RESERVE
        );
        b.button(Some(Txt::key("ui.foundry_settlements.preventive_doses")), Txt::key(state), Some(Txt::from(tip)), Click::PreventiveDoses, true, on);
        b.push(Row::text(Txt::key("ui.foundry_settlements.medicine_guest_note"), Tone::Muted));
        b.push(Row::text(Txt::key("ui.foundry_settlements.medicine_animal_note"), Tone::Muted));
    },
};
