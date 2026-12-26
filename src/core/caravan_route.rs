//! #86: where an expedition may go and what the land on the way does to its speed.

use super::camp::{Camp, KnownState};
use super::caravan::{
    Caravan, CaravanDraft, CaravanError, CaravanId, CaravanState, ExpeditionKind, MIN_TRAVEL_TICKS,
    Purpose, Terrain, TravelMode, distance_2d,
};
use super::claims::{Claim, chunk, within};
use super::infest::SiteKind;
use super::sites::SiteKey;
use super::strays::OVERWORLD;
use super::ui::caravan::default_draft;
use super::ui::view::Txt;
use super::{Pos, World, short};

pub const ROUTE_SAMPLES: i32 = 8;
pub const MAX_DESTINATION: i32 = 32_000;
/// A destination this close to a target is that target.
pub const TARGET_REACH: f32 = 32.0;
pub const MAX_TARGETS: usize = 12;

pub fn terrain_of_biome(biome: &str) -> Terrain {
    let b = short(biome);
    if b == "desert" || b.ends_with("badlands") {
        Terrain::Desert
    } else if b.ends_with("swamp") {
        Terrain::Swamp
    } else if b.ends_with("_peaks")
        || b.starts_with("windswept")
        || b == "snowy_slopes"
        || b == "grove"
    {
        Terrain::Mountain
    } else if b.starts_with("snowy") || b.starts_with("frozen") || b == "ice_spikes" {
        Terrain::Snow
    } else if b.ends_with("forest")
        || b.ends_with("taiga")
        || b.ends_with("jungle")
        || b == "cherry_grove"
        || b == "pale_garden"
    {
        Terrain::Forest
    } else {
        Terrain::Plains
    }
}

/// The land at the middle of each of [`ROUTE_SAMPLES`] equal legs; plains where unknown.
pub fn sample_route(
    origin: Pos,
    destination: Pos,
    terrain_at: impl Fn(Pos) -> Option<Terrain>,
) -> Vec<Terrain> {
    let at = |from: i32, to: i32, half: i64| {
        let delta = i64::from(to) - i64::from(from);
        (i64::from(from) + delta * half / i64::from(ROUTE_SAMPLES * 2)) as i32
    };
    (0..ROUTE_SAMPLES)
        .map(|leg| {
            let half = i64::from(leg * 2 + 1);
            let p = [
                at(origin[0], destination[0], half),
                origin[1].max(64),
                at(origin[2], destination[2], half),
            ];
            terrain_at(p).unwrap_or(Terrain::Plains)
        })
        .collect()
}

/// The speed over the whole route: each equal leg takes its own time. `fallback` when none is sampled.
pub fn route_factor(route: &[Terrain], fallback: Terrain, has_camel: bool) -> f32 {
    if route.is_empty() {
        return fallback.speed_factor(has_camel);
    }
    let time: f32 = route.iter().map(|t| 1.0 / t.speed_factor(has_camel)).sum();
    route.len() as f32 / time
}

/// The land met most on the way, plains only when nothing else is.
pub fn main_terrain(route: &[Terrain]) -> Terrain {
    let count = |t: Terrain| route.iter().filter(|&&r| r == t).count();
    route
        .iter()
        .copied()
        .filter(|&t| t != Terrain::Plains)
        .max_by_key(|&t| count(t))
        .unwrap_or(Terrain::Plains)
}

pub fn terrain_key(t: Terrain) -> &'static str {
    match t {
        Terrain::Plains => "screen.foundry_settlements.caravan_terrain_plains",
        Terrain::Road => "screen.foundry_settlements.caravan_terrain_road",
        Terrain::Forest => "screen.foundry_settlements.caravan_terrain_forest",
        Terrain::Desert => "screen.foundry_settlements.caravan_terrain_desert",
        Terrain::Mountain => "screen.foundry_settlements.caravan_terrain_mountain",
        Terrain::Swamp => "screen.foundry_settlements.caravan_terrain_swamp",
        Terrain::Snow => "screen.foundry_settlements.caravan_terrain_snow",
    }
}

