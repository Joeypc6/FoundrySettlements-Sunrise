//! SCALE1 (#864): how fast a settlement's life runs.
//!
//! - Pacing: every long process is timed in Minecraft days, one of which stands for 3 to 4 days of the
//!   colony's story, so a disease or a season is worth playing through at 1x speed.
//! - Night skips: when the players sleep, the clock jumps to morning while the game time stands still.
//!   [`Camp::skip_night`] lets the settlement live those hours too, without starving or breaking anyone.
//! - The settlement's clock: while none of its people are online a settlement stands still, and
//!   [`Camp::tick_paused`] moves every saved deadline along with the game time, so nothing has run out by the
//!   time they are back.

use super::camp::{Camp, Colonist, HUNGRY, REST_PER_TICK, TIRE_PER_TICK};
use super::corpses::Corpse;
use super::events::{EventState, Rescue, Role};
use super::rules::Rules;
use super::{recreation, traits};
use serde::{Deserialize, Serialize};

pub const MC_DAY: u64 = 24_000;
pub const MC_HOUR: u64 = MC_DAY / 24;

/// Ticks for a time told in days of the colony's story, three and a half of which pass in one Minecraft day.
pub const fn story_days(days: u64) -> u64 {
    days * MC_DAY * 2 / 7
}

/// How long something lasts, in ticks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    pub min: u64,
    pub max: u64,
}

impl Span {
    pub(super) const fn days(min_tenths: u64, max_tenths: u64) -> Span {
        Span { min: min_tenths * MC_DAY / 10, max: max_tenths * MC_DAY / 10 }
    }

    /// A length in the span for `roll`.
    pub const fn at(self, roll: u64) -> u64 {
        self.min + roll % (self.max - self.min + 1)
    }
}

/// An infection, flu or plague, from falling ill to being over it.
pub const DISEASE: Span = Span::days(20, 30);
pub const INSPIRATION: Span = Span::days(20, 30);
pub const SEASON: Span = Span::days(40, 50);
/// Getting over a dependence.
pub const WITHDRAWAL: Span = Span::days(30, 50);
/// The quiet between two big threats.
pub const THREAT_GAP: Span = Span::days(15, 30);
/// A great machine's start, such as a reactor's.
pub const STARTUP: Span = Span::days(50, 60);

/// A skip lands in the first moments of a day.
const DAWN: u64 = 200;
/// A sleeping settlement wakes no hungrier or duller than this, unless it went to bed so.
const NIGHT_FLOOR: f32 = HUNGRY + 5.0;
/// Whatever the skip brings closer still leaves the players time to get up.
pub const WAKE_LEAD: u64 = 1_200;

/// The hours the players slept away between two looks at the world's clocks (`day` is the time of day counter,
/// `game` the game time); 0 when time only ran, went back, or was set to something else than a morning.
pub fn night_skip(was: (u64, u64), is: (u64, u64)) -> u64 {
    let ran = is.1.saturating_sub(was.1);
    let skipped = is.0.saturating_sub(was.0).saturating_sub(ran);
    if is.0 % MC_DAY < DAWN && skipped > DAWN && skipped <= MC_DAY { skipped } else { 0 }
}

/// What to do with a colonist's body: `Some(true)` holds it still, `Some(false)` lets it go, `None` leaves it be.
/// `held` marks the ones held here, saved with the body: whoever stands still for another reason is never let go.
pub fn hold(paused: bool, held: bool, still: bool) -> Option<bool> {
    match (paused, held) {
        (true, false) if !still => Some(true),
        (false, true) => Some(false),
        _ => None,
    }
}

/// Whether a settlement's time runs, saved with it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SettlementClock {
    /// When its time stopped; `None` while it runs.
    pub paused_since: Option<u64>,
    /// Up to when the deadlines have been moved along.
    pub mark: u64,
    /// All the ticks it stood still.
    pub frozen: u64,
}

impl SettlementClock {
    pub fn paused(&self) -> bool {
        self.paused_since.is_some()
    }

