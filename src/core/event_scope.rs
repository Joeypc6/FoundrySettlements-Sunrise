//! SCALE3 (#866): which settlement a place belongs to when something happens there.
//!
//! Every column belongs to one settlement at most ([`owner_of`]), so an eclipse, a drought or a power storm of
//! one settlement stops at its neighbour's border. [`may_target`] is the one rule for whom a settlement's own
//! weapons may hit.

use super::Pos;
use super::animals::Owner;
use super::camp::Camp;
use super::claims::{chunk, within};
use super::hydroponics::{Greenhouse, LAMP_C};
use super::permissions::Rank;
use super::temperature::{Climate, outdoor_c};
use std::collections::HashSet;
use std::sync::Arc;

/// How far from its centre a settlement's events reach over land nobody claimed.
pub const REACH: i32 = 128;

/// The land of one settlement, as x and z.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ground {
    pub center: [i32; 2],
    /// The chunk its claim is centred on, and how many chunks the claim reaches.
    pub heart: [i32; 2],
    pub radius: i32,
}

impl Ground {
    pub fn of(camp: &Camp) -> Ground {
        Ground { center: [camp.center[0], camp.center[2]], heart: chunk(camp.hall.unwrap_or(camp.center)), radius: camp.claim_radius }
    }
}

/// The settlement whose events reach column `at`: the one that claims it, else the nearest within [`REACH`].
pub fn owner_of(grounds: &[Ground], at: [i32; 2]) -> Option<usize> {
    let c = [at[0].div_euclid(16), at[1].div_euclid(16)];
    if let Some(i) = grounds.iter().position(|g| within(g.heart, c, g.radius)) {
        return Some(i);
    }
    let away = |g: &Ground| [(at[0] - g.center[0]).abs(), (at[1] - g.center[1]).abs()];
    grounds.iter().enumerate().map(|(i, g)| (away(g), i)).filter(|(d, _)| d[0] <= REACH && d[1] <= REACH).min_by_key(|(d, i)| (d[0] + d[1], *i)).map(|(_, i)| i)
}

/// A settlement and its residents.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Keepers {
    pub colony: u32,
    pub residents: Vec<u128>,
}

/// What a settlement's running events do to its land.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sky {
    /// The temperature outdoors with the events' share, if its climate could be read.
    pub outdoor_c: Option<f32>,
    /// The season's share of it.
    pub season_c: f32,
    /// The settlement's rooms and how warm they are, read together with the climate.
    pub rooms: Vec<(Arc<HashSet<Pos>>, f32)>,
    pub light_offset: i32,
    pub eclipse: bool,
    pub drought: bool,
    /// Toxic ash falls, and whose animals without a roof it sickens.
    pub ash: Option<Keepers>,
    /// Cold enough that nothing grows under the open sky.
    pub cold_snap: bool,
    pub power_outage: bool,
    /// The share of new wild animals that still come.
    pub wildlife_percent: Option<u8>,
    /// Where crops stand still, and how far around.
    pub growth_stops: Vec<(Pos, u32)>,
}

impl Sky {
    /// A settlement whose time stands still has no event weather.
    pub fn of(camp: &Camp, now: u64, climate: Option<Climate>) -> Sky {
        let calm = match climate {
            Some(c) => Sky {
                outdoor_c: Some(outdoor_c(&c)),
                season_c: c.season_c,
                rooms: camp.rt.rooms.rooms.iter().filter_map(|r| Some((r.cells.clone(), r.t_c?))).collect(),
                ..Sky::default()
            },
            None => Sky::default(),
        };
        if camp.clock.paused() {
            return calm;
        }
        let light_offset = camp.event_light_offset(now);
        Sky {
            outdoor_c: calm.outdoor_c.map(|t| t + camp.event_temp_offset(now)),
            light_offset,
            eclipse: light_offset <= super::events::ECLIPSE_OFFSET,
            drought: camp.event_drought(now),
            ash: camp.trade.events.ash.active(now).then(|| Keepers { colony: camp.colony_id, residents: camp.permissions.residents(camp.owner) }),
            cold_snap: camp.event_temp_offset(now) <= -10.0,
            power_outage: camp.event_power_outage(now),
            wildlife_percent: camp.event_wildlife_percent(now),
            growth_stops: camp.trade.events.growth_stops.iter().filter(|g| g.until > now).map(|g| (g.center, g.radius)).collect(),
            ..calm
        }
    }

    /// Whether a cold snap stops the crop at `pos`: a running sun lamp or a warm room shields it.
    pub fn snap_stops(&self, pos: Pos, under_sky: bool, green: &Greenhouse) -> bool {
        self.cold_snap && under_sky && !green.shines_on(pos) && self.room_c(pos).is_none_or(|t| t < LAMP_C)
    }

    /// How warm the settlement's room at `pos` is, if one is there.
    pub fn room_c(&self, pos: Pos) -> Option<f32> {
        self.rooms.iter().find(|(cells, _)| cells.contains(&pos)).map(|(_, t)| *t)
    }

