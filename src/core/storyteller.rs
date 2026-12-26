//! STORY1-2 (#881, #882): each settlement's storyteller, which decides when its next major threat comes and
//! how strong it is.
//!
//! - Strength: [`Camp::raid_points`], from the settlement's wealth and people, its adaptation (falls when
//!   colonists go down, die or are carried off, grows back over calm days), its difficulty and its age.
//! - Time: a [`Storyteller`] sets the gap to the next [`Major`] threat, a raid or a big random event.
//!   All times are deadlines [`timing`](super::timing) moves along while the settlement stands still.
//!
//! With the rule `storyteller` off, raids follow `raid_min_nights` and `raid_average_nights` and big events
//! the random event schedule.

use super::World;
use super::camp::Camp;
use super::event_registry::EventDifficulty;
use super::narrator_styles::NarratorStyle;
use super::raids::Outcome;
use super::recreation::roll;
use super::rules::Rules;
use super::scheduler::{self, Pass};
use super::timing::{self, MC_DAY, Span};
use super::wealth::{self, SettlementWealth};
use super::{BlockView, Line, Work};
use crate::line;
use serde::{Deserialize, Serialize};

/// Ticks between two counts of a settlement's wealth.
pub const WEALTH_EVERY: u64 = 1_200;
/// The points one raider costs, and the fewest and most a threat has.
pub const POINTS_PER_RAIDER: u32 = 60;
pub const MIN_POINTS: u32 = 60;
pub const MAX_POINTS: u32 = 10_000;
/// A settlement with fewer hands than this is left alone.
pub const MIN_FIGHTERS: f32 = 3.0;
/// The adaptation factor's bounds.
pub const ADAPT_MIN: f32 = 0.4;
pub const ADAPT_MAX: f32 = 1.3;
/// What a calm day gives back below and above 1.
const RECOVER: f32 = 0.05;
const HARDEN: f32 = 0.02;
/// Below this a settlement is still hurt, and Fortune leaves it a breather.
const HURT: f32 = 0.7;
/// The quiet after a raid that cost the settlement more than half its people.
const MERCY: u64 = 5 * MC_DAY;
/// Nothing major comes this long after the storyteller begins, on top of its first gap.
const FIRST_QUIET: u64 = 2 * MC_DAY;
/// A young settlement's threats start at this share and grow to full strength over [`RAMP_DAYS`].
const RAMP_FROM: f32 = 0.6;
const RAMP_DAYS: f32 = 20.0;
/// The share of major threats that are raids, in percent; the others are big events.
const RAIDS: u64 = 65;

/// Points for a settlement's wealth, and per colonist at that wealth.
const WEALTH_POINTS: [(f32, f32); 5] = [(0.0, 0.0), (5_000.0, 0.0), (100_000.0, 900.0), (400_000.0, 2_400.0), (1_000_000.0, 4_200.0)];
const COLONIST_POINTS: [(f32, f32); 4] = [(0.0, 15.0), (10_000.0, 15.0), (400_000.0, 140.0), (1_000_000.0, 200.0)];

