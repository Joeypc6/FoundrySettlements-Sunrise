//! GEAR (#853): the combat device on a colonist's Gear tab.

use super::paper::{Opt, Row, Tile, Tone};
use super::registry::SectionDef;
use super::view::Txt;
use crate::core::screens::Click;
use crate::core::utility_gear::{Gear, GearRefusal};
use crate::line;

pub const SECTION: SectionDef = SectionDef {
    tab: super::body::GEAR.id,
    order: 400,
    header: Some("ui.foundry_settlements.device"),
    visible: |c| c.colonist().is_some_and(|c| c.prisoner.is_none()),
    build: |b, ctx| {
        let Some(c) = ctx.colonist() else { return };
        let hint = Txt::from(line!("screen.foundry_settlements.click_hint", "Left click: next, right click: back"));
        b.choice(Txt::key("ui.foundry_settlements.device_choice"), None, vec![Opt::new(Txt::from(c.gear_choice.name()), Click::Device { id: c.id }).tip(hint)]);
        let Some(worn) = &c.utility else {
            b.push(Row::text(Txt::key("ui.foundry_settlements.device_none"), Tone::Muted));
            return;
        };
        let mut card = Tile::new(worn.gear.item(), Txt::from(worn.gear.name()), Txt::lit(""));
        match worn.gear.charges() {
            Some(n) => {
                let left = n.saturating_sub(worn.used);
                card.value = Txt::from(line!("ui.foundry_settlements.device_uses", "Uses left: %s", left));
                card = card.tone(if left == 0 { Tone::Bad } else { Tone::Ink });
            }
            None => {
                let full = worn.ward.level(worn.quality, b.camp.rt.last_tick.unwrap_or(0)) / crate::core::shield_belt::capacity(worn.quality);
                card.value = Txt::from(line!("ui.foundry_settlements.device_charge", "Charge %s%%, %s", format!("{:.0}", full * 100.0), worn.quality.name()));
                card = card.bar((full * 100.0).round().clamp(0.0, 100.0) as u8);
            }
        }
        b.tiles(1, vec![(card, Click::Nothing)]);
        if worn.gear != Gear::WardBelt {
            let tip = if worn.gear == Gear::SmokeSatchel { "ui.foundry_settlements.device_use_smoke_tip" } else { "ui.foundry_settlements.device_use_tip" };
            let using = Opt::new(Txt::key("ui.foundry_settlements.device_use"), Click::UseDevice { id: c.id }).tip(Txt::key(tip));
            b.choice(Txt::lit(""), None, vec![using.ok_or(c.drafted, Txt::from(GearRefusal::NotDrafted.line()))]);
        }
    },
};
