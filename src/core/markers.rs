//! KIDNAP K8: player-visible map markers for revealed captive outposts and quest spots (`specs/KIDNAP.md` §7).
//!
//! Only what the colony knows (`Reveal`) is ever emitted; `CaptiveState` is never read and an unnamed
//! stranger's name is never included in a label.

use super::camp::Camp;
use super::captivity;
use super::permissions::Action;
use super::pvp::PvpPhase;
use super::raid_run;
use super::{Line, Pos};
use crate::line;
use std::collections::{BTreeMap, BTreeSet};

/// Dimension id for overworld captive outposts.
pub const OVERWORLD: &str = "minecraft:overworld";
/// Frontier marker colour for revealed captive prison camps (`specs/MAP.md` §4).
pub const CAPTIVE_COLOR: u32 = 0x8E44AD;
/// Marker colour of a known Illager outpost.
pub const OUTPOST_COLOR: u32 = 0x777777;
/// Frontier marker letter for revealed captive prison camps (`specs/MAP.md` §4).
pub const CAPTIVE_LETTER: char = 'K';
/// Id prefix of colony raid markers.
pub const PVP_PREFIX: &str = "pvp-";
/// Id prefix, colour and letter of the places of accepted quests.
pub const QUEST_PREFIX: &str = "site-";
pub const QUEST_COLOR: u32 = 0xD4A017;
pub const QUEST_LETTER: char = 'Q';

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MapMarker {
    pub id: String,
    pub pos: Pos,
    pub dimension: String,
    pub label: Line,
    pub colour: u32,
    pub hours_left: u32,
}

fn named_label(name: &str) -> Line {
    line!("marker.foundry_settlements.captive_camp", "Camp of %s", name.to_owned())
}

fn unknown_label() -> Line {
    line!("marker.foundry_settlements.unknown_camp", "Unknown captive camp")
}

/// All player-visible captive/quest markers for `camp`: outposts from a delivered letter and
/// revealed quest spots only. Never inspects `CaptiveState` and never names an unnamed stranger.
pub fn markers(camp: &Camp) -> Vec<MapMarker> {
    let mut out = Vec::new();
    let mut seen_records = BTreeSet::new();

    for r in &camp.kidnapped {
        let Some(rev) = &r.reveal else { continue };
        seen_records.insert(r.info.record_id);
        let label = if rev.named { named_label(&r.info.name) } else { unknown_label() };
        out.push(MapMarker {
            id: format!("kidnap-{}-{}-{}", camp.center[0], camp.center[2], r.info.record_id),
            pos: rev.pos,
            dimension: OVERWORLD.to_owned(),
            label,
            colour: CAPTIVE_COLOR,
            hours_left: rev.until.saturating_sub(r.hours),
        });
    }

    let clock_hours = (camp.captive_clock / captivity::HOUR_TICKS) as u32;
    for q in &camp.quests {
        let Some(rev) = &q.reveal else { continue };
        if q.record.is_some_and(|rid| seen_records.contains(&rid)) {
            continue;
        }
        let label = if rev.named {
            q.record
                .and_then(|rid| camp.kidnapped.iter().find(|r| r.info.record_id == rid))
                .map_or_else(unknown_label, |r| named_label(&r.info.name))
        } else {
            unknown_label()
        };
        let hours_left = if rev.until > 0 {
            rev.until.saturating_sub(clock_hours)
        } else {
            (q.until.saturating_sub(camp.captive_clock) / captivity::HOUR_TICKS) as u32
        };
        out.push(MapMarker {
            id: format!("quest-{}-{}-{}-{}", camp.center[0], camp.center[2], rev.pos[0], rev.pos[2]),
            pos: rev.pos,
            dimension: OVERWORLD.to_owned(),
            label,
            colour: CAPTIVE_COLOR,
            hours_left,
        });
    }

    for em in &camp.trade.events.markers {
        let hours_left = (em.expires_at.saturating_sub(camp.trade.events.last_tick) / captivity::HOUR_TICKS) as u32;
        out.push(MapMarker {
            id: em.id.clone(),
            pos: em.pos,
            dimension: em.dimension.clone(),
            label: Line::lit(em.label_fallback.clone()),
            colour: em.colour,
            hours_left,
        });
    }

    for o in camp.illagers.outposts.iter().filter(|o| !o.destroyed && camp.rt.mob_rules.illager_raids) {
        out.push(MapMarker {
            id: format!("illager-{}-{}", o.pos[0], o.pos[2]),
            pos: o.pos,
            dimension: OVERWORLD.to_owned(),
            label: line!("marker.foundry_settlements.illager_outpost", "Illager outpost"),
            colour: OUTPOST_COLOR,
            hours_left: 24,
        });
    }

    let now = camp.rt.last_tick.unwrap_or(0);
    for q in camp.quest_board.list.iter().filter(|q| q.state == super::quests::State::Active) {
        let Some(site) = &q.site else { continue };
        out.push(MapMarker {
            id: format!("{QUEST_PREFIX}{}-{}-{}", camp.center[0], camp.center[2], q.id),
            pos: site.pos,
            dimension: OVERWORLD.to_owned(),
            label: q.kind.title(),
            colour: QUEST_COLOR,
            hours_left: (q.until.saturating_sub(now) / captivity::HOUR_TICKS) as u32,
        });
    }
    let raid_marker = |id: String, pos: Pos, label: Line, until: u64| MapMarker {
        id,
        pos,
        dimension: OVERWORLD.to_owned(),
        label,
        colour: super::map::RAID_COLOR,
        hours_left: (until.saturating_sub(now) / captivity::HOUR_TICKS) as u32,
    };
    if let Some(raid) = camp.pvp.outgoing.as_ref().filter(|r| r.phase != PvpPhase::Returning) {
        let label = line!("marker.foundry_settlements.pvp_target", "Raid target: %s", raid.target_name.clone());
        out.push(raid_marker(format!("{PVP_PREFIX}out-{}-{}", camp.center[0], camp.center[2]), raid.approach, label, raid.until));
    }
    for raid in &camp.rt.pvp.incoming {
        let label = line!("marker.foundry_settlements.pvp_incoming", "Raiders of %s", raid.from.clone());
        let id = format!("{PVP_PREFIX}in-{}-{}-{}-{}", camp.center[0], camp.center[2], raid.approach[0], raid.approach[2]);
        out.push(raid_marker(id, raid.approach, label, raid.until));
    }

    out.sort_by(|a, b| a.id.cmp(&b.id));
    out
}

