//! #347: the loadout rows of a colonist's Gear tab.

use super::paper::Row;
use super::registry::SectionDef;
use super::view::Txt;
use crate::core::loadout::LoadoutAct;
use crate::core::screens::Click;
use crate::line;

pub const SECTION: SectionDef = SectionDef {
    tab: super::body::GEAR.id,
    order: 500,
    header: Some("ui.foundry_settlements.loadout"),
    visible: |c| c.colonist().is_some_and(|c| c.prisoner.is_none()),
    build: |b, ctx| {
        let Some(c) = ctx.colonist() else { return };
        let Some(i) = b.camp.index(c.id) else { return };
        let rule = b.camp.loadout_of(i);
        let own = b.camp.loadouts.own.contains_key(&c.id.0);
        let hint = || {
            Some(Txt::from(line!(
                "screen.foundry_settlements.click_hint",
                "Left click: next, right click: back"
            )))
        };
        let click = |act| Click::Loadout { id: c.id, act };
        let tool = if rule.tool {
            "ui.foundry_settlements.loadout_yes"
        } else {
            "ui.foundry_settlements.loadout_no"
        };
        for (key, value, act) in [
            (
                "ui.foundry_settlements.loadout_meals",
                Txt::from(line!(
                    "ui.foundry_settlements.loadout_count",
                    "%s",
                    rule.meals.to_string()
                )),
                LoadoutAct::Meals,
            ),
            (
                "ui.foundry_settlements.loadout_medicine",
                Txt::from(line!(
                    "ui.foundry_settlements.loadout_count",
                    "%s",
                    rule.medicine.to_string()
                )),
                LoadoutAct::Medicine,
            ),
            (
                "ui.foundry_settlements.loadout_torches",
                Txt::from(line!(
                    "ui.foundry_settlements.loadout_count",
                    "%s",
                    rule.torch_stacks.to_string()
                )),
                LoadoutAct::Torches,
            ),
            (
                "ui.foundry_settlements.loadout_tool",
                Txt::key(tool),
                LoadoutAct::Tool,
            ),
        ] {
            b.button(Some(Txt::key(key)), value, hint(), click(act), true, own);
        }
        b.button(
            None,
            Txt::key("ui.foundry_settlements.loadout_save"),
            None,
            click(LoadoutAct::SaveDefault),
            true,
            false,
        );
        if own {
            b.button(
                None,
                Txt::key("ui.foundry_settlements.loadout_reset"),
                None,
                click(LoadoutAct::Reset),
                true,
                false,
            );
        }
        b.button(
            None,
            Txt::key("ui.foundry_settlements.loadout_reset_default"),
            None,
            click(LoadoutAct::ResetDefault),
            true,
            false,
        );
        let source = if own {
            "ui.foundry_settlements.loadout_own"
        } else {
            "ui.foundry_settlements.loadout_default"
        };
        b.push(Row::text(Txt::key(source), super::paper::Tone::Muted));
    },
};