    /// The temperature a crop at `pos` feels: its room's, else the outdoor one. Away from the open sky it feels no
    /// season, and with `freeze` off (`winter_crop_freeze`) no winter anywhere.
    pub fn crop_c(&self, pos: Pos, under_sky: bool, freeze: bool) -> Option<f32> {
        let room = self.room_c(pos);
        let outdoor = self.outdoor_c?;
        let mild = outdoor - self.season_c.min(0.0);
        Some(match room {
            Some(t) if freeze => t,
            Some(t) => t.max(mild),
            None if !under_sky => outdoor - self.season_c,
            None if freeze => outdoor,
            None => mild,
        })
    }

    /// Haze dims the sun without hiding it.
    pub fn hazy(&self) -> bool {
        self.light_offset < 0 && !self.eclipse
    }

    pub fn growth_stopped(&self, pos: Pos) -> bool {
        self.growth_stops.iter().any(|&(c, r)| (pos[0] - c[0]).unsigned_abs() <= r && (pos[2] - c[2]).unsigned_abs() <= r)
    }
}

/// Every settlement's land and the sky over it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EventScope {
    pub grounds: Vec<Ground>,
    pub skies: Vec<Sky>,
}

impl EventScope {
    pub fn of(camps: &[Camp], now: u64, mut climate: impl FnMut(&Camp) -> Option<Climate>) -> EventScope {
        EventScope {
            grounds: camps.iter().map(Ground::of).collect(),
            skies: camps.iter().map(|c| Sky::of(c, now, climate(c))).collect(),
        }
    }

    pub fn sky_at(&self, pos: Pos) -> Option<&Sky> {
        self.skies.get(owner_of(&self.grounds, [pos[0], pos[2]])?)
    }

    /// Whether toxic ash at `pos` sickens an animal of `owner`: only the struck settlement's and its residents' own.
    pub fn ash_sickens(&self, pos: Pos, owner: Option<Owner>) -> bool {
        let keepers = self.sky_at(pos).and_then(|sky| sky.ash.as_ref());
        keepers.zip(owner).is_some_and(|(k, owner)| owner.is_of(k.colony, &k.residents))
    }
}

/// A settlement's weapon that picks or finds its own targets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Weapon {
    Turret,
    Trap,
    /// Hits an area, so it also needs the ground's owner to be an enemy.
    Mortar,
    DropPod,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// Raiders and hostile mobs.
    Foe,
    Player(u128),
    /// A colonist or animal of the settlement with this `colony_id`.
    Settlement(u32),
}

/// The players [`may_target`] lets settlement `shooter`'s weapons hit.
pub fn enemy_players(camps: &[Camp], shooter: usize) -> std::collections::BTreeSet<u128> {
    let me = &camps[shooter];
    let ranked = me.permissions.players.iter().filter(|(_, r)| *r == Rank::Hostile).map(|(p, _)| *p);
    let raiding = camps.iter().filter(|c| super::pvp::at_war(me, c)).flat_map(|c| c.permissions.residents(c.owner));
    ranked.chain(raiding).filter(|&p| may_target(camps, shooter, Weapon::Turret, Target::Player(p), me.center)).collect()
}

/// Whether settlement `shooter`'s `weapon` may hit `target` at `at`: foes always, other settlements only during
/// a PvP raid between the two, players only as [`player_is_fair_game`] says. Own people, allies and guests never.
pub fn may_target(camps: &[Camp], shooter: usize, weapon: Weapon, target: Target, at: Pos) -> bool {
    let Some(me) = camps.get(shooter).filter(|c| !c.clock.paused()) else { return false };
    let enemy = |other: &Camp| at_war_now(me, other);
    if matches!(weapon, Weapon::Mortar | Weapon::DropPod) {
        let there = camps.iter().position(|c| super::claims::Claim::of(c).holds(at));
        if there.is_some_and(|i| i != shooter && !enemy(&camps[i])) {
            return false;
        }
    }
    match target {
        Target::Foe => true,
        Target::Settlement(id) => id != me.colony_id && camps.iter().any(|c| c.colony_id == id && enemy(c)),
        Target::Player(who) => player_is_fair_game(camps, me, who, at),
    }
}

fn at_war_now(me: &Camp, other: &Camp) -> bool {
    me.rt.rules.pvp_raids_enabled && !other.clock.paused() && super::pvp::at_war(me, other)
}

/// Whether `me`'s weapons may hit player `who`: never while the server's PvP raids are off. An enemy in a raid
/// always; one ranked hostile only when both settlements opted in to PvP, and not on the land of any
/// settlement of theirs.
fn player_is_fair_game(camps: &[Camp], me: &Camp, who: u128, at: Pos) -> bool {
    let rank = me.permissions.rank_of(who, me.owner);
    if !matches!(rank, Rank::Hostile | Rank::Neutral) {
        return false;
    }
    let consents = |c: &Camp| {
        let agreed = me.pvp.pvp_opt_in && c.pvp.pvp_opt_in && !super::pvp::allied(me, c);
        rank == Rank::Hostile && me.rt.rules.pvp_raids_enabled && agreed && !c.clock.paused()
    };
    let theirs: Vec<&Camp> = camps.iter().filter(|c| c.colony_id != me.colony_id && c.permissions.residents(c.owner).contains(&who)).collect();
    let at_home = theirs.iter().any(|c| super::claims::Claim::of(c).holds(at));
    theirs.iter().any(|c| at_war_now(me, c)) || (!at_home && theirs.iter().any(|c| consents(c)))
}
