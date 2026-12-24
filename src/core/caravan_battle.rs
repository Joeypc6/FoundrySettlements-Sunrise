//! #464: the temporary battle site of a party caught on the road while travelling alone.

use super::camp::Camp;
use super::caravan::{Caravan, CaravanId, CaravanState, TravelMode};
use super::caravan_travel::{self, FETCH_WAIT, HOUR, SITE_REACH};
use super::events::EventMarker;
use super::traders::{DAY, centre, ground};
use super::{Pos, World};
use crate::line;
use serde::{Deserialize, Serialize};

/// A player this close to the site has the fight happen in the world.
pub const WATCH: f64 = 64.0;
/// A fight in the world running longer than this is finished off the map.
pub const LIVE_LIMIT: u64 = 3 * HOUR;
pub const FOE: &str = "foundry_settlements:barbarian";
const FOE_DISTANCE: i32 = 5;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Battle {
    /// Where on the road the party was caught.
    pub at: Pos,
    /// The ground of the fight, until everyone is off it again.
    pub post: Option<Pos>,
    /// Whether the fight is going on in the world.
    pub live: bool,
    /// Attackers still standing while the fight is off the map.
    pub left: u8,
    /// The attackers in the world.
    pub foes: Vec<u128>,
    pub since: u64,
    /// Whether the site's chunk is force-loaded by us.
    pub held: bool,
    /// The rest of this fight stays off the map.
    pub closed: bool,
}

/// The point of the road a lone party has reached.
pub fn road_spot(c: &Caravan, now: u64) -> Pos {
    let share =
        (c.eta_tick.saturating_sub(now) as f32 / c.travel_ticks.max(1) as f32).clamp(0.0, 1.0);
    let out = match c.state {
        CaravanState::Returning => share,
        CaravanState::AtSite => 1.0,
        _ => 1.0 - share,
    };
    std::array::from_fn(|k| {
        c.origin[k] + ((c.destination[k] - c.origin[k]) as f32 * out).round() as i32
    })
}

pub(crate) fn marker_id(id: CaravanId) -> String {
    format!("caravan-battle-{id}")
}

fn mark(camp: &mut Camp, id: CaravanId, at: Pos, now: u64) {
    let id = marker_id(id);
    let markers = &mut camp.trade.events.markers;
    if markers
        .iter()
        .any(|m| m.id == id && m.expires_at > now.saturating_add(HOUR))
    {
        return;
    }
    markers.retain(|m| m.id != id);
    markers.push(EventMarker {
        id,
        pos: at,
        dimension: "minecraft:overworld".to_owned(),
        label_key: "marker.foundry_settlements.caravan_battle".to_owned(),
        label_fallback: "Caravan ambush".to_owned(),
        colour: 0x8E1B1B,
        expires_at: now.saturating_add(DAY),
    });
}

/// Opens the site of a party caught on its own.
pub(crate) fn caught(camp: &mut Camp, c: &mut Caravan, at: u64) {
    let spot = road_spot(c, at);
    c.trip.battle = Some(Battle {
        at: spot,
        left: 2 + ((at / HOUR + u64::from(c.id)) % 3) as u8,
        ..Default::default()
    });
    mark(camp, c.id, spot, at);
    camp.rt.jail.notes.push(line!(
        "message.foundry_settlements.caravan_battle_site",
        "The fight is at %s, %s. Go there to see your people fight it out.",
        spot[0],
        spot[2]
    ));
}

/// Whether a player is there to see it, which is when the fight happens in the world.
pub(crate) fn watched(c: &Caravan, w: &dyn World) -> bool {
    c.trip
        .battle
        .as_ref()
        .is_some_and(|b| !b.closed && !w.peaceful() && w.player_within(b.at, WATCH))
}

/// Runs the battle site of `c`: opens the fight for a watcher, ends it, and cleans up after it.
pub(crate) fn step(camp: &mut Camp, c: &mut Caravan, w: &mut dyn World, now: u64) {
    let Some(mut b) = c.trip.battle.take() else {
        return;
    };
    let lone = c.mode == TravelMode::Autonomous && c.state.is_away();
    if let Some(post) = b.post.filter(|_| b.live) {
        b.foes
            .retain(|&u| w.raider_health(u).is_none_or(|(health, _)| health > 0.0));
        if !lone || c.trip.ambush.is_none() {
            end(&mut b, w);
        } else if b.foes.is_empty() {
            caravan_travel::ambush_won(camp, c, now);
            end(&mut b, w);
        } else if given_up(camp, c, &mut b, w, post, now) {
            end(&mut b, w);
        } else {
            for creature in w.creatures(post, SITE_REACH as i32) {
                if camp.is_threat(&creature)
                    && !camp.rt.threats.iter().any(|t| t.handle == creature.handle)
                {
                    camp.rt.threats.push(creature);
                }
            }
        }
    }
    if !b.live && b.post.is_some() {
        leave(camp, c, &mut b, w, now);
    }
    if b.post.is_none() {
        if c.trip.ambush.is_none() || !lone {
            let id = marker_id(c.id);
            camp.trade.events.markers.retain(|m| m.id != id);
            return;
        }
        if !b.closed {
            open(camp, c, &mut b, w, now);
        }
    }
    mark(camp, c.id, b.at, now);
    c.trip.battle = Some(b);
}