/// `x` on a line through `points`, flat before the first and after the last.
fn curve(points: &[(f32, f32)], x: f32) -> f32 {
    let Some(i) = points.iter().position(|p| x < p.0) else { return points[points.len() - 1].1 };
    if i == 0 {
        return points[0].1;
    }
    let ((x0, y0), (x1, y1)) = (points[i - 1], points[i]);
    y0 + (y1 - y0) * (x - x0) / (x1 - x0)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Storyteller {
    /// A steady beat of threats.
    Chronicler,
    /// Long peaceful stretches.
    Steward,
    /// Anything, any time.
    Fortune,
}

impl Storyteller {
    pub const ALL: [Storyteller; 3] = [Storyteller::Chronicler, Storyteller::Steward, Storyteller::Fortune];

    pub fn title(self) -> Line {
        match self {
            Storyteller::Chronicler => line!("ui.foundry_settlements.story_chronicler", "Steady Chronicler"),
            Storyteller::Steward => line!("ui.foundry_settlements.story_steward", "Quiet Steward"),
            Storyteller::Fortune => line!("ui.foundry_settlements.story_fortune", "Fickle Fortune"),
        }
    }

    pub fn tip_key(self) -> &'static str {
        match self {
            Storyteller::Chronicler => "ui.foundry_settlements.story_chronicler_tip",
            Storyteller::Steward => "ui.foundry_settlements.story_steward_tip",
            Storyteller::Fortune => "ui.foundry_settlements.story_fortune_tip",
        }
    }

    /// The pace of the smaller random events under this storyteller.
    pub fn style(self) -> NarratorStyle {
        match self {
            Storyteller::Chronicler => NarratorStyle::Rising,
            Storyteller::Steward => NarratorStyle::Steady,
            Storyteller::Fortune => NarratorStyle::Chaotic,
        }
    }

    /// Ticks from one major threat to the next. A raid also waits for nightfall, up to a day more, so the
    /// longest gaps here are a day short of the promised 6 (Chronicler) and 12 (Steward) days.
    /// `breather`: Fortune may not strike back to back now.
    pub fn gap(self, seed: u64, breather: bool) -> u64 {
        let (kind, length) = (roll(seed ^ 0x51) % 10, roll(seed ^ 0x52));
        match self {
            Storyteller::Chronicler => Span::days(30, 50).at(length),
            Storyteller::Steward => Span::days(80, 110).at(length),
            Storyteller::Fortune => {
                let gap = match kind {
                    0..=1 => Span::days(5, 15),
                    2..=7 => Span::days(15, 50),
                    _ => Span::days(50, 80),
                }
                .at(length);
                if breather { gap.max(timing::THREAT_GAP.max) } else { gap }
            }
        }
    }

    /// The share of the settlement's points a threat gets.
    fn strength(self, seed: u64) -> f32 {
        match self {
            Storyteller::Chronicler | Storyteller::Steward => 1.0,
            Storyteller::Fortune => 0.5 + (roll(seed ^ 0x53) % 1_001) as f32 / 1_000.0,
        }
    }
}

/// How hard a settlement wants its threats.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThreatLevel {
    Calm,
    Easy,
    Normal,
    Hard,
    Brutal,
}

impl ThreatLevel {
    pub const ALL: [ThreatLevel; 5] = [ThreatLevel::Calm, ThreatLevel::Easy, ThreatLevel::Normal, ThreatLevel::Hard, ThreatLevel::Brutal];

    pub fn title(self) -> Line {
        match self {
            ThreatLevel::Calm => line!("ui.foundry_settlements.threat_calm", "Calm"),
            ThreatLevel::Easy => line!("ui.foundry_settlements.threat_easy", "Easy"),
            ThreatLevel::Normal => line!("ui.foundry_settlements.threat_normal", "Fair fight"),
            ThreatLevel::Hard => line!("ui.foundry_settlements.threat_hard", "Hard"),
            ThreatLevel::Brutal => line!("ui.foundry_settlements.threat_brutal", "Brutal"),
        }
    }

    pub fn percent(self) -> u32 {
        match self {
            ThreatLevel::Calm => 50,
            ThreatLevel::Easy => 75,
            ThreatLevel::Normal => 100,
            ThreatLevel::Hard => 150,
            ThreatLevel::Brutal => 220,
        }
    }

    pub fn next(self) -> ThreatLevel {
        ThreatLevel::ALL[(self as usize + 1) % ThreatLevel::ALL.len()]
    }

    /// The difficulty of the smaller random events.
    fn events(self) -> EventDifficulty {
        match self {
            ThreatLevel::Calm | ThreatLevel::Easy => EventDifficulty::Easy,
            ThreatLevel::Normal => EventDifficulty::Normal,
            ThreatLevel::Hard | ThreatLevel::Brutal => EventDifficulty::Hard,
        }
    }
}

/// `percent` within the server's bounds; the upper one wins when they cross.
pub fn clamp_percent(rules: &Rules, percent: f32) -> f32 {
    percent.max(rules.threat_min_percent as f32).min(rules.threat_max_percent as f32)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MajorKind {
    Raid,
    Event,
}

/// The next major threat.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Major {
    pub at: u64,
    pub kind: MajorKind,
    /// The storyteller's own share of the settlement's points.
    pub strength: f32,
}

/// A colonist the settlement could not protect.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Loss {
    Downed,
    /// Died, was carried off or turned.
    Gone,
}