    pub fn is_new(&self) -> bool {
        *self == SettlementClock::default()
    }
}

/// Moves deadlines `by` ticks later. 0 stands for "never" and stays.
pub(super) struct Shift(pub(super) u64);

impl Shift {
    pub(super) fn at(&self, t: &mut u64) {
        if *t != 0 {
            *t = t.saturating_add(self.0);
        }
    }

    pub(super) fn all<'a>(&self, stamps: impl IntoIterator<Item = &'a mut u64>) {
        stamps.into_iter().for_each(|t| self.at(t));
    }
}

/// Stops the time of every settlement none of whose people are in `online`, and starts the others'; true when any
/// changed. Players raiding across its border keep a settlement's time running.
pub fn settle(camps: &mut [Camp], rules: &Rules, online: &[u128], now: u64) -> bool {
    let running: Vec<bool> = (0..camps.len())
        .map(|i| {
            let c = &camps[i];
            !rules.offline_pause || super::pvp::involved(camps, i) || c.permissions.residents(c.owner).iter().any(|p| online.contains(p))
        })
        .collect();
    camps.iter_mut().zip(running).fold(false, |changed, (camp, run)| camp.set_running(run, now) | changed)
}

impl Camp {
    /// Starts or stops the settlement's time; true when that changed anything.
    pub fn set_running(&mut self, running: bool, now: u64) -> bool {
        if running != self.clock.paused() {
            return false;
        }
        if !running {
            self.clock.paused_since = Some(now);
            self.clock.mark = now;
            return true;
        }
        self.keep_deadlines(now);
        self.clock.paused_since = None;
        self.rt.last_tick = Some(now);
        // The night the players come back in is no nightfall, and the relations that drifted meanwhile did not.
        self.raids.night = None;
        if self.factions.drift_day != 0 {
            self.factions.drift_day = self.factions.drift_day.max(now / MC_DAY);
        }
        true
    }

    /// The tick of a settlement whose time stands still. Only the count towards being abandoned goes on.
    pub fn tick_paused(&mut self, now: u64) {
        let dt = self.rt.last_tick.map_or(0, |t| now.saturating_sub(t).min(200)) as u32;
        self.rt.last_tick = Some(now);
        if let Some(in_range) = self.rt.managers_in_range {
            let away = dt.saturating_mul(self.rt.rules.debug_away_speed.max(1) as u32);
            if let Some(note) = super::abandon::tick_away(self, in_range, away) {
                self.rt.abandon_notice = Some(note);
            }
        }
        self.keep_deadlines(now);
    }

    fn keep_deadlines(&mut self, now: u64) {
        let by = now.saturating_sub(self.clock.mark);
        self.clock.mark = now;
        if by == 0 {
            return;
        }
        self.clock.frozen = self.clock.frozen.saturating_add(by);
        self.shift_deadlines(by);
        // The captives' own clock counts from its last look.
        self.rt.captivity.seen_at = Some(now);
        for k in &mut self.kidnapped {
            k.seen_at = now;
        }
    }

