//! The power grid's readout, a section on the town hall overview.

use super::paper::{Pill, Tone};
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
        super::power_tab::overview(b, &power);
        if power.brownout {
            b.pills(vec![Pill::new(Txt::from(crate::line!("ui.foundry_settlements.power_brownout", "Brownout: %s machines are off", power.shed_count)), Tone::Bad).tip(Txt::from(&hall::power_readout(&power)))]);
        }
    },
};