/// The route of the party being formed, for the window.
pub fn preview(camp: &Camp, w: &dyn World) -> Vec<Terrain> {
    let destination = camp
        .caravan_draft
        .as_ref()
        .map_or_else(|| default_draft(camp).destination, |d| d.destination);
    sample_route(camp.center, destination, |p| w.terrain_at(p))
}

/// Samples the route once for a new party; one already on its way is re-timed by it.
pub(crate) fn sample(camp: &mut Camp, w: &dyn World, now: u64) {
    for idx in 0..camp.caravans.len() {
        let c = &camp.caravans[idx];
        let just_left = c.state == CaravanState::Outbound
            && now.saturating_sub(c.departed_tick) < super::caravan_travel::HOUR;
        if !c.route.is_empty() || !(c.state == CaravanState::Packing || just_left) {
            continue;
        }
        let route = sample_route(c.origin, c.destination, |p| w.terrain_at(p));
        let camel = c.animals.iter().any(|&a| {
            camp.herd
                .iter()
                .any(|h| h.uuid == a && h.kind == "minecraft:camel")
        });
        let c = &mut camp.caravans[idx];
        if just_left {
            let scale = c.terrain.speed_factor(camel) / route_factor(&route, c.terrain, camel);
            let ticks = ((c.travel_ticks as f32 * scale).round() as u64).max(MIN_TRAVEL_TICKS);
            c.eta_tick = c
                .eta_tick
                .saturating_sub(c.travel_ticks)
                .saturating_add(ticks);
            c.travel_ticks = ticks;
        }
        c.route = route;
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TargetName {
    /// An event's map marker.
    Marker {
        key: String,
        fallback: String,
    },
    Infest(SiteKind),
    Site(String),
}

impl TargetName {
    pub fn txt(&self) -> Txt {
        match self {
            TargetName::Marker { key, .. } => Txt::Key {
                key: key.clone(),
                args: Vec::new(),
            },
            TargetName::Infest(kind) => Txt::from(kind.line()),
            TargetName::Site(name) => Txt::lit(name.clone()),
        }
    }
}

/// An event or a ruin an expedition can be sent to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub kind: ExpeditionKind,
    pub pos: [i32; 2],
    pub name: TargetName,
    pub site: Option<SiteKey>,
}

/// Active events first, then infestations, then ruins; only places a party may be sent to.
pub fn targets(camp: &Camp, now: u64) -> Vec<Target> {
    let events = camp
        .trade
        .events
        .markers
        .iter()
        .filter(|m| {
            m.dimension == OVERWORLD && m.expires_at > now && !m.id.starts_with("caravan-battle-")
        })
        .map(|m| Target {
            kind: ExpeditionKind::Event,
            pos: [m.pos[0], m.pos[2]],
            name: TargetName::Marker {
                key: m.label_key.clone(),
                fallback: m.label_fallback.clone(),
            },
            site: None,
        });
    let infested = camp
        .infest_sites
        .iter()
        .filter(|s| !s.clear)
        .map(|s| Target {
            kind: ExpeditionKind::Event,
            pos: [s.pos[0], s.pos[2]],
            name: TargetName::Infest(s.kind),
            site: None,
        });
    let ruins = camp
        .known
        .iter()
        .filter(|k| matches!(k.state, KnownState::Ruined | KnownState::Abandoned))
        .map(|k| Target {
            kind: ExpeditionKind::Ruins,
            pos: k.pos,
            name: TargetName::Site(k.name.clone()),
            site: Some(k.key),
        });
    events
        .chain(infested)
        .chain(ruins)
        .filter(|t| check_destination(camp, [t.pos[0], camp.center[1], t.pos[1]]).is_ok())
        .take(MAX_TARGETS)
        .collect()
}

/// A place a player may name: within reach, and outside every colony's claim.
pub fn check_destination(camp: &Camp, destination: Pos) -> Result<(), CaravanError> {
    if distance_2d(camp.center, destination) > MAX_DESTINATION as f32 {
        return Err(CaravanError::TooFar {
            max: MAX_DESTINATION,
        });
    }
    let theirs = camp
        .rt
        .caravan
        .claims
        .iter()
        .any(|&(heart, radius)| within(chunk(heart), chunk(destination), radius));
    if theirs || Claim::of(camp).holds(destination) {
        return Err(CaravanError::InClaim);
    }
    Ok(())
}

/// What a player's choice must satisfy before the party forms.
pub fn check_draft(camp: &Camp, draft: &CaravanDraft, now: u64) -> Result<(), CaravanError> {
    // An allied colony is a claim by nature.
    if matches!(draft.purpose, Purpose::AllyTrade { .. }) {
        return Ok(());
    }
    check_destination(camp, draft.destination)?;
    if draft.purpose == Purpose::DormantArk && camp.endgame.vessel.is_none_or(|v| [v[0], v[2]] != [draft.destination[0], draft.destination[2]]) {
        return Err(CaravanError::NoTarget);
    }
    if let Purpose::Rescue { captive_id } = draft.purpose {
        let here = draft.destination;
        let found = super::caravan_rescue::captives(camp).iter().any(|c| {
            c.record == captive_id
                && distance_2d(here, [c.pos[0], here[1], c.pos[1]]) <= TARGET_REACH
        });
        if !found {
            return Err(CaravanError::NoCaptive);
        }
    }
    if let Purpose::Expedition {
        kind: kind @ (ExpeditionKind::Event | ExpeditionKind::Ruins),
        ..
    } = draft.purpose
    {
        let here = draft.destination;
        let found = targets(camp, now).iter().any(|t| {
            t.kind == kind && distance_2d(here, [t.pos[0], here[1], t.pos[1]]) <= TARGET_REACH
        });
        if !found {
            return Err(CaravanError::NoTarget);
        }
    }
    Ok(())
}

/// Sends the draft to target `index` of [`targets`].
pub fn pick_target(camp: &mut Camp, index: usize, now: u64) -> Option<Target> {
    let target = targets(camp, now).into_iter().nth(index)?;
    let destination = [target.pos[0], camp.center[1], target.pos[1]];
    let mut draft = camp
        .caravan_draft
        .clone()
        .unwrap_or_else(|| default_draft(camp));
    draft.destination = destination;
    draft.purpose = Purpose::Expedition {
        site: target.site,
        kind: target.kind,
    };
    camp.caravan_draft = Some(draft);
    Some(target)
}

/// Sets the draft's trip kind; an event or ruin trip also heads for the first such target.
pub fn set_kind(camp: &mut Camp, kind: ExpeditionKind, now: u64) -> Result<(), CaravanError> {
    if matches!(kind, ExpeditionKind::Event | ExpeditionKind::Ruins) {
        let index = targets(camp, now)
            .iter()
            .position(|t| t.kind == kind)
            .ok_or(CaravanError::NoTarget)?;
        pick_target(camp, index, now);
        return Ok(());
    }
    let mut draft = camp
        .caravan_draft
        .clone()
        .unwrap_or_else(|| default_draft(camp));
    let site = match draft.purpose {
        Purpose::Expedition { site, .. } => site,
        _ => None,
    };
    draft.purpose = Purpose::Expedition { site, kind };
    camp.caravan_draft = Some(draft);
    Ok(())
}

/// The next kind that can be chosen now.
pub fn next_kind(camp: &Camp, kind: ExpeditionKind, now: u64) -> ExpeditionKind {
    let order = [
        ExpeditionKind::Scout,
        ExpeditionKind::Resource,
        ExpeditionKind::Event,
        ExpeditionKind::Ruins,
    ];
    let at = order.iter().position(|&k| k == kind).unwrap_or(0);
    let open = targets(camp, now);
    (1..=order.len())
        .map(|step| order[(at + step) % order.len()])
        .find(|k| {
            matches!(k, ExpeditionKind::Scout | ExpeditionKind::Resource)
                || open.iter().any(|t| t.kind == *k)
        })
        .unwrap_or(ExpeditionKind::Scout)
}

/// Moves the draft's destination to typed coordinates; a trip bound to an event or ruin becomes a resource trip.
pub fn set_destination(camp: &mut Camp, x: i32, z: i32) -> Result<(), CaravanError> {
    let destination = [x, camp.center[1], z];
    check_destination(camp, destination)?;
    let mut draft = camp
        .caravan_draft
        .clone()
        .unwrap_or_else(|| default_draft(camp));
    draft.destination = destination;
    draft.purpose = match draft.purpose {
        Purpose::Expedition {
            kind: ExpeditionKind::Scout,
            ..
        } => Purpose::Expedition {
            site: None,
            kind: ExpeditionKind::Scout,
        },
        Purpose::Travel { .. } => Purpose::Travel {
            target: destination,
        },
        _ => Purpose::Expedition {
            site: None,
            kind: ExpeditionKind::Resource,
        },
    };
    camp.caravan_draft = Some(draft);
    Ok(())
}

/// How far along the leg it is on a party is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Progress {
    pub pct: u8,
    /// Ticks until this leg ends.
    pub arrive: Option<u64>,
    /// Ticks until the party is home.
    pub home: Option<u64>,
    /// A led party has no clock: what is left to walk.
    pub blocks: Option<u32>,
}