    /// Everything that runs out, falls due or grows with time, `by` ticks later. History, the days a daily roll
    /// was made and the PvP cooldowns between real players keep the time they had. `pause_tests`
    /// checks every stamp of a full save: a new one belongs here, or in the list of history there.
    fn shift_deadlines(&mut self, by: u64) {
        let s = Shift(by);
        for c in &mut self.colonists {
            shift_colonist(c, &s);
        }
        // Whole days only, so the ticks left over count towards the next one.
        let days = self.clock.frozen / MC_DAY - self.clock.frozen.saturating_sub(by) / MC_DAY;
        Shift(days).all(self.social.couples.iter_mut().map(|c| &mut c.since));
        s.all(self.social.couples.iter_mut().flat_map(|c| [&mut c.ask_after, &mut c.next_tender].into_iter().chain(&mut c.engaged)));
        s.all([&mut self.social.next_ceremony, &mut self.social.next_party, &mut self.social.next_brawl]);
        s.all(self.social.gathering.iter_mut().map(|g| &mut g.until));
        s.all(self.social.funerals.iter_mut().map(|f| &mut f.lapses));
        s.all(self.social.brawl.iter_mut().flat_map(|f| f.swing.iter_mut().chain([&mut f.until])));
        s.all(self.casks.iter_mut().map(|c| &mut c.ready));
        s.at(&mut self.last_visit);
        s.all(self.visitor.iter_mut().map(|v| &mut v.arrived));
        s.all(self.guilt.iter_mut().map(|g| &mut g.1));
        s.all(self.needs.since.values_mut());
        s.all(self.roosts.iter_mut().map(|r| &mut r.1));
        // The dead: a memorial finds its body by the hour of death, so all of them move together.
        let bagged = self.bagged.iter_mut().map(|b| {
            s.at(&mut b.seen);
            &mut b.corpse
        });
        let buried = self.burials.iter_mut().filter_map(|b| {
            s.all([&mut b.died, &mut b.buried]);
            b.body.as_deref_mut()
        });
        let risen = self.risen.iter_mut().map(|r| &mut r.corpse);
        self.corpses.iter_mut().chain(bagged).chain(buried).chain(risen).for_each(|c| shift_corpse(c, &s));
        s.all(self.memorials.iter_mut().flat_map(|m| [&mut m.died].into_iter().chain(&mut m.revived)));
        s.all(self.asks.seen.values_mut());
        s.all(self.pending_drops.iter_mut().map(|p| &mut p.next_try));
        s.all(self.jail_save.transit.iter_mut().map(|t| &mut t.since));
        s.all(self.kidnapped.iter_mut().map(|k| &mut k.info.since));
        self.kidnapped.iter_mut().map(|k| &mut k.colonist).chain(self.infected.iter_mut().map(|i| &mut i.colonist)).for_each(|c| shift_colonist(c, &s));
        s.all(self.escape_repairs.values_mut().flat_map(|r| [&mut r.since].into_iter().chain(&mut r.paused_at)));
        for b in &mut self.ledger.boxes {
            s.all([&mut b.last, &mut b.seen, &mut b.roof_checked].into_iter().chain(&mut b.complained));
            s.all(b.lots.values_mut().flatten().map(|l| &mut l.born));
        }
        // What the colonists asked for and were promised.
        s.all(self.asks.open.iter_mut().map(|o| &mut o.raised));
        s.all(self.asks.promises.iter_mut().flat_map(|p| [&mut p.made, &mut p.due]));
        s.all(self.asks.last.values_mut().chain(&mut self.asks.last_any).chain(&mut self.asks.direction_ended));
        s.all(self.asks.direction.iter_mut().flat_map(|d| [&mut d.started, &mut d.until]));
        // Work, stores and the questions about them.
        s.all(self.modules.board.stamps());
        s.all(self.modules.decor.asks.values_mut().map(|a| &mut a.expires).chain(self.modules.decor.next_ask.values_mut()));
        s.all([&mut self.wood.asked_inside, &mut self.wood.asked_outside, &mut self.mining.asked_at, &mut self.freezer.complaint].into_iter().flatten());
        s.all(self.heating.coolers.iter_mut().map(|c| &mut c.2).chain(self.heating.active.values_mut()));
        s.at(&mut self.research.last_unit);
        s.all(self.research.active.iter_mut().map(|r| &mut r.started));
        s.all(self.machine_runs.iter_mut().map(|m| &mut m.since));
        s.all(self.mine_sites.iter_mut().map(|m| &mut m.revisit));
        s.all(self.factions.list.iter_mut().flat_map(|f| &mut f.last_call));
        // Fire, animals, insects.
        s.all(self.fires.fires.iter_mut().map(|f| &mut f.next));
        s.all(self.fires.foamed.iter_mut().map(|f| &mut f.1).chain(&mut self.fires.rained));
        s.all(self.defences.stamps());
        // The herd's rows go along; an animal in the world catches up by its own checkpoint.
        for a in &mut self.herd {
            a.data.shift(&s);
            a.data.frozen_seen = self.clock.frozen;
        }
        s.all(self.leads.iter_mut().flat_map(|l| l.stamps()));
        s.all([&mut self.pets.stray_rolled, &mut self.pets.parrot_warned].into_iter().flatten());
        s.all(self.illagers.patrol.values_mut());
        s.all(self.shocked.iter_mut().flat_map(|x| [&mut x.until, &mut x.adapted_until]));
        s.all(self.cures.iter_mut().map(|c| &mut c.started));
        s.all([&mut self.infest.last_outbreak, &mut self.infest.last_mining, &mut self.illagers.quiet_until, &mut self.mob_events.next_at]);
        s.all(self.mob_events.last.values_mut());
        s.all(self.mob_events.active.iter_mut().flat_map(|m| [&mut m.started, &mut m.until]));
        // The raid: its start also names it in the other two records.
        s.all(self.raids.active.iter_mut().flat_map(|r| {
            // Its bar keeps the name it was put up with.
            r.bar = r.bar_id();
            r.stamps()
        }));
        s.all([&mut self.raid_ai.fates.raid, &mut self.raid_ai.fire.raid].into_iter().flatten());
        s.all(self.raid_ai.groups.iter_mut().map(|g| &mut g.started));
        s.all(self.raid_ai.fates.downed.iter_mut().flat_map(|d| [&mut d.since].into_iter().chain(&mut d.stunned)));
        s.all(self.raid_ai.frenzied.iter_mut().map(|f| &mut f.until));
        s.all(&mut self.raid_ai.rockets.raid);
        s.all(self.raid_ai.rockets.list.iter_mut().filter_map(|r| r.aim.as_mut()).map(|a| &mut a.fire_at));
        s.all(self.smoke.iter_mut().map(|x| &mut x.until));
        s.all(self.raid_ai.fire.torches.iter_mut().map(|t| &mut t.cooldown_until));
        for c in self.caravans.iter_mut().filter(|c| c.state.is_active()) {
            s.all([&mut c.formed_tick, &mut c.departed_tick, &mut c.eta_tick, &mut c.trip.hour_tick]);
            s.all(c.trip.lost_since.iter_mut().chain(c.trip.stranded.iter_mut().map(|x| &mut x.until)));
            s.all(c.trip.battle.iter_mut().map(|b| &mut b.since));
            s.all(c.perishables.values_mut().flatten().map(|l| &mut l.born));
        }
        s.all(&mut self.trade.start);
        s.all(self.trade.called.iter_mut().map(|c| &mut c.at));
        s.all(self.trade.caravan.iter_mut().flat_map(|c| [&mut c.arrived, &mut c.leaves]));
        for g in &mut self.trade.guests {
            s.all([&mut g.arrived, &mut g.leaves]);
            s.all(&mut g.stay_from);
            match &mut g.role {
                Role::Refugee { sheltered: Some(t), .. } | Role::Wild { next_try: t, .. } | Role::Survivor { rescue: Rescue::Resting { since: t, .. }, .. } => s.at(t),
                _ => {}
            }
        }
        s.all(self.comms.stamps());
        shift_events(&mut self.trade.events, &s);
        s.all(self.story.stamps());
        s.all(self.quest_board.stamps());
        s.at(&mut self.endgame.founded);
        s.all(self.endgame.startup.iter_mut().flat_map(|x| [&mut x.ready, &mut x.next_wave, &mut x.seen]));
    }