/// Saved with the settlement.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct StoryState {
    /// `None`: the server's, from `events_narrator`.
    pub teller: Option<Storyteller>,
    /// `None`: the server's, from `events_difficulty`.
    pub level: Option<ThreatLevel>,
    /// When the storyteller began; 0 before that.
    pub since: u64,
    pub next: Option<Major>,
    /// The gap to `next` counts from here.
    pub planned_from: u64,
    /// The breather after a raid: nothing major comes before.
    pub quiet_until: u64,
    /// When the last major threat came.
    pub last: Option<u64>,
    /// The last two came close together.
    pub crowded: bool,
    /// Threats planned so far.
    pub count: u32,
    pub adaptation: f32,
    /// Until then the settlement recovers from its last loss without adapting.
    pub calm_from: u64,
    /// Up to when calm time has been counted.
    pub adapted_at: u64,
    pub wealth: SettlementWealth,
}

impl Default for StoryState {
    fn default() -> StoryState {
        StoryState {
            teller: None,
            level: None,
            since: 0,
            next: None,
            planned_from: 0,
            quiet_until: 0,
            last: None,
            crowded: false,
            count: 0,
            adaptation: 1.0,
            calm_from: 0,
            adapted_at: 0,
            wealth: SettlementWealth::default(),
        }
    }
}

impl StoryState {
    pub fn due(&self, now: u64) -> Option<MajorKind> {
        self.next.filter(|m| now >= m.at).map(|m| m.kind)
    }

    /// Plans the next major threat a gap after `from`.
    fn plan(&mut self, seed: u64, teller: Storyteller, from: u64) {
        let seed = roll(seed ^ u64::from(self.count).wrapping_mul(0x9E37_79B9));
        let kind = if roll(seed ^ 0x54) % 100 < RAIDS { MajorKind::Raid } else { MajorKind::Event };
        let gap = teller.gap(seed, self.crowded || self.adaptation < HURT);
        self.planned_from = from;
        self.next = Some(Major { at: (from + gap).max(self.quiet_until), kind, strength: teller.strength(seed) });
    }

    fn begin(&mut self, seed: u64, teller: Storyteller, now: u64) {
        self.since = now.max(1);
        self.adapted_at = self.since;
        self.plan(seed, teller, now + FIRST_QUIET);
    }

    /// A major threat came.
    pub fn struck(&mut self, seed: u64, teller: Storyteller, now: u64) {
        self.crowded = self.last.is_some_and(|t| now < t + timing::THREAT_GAP.min);
        self.last = Some(now);
        self.count += 1;
        self.plan(seed, teller, now);
    }

    /// The planned threat has nothing to come with.
    pub fn postpone(&mut self, seed: u64, teller: Storyteller, now: u64) {
        self.count += 1;
        self.plan(seed, teller, now);
    }

    /// Another storyteller takes over: the same threat, at the time they would have given it. Choosing back and
    /// forth therefore gains nothing, and a threat that is already due stays due.
    pub fn choose(&mut self, seed: u64, teller: Storyteller, now: u64) {
        self.teller = Some(teller);
        if self.since == 0 || self.due(now).is_some() {
            return;
        }
        self.plan(seed, teller, self.planned_from);
        if let Some(next) = &mut self.next {
            next.at = next.at.max(now);
        }
    }

    /// A raid is over: the next major threat leaves time to recover, more after losses.
    pub fn raid_over(&mut self, outcome: Outcome, now: u64) {
        let quiet = if outcome.mercy {
            MERCY
        } else if !outcome.held_off || self.adaptation < HURT {
            timing::THREAT_GAP.max
        } else {
            timing::THREAT_GAP.min
        };
        self.quiet_until = self.quiet_until.max(now + quiet);
        if let Some(next) = &mut self.next {
            next.at = next.at.max(self.quiet_until);
        }
    }

    /// The next major threat comes `by` ticks sooner, never within `lead` of `now` or in a breather.
    pub fn hasten(&mut self, by: u64, now: u64, lead: u64) {
        if let Some(next) = &mut self.next {
            let at = next.at.saturating_sub(by).max((now + lead).max(self.quiet_until).min(next.at));
            self.planned_from = self.planned_from.saturating_sub(next.at - at);
            next.at = at;
        }
    }

