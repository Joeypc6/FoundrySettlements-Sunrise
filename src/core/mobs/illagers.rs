//! MOBS G5a: the Illager raid culture (MOBS 11.2): its vanilla units, scouting patrols, known outposts and Bad Omen.

use crate::core::camp::{Camp, Known};
use crate::core::claims::Claim;
use crate::core::factions::FactionKind;
use crate::core::raid_run::direction;
use crate::core::raids::{Culture, Pending, Role};
use crate::core::sites::{Site, SiteKey, SiteState};
use crate::core::thoughts::DAY;
use crate::core::{Pos, World};
use crate::line;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const PILLAGER: &str = "minecraft:pillager";
pub const VINDICATOR: &str = "minecraft:vindicator";
/// The culture's rows beside [`crate::core::raids::RAIDERS`]: vanilla types, so no hook may treat every such mob as a raider.
pub const UNITS: [(&str, Culture, Role); 3] = [
    (VINDICATOR, Culture::Illager, Role::Melee),
    (PILLAGER, Culture::Illager, Role::Archer),
    (crate::core::raiders::EVOKER, Culture::Illager, Role::Chief),
];
pub const SCOUT_TICKS: u64 = 6_000;
/// How far outside the claim a patrol counts as scouting it.
pub const PATROL_REACH: i32 = 128;
pub const OUTPOST_REACH: i64 = 600;
/// Pillagers this close to an outpost still hold it.
pub const CLEAR_RADIUS: i32 = 32;
pub const QUIET: u64 = 20 * DAY;
/// Nights a sighting takes off the wait for the next raid.
pub const SOONER: u32 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Outpost {
    pub pos: Pos,
    #[serde(default)]
    pub captain_slain: bool,
    #[serde(default)]
    pub destroyed: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct IllagerState {
    #[serde(default)]
    pub outposts: Vec<Outpost>,
    #[serde(default)]
    pub scouted: bool,
    #[serde(default)]
    pub ominous: bool,
    #[serde(default)]
    pub quiet_until: u64,
    /// Players whose running Bad Omen was already counted.
    #[serde(default)]
    pub omened: Vec<u128>,
    /// The running raid's evokers, dead ones included: only their vexes are the raid's.
    #[serde(default)]
    pub evokers: Vec<u128>,
    /// First tick each patrol member was seen in reach.
    #[serde(skip)]
    pub patrol: BTreeMap<u128, u64>,
    /// A raid of this culture ended: its vexes are to be discarded.
    #[serde(default)]
    pub sweep_vexes: bool,
}

impl IllagerState {
    pub fn is_empty(&self) -> bool {
        *self == IllagerState::default()
    }
}

fn heart(camp: &Camp) -> Pos {
    Claim::of(camp).heart()
}

fn near(a: Pos, b: Pos, reach: i64) -> bool {
    let (dx, dz) = (i64::from(a[0] - b[0]), i64::from(a[2] - b[2]));
    dx * dx + dz * dz <= reach * reach
}

pub fn may_pick_illager(camp: &Camp, now: u64) -> bool {
    let s = &camp.illagers;
    camp.rt.mob_rules.illager_raids
        && now >= s.quiet_until
        && (s.ominous
            || s.scouted
            || s.outposts
                .iter()
                .any(|o| !o.destroyed && near(heart(camp), o.pos, OUTPOST_REACH)))
}

/// The Illagers' share of the faction pick: certain under Bad Omen, else an even roll while they may come.
pub fn pick(camp: &Camp, now: u64, roll: u64) -> Option<u8> {
    (may_pick_illager(camp, now) && (camp.illagers.ominous || roll % 2 == 0))
        .then_some(FactionKind::Illagers.slot())
}

/// The patrol members now in reach of the claim; true when they have just scouted it.
pub fn patrol_seen(camp: &mut Camp, members: &[u128], now: u64) -> bool {
    if !camp.rt.mob_rules.illager_raids {
        return false;
    }
    let seen = &mut camp.illagers.patrol;
    seen.retain(|id, _| members.contains(id));
    let mut lasted = false;
    for &id in members {
        lasted |= now.saturating_sub(*seen.entry(id).or_insert(now)) >= SCOUT_TICKS;
    }
    lasted && scouted(camp)
}

pub fn scouted(camp: &mut Camp) -> bool {
    if camp.illagers.scouted || !camp.rt.mob_rules.illager_raids {
        return false;
    }
    camp.illagers.scouted = true;
    camp.raids.nights_since = camp.raids.nights_since.saturating_add(SOONER);
    let now = camp.rt.last_tick.unwrap_or(0);
    camp.story.hasten(u64::from(SOONER) * DAY, now, crate::core::timing::WAKE_LEAD);
    let name = camp.name.clone();
    camp.rt.jail.notes.push(line!(
        "message.foundry_settlements.mobs_illager_scouts",
        "Illager scouts have seen %s.",
        name
    ));
    true
}

/// A player in the claim with a new Bad Omen books an Illager raid for the next night; `over` lists those whose omen ran out.
pub fn omen(camp: &mut Camp, players: &[u128], over: &[u128], now: u64) -> bool {
    camp.illagers.omened.retain(|p| !over.contains(p));
    if !camp.rt.mob_rules.illager_raids || now < camp.illagers.quiet_until {
        return false;
    }
    let mut booked = false;
    for &player in players {
        if !camp.illagers.omened.contains(&player) {
            camp.illagers.omened.push(player);
            camp.illagers.ominous = true;
            // One an operator booked stays theirs.
            if !camp.raids.next.as_ref().is_some_and(|p| p.forced) {
                camp.raids.next = Some(Pending {
                    forced: true,
                    omen: true,
                    day_at: None,
                });
            }
            booked = true;
        }
    }
    booked
}

pub fn found_outpost(camp: &mut Camp, pos: Pos) -> bool {
    if !camp.rt.mob_rules.illager_raids
        || !near(heart(camp), pos, OUTPOST_REACH)
        || camp.illagers.outposts.iter().any(|o| near(o.pos, pos, 64))
    {
        return false;
    }
    camp.illagers.outposts.push(Outpost {
        pos,
        captain_slain: false,
        destroyed: false,
    });
    true
}

/// Brings the colony's record and known list of an outpost in line with the world's site; true on a change.
pub fn agree(camp: &mut Camp, site: &Site, day: u64) -> bool {
    let Some(o) = camp
        .illagers
        .outposts
        .iter_mut()
        .find(|o| SiteKey::outpost([o.pos[0], o.pos[2]]) == site.key)
    else {
        return false;
    };
    let ruined = site.state == SiteState::Ruined && !o.destroyed;
    o.destroyed |= ruined;
    if camp.known.iter().any(|k| k.key == site.key && k.state == site.state) {
        return ruined;
    }
    camp.remember_site(Known {
        key: site.key,
        pos: site.pos,
        faction: site.faction,
        name: site.name.clone(),
        state: site.state,
        seen_day: day,
    }) || ruined
}

/// A patrol captain or pillager of an outpost fell at `pos`.
pub fn captain_slain(camp: &mut Camp, pos: Pos) -> bool {
    let reach = i64::from(CLEAR_RADIUS);
    let Some(o) = camp
        .illagers
        .outposts
        .iter_mut()
        .find(|o| !o.destroyed && !o.captain_slain && near(o.pos, pos, reach))
    else {
        return false;
    };
    o.captain_slain = true;
    true
}

/// The outpost at `pos` lost its captain and its last pillager.
pub fn destroy_outpost(camp: &mut Camp, pos: Pos, now: u64) -> bool {
    let Some(o) = camp
        .illagers
        .outposts
        .iter_mut()
        .find(|o| o.pos == pos && !o.destroyed && o.captain_slain)
    else {
        return false;
    };
    o.destroyed = true;
    camp.illagers.quiet_until = now + QUIET;
    camp.illagers.ominous = false;
    camp.illagers.scouted = false;
    let from = direction(heart(camp), pos);
    camp.rt.jail.notes.push(line!(
        "message.foundry_settlements.mobs_illager_outpost_destroyed",
        "The Illager outpost %s has been destroyed.",
        from
    ));
    true
}

/// A raid of `culture` went out: what invited it is used up.
pub fn launched(camp: &mut Camp, culture: Culture) {
    if culture == Culture::Illager {
        camp.illagers.scouted = false;
        camp.illagers.ominous = false;
    }
}

pub(crate) fn tick(camp: &mut Camp, _w: &mut dyn World, _now: u64) {
    remember_evokers(camp);
}

pub fn remember_evokers(camp: &mut Camp) {
    let Some(raid) = camp
        .raids
        .active
        .as_ref()
        .filter(|r| r.culture == Culture::Illager)
    else {
        return;
    };
    for member in raid.points.iter().flat_map(|p| &p.members) {
        if member.kind == crate::core::raiders::EVOKER
            && !camp.illagers.evokers.contains(&member.uuid)
        {
            camp.illagers.evokers.push(member.uuid);
        }
    }
}

pub fn ended(camp: &mut Camp, culture: Culture) {
    camp.illagers.sweep_vexes |= culture == Culture::Illager;
}
