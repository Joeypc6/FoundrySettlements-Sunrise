//! MED: the medicine rule rows of the Health tab and the colony's defaults in the town hall window.

use super::paper::{Opt, Rows, Tile, Tone};
use super::registry::SectionDef;
use super::view::Txt;
use crate::core::camp::Colonist;
use crate::core::disease_outbreak::{DOSE_HOURS, DOSE_RESERVE};
use crate::core::medical_policy::MedGroup;
use crate::core::screens::Click;
use crate::line;

fn hint() -> Txt {
    Txt::from(line!("screen.foundry_settlements.click_hint", "Left click: next, right click: back"))
}

/// The colonist's rule, and whether it is the colony default or its own.
pub(super) fn colonist_rows(b: &mut Rows, c: &Colonist) {
    let policy = b.camp.medicine_policy_of(c).label();
    let click = Click::MedicineRule { id: c.id };
    let source = if c.medicine_follows { "ui.foundry_settlements.medicine_rule_default" } else { "ui.foundry_settlements.medicine_rule_own" };
    let step = Opt::new(Txt::from(policy), click).tip(hint()).marked(!c.medicine_follows);
    b.entry("minecraft:paper", Txt::key("ui.foundry_settlements.medicine_rule"), Txt::key(source), Tone::Muted, None, vec![step]);
}

pub const DEFAULTS: SectionDef = SectionDef {
    tab: super::sheet::ORDERS.id,
    order: 910,
    header: Some("ui.foundry_settlements.medicine_defaults"),
    visible: |_| true,
    build: |b, _| {
        let cards = MedGroup::ALL.map(|group| {
            let icon = match group {
                MedGroup::Colonist => "workers",
                MedGroup::Prisoner => "minecraft:iron_bars",
                MedGroup::Guest => "minecraft:bell",
                MedGroup::Animal => "animals",
            };
            let note = match group {
                MedGroup::Guest => Some("ui.foundry_settlements.medicine_guest_note"),
                MedGroup::Animal => Some("ui.foundry_settlements.medicine_animal_note"),
                _ => None,
            };
            let tip = note.map_or_else(hint, |note| Txt::Template { en: "%s\n%s".into(), args: vec![Txt::key(note), hint()] });
            (Tile::new(icon, Txt::from(group.label()), Txt::from(b.camp.medicine_default(group).label())).tip(tip), Click::MedicineDefault { group })
        });
        b.tiles(2, cards.into());
        let tip = line!(
            "ui.foundry_settlements.preventive_doses_tip",
            "Every healthy colonist takes one herbal medicine or medicine every %s days and catches no illness while it lasts. %s stay in the stockpile for the sick.",
            (DOSE_HOURS / 24.0).to_string(),
            DOSE_RESERVE
        );
        let doses = Opt::switch(b.camp.preventive_doses, Click::PreventiveDoses);
        b.choice(Txt::key("ui.foundry_settlements.preventive_doses"), Some(Txt::from(tip)), vec![doses]);
    },
};
