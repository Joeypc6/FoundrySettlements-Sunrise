//! ENDGAME1-2 (#927, #928): the Aether Ark a settlement builds and leaves the world with, the siege its reactor
//! draws while it starts up, the dormant ark far away, and the settlement's Victory Chronicle.

use super::body::Rng;
use super::camp::Camp;
use super::caravan::{Caravan, CaravanEventKind, Purpose, distance_2d};
use super::caravan_travel::{self, LEFT_BEHIND};
use super::chronicle::{Means, Victory};
use super::claims::Claim;
use super::permissions::Action;
use super::raids::{self, Size, Start};
use super::scheduler::{self, Pass};
use super::timing::{MC_DAY, MC_HOUR, STARTUP};
use super::{BlockView, ColonistId, Line, Pos, World};
use crate::line;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

pub const PLAQUE: &str = "foundry_settlements:victory_plaque";
/// The most connected parts the helm looks through.
pub const MAX_PARTS: usize = 512;
/// How often the ark is looked at while nothing is starting, and while its reactor is.
const LOOK_EVERY: u64 = 100;
const RUN_EVERY: u64 = 20;
const FIRST_WAVE: u64 = MC_DAY / 2;
/// No wave comes this close to the end of the startup.
const LAST_CALM: u64 = MC_DAY / 4;
/// A wave with nowhere to spawn is tried again after this long.
const RETRY: u64 = 200;
/// How far the dormant ark lies from its settlement, and at least from everybody's land.
const VESSEL_NEAR: u64 = 4_000;
const VESSEL_FAR: u64 = 6_000;
pub const VESSEL_CLEAR: f32 = 1_500.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Keel,
    Reactor,
    Helm,
    Thruster,
    Berth,
}

impl Part {
    pub const ALL: [Part; 5] = [Part::Keel, Part::Reactor, Part::Helm, Part::Thruster, Part::Berth];

    pub fn block(self) -> &'static str {
        match self {
            Part::Keel => "foundry_settlements:structural_keel",
            Part::Reactor => "foundry_settlements:aether_reactor",
            Part::Helm => "foundry_settlements:helm_console",
            Part::Thruster => "foundry_settlements:sky_thruster",
            Part::Berth => "foundry_settlements:stasis_berth",
        }
    }

    pub fn of(block: &str) -> Option<Part> {
        Part::ALL.into_iter().find(|p| p.block() == block)
    }

    /// The research without which the part does not count.
    pub fn research(self) -> &'static str {
        match self {
            Part::Keel => "foundry/sky_framing",
            Part::Reactor => "foundry/aether_reactor",
            Part::Helm => "foundry/helm_console",
            Part::Thruster => "foundry/sky_thrusters",
            Part::Berth => "foundry/stasis_berths",
        }
    }

    pub fn title(self) -> Line {
        match self {
            Part::Keel => line!("block.foundry_settlements.structural_keel", "Structural Keel"),
            Part::Reactor => line!("block.foundry_settlements.aether_reactor", "Aether Reactor"),
            Part::Helm => line!("block.foundry_settlements.helm_console", "Helm Console"),
            Part::Thruster => line!("block.foundry_settlements.sky_thruster", "Sky-Thruster"),
            Part::Berth => line!("block.foundry_settlements.stasis_berth", "Stasis Berth"),
        }
    }

    /// How many an ark needs.
    pub fn needed(self) -> usize {
        match self {
            Part::Keel => 12,
            Part::Thruster => 4,
            Part::Reactor | Part::Helm | Part::Berth => 1,
        }
    }

    fn single(self) -> bool {
        matches!(self, Part::Reactor | Part::Helm)
    }
}

/// The parts joined face to face with a helm.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Survey {
    found: [Vec<Pos>; Part::ALL.len()],
    pub too_big: bool,
}

impl Survey {
    pub fn of(&self, part: Part) -> &[Pos] {
        &self.found[part as usize]
    }

    fn parts(&self) -> impl Iterator<Item = Pos> + '_ {
        self.found.iter().flatten().copied()
    }
}

/// Walks the ark from its helm; `None` while a part of it is not loaded.
pub fn survey(w: &dyn World, helm: Pos) -> Option<Survey> {
    survey_by(|p| (w.block(p) != BlockView::Unloaded).then(|| w.block_id(p).and_then(|id| Part::of(&id))), helm)
}