/// Every marker `player` is allowed to see across all camps (`AccessHuts`).
pub fn player_markers(camps: &[Camp], player: u128) -> Vec<MapMarker> {
    let mut out: Vec<MapMarker> = camps
        .iter()
        .filter(|c| c.can(player, Action::AccessHuts))
        .flat_map(markers)
        .collect();
    out.sort_by(|a, b| a.id.cmp(&b.id));
    out.dedup_by(|a, b| a.id == b.id);
    out
}

/// Marker ids belonging to camps led by `player` (eligible for the automatic lodestone compass).
pub fn leader_marker_ids(camps: &[Camp], player: u128) -> BTreeSet<String> {
    camps
        .iter()
        .filter(|c| c.owner == player)
        .flat_map(markers)
        .map(|m| m.id)
        .collect()
}

/// Finds the revealed outpost marker for a named captive (accepting `_` for spaces).
/// Returns `None` if no such captive exists or no outpost has been revealed for them.
pub fn find_revealed_marker(camp: &Camp, name: &str) -> Option<MapMarker> {
    let idx = captivity::find_record(camp, name)?;
    let r = &camp.kidnapped[idx];
    let rev = r.reveal.as_ref()?;
    let label = if rev.named { named_label(&r.info.name) } else { unknown_label() };
    Some(MapMarker {
        id: format!("kidnap-{}-{}-{}", camp.center[0], camp.center[2], r.info.record_id),
        pos: rev.pos,
        dimension: OVERWORLD.to_owned(),
        label,
        colour: CAPTIVE_COLOR,
        hours_left: rev.until.saturating_sub(r.hours),
    })
}

/// Horizontal distance in blocks between two positions.
pub fn distance_blocks(from: Pos, to: Pos) -> u32 {
    let dx = f64::from(to[0] - from[0]);
    let dz = f64::from(to[2] - from[2]);
    dx.hypot(dz).round() as u32
}

/// Fallback event/status line with coordinates, dimension, distance, direction, and time left.
pub fn location_line(origin: Pos, marker: &MapMarker) -> Line {
    let dist = distance_blocks(origin, marker.pos);
    let dir = raid_run::direction(origin, marker.pos);
    line!(
        "message.foundry_settlements.captive_marker_at",
        "%s: %s %s (%s, %s blocks %s, %s h left)",
        marker.label.clone(),
        marker.pos[0],
        marker.pos[2],
        marker.dimension.clone(),
        dist,
        dir,
        marker.hours_left
    )
}

/// Tracks the last marker list delivered to each player so sinks are called only on change,
/// including an empty slice when all markers for that player end.
#[derive(Default)]
pub struct MarkerTracker {
    last: BTreeMap<u128, Vec<MapMarker>>,
}

impl MarkerTracker {
    /// Delivers `current` to `deliver` only if it changed from what was last sent to `player`.
    /// Returns `true` when `deliver` was invoked.
    pub fn sync<F>(&mut self, player: u128, current: Vec<MapMarker>, mut deliver: F) -> bool
    where
        F: FnMut(u128, &[MapMarker]),
    {
        match self.last.get(&player) {
            None if current.is_empty() => false,
            Some(prev) if *prev == current => false,
            _ => {
                deliver(player, &current);
                if current.is_empty() {
                    self.last.remove(&player);
                } else {
                    self.last.insert(player, current);
                }
                true
            }
        }
    }

    pub fn forget(&mut self, player: u128) {
        self.last.remove(&player);
    }

    pub fn reset(&mut self) {
        self.last.clear();
    }
}