    /// `living`: the colonists before the loss. A small settlement feels it more.
    pub fn lost(&mut self, loss: Loss, living: usize, now: u64) {
        let drop = 0.15 + 0.5 / living.max(1) as f32;
        let share = match loss {
            Loss::Downed => 1.0 / 3.0,
            Loss::Gone => 1.0,
        };
        self.adaptation = (self.adaptation - drop * share).max(ADAPT_MIN);
        self.calm_from = now + MC_DAY;
    }

    /// Counts the calm time up to `now`.
    pub fn adapt(&mut self, now: u64) {
        let calm = now.saturating_sub(self.adapted_at.max(self.calm_from)) as f32 / MC_DAY as f32;
        self.adapted_at = now;
        let to_one = ((1.0 - self.adaptation).max(0.0) / RECOVER).min(calm);
        self.adaptation = (self.adaptation + to_one * RECOVER + (calm - to_one) * HARDEN).min(ADAPT_MAX);
    }

    /// The share of full strength a settlement this old meets.
    fn ramp(&self, now: u64) -> f32 {
        let days = if self.since == 0 { 0.0 } else { now.saturating_sub(self.since) as f32 / MC_DAY as f32 };
        (RAMP_FROM + (1.0 - RAMP_FROM) * days / RAMP_DAYS).min(1.0)
    }

    /// Its deadlines, for a settlement whose time stood still.
    pub(super) fn stamps(&mut self) -> impl Iterator<Item = &mut u64> {
        [&mut self.since, &mut self.calm_from, &mut self.adapted_at, &mut self.planned_from, &mut self.quiet_until]
            .into_iter()
            .chain(&mut self.last)
            .chain(self.next.iter_mut().map(|m| &mut m.at))
    }

    /// The players slept `skipped` ticks away, which the settlement lived too.
    pub(super) fn slept(&mut self, skipped: u64, now: u64) {
        for t in [&mut self.since, &mut self.calm_from, &mut self.adapted_at, &mut self.quiet_until].into_iter().chain(&mut self.last).filter(|t| **t != 0) {
            *t = t.saturating_sub(skipped).max(1);
        }
        self.hasten(skipped, now, timing::WAKE_LEAD);
    }
}

impl Camp {
    pub fn storyteller(&self) -> Storyteller {
        self.story.teller.unwrap_or(match NarratorStyle::parse(&self.rt.rules.events_narrator) {
            Some(NarratorStyle::Chaotic) => Storyteller::Fortune,
            _ => Storyteller::Chronicler,
        })
    }

    pub fn threat_level(&self) -> ThreatLevel {
        self.story.level.unwrap_or(match EventDifficulty::parse(&self.rt.rules.events_difficulty) {
            Some(EventDifficulty::Easy) => ThreatLevel::Easy,
            Some(EventDifficulty::Hard) => ThreatLevel::Hard,
            _ => ThreatLevel::Normal,
        })
    }

    /// The settlement's own pace and difficulty of random events, where it chose one.
    pub(super) fn story_event_choice(&self) -> (Option<NarratorStyle>, Option<EventDifficulty>) {
        if !self.rt.rules.storyteller {
            return (None, None);
        }
        (self.story.teller.map(Storyteller::style), self.story.level.map(ThreatLevel::events))
    }

    /// Who could stand against a threat at home: a guard counts more, children and the downed little, prisoners and
    /// those away with a caravan nothing.
    pub fn fighters(&self) -> f32 {
        self.colonists
            .iter()
            .enumerate()
            .filter(|(i, c)| c.prisoner.is_none() && !self.colonist_away_on_caravan(*i))
            .map(|(_, c)| if c.child_until.is_some() || self.colonist_downed(c.id) { 0.25 } else if c.hired == Some(Work::Guard) { 1.25 } else { 1.0 })
            .sum()
    }

    /// The strength of a threat now, `strength` being the storyteller's own share; 0 for a settlement too small
    /// to be threatened.
    pub fn raid_points(&self, strength: f32, now: u64) -> u32 {
        let fighters = self.fighters();
        if fighters < MIN_FIGHTERS {
            return 0;
        }
        let wealth = self.story.wealth.total();
        let full = curve(&WEALTH_POINTS, wealth) + fighters * curve(&COLONIST_POINTS, wealth);
        let share = clamp_percent(&self.rt.rules, self.threat_level().percent() as f32 * strength) / 100.0;
        ((full * share * self.story.adaptation * self.story.ramp(now)) as u32).clamp(MIN_POINTS, MAX_POINTS)
    }

