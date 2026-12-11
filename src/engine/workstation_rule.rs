//! A player placing a production block in a building it doesn't belong to, or a living room, is refused.

use crate::core::workstation_rule::{self as rule, Site, Violation};
use mod_api::*;

pub fn entity_place(host: &mut dyn ServerHost, event: &mut EntityPlaceEvent) -> Flow {
    let Some(placer) = event.placer else {
        return Flow::Continue;
    };
    if super::kind_of(host, placer) != "minecraft:player" {
        return Flow::Continue;
    }
    let Some(uuid) = placer.uuid(host).filter(|u| *u != super::FAKE_UUID) else {
        return Flow::Continue;
    };
    let Some(block) = event
        .state
        .block()
        .id(&*host)
        .map(str::to_owned)
        .filter(|b| rule::is_production(b))
    else {
        return Flow::Continue;
    };
    let pos = [event.pos.x, event.pos.y, event.pos.z];
    let site =
        super::state::try_with_state(|s| s.camps.iter().find_map(|c| c.site_at(pos))).flatten();
    let Some(site) = site else {
        return Flow::Continue;
    };
    if matches!(&site, Site::Building(id) if rule::belongs(&block, id)) {
        return Flow::Continue;
    }
    if let Some(p) = host.player(uuid) {
        let _ = p.action_bar(host, super::lang::text(&Violation { block, site }.line()));
    }
    super::resync::refused(uuid);
    Flow::Cancel
}
