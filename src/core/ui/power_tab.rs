//! The colony's Power tab (#148): what each tier makes and uses, what is stored, and what is wrong.

use super::paper::{Row, Tone};
use super::registry::{TabDef, Window};
use super::view::Txt;
use crate::core::hall::{self, PowerView};
use crate::core::power::VoltageTier;

/// The tab's lines, each with whether it is a warning.
pub fn lines(p: &PowerView) -> Vec<(hall::Txt, bool)> {
    let mut out: Vec<(hall::Txt, bool)> = Vec::new();
    for tier in [
        VoltageTier::Ulv,
        VoltageTier::Lv,
        VoltageTier::Mv,
        VoltageTier::Hv,
    ] {
        let [made, used] = p.tiers[tier as usize];
        if made > 0 || used > 0 {
            out.push((
                crate::line!(
                    "ui.foundry_settlements.power_tier",
                    "%s: makes %s EU/t, uses %s EU/t",
                    tier.name(),
                    made,
                    used
                )
                .into(),
                false,
            ));
        }
    }
    out.push((
        crate::line!(
            "ui.foundry_settlements.power_stored",
            "Stored: %s of %s EU",
            p.stored_eu,
            p.capacity_eu
        )
        .into(),
        false,
    ));
    out.extend(
        [hall::external_readout(p), hall::battery_readout(p)]
            .into_iter()
            .flatten()
            .map(|t| (t, false)),
    );
    let mut warnings: Vec<hall::Txt> = Vec::new();
    if p.demand_eu > p.generation_eu {
        warnings.push(
            crate::line!(
                "ui.foundry_settlements.power_overload",
                "Overload: machines need %s EU/t, sources make %s EU/t",
                p.demand_eu,
                p.generation_eu
            )
            .into(),
        );
    }
    if p.shed_count > 0 {
        warnings.push(
            crate::line!(
                "ui.foundry_settlements.power_brownout",
                "Brownout: %s machines are off",
                p.shed_count
            )
            .into(),
        );
    }
    if p.burnt_cables > 0 {
        warnings.push(
            crate::line!(
                "ui.foundry_settlements.power_burnt",
                "Burnt or broken cables waiting for an Electrician: %s",
                p.burnt_cables
            )
            .into(),
        );
    }
    if p.broken_machines > 0 {
        warnings.push(
            crate::line!(
                "ui.foundry_settlements.power_broken",
                "Wrecked machines waiting for repair: %s",
                p.broken_machines
            )
            .into(),
        );
    }
    if warnings.is_empty() {
        out.push((
            crate::line!("ui.foundry_settlements.power_fine", "No warnings").into(),
            false,
        ));
    }
    out.extend(warnings.into_iter().map(|t| (t, true)));
    out
}

pub const TAB: TabDef = TabDef::rows(
    Window::Colony,
    "foundry:colony/power",
    "stats",
    "ui.foundry_settlements.power_tab",
    997,
    17,
    |b, _| {
        for (line, warning) in lines(&hall::power_view(b.camp)) {
            let tone = if warning { Tone::Bad } else { Tone::Ink };
            b.push(Row::text(Txt::from(&line), tone));
        }
    },
)
.visible(|x| hall::power_view(x.camp).has_grid());
