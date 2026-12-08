//! Jade's lines for colonists (optional: only with Jade installed). Over a colonist, Jade shows its
//! profession and level, what it is doing, its mood, and food and rest. The server answers (it has the
//! camp); over a hut's workstation, the hut, its tier and staff; over an order's block, what is
//! being built. The text goes as Jade's translation markers, so each client reads it in its own language.

#[cfg(feature = "jade")]
use crate::core::{Arg, Line};
#[cfg(feature = "jade")]
use mod_api::*;

/// A core line as Jade's translation marker (nested lines nest).
#[cfg(feature = "jade")]
fn marker(l: &Line) -> String {
    let args: Vec<String> = l
        .args
        .iter()
        .map(|a| match a {
            Arg::Str(s) => s.clone(),
            Arg::Line(n) => marker(n),
        })
        .collect();
    if l.key.is_empty() {
        return l.to_english();
    }
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    jade::tr(l.key, &l.en, &refs)
}

#[cfg(feature = "jade")]
fn colonist_lines(host: &mut dyn ServerHost, _req: &jade::Request, e: EntityRef, lines: &mut Vec<jade::Line>) {
    let kind = super::kind_of(&*host, e);
    if crate::core::raids::raider(&kind).is_some() {
        let Some(uuid) = e.uuid(host) else { return };
        if super::state::with_state(|s| s.camps.iter().any(|c| c.raid_ai.fates.is_down(uuid))) {
            lines.push(jade::Line::text(marker(&crate::line!("message.foundry_settlements.jade_raider_downed", "Downed"))));
        }
        return;
    }
    if kind != super::COLONIST {
        return;
    }
    let Some(uuid) = e.uuid(host) else { return };
    let found = super::state::with_state(|s| {
        s.camps.iter().find_map(|camp| {
            let c = camp.colonists.iter().find(|c| c.uuid == uuid)?;
            let role = c.hired.map_or_else(|| crate::line!("message.foundry_settlements.colonist_word", "colonist"), |w| w.title_line());
            let down = camp.colonist_downed(c.id).then(|| {
                let cons = c.body.capacities().consciousness.min(1.0);
                if c.asleep && c.sickbed.is_some() {
                    crate::line!("message.foundry_settlements.jade_resting", "Resting in a hospital bed")
                } else {
                    crate::line!("message.foundry_settlements.jade_downed", "Downed (consciousness %s%%)", format!("{:.0}", cons * 100.0))
                }
            });
            Some(vec![
                down.unwrap_or_default(),
                crate::line!("message.foundry_settlements.jade_level", "Level %s %s of %s", c.level(), role, &camp.name),
                c.status.clone(),
                crate::line!("message.foundry_settlements.jade_needs", "Food %s, rest %s", format!("{:.0}", c.hunger), format!("{:.0}", c.rest)),
                crate::core::recreation::need_line(c),
                crate::core::people::mood_line(c.mood),
                super::citizens::visual_of(c).jade_line().unwrap_or_default(),
                c.hand.as_ref().map(|h| crate::core::part_spoil::jade_carrying(&crate::core::modules::item_name(&h.item), h.rot, crate::core::part_spoil::HELD_PART_MULT)).unwrap_or_default(),
            ])
        })
    });
    for l in found.unwrap_or_default() {
        if !l.is_empty() {
            lines.push(jade::Line::text(marker(&l)));
        }
    }
}

/// Hut stations and order sites: the camp's lines for the block.
#[cfg(feature = "jade")]
fn block_lines(host: &mut dyn ServerHost, req: &jade::Request, lines: &mut Vec<jade::Line>) {
    if req.dimension != super::DIMENSION {
        return;
    }
    let found = super::state::with_state(|s| {
        let mut lines = s.camps.iter().flat_map(|c| c.block_lines(req.pos)).collect::<Vec<_>>();
        lines.extend(super::part_block::jade_lines(s, req.pos));
        lines
    });
    // FILTH-FL1: kind and thickness of a filth block; FOOD3: crop growth & limiting condition.
    let found = found
        .into_iter()
        .chain(super::filth::jade_line(host, req.pos))
        .chain(super::crops::jade_line(host, req.pos));
    for l in found {
        lines.push(jade::Line::text(marker(&l)));
    }
}

/// Registers the provider (idempotent; call from a server hook behind `if_installed!`).
#[cfg(feature = "jade")]
pub fn register() {
    jade::register_server_entity(colonist_lines);
    jade::register_server(block_lines);
}

#[cfg(not(feature = "jade"))]
pub fn register() {}