    /// The points of the raid the storyteller has planned.
    pub(super) fn planned_points(&self, now: u64) -> u32 {
        self.raid_points(self.story.next.map_or(1.0, |m| m.strength), now)
    }

    /// For `/foundry raids status`.
    pub fn story_line(&self, now: u64) -> Line {
        line!(
            "message.foundry_settlements.story_status",
            "Storyteller %s, difficulty %s: %s raid points, wealth %s, adaptation %s%%.",
            self.storyteller().title(),
            self.threat_level().title(),
            self.raid_points(1.0, now),
            self.story.wealth.total().round() as u64,
            (self.story.adaptation * 100.0).round() as u32
        )
    }

    pub fn choose_storyteller(&mut self, teller: Storyteller, now: u64) {
        let seed = self.seed();
        self.story.choose(seed, teller, now);
    }

    pub(super) fn story_struck(&mut self, now: u64) {
        let (seed, teller) = (self.seed(), self.storyteller());
        self.story.struck(seed, teller, now);
    }

    pub(super) fn story_postpone(&mut self, now: u64) {
        let (seed, teller) = (self.seed(), self.storyteller());
        self.story.postpone(seed, teller, now);
    }

    fn story_raids_on(&self, w: &dyn World) -> bool {
        !w.peaceful() && self.rt.raid_settings.enabled && self.raids.enabled
    }

    fn story_events_on(&self) -> bool {
        self.rt.rules.events_enabled && self.rt.rules.events_threat_big
    }

    /// The storyteller's raid cannot come here: a big event takes its place, or the threat is put off. What an
    /// operator or a Bad Omen booked goes on waiting.
    pub(super) fn story_raid_failed(&mut self, now: u64) {
        if !self.rt.rules.storyteller {
            return;
        }
        self.raids.next = self.raids.next.take().filter(|p| p.forced);
        if self.story.due(now) != Some(MajorKind::Raid) {
            return;
        }
        let events = self.story_events_on();
        match &mut self.story.next {
            Some(next) if events => next.kind = MajorKind::Event,
            _ => self.story_postpone(now),
        }
    }

    pub(super) fn story_loss(&mut self, loss: Loss, now: u64) {
        let living = self.colonists.iter().filter(|c| c.prisoner.is_none()).count();
        self.story.lost(loss, living, now);
    }

    /// Once per tick, before the events and raids: the wealth count when it is its turn, and a due raid.
    pub(super) fn story_tick(&mut self, w: &dyn World, now: u64) {
        if !self.rt.rules.storyteller {
            return;
        }
        if self.story.since == 0 {
            let (seed, teller) = (self.seed(), self.storyteller());
            self.story.begin(seed, teller, now);
        }
        if self.rt.last_wealth.is_none_or(|t| now >= t + WEALTH_EVERY || now < t) {
            self.rt.last_wealth = Some(scheduler::mark(now, WEALTH_EVERY, self.rt.stagger, Pass::Wealth));
            self.story.adapt(now);
            // Unloaded chests would read as poverty.
            if w.block(self.center) != BlockView::Unloaded {
                self.story.wealth = wealth::count(self, w);
            }
        }
        // One threat at a time.
        if self.raids.active.is_some() {
            return;
        }
        let Some(kind) = self.story.due(now) else { return };
        // A starting reactor draws threats of its own.
        if self.fighters() < MIN_FIGHTERS || self.endgame.startup.is_some_and(|s| !s.stable(now)) {
            self.story_postpone(now);
            return;
        }
        let raids_on = self.story_raids_on(w);
        match kind {
            MajorKind::Raid if raids_on => {
                if self.raids.next.is_none() && super::raids::can_raid(self, w) {
                    self.raids.next = Some(super::raids::Pending::default());
                }
            }
            MajorKind::Raid => self.story_raid_failed(now),
            MajorKind::Event if self.story_events_on() => {}
            MajorKind::Event => match &mut self.story.next {
                Some(next) if raids_on => next.kind = MajorKind::Raid,
                _ => self.story_postpone(now),
            },
        }
    }
}