    /// The players slept `skipped` ticks away: the settlement lived them too. Nobody bleeds, sickens or breaks
    /// down in them, and nobody wakes starving who did not go to bed hungry.
    pub fn skip_night(&mut self, skipped: u64, now: u64, woke_at: u64) {
        if self.clock.paused() || skipped == 0 {
            return;
        }
        let hunger = super::food::hunger_per_tick(&self.rt.rules);
        let from = woke_at.saturating_sub(skipped);
        for c in &mut self.colonists {
            if c.on_caravan() {
                continue;
            }
            let ticks = skipped as f32;
            // Who was in bed slept on; the others lived the hours of their plan, a night owl's free ones awake.
            let [anything, work, _, leisure] = if c.asleep { [0; 4] } else { c.day_plan.ticks_between(from, woke_at) };
            let plays = !(c.sick || c.drafted || c.prisoner.is_some() || self.rt.downed.contains(&c.id));
            let (play, idle) = if plays { (leisure as f32, 0) } else { (0.0, leisure) };
            let bored = (work + idle + if traits::night_owl(&c.traits) { anything } else { 0 }) as f32;
            let awake = play + bored;
            let (food, fun, rest) = (c.hunger, c.recreation.level, c.rest);
            c.drain_hunger(hunger * c.hunger_mult() * ticks);
            c.hunger = c.hunger.max(food.min(NIGHT_FLOOR));
            c.recreation.level = (fun - recreation::DECAY_PER_TICK * bored + recreation::GAIN_PER_TICK * play).clamp(fun.min(NIGHT_FLOOR), recreation::FULL);
            let rested = rest + REST_PER_TICK * traits::rest_mult(&c.traits) * (ticks - awake) - TIRE_PER_TICK * c.tire_mult() * awake;
            c.rest = rested.clamp(rest.min(NIGHT_FLOOR), super::camp::FULL);
        }
        self.tender_nights(now, skipped);
        let nearer = |t: &mut u64| {
            if *t > now {
                *t = t.saturating_sub(skipped).max((now + WAKE_LEAD).min(*t));
            }
        };
        self.colonists.iter_mut().filter(|c| !c.on_caravan()).filter_map(|c| c.inspiration.as_mut()).for_each(|x| nearer(&mut x.until));
        nearer(&mut self.social.next_party);
        self.colonists.iter_mut().filter(|c| !c.on_caravan()).for_each(|c| c.tonics.slept(skipped, now, c.prisoner.is_some(), nearer));
        self.casks.iter_mut().for_each(|c| nearer(&mut c.ready));
        nearer(&mut self.trade.events.next_at);
        nearer(&mut self.mob_events.next_at);
        nearer(&mut self.quest_board.next_offer_at);
        if let Some(planned) = &mut self.trade.events.planned {
            nearer(&mut planned.at);
        }
        // The hazards that hang over the land pass while people sleep; nobody sickens for those hours.
        let e = &mut self.trade.events;
        nearer(&mut e.ash.until);
        e.hums.iter_mut().for_each(|x| nearer(&mut x.until));
        e.storms.iter_mut().for_each(|x| nearer(&mut x.until));
        e.temp_offsets.iter_mut().for_each(|x| nearer(&mut x.until));
        e.light_offsets.iter_mut().for_each(|x| nearer(&mut x.until));
        e.wildlife.iter_mut().for_each(|x| nearer(&mut x.until));
        self.story.slept(skipped, now);
        if self.endgame.founded != 0 {
            self.endgame.founded = self.endgame.founded.saturating_sub(skipped).max(1);
        }
    }
}