/// [`survey`] over any reader of parts; the reader gives `None` for a block that is not loaded.
pub fn survey_by(part_at: impl Fn(Pos) -> Option<Option<Part>>, helm: Pos) -> Option<Survey> {
    let mut out = Survey::default();
    let mut seen = HashSet::from([helm]);
    let mut next = vec![helm];
    while let Some(p) = next.pop() {
        let Some(part) = part_at(p)? else { continue };
        if out.parts().count() >= MAX_PARTS {
            out.too_big = true;
            break;
        }
        out.found[part as usize].push(p);
        for [dx, dy, dz] in [[1, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0], [0, 0, 1], [0, 0, -1]] {
            let q = [p[0] + dx, p[1] + dy, p[2] + dz];
            if seen.insert(q) {
                next.push(q);
            }
        }
    }
    Some(out)
}

/// What keeps the ark from flying, for the players; empty when it is complete.
pub fn problems(camp: &Camp, s: &Survey) -> Vec<Line> {
    let mut out = Vec::new();
    for part in Part::ALL {
        let have = s.of(part).len();
        if !camp.research.has(part.research()) {
            out.push(line!("message.foundry_settlements.ark_unresearched", "%s: not researched yet.", part.title()));
        } else if have < part.needed() {
            out.push(line!("message.foundry_settlements.ark_missing", "%s: %s of %s joined to the helm.", part.title(), have as u32, part.needed() as u32));
        } else if part.single() && have > 1 {
            out.push(line!("message.foundry_settlements.ark_extra", "%s: an ark takes only one.", part.title()));
        }
    }
    let claim = Claim::of(camp);
    if s.too_big {
        out.push(line!("message.foundry_settlements.ark_too_big", "The ark has more than %s parts.", MAX_PARTS as u32));
    }
    if s.parts().any(|p| !claim.holds(p)) {
        out.push(line!("message.foundry_settlements.ark_outside", "The ark reaches past the settlement's land."));
    }
    out
}

/// Whether anything of the ark shows in the settlement's window.
pub fn discovered(camp: &Camp) -> bool {
    !camp.endgame.victories.is_empty() || camp.endgame.startup.is_some() || Part::ALL.iter().any(|p| camp.research.has(p.research()))
}

/// A reactor starting up; once `ready` is past it is stable and the ark may leave.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Startup {
    pub reactor: Pos,
    pub ready: u64,
    pub next_wave: u64,
    /// Waves so far.
    pub wave: u32,
    /// The last wave is still to come down from the sky.
    pub landing: bool,
    /// The last look at it.
    pub seen: u64,
}

impl Startup {
    pub fn stable(&self, now: u64) -> bool {
        now >= self.ready
    }

    /// Stands still for `by` ticks: a stable reactor stays stable.
    fn hold(&mut self, was: u64, by: u64) {
        self.hold_ready(was, by);
        self.next_wave += by;
    }

    fn hold_ready(&mut self, was: u64, by: u64) {
        if !self.stable(was) {
            self.ready += by;
        }
    }

    fn wave_due(&self, now: u64) -> bool {
        now >= self.next_wave && self.next_wave + LAST_CALM <= self.ready
    }
}

/// The time from wave `n` (from 0) to the one after it: about a day at first, half a day at last.
pub fn wave_gap(n: u32) -> u64 {
    MC_DAY * 100u64.saturating_sub(8 * u64::from(n)).max(55) / 100
}

/// The strength of wave `n` (from 0) as a share of the settlement's own raids.
pub fn wave_strength(n: u32) -> f32 {
    (0.8 + 0.15 * n as f32).min(2.0)
}

/// The ark of a settlement, as saved with it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Endgame {
    /// The helm the settlement's people used last.
    pub helm: Option<Pos>,
    pub startup: Option<Startup>,
    /// Who the owner has told to board.
    pub passengers: Vec<ColonistId>,
    /// The dormant ark a caravan can wake.
    pub vessel: Option<Pos>,
    pub peak_wealth: u64,
    /// When the settlement's days began; 0 is not yet known.
    pub founded: u64,
    pub victories: Vec<Victory>,
    /// Victory plaques still to be delivered to the stockpile.
    pub plaques: u32,
}

/// The unsaved half.
#[derive(Clone, Debug, Default)]
pub struct Live {
    pub survey: Option<Survey>,
    looked: Option<u64>,
    counted: Option<u64>,
    /// Presses in the window, for the next tick.
    pub asks: Vec<(u128, Ask)>,
    /// News for every player on the server.
    pub news: Vec<Line>,
    /// Who boarded the dormant ark this tick; their bodies leave the world with it.
    aboard: Vec<(ColonistId, u128)>,
}

