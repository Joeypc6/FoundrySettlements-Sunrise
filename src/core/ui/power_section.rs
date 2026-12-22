//! The power grid's readout, a section on the town hall overview.

use super::paper::{Row, Tone};
use super::registry::SectionDef;
use super::sheet;
use super::view::Txt;
use crate::core::hall;

pub const POWER: SectionDef = SectionDef {
    tab: sheet::ROSTER.id,
    order: 100,
    header: Some("ui.foundry_settlements.overview_power"),
    visible: |x| hall::power_view(x.camp).has_grid(),
    build: |b, x| {
        let power = hall::power_view(x.camp);
        let tone = if power.brownout { Tone::Bad } else { Tone::Muted };
        b.push(Row::text(Txt::from(&hall::power_readout(&power)), tone));
        for extra in [hall::external_readout(&power), hall::battery_readout(&power)].into_iter().flatten() {
            b.push(Row::text(Txt::from(&extra), Tone::Muted));
        }
    },
};