/// The clocks of one person, alive, dead or taken.
fn shift_colonist(c: &mut Colonist, s: &Shift) {
    s.at(&mut c.joined);
    s.at(&mut c.last_slept);
    s.all([&mut c.bitten, &mut c.child_until].into_iter().flatten());
    s.all(c.poison.iter_mut().map(|p| &mut p.start));
    s.all(c.burning.iter_mut().map(|b| &mut b.next));
    s.all(c.leaving.iter_mut().map(|l| &mut l.since));
    s.all(c.prisoner.iter_mut().map(|p| &mut p.guilty_until));
    s.all(c.sleeper.iter_mut().map(|x| &mut x.due));
    s.all(c.body.heart_attack.iter_mut().flat_map(|h| [&mut h.until, &mut h.seen]));
    s.all(c.meal_log.sick.iter_mut().map(|x| &mut x.1));
    s.all(c.thoughts.list.iter_mut().map(|t| &mut t.until));
    s.all(c.thoughts.dull.iter_mut().flat_map(|d| [&mut d.since, &mut d.last]));
    s.all([&mut c.exposure.last, &mut c.room_mood.last, &mut c.mind.last_check]);
    s.all(c.room_mood.slept.iter_mut().map(|x| &mut x.1.until));
    s.all([&mut c.room_mood.dined, &mut c.room_mood.relaxed].into_iter().flatten().map(|t| &mut t.until));
    s.all(c.mind.under_since.iter_mut().chain(&mut c.mind.orders));
    s.all(c.mind.active.iter_mut().flat_map(|a| [&mut a.started, &mut a.until, &mut a.next]));
    s.all(c.mind.buffs.iter_mut().map(|b| &mut b.until));
    s.all(c.inspiration.iter_mut().map(|x| &mut x.until));
    c.tonics.shift(s);
    s.all(c.hand.iter_mut().map(|h| &mut h.stamp));
    s.all(c.utility.iter_mut().map(|u| &mut u.ward.since));
    s.all(c.memory.recent.iter_mut().map(|e| &mut e.time));
    s.all(c.duty.iter_mut().flat_map(|d| d.stamps()));
    s.at(&mut c.recreation.last_mischief);
    s.all(c.recreation.session.iter_mut().flat_map(|x| [&mut x.started, &mut x.until].into_iter().chain(&mut x.playing_since)));
}

