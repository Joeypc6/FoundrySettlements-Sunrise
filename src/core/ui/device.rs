//! GEAR (#853): the combat device on a colonist's Gear tab.

use super::paper::{Row, Tone};
use super::registry::SectionDef;
use super::view::Txt;
use crate::core::screens::Click;
use crate::core::utility_gear::Gear;
use crate::line;

pub const SECTION: SectionDef = SectionDef {
    tab: super::body::GEAR.id,
    order: 400,
    header: Some("ui.foundry_settlements.device"),
    visible: |c| c.colonist().is_some_and(|c| c.prisoner.is_none()),
    build: |b, ctx| {
        let Some(c) = ctx.colonist() else { return };
        let hint = Txt::from(line!("screen.foundry_settlements.click_hint", "Left click: next, right click: back"));
        b.button(Some(Txt::key("ui.foundry_settlements.device_choice")), Txt::from(c.gear_choice.name()), Some(hint), Click::Device { id: c.id }, true, false);
        let Some(worn) = &c.utility else {
            b.push(Row::text(Txt::key("ui.foundry_settlements.device_none"), Tone::Muted));
            return;
        };
        let state = match worn.gear.charges() {
            Some(n) => line!("ui.foundry_settlements.device_uses", "Uses left: %s", n.saturating_sub(worn.used)),
            None => {
                let full = worn.ward.level(worn.quality, b.camp.rt.last_tick.unwrap_or(0)) / crate::core::shield_belt::capacity(worn.quality);
                line!("ui.foundry_settlements.device_charge", "Charge %s%%, %s", format!("{:.0}", full * 100.0), worn.quality.name())
            }
        };
        b.push(Row::Pair { left: Txt::from(worn.gear.name()), right: Txt::from(state), tone: Tone::Ink });
        if worn.gear != Gear::WardBelt {
            let tip = if worn.gear == Gear::SmokeSatchel { "ui.foundry_settlements.device_use_smoke_tip" } else { "ui.foundry_settlements.device_use_tip" };
            b.button(None, Txt::key("ui.foundry_settlements.device_use"), Some(Txt::key(tip)), Click::UseDevice { id: c.id }, c.drafted && b.camp.may_draft(b.viewer, false), false);
        }
    },
};
