//! #347: the loadout rows of a colonist's Gear tab.

use super::paper::{Opt, Tile, Tone};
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
        // A card a thing to carry: a press steps it, a right press steps it back.
        let hint = Txt::from(line!("screen.foundry_settlements.click_hint", "Left click: next, right click: back"));
        let click = |act| Click::Loadout { id: c.id, act };
        let tone = if own { Tone::Title } else { Tone::Ink };
        let card = |icon: &str, key: &str, value: Txt, act| (Tile::new(icon, Txt::key(&format!("ui.foundry_settlements.{key}")), value).tone(tone).tip(hint.clone()), click(act));
        let count = |n: u32| Txt::lit(n.to_string());
        let tool = Txt::key(if rule.tool { "ui.foundry_settlements.loadout_yes" } else { "ui.foundry_settlements.loadout_no" });
        b.tiles(2, vec![
            card("minecraft:bread", "loadout_meals", count(rule.meals.into()), LoadoutAct::Meals),
            card("minecraft:paper", "loadout_medicine", count(rule.medicine.into()), LoadoutAct::Medicine),
            card("minecraft:torch", "loadout_torches", count(rule.torch_stacks.into()), LoadoutAct::Torches),
            card("minecraft:iron_pickaxe", "loadout_tool", tool, LoadoutAct::Tool),
        ]);
        let button = |key: &str, tip: &str, act| Opt::new(Txt::key(&format!("ui.foundry_settlements.{key}")), click(act)).tip(Txt::key(&format!("ui.foundry_settlements.{tip}")));
        let source = if own { "ui.foundry_settlements.loadout_own" } else { "ui.foundry_settlements.loadout_default" };
        let mut options = vec![button("loadout_save_short", "loadout_save", LoadoutAct::SaveDefault)];
        if own {
            options.push(button("loadout_reset_short", "loadout_reset", LoadoutAct::Reset));
        }
        options.push(button("loadout_builtin_short", "loadout_reset_default", LoadoutAct::ResetDefault));
        b.choice(Txt::key(source), None, options);
    },
};