/// A body rots, rises and is remembered by the same clock.
fn shift_corpse(c: &mut Corpse, s: &Shift) {
    s.all([&mut c.died, &mut c.last]);
    if let Some(dead) = &mut c.snapshot {
        shift_colonist(&mut dead.colonist, s);
    }
}

fn shift_events(e: &mut EventState, s: &Shift) {
    s.all([&mut e.next_at, &mut e.last_tick]);
    s.all(e.last.values_mut().chain(&mut e.last_big_threat_at));
    s.all(e.planned.iter_mut().map(|p| &mut p.at));
    s.all(e.temp_offsets.iter_mut().map(|x| &mut x.until));
    s.all(e.light_offsets.iter_mut().map(|x| &mut x.until));
    s.all(e.power_outages.iter_mut().map(|x| &mut x.until));
    s.all(e.wildlife.iter_mut().map(|x| &mut x.until));
    s.all(e.growth_stops.iter_mut().map(|x| &mut x.until));
    s.all(e.droughts.iter_mut().map(|x| &mut x.until));
    s.all(e.festivals.iter_mut().map(|x| &mut x.until));
    s.all(e.markers.iter_mut().map(|x| &mut x.expires_at));
    s.all(e.storms.iter_mut().flat_map(|x| [&mut x.until, &mut x.next]));
    s.all(e.bandit.iter_mut().map(|x| &mut x.until));
    s.all(e.war_machine.iter_mut().flat_map(|x| [&mut x.landed, &mut x.guards_retry_at]));
    s.all(e.siege.iter_mut().map(|x| &mut x.next_shell));
    s.all(e.curse.iter_mut().flat_map(|x| [&mut x.next_effect, &mut x.last]));
    s.all(e.fortress.iter_mut().flat_map(|x| [&mut x.next_shot, &mut x.next_wave]));
    s.all([&mut e.ash.until, &mut e.ash.last, &mut e.ash.next_wither, &mut e.ash.next_sweep]);
    s.all(e.hums.iter_mut().map(|x| &mut x.until));
    s.all(e.blight.iter_mut().map(|x| &mut x.next));
    s.all(e.falling.iter_mut().map(|x| &mut x.due));
    s.all(e.mad.iter_mut().map(|x| &mut x.since));
    s.all(e.sagging_roof.iter_mut().map(|x| &mut x.at));
    for flood in &mut e.floods {
        s.at(&mut flood.until);
        s.all(flood.cells.iter_mut().flat_map(|c| &mut c.due));
    }
    s.all(e.lava.iter_mut().flat_map(|x| [&mut x.until, &mut x.poured]));
    s.all(e.peace_talks.iter_mut().map(|x| &mut x.until));
    s.all(e.demand.iter_mut().map(|x| &mut x.seen));
}
