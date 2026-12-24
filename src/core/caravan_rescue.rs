//! #86: a party sent to the captors' camp brings a kidnapped colonist home.

use super::World;
use super::body::Rng;
use super::camp::Camp;
use super::caravan::{Caravan, CaravanEventKind, Purpose, TravelMode};
use super::caravan_route::{MAX_TARGETS, check_destination};
use super::caravan_travel::{fight, living};
use super::kidnap::{CaptiveState, FLAG_OUTPOST_RESCUE, FLAG_SLEEPER, FLAG_SPIED};
use super::prison_camp::{self, TRAVEL_BLOCKS_PER_HOUR};
use super::ui::caravan::default_draft;

/// A kidnapped colonist whose captors' camp is known.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Captive {
    pub record: u32,
    pub name: String,
    pub pos: [i32; 2],
}

fn held(camp: &Camp, record: u32) -> Option<usize> {
    camp.kidnapped.iter().position(|r| {
        r.info.record_id == record && r.state == CaptiveState::Held && r.reveal.is_some()
    })
}

/// Held colonists a party can be sent for.
pub fn captives(camp: &Camp) -> Vec<Captive> {
    camp.kidnapped
        .iter()
        .filter(|r| r.state == CaptiveState::Held)
        .filter_map(|r| {
            r.reveal.as_ref().map(|v| Captive {
                record: r.info.record_id,
                name: r.info.name.clone(),
                pos: [v.pos[0], v.pos[2]],
            })
        })
        .filter(|c| check_destination(camp, [c.pos[0], camp.center[1], c.pos[1]]).is_ok())
        .take(MAX_TARGETS)
        .collect()
}

/// Sends the draft to the camp holding `record`.
pub fn pick(camp: &mut Camp, record: u32) -> Option<Captive> {
    let captive = captives(camp).into_iter().find(|c| c.record == record)?;
    let destination = [captive.pos[0], camp.center[1], captive.pos[1]];
    let mut draft = camp
        .caravan_draft
        .clone()
        .unwrap_or_else(|| default_draft(camp));
    draft.destination = destination;
    draft.purpose = Purpose::Rescue { captive_id: record };
    camp.caravan_draft = Some(draft);
    Some(captive)
}

/// A led party waits at the camp until its guards are beaten.
pub(crate) fn guarded(camp: &Camp, c: &Caravan, w: &dyn World) -> bool {
    let Purpose::Rescue { captive_id } = c.purpose else {
        return false;
    };
    !w.peaceful()
        && held(camp, captive_id)
            .and_then(|i| camp.kidnapped[i].reveal.as_ref())
            .is_some_and(|r| r.guards > 0)
}

/// The party is at the camp: a lone party fights the guards, a led one has already been let in.
pub(crate) fn resolve(camp: &mut Camp, c: &mut Caravan, captive: u32, rng: &mut Rng, at: u64) {
    let Some(i) = held(camp, captive) else {
        c.record(at, CaravanEventKind::Missed, String::new());
        return;
    };
    let guards = camp.kidnapped[i].reveal.as_ref().map_or(0, |r| r.guards);
    let won = c.mode != TravelMode::Autonomous
        || guards == 0
        || fight(camp, c, rng, f32::from(guards), at);
    if !won || living(camp, c).is_empty() {
        c.record(at, CaravanEventKind::Repelled, String::new());
        return;
    }
    let rec = &mut camp.kidnapped[i];
    if let Some(reveal) = rec.reveal.take() {
        if reveal.sleeper {
            rec.flags |= FLAG_SLEEPER;
        }
        if reveal.spied {
            rec.flags |= FLAG_SPIED;
        }
    }
    // Arrival waits for the party: `come_home` sets the hour.
    rec.state = CaptiveState::Escaping {
        arrives: u32::MAX,
        safe: true,
    };
    rec.state_hour = rec.hours;
    rec.flags |= FLAG_OUTPOST_RESCUE;
    let name = rec.info.name.clone();
    c.trip.freed = Some(captive);
    c.record(at, CaravanEventKind::Rescued, name);
}

/// The party is over: the freed colonist arrives with it, or walks alone if none of it is left.
pub(crate) fn come_home(camp: &mut Camp, c: &mut Caravan, with_party: bool) {
    let Some(captive) = c.trip.freed.take() else {
        return;
    };
    let walk = super::markers::distance_blocks(c.destination, c.origin);
    let walk = ((f64::from(walk) / TRAVEL_BLOCKS_PER_HOUR).ceil() as u32).max(1);
    let Some(rec) = camp
        .kidnapped
        .iter_mut()
        .find(|r| r.info.record_id == captive && matches!(r.state, CaptiveState::Escaping { .. }))
    else {
        return;
    };
    rec.state = CaptiveState::Escaping {
        arrives: if with_party {
            rec.hours
        } else {
            rec.hours.saturating_add(walk)
        },
        safe: with_party,
    };
}

/// Takes down the camp a party has emptied: its blocks, guards and captive figure.
pub(crate) fn clear_sites(camp: &mut Camp, w: &mut dyn World) {
    let freed: Vec<u32> = camp.caravans.iter().filter_map(|c| c.trip.freed).collect();
    for captive in freed {
        let Some(site) = prison_camp::detach_site_to_ruins(camp, captive) else {
            continue;
        };
        for guard in site.guard_entities {
            w.raider_remove(guard);
        }
        if let Some(figure) = site.captive_entity {
            w.guest_remove(figure);
        }
    }
}
