//! SCALE3 (#866): which settlement a place belongs to when something happens there.
//!
//! Every column belongs to one settlement at most ([`owner_of`]), so an eclipse, a drought or a power storm of
//! one settlement stops at its neighbour's border. [`may_target`] is the one rule for whom a settlement's own
//! weapons may hit.

use super::Pos;
use super::camp::Camp;
use super::claims::{chunk, within};
use super::permissions::Rank;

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

/// What a settlement's running events do to its land.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sky {
    /// The temperature outdoors with the events' share, if its climate could be read.
    pub outdoor_c: Option<f32>,
    pub light_offset: i32,
    pub eclipse: bool,
    pub drought: bool,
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
    pub fn of(camp: &Camp, now: u64, outdoor_c: Option<f32>) -> Sky {
        if camp.clock.paused() {
            return Sky { outdoor_c, ..Sky::default() };
        }
        let light_offset = camp.event_light_offset(now);
        Sky {
            outdoor_c: outdoor_c.map(|t| t + camp.event_temp_offset(now)),
            light_offset,
            eclipse: light_offset <= super::events::ECLIPSE_OFFSET,
            drought: camp.event_drought(now),
            cold_snap: camp.event_temp_offset(now) <= -10.0,
            power_outage: camp.event_power_outage(now),
            wildlife_percent: camp.event_wildlife_percent(now),
            growth_stops: camp.trade.events.growth_stops.iter().filter(|g| g.until > now).map(|g| (g.center, g.radius)).collect(),
        }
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
    pub fn of(camps: &[Camp], now: u64, mut outdoor_c: impl FnMut(&Camp) -> Option<f32>) -> EventScope {
        EventScope {
            grounds: camps.iter().map(Ground::of).collect(),
            skies: camps.iter().map(|c| Sky::of(c, now, outdoor_c(c))).collect(),
        }
    }

    pub fn sky_at(&self, pos: Pos) -> Option<&Sky> {
        self.skies.get(owner_of(&self.grounds, [pos[0], pos[2]])?)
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

/// Whether settlement `shooter`'s `weapon` may hit `target` at `at`: foes always, other settlements only during
/// a PvP raid between the two, players only when hostile or raiding. Own people, allies and guests never.
pub fn may_target(camps: &[Camp], shooter: usize, weapon: Weapon, target: Target, at: Pos) -> bool {
    let Some(me) = camps.get(shooter).filter(|c| !c.clock.paused()) else { return false };
    let enemy = |other: &Camp| !other.clock.paused() && super::pvp::at_war(me, other);
    if matches!(weapon, Weapon::Mortar | Weapon::DropPod) {
        let there = camps.iter().position(|c| super::claims::Claim::of(c).holds(at));
        if there.is_some_and(|i| i != shooter && !enemy(&camps[i])) {
            return false;
        }
    }
    match target {
        Target::Foe => true,
        Target::Settlement(id) => id != me.colony_id && camps.iter().any(|c| c.colony_id == id && enemy(c)),
        Target::Player(who) => match me.permissions.rank_of(who, me.owner) {
            Rank::Owner | Rank::Officer | Rank::Member | Rank::Friend | Rank::Visitor => false,
            Rank::Hostile => true,
            Rank::Neutral => camps.iter().any(|c| c.permissions.residents(c.owner).contains(&who) && enemy(c)),
        },
    }
}