fn percent(done: f32, of: f32) -> u8 {
    if of <= 0.0 {
        100
    } else {
        (done / of * 100.0).clamp(0.0, 100.0) as u8
    }
}

pub fn progress(camp: &Camp, c: &Caravan, now: u64) -> Progress {
    if c.state == CaravanState::Packing {
        let want: u32 = c.manifest.values().sum();
        let have: u32 = c
            .manifest
            .iter()
            .map(|(item, &n)| c.cargo.get(item).copied().unwrap_or(0).min(n))
            .sum();
        return Progress {
            pct: percent(have as f32, want as f32),
            ..Default::default()
        };
    }
    let led = matches!(c.mode, TravelMode::PlayerLed { .. });
    let left = c.eta_tick.saturating_sub(now);
    match c.state {
        CaravanState::Outbound | CaravanState::Returning if led => {
            let goal = if c.state == CaravanState::Outbound {
                c.destination
            } else {
                camp.center
            };
            let whole = distance_2d(c.origin, c.destination);
            let rest = distance_2d(c.trip.at.unwrap_or(c.origin), goal);
            Progress {
                pct: percent(whole - rest, whole),
                blocks: Some(rest.round() as u32),
                ..Default::default()
            }
        }
        CaravanState::Outbound => Progress {
            pct: percent(
                now.saturating_sub(c.departed_tick) as f32,
                c.eta_tick.saturating_sub(c.departed_tick) as f32,
            ),
            arrive: Some(left),
            home: Some(left.saturating_add(c.travel_ticks)),
            blocks: None,
        },
        CaravanState::Returning => Progress {
            pct: percent(
                c.travel_ticks.saturating_sub(left) as f32,
                c.travel_ticks as f32,
            ),
            arrive: Some(left),
            home: Some(left),
            blocks: None,
        },
        _ => Progress {
            pct: 100,
            home: (!led).then_some(c.travel_ticks),
            ..Default::default()
        },
    }
}

impl Camp {
    /// Forms a party `player` asked for; only the owner sends one to the dormant ark.
    pub fn dispatch_caravan_by(&mut self, player: u128, draft: CaravanDraft, now: u64) -> Result<CaravanId, CaravanError> {
        if draft.purpose != Purpose::DormantArk {
            return self.dispatch_caravan(draft, now);
        }
        if !self.can(player, super::permissions::Action::StartReactor) {
            return Err(CaravanError::OwnerOnly);
        }
        check_draft(self, &draft, now)?;
        self.form_caravan(None, draft, now)
    }

    /// The player's way to form a party: the destination is checked first.
    pub fn dispatch_caravan(
        &mut self,
        draft: CaravanDraft,
        now: u64,
    ) -> Result<CaravanId, CaravanError> {
        if draft.purpose == Purpose::DormantArk {
            return Err(CaravanError::OwnerOnly);
        }
        check_draft(self, &draft, now)?;
        self.form_caravan(None, draft, now)
    }
}