impl Live {
    /// Looks at the ark again on the next tick.
    pub fn look_again(&mut self) {
        self.looked = Some(0);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ask {
    Start,
    Stop,
    Launch,
}

fn denied() -> Line {
    line!("message.foundry_settlements.ark_owner_only", "Only the settlement's owner may do that.")
}

fn no_helm() -> Line {
    line!("message.foundry_settlements.ark_no_helm", "Use a Helm Console of the ark first.")
}

/// Carries out the owner's order, or says why not.
pub fn act(camp: &mut Camp, w: &mut dyn World, player: u128, ask: Ask, now: u64) -> Result<Line, Line> {
    if !camp.can(player, Action::StartReactor) {
        return Err(denied());
    }
    match ask {
        Ask::Start => start(camp, w, now),
        Ask::Stop => {
            if camp.endgame.startup.take().is_none() {
                return Err(not_running());
            }
            Ok(line!("message.foundry_settlements.ark_stopped", "The Aether Reactor was shut down."))
        }
        Ask::Launch => launch(camp, w, now),
    }
}

fn not_running() -> Line {
    line!("message.foundry_settlements.ark_not_running", "The Aether Reactor is not running.")
}

/// The finished ark at the settlement's helm.
fn whole(camp: &Camp, w: &dyn World) -> Result<Survey, Line> {
    let helm = camp.endgame.helm.ok_or_else(no_helm)?;
    let s = survey(w, helm).ok_or_else(|| line!("message.foundry_settlements.ark_unloaded", "The ark is too far away; go to it first."))?;
    match problems(camp, &s).into_iter().next() {
        Some(problem) => Err(problem),
        None => Ok(s),
    }
}

fn start(camp: &mut Camp, w: &dyn World, now: u64) -> Result<Line, Line> {
    if camp.endgame.startup.is_some() {
        return Err(line!("message.foundry_settlements.ark_running", "The Aether Reactor is already running."));
    }
    let ark = whole(camp, w)?;
    let length = STARTUP.at(Rng::new(now ^ camp.owner as u64).next_u64());
    camp.endgame.startup = Some(Startup { reactor: ark.of(Part::Reactor)[0], ready: now + length, next_wave: now + FIRST_WAVE, wave: 0, landing: false, seen: now });
    camp.rt.jail.notes.push(line!(
        "message.foundry_settlements.ark_started",
        "The Aether Reactor of %s hums to life and needs %s hours. Its light draws raiders, wave after wave.",
        camp.name.clone(),
        length.div_ceil(MC_HOUR)
    ));
    Ok(line!("message.foundry_settlements.ark_start_ok", "The Aether Reactor is starting up."))
}

/// Whether the owner may send this colonist aboard.
pub fn can_board(camp: &Camp, id: ColonistId) -> bool {
    camp.index(id).is_some_and(|i| {
        let c = &camp.colonists[i];
        c.prisoner.is_none() && c.leaving.is_none() && c.on_caravan.is_none() && !camp.stowed(c.uuid) && !camp.pvp.outgoing.as_ref().is_some_and(|r| r.party.contains(&id))
    })
}

/// Puts a colonist on the passenger list or takes them off it.
pub fn toggle_passenger(camp: &mut Camp, player: u128, id: ColonistId) -> Result<(), Line> {
    if !camp.can(player, Action::StartReactor) {
        return Err(denied());
    }
    if let Some(at) = camp.endgame.passengers.iter().position(|p| *p == id) {
        camp.endgame.passengers.remove(at);
    } else if can_board(camp, id) {
        camp.endgame.passengers.push(id);
    } else {
        return Err(line!("message.foundry_settlements.ark_cannot_board", "That colonist cannot board now."));
    }
    Ok(())
}

fn drop_absent_passengers(camp: &mut Camp) {
    let free: HashSet<ColonistId> = camp.colonists.iter().filter(|c| c.prisoner.is_none()).map(|c| c.id).collect();
    camp.endgame.passengers.retain(|p| free.contains(p));
}

fn launch(camp: &mut Camp, w: &mut dyn World, now: u64) -> Result<Line, Line> {
    drop_absent_passengers(camp);
    let startup = camp.endgame.startup.ok_or_else(not_running)?;
    if !startup.stable(now) {
        return Err(line!("message.foundry_settlements.ark_not_ready", "Hours the Aether Reactor still needs: %s.", (startup.ready - now).div_ceil(MC_HOUR)));
    }
    let ark = whole(camp, w)?;
    if ark.of(Part::Reactor) != [startup.reactor] {
        return Err(line!("message.foundry_settlements.ark_other_reactor", "The running reactor is not part of this ark."));
    }
    let going = camp.endgame.passengers.clone();
    let berths = ark.of(Part::Berth).len();
    if going.is_empty() {
        return Err(line!("message.foundry_settlements.ark_nobody", "Choose who boards the ark first."));
    }
    if going.len() > berths {
        return Err(line!("message.foundry_settlements.ark_full", "%s are to board, but the ark has %s berths.", going.len() as u32, berths as u32));
    }
    for &id in &going {
        if !can_board(camp, id) || w.colonist_pos(id).is_none() {
            let name = camp.index(id).map_or_else(String::new, |i| camp.colonists[i].name.clone());
            return Err(line!("message.foundry_settlements.ark_absent", "%s cannot board now.", name));
        }
    }
    camp.endgame.peak_wealth = camp.endgame.peak_wealth.max(wealth(camp, w));
    let mut names = Vec::new();
    for id in going {
        let Some(i) = camp.index(id) else { continue };
        w.see_off(id, camp.colonists[i].uuid);
        names.extend(depart(camp, id));
    }
    let helm = ark.of(Part::Helm)[0];
    for p in ark.parts().filter(|p| *p != helm) {
        w.event_set_block(p, "minecraft:air");
    }
    if !w.event_set_block(helm, PLAQUE) {
        camp.endgame.plaques += 1;
    }
    (camp.endgame.startup, camp.endgame.helm, camp.rt.endgame.survey) = (None, None, None);
    camp.endgame.passengers.clear();
    record(camp, Means::Ark, names, now);
    w.persist_soon();
    Ok(line!("message.foundry_settlements.ark_launch_ok", "The Aether Ark has left. A Victory Plaque marks the place."))
}

/// Takes a colonist who leaves alive and well off the roster; their name.
fn depart(camp: &mut Camp, id: ColonistId) -> Option<String> {
    let name = camp.colonists[camp.index(id)?].name.clone();
    camp.remove(id);
    camp.rt.last_pos.remove(&id);
    for c in &mut camp.colonists {
        c.bonds.colonists.remove(&id.0);
    }
    Some(name)
}

/// The days the settlement has lived.
pub fn days(camp: &Camp, now: u64) -> u64 {
    match camp.endgame.founded {
        0 => 0,
        since => now.saturating_sub(since) / MC_DAY,
    }
}

fn record(camp: &mut Camp, means: Means, launched: Vec<String>, now: u64) {
    let fallen: Vec<String> = camp.memorials.iter().filter(|m| m.revived.is_none()).map(|m| m.name.clone()).collect();
    camp.rt.endgame.news.push(line!(
        "message.foundry_settlements.ark_news",
        "%s has left the world behind: %s colonists sail the sky after %s days. The settlement lives on.",
        camp.name.clone(),
        launched.len() as u32,
        days(camp, now)
    ));
    let victory = Victory { at: now, settlement: camp.name.clone(), leader: camp.owner_name.clone(), means, launched, days: days(camp, now), peak_wealth: camp.endgame.peak_wealth, fallen };
    camp.endgame.victories.push(victory);
}

fn wealth(camp: &Camp, w: &dyn World) -> u64 {
    super::wealth::count(camp, w).total().max(0.0) as u64
}

/// Each camp tick, after the raid of the settlement had its turn.
pub(super) fn tick(camp: &mut Camp, w: &mut dyn World, now: u64) {
    let aboard = std::mem::take(&mut camp.rt.endgame.aboard);
    if !aboard.is_empty() {
        aboard.into_iter().for_each(|(id, uuid)| w.see_off(id, uuid));
        w.persist_soon();
    }
    for (player, ask) in std::mem::take(&mut camp.rt.endgame.asks) {
        let (Ok(answer) | Err(answer)) = act(camp, w, player, ask, now);
        camp.rt.asks.failed.push((player, answer));
        camp.rt.endgame.look_again();
    }
    let every = if camp.endgame.startup.is_some() { RUN_EVERY } else { LOOK_EVERY };
    let turn = scheduler::mark(now, every, camp.rt.stagger, Pass::Ark);
    // After a load the first look waits for the settlement's own turn.
    let looked = *camp.rt.endgame.looked.get_or_insert(if camp.rt.stagger.is_some() { turn } else { 0 });
    if now >= looked && now < looked + every {
        return;
    }
    camp.rt.endgame.looked = Some(turn);
    keep_records(camp, w, now);
    drop_absent_passengers(camp);
    let ark = camp.endgame.helm.and_then(|helm| survey(w, helm));
    if let Some(mut startup) = camp.endgame.startup {
        let lasts = run(camp, w, &mut startup, ark.as_ref(), now);
        camp.endgame.startup = lasts.then_some(startup);
    }
    if ark.is_some() {
        camp.rt.endgame.survey = ark;
    }
    seek_vessel(camp, w);
    deliver_plaques(camp, w);
}

fn keep_records(camp: &mut Camp, w: &dyn World, now: u64) {
    if camp.endgame.founded == 0 {
        let first = camp.colonists.iter().map(|c| c.joined).chain([camp.story.since, now]).filter(|t| *t != 0).min();
        camp.endgame.founded = first.unwrap_or(1);
    }
    if camp.rt.rules.storyteller {
        camp.endgame.peak_wealth = camp.endgame.peak_wealth.max(camp.story.wealth.total().max(0.0) as u64);
    } else if camp.rt.endgame.counted.is_none_or(|t| now < t || now >= t + MC_DAY) && w.block(camp.center) != BlockView::Unloaded {
        camp.rt.endgame.counted = Some(now);
        camp.endgame.peak_wealth = camp.endgame.peak_wealth.max(wealth(camp, w));
    }
}

/// `/foundry debug reactor due`: the startup ends in an hour; false while none runs.
pub(crate) fn nearly_ready(camp: &mut Camp, now: u64) -> bool {
    let Some(s) = camp.endgame.startup.as_mut() else { return false };
    s.ready = s.ready.min(now + MC_HOUR);
    true
}

/// One look at a starting reactor; false when it is lost.
fn run(camp: &mut Camp, w: &mut dyn World, s: &mut Startup, ark: Option<&Survey>, now: u64) -> bool {
    let was = std::mem::replace(&mut s.seen, now);
    let dt = now.saturating_sub(was);
    let watched = w.any_online(&camp.permissions.residents(camp.owner));
    let Some(ark) = ark.filter(|_| watched && w.block(s.reactor) != BlockView::Unloaded) else {
        s.hold(was, dt);
        return true;
    };
    if w.block_id(s.reactor).as_deref() != Some(Part::Reactor.block()) {
        camp.rt.jail.notes.push(line!("message.foundry_settlements.ark_reactor_lost", "The Aether Reactor was destroyed. The startup is lost."));
        return false;
    }
    if s.wave_due(now) && (camp.raids.active.is_some() || !raids::server_has_room(camp)) {
        s.hold(was, dt);
        return true;
    }
    let broken = !problems(camp, ark).is_empty() || ark.of(Part::Reactor) != [s.reactor];
    s.landing &= camp.raids.active.as_ref().is_some_and(|r| r.landing.is_some());
    let mut held = if broken || s.landing { dt } else { 0 };
    if s.wave_due(now) && !wave(camp, w, s, was, now) {
        held = held.max(dt.min(now - s.next_wave));
    }
    s.hold_ready(was, held);
    if !s.stable(was) && s.stable(now) {
        camp.rt.jail.notes.push(line!("message.foundry_settlements.ark_stable", "The Aether Reactor is stable. The owner may launch the ark."));
    }
    true
}

fn wave_held() -> Line {
    line!("message.foundry_settlements.ark_wave_held", "The Aether Reactor waits: the raiders its light drew have found no way here yet.")
}

/// A raid from the sky was called off because nobody could land: if it was a wave, that wave is due again.
pub(super) fn landing_failed(camp: &mut Camp, now: u64) {
    let Some(s) = camp.endgame.startup.as_mut().filter(|s| s.landing) else { return };
    s.landing = false;
    s.wave = s.wave.saturating_sub(1);
    s.hold_ready(s.seen, now.saturating_sub(s.seen));
    (s.next_wave, s.seen) = (now, now);
    camp.rt.jail.notes.push(wave_held());
}

/// Sends the wave that is due; false while it has no way to come, tried again every [`RETRY`] ticks.
fn wave(camp: &mut Camp, w: &mut dyn World, s: &mut Startup, was: u64, now: u64) -> bool {
    if !w.peaceful() && camp.rt.raid_settings.enabled {
        let first = was < s.next_wave;
        if !first && (now - s.next_wave) / RETRY == (was - s.next_wave) / RETRY {
            return false;
        }
        if raids::send_sized(camp, w, true, None, Size::Share(wave_strength(s.wave)), None) != Start::Started {
            if first {
                camp.rt.jail.notes.push(wave_held());
            }
            return false;
        }
        s.landing = camp.raids.active.as_ref().is_some_and(|r| r.landing.is_some());
        camp.rt.jail.notes.push(line!("message.foundry_settlements.ark_wave", "Raiders follow the reactor's light: wave %s.", s.wave + 1));
    }
    s.next_wave = now + wave_gap(s.wave);
    s.wave += 1;
    true
}

fn clear_of_land(camp: &Camp, p: Pos) -> bool {
    let own = Claim::of(camp);
    camp.rt.caravan.claims.iter().copied().chain([(own.heart(), own.radius)]).all(|(heart, radius)| distance_2d(heart, p) >= VESSEL_CLEAR + radius.max(0) as f32 * 16.0)
}

/// Finds the dormant ark a place far from everybody's land, and another once somebody settles beside it.
fn seek_vessel(camp: &mut Camp, w: &dyn World) {
    if camp.active_caravans().any(|c| c.purpose == Purpose::DormantArk) {
        return;
    }
    if !camp.rt.rules.dormant_ark || !camp.research.has(Part::Helm.research()) {
        camp.endgame.vessel = None;
        return;
    }
    if camp.endgame.vessel.is_some_and(|p| clear_of_land(camp, p)) {
        return;
    }
    let mut rng = Rng::new(w.world_seed() ^ camp.owner as u64 ^ (camp.center[0] as u64).rotate_left(17) ^ (camp.center[2] as u64).rotate_left(41) ^ ((camp.endgame.victories.len() as u64) << 7));
    camp.endgame.vessel = (0..32)
        .map(|_| {
            let angle = ((rng.next_u64() % 360) as f64).to_radians();
            let far = (VESSEL_NEAR + rng.next_u64() % (VESSEL_FAR - VESSEL_NEAR)) as f64;
            [camp.center[0] + (far * angle.cos()) as i32, camp.center[1], camp.center[2] + (far * angle.sin()) as i32]
        })
        .find(|p| clear_of_land(camp, *p));
}

/// The caravan reached the dormant ark: whoever is with it boards and does not come back.
pub(super) fn board(camp: &mut Camp, c: &mut Caravan, w: &dyn World, at: u64) {
    let waits = camp.endgame.vessel.is_some_and(|v| [v[0], v[2]] == [c.destination[0], c.destination[2]]);
    let there = |id: ColonistId, uuid: u128| {
        c.trip.stowed.iter().any(|s| s.uuid == uuid)
            || w.colonist_pos(id).is_some_and(|p| distance_2d([p[0] as i32, p[1] as i32, p[2] as i32], c.destination) <= LEFT_BEHIND)
    };
    let party: Vec<(ColonistId, u128)> = caravan_travel::living(camp, c)
        .into_iter()
        .map(|i| (camp.colonists[i].id, camp.colonists[i].uuid))
        .filter(|&(id, uuid)| waits && there(id, uuid))
        .collect();
    if party.is_empty() {
        c.record(at, CaravanEventKind::Visited, String::new());
        return;
    }
    let names: Vec<String> = party.iter().filter_map(|&(id, _)| depart(camp, id)).collect();
    let left = |id: &ColonistId| party.iter().any(|(gone, _)| gone == id);
    c.members.retain(|m| !left(m));
    c.trip.roster.retain(|(m, _)| !left(m));
    c.trip.stowed.retain(|s| !s.colonist.as_ref().is_some_and(left));
    camp.rt.endgame.aboard.extend(party);
    c.record(at, CaravanEventKind::Boarded, String::new());
    camp.endgame.vessel = None;
    camp.endgame.plaques += 1;
    record(camp, Means::Dormant, names, at);
}

/// Whether the caravan's people left with the dormant ark instead of being lost.
pub(super) fn boarded(c: &Caravan) -> bool {
    c.log.iter().any(|e| e.kind == CaravanEventKind::Boarded)
}

fn deliver_plaques(camp: &mut Camp, w: &mut dyn World) {
    let Some(&at) = camp.rt.stockpiles.first() else { return };
    if camp.endgame.plaques == 0 || w.container(at).is_none() {
        return;
    }
    let mut left = camp.endgame.plaques.saturating_sub(w.stock_give(at, PLAQUE, camp.endgame.plaques));
    if left > 0 {
        left = left.saturating_sub(w.stock_spill(at, PLAQUE, left));
    }
    // What the world would not take is tried again.
    camp.endgame.plaques = left;
}