/// Whether a live fight is to be finished off the map.
fn given_up(camp: &Camp, c: &Caravan, b: &mut Battle, w: &dyn World, post: Pos, now: u64) -> bool {
    let party = caravan_travel::living(camp, c);
    let overdue = now >= b.since.saturating_add(LIVE_LIMIT);
    // Right after a restart nothing is loaded yet, so nothing can be judged.
    if !overdue
        && !party
            .iter()
            .any(|&i| w.colonist_pos(camp.colonists[i].id).is_some())
    {
        return false;
    }
    let beaten = party
        .iter()
        .all(|&i| camp.colonists[i].body.capacities().is_downed());
    b.closed |= overdue || beaten;
    b.closed || w.peaceful() || !w.player_within(post, WATCH * 1.5)
}

/// Brings the lone party and its attackers into the world.
fn open(camp: &mut Camp, c: &mut Caravan, b: &mut Battle, w: &mut dyn World, now: u64) {
    if w.peaceful() || !w.player_within(b.at, WATCH) {
        return;
    }
    // The road's height is only known once it is loaded.
    let Some(post) = [0, 24, -24, 48]
        .iter()
        .find_map(|dy| ground(&*w, b.at[0], b.at[2], b.at[1] + dy))
    else {
        return;
    };
    let party = caravan_travel::living(camp, c);
    if party
        .iter()
        .all(|&i| camp.colonists[i].body.capacities().is_downed())
    {
        return;
    }
    let mut arrived = false;
    for (k, &i) in party.iter().enumerate() {
        let uuid = camp.colonists[i].uuid;
        let at = [post[0] - (k % 3) as i32, post[1], post[2] + (k / 3) as i32];
        if w.restore_entity(uuid, centre(at)) {
            c.trip.stowed.retain(|s| s.uuid != uuid);
            arrived = true;
        }
    }
    if !arrived {
        return;
    }
    b.post = Some(post);
    b.since = now;
    b.held = w.hold_chunk(post, true);
    for k in 0..i32::from(b.left) {
        let (x, z) = (post[0] + FOE_DISTANCE, post[2] + k);
        let at = ground(w, x, z, post[1]).unwrap_or([x, post[1], z]);
        b.foes.extend(w.siege_crew(FOE, at));
    }
    b.live = !b.foes.is_empty();
    b.closed = !b.live;
}

/// Takes the attackers off the map; those still standing are remembered.
fn end(b: &mut Battle, w: &mut dyn World) {
    b.left = b.foes.len() as u8;
    for uuid in b.foes.drain(..) {
        w.raider_remove(uuid);
    }
    b.live = false;
}

/// Takes a lone party off the site again, then lets its chunk go.
fn leave(camp: &mut Camp, c: &mut Caravan, b: &mut Battle, w: &mut dyn World, now: u64) {
    let party = caravan_travel::living(camp, c);
    if c.mode == TravelMode::Autonomous && c.state.is_away() {
        for &i in &party {
            camp.abort(i);
        }
        caravan_travel::stow_party(camp, c, w);
        let out = party.iter().all(|&i| {
            c.trip
                .stowed
                .iter()
                .any(|s| s.uuid == camp.colonists[i].uuid)
        });
        if !out && now < b.since.saturating_add(LIVE_LIMIT + FETCH_WAIT) {
            return;
        }
    }
    if let Some(post) = b.post.take().filter(|_| b.held) {
        w.hold_chunk(post, false);
    }
    b.held = false;
}

impl Camp {
    /// The ground colonist `i` is fighting an ambush on.
    pub(crate) fn caravan_battle_post(&self, i: usize) -> Option<Pos> {
        let battle = self
            .caravan(self.colonists[i].on_caravan?)?
            .trip
            .battle
            .as_ref()?;
        battle.post.filter(|_| battle.live)
    }

    /// An attacker at a battle site died; false when `uuid` is none of them.
    pub(crate) fn ambush_foe_died(&mut self, uuid: u128) -> bool {
        self.caravans
            .iter_mut()
            .filter_map(|c| c.trip.battle.as_mut())
            .any(|b| {
                let before = b.foes.len();
                b.foes.retain(|&u| u != uuid);
                b.foes.len() != before
            })
    }

    /// Member `i` holds the battle site.
    pub(crate) fn caravan_battle_step(&mut self, i: usize, w: &mut dyn World, post: Pos, now: u64) {
        let id = self.colonists[i].id;
        let Some(pos) = w.colonist_pos(id) else {
            return;
        };
        if !self.rt.downed.contains(&id) {
            self.hold(i, w, pos, post, now);
            self.run_stage(i, w, pos, now);
        }
        self.colonists[i].status = line!(
            "status.foundry_settlements.caravan_fighting",
            "Fighting off an ambush"
        );
    }
}
