//! Mental breaks (MINECOLONIES-PLAN.md, row MB1), after the colony sim's mental breaks.
//!
//! A colonist whose mood stays under its break threshold risks a break; the longer it stays under,
//! the likelier. Three tiers (minor / major / extreme) have their own threshold and mean time between
//! breaks, and each tier has its own break types. A break runs for a type-specific time, then ends
//! with a catharsis mood buff. During it the colonist ignores work orders (its task is dropped and
//! the dispatcher skips it) and others react: being insulted or attacked costs mood and opinion.
//!
//! The recreation breakdown ([`super::recreation::Breakdown`], the meter at 0) is one cause of the
//! same system: while it lasts it costs mood ([`super::recreation::mood_input`]), a break that starts
//! meanwhile has [`Cause::Recreation`], and the breakdown keeps its own meter-driven refusal and its
//! saved state. Prisoners break too ([`Camp::prisoner_mind`]): a break shortens the
//! prison's break-out timer (RC1).
//!
//! The leader: a colonist the player gives many orders in a short time while its mood is low grows
//! resentful; a murderous rage of a resentful colonist goes for the player ([`Target::Leader`]).
//!
//! Nothing here names an engine type: the engine reads [`view`] to draw a break (MB2).

use super::camp::{Camp, Colonist, block_of};
use super::jobs::REACH2;
use super::people::{CauseKind, EventKind, Trait};
use super::prison::{self, Prisoner};
use super::recreation::{roll, standable};
use super::{ColonistId, Face, Line, Pos, Vec3, World, dist2, nutrition};
use crate::line;
use serde::{Deserialize, Serialize};

/// Ticks in a game day, and in a game hour (the colony sim's durations are in hours; 1 hour = 1000 ticks).
pub const DAY: u64 = 24_000;
pub const HOUR: u64 = 1_000;
/// Ticks between two checks for a new break (and the resentment decay step).
pub const CHECK_EVERY: u64 = 150;
/// Ticks between two acts of a running break.
pub const ACT_EVERY: u64 = 20;
/// The rising risk stops growing after this many days under the threshold (a multiple of 1 + this).
pub const RISE_DAYS: f32 = 4.0;
/// Catharsis: the mood it gives (the colony sim +40 of 100 = 80 of Foundry's 200), how long, and how many stack.
pub const CATHARSIS: f32 = 80.0;
pub const CATHARSIS_FOR: u64 = 3 * DAY;
pub const CATHARSIS_STACK: usize = 5;
/// Each further stacked catharsis counts this much of the one before (colony-sim wiki: 0.75).
pub const CATHARSIS_FALLOFF: f32 = 0.75;
/// An insult costs the victim this much mood for [`INSULT_FOR`] (the colony sim: up to -33 over 10 stacked).
pub const INSULT_MOOD: i32 = -6;
pub const INSULT_FOR: u64 = DAY;
pub const INSULT_OPINION: i32 = -8;
/// Being attacked by a colonist.
pub const ATTACKED_MOOD: i32 = -12;
pub const ATTACKED_FOR: u64 = 2 * DAY;
pub const ATTACKED_OPINION: i32 = -25;
/// Damage per blow: berserk, a colonist's rage, a rage against the leader.
pub const BERSERK_DAMAGE: f32 = 2.0;
pub const RAGE_DAMAGE: f32 = 3.0;
pub const LEADER_DAMAGE: f32 = 3.0;
/// Reach for a punch (squared), and how far a colonist looks for someone to hit or insult.
pub const HIT_REACH2: f64 = REACH2;
pub const SEEK_RANGE: f64 = 24.0;
/// A rage against the leader ends when the leader is this far away.
pub const LEADER_FAR: f64 = 48.0;
/// Most blocks one tantrum breaks, and most fires one spree sets.
pub const TANTRUM_MAX: u32 = 12;
pub const FIRES_MAX: u32 = 8;

// ---------------------------------------------------------------- resentment

/// Orders inside this window count as "many in a short time".
pub const ORDER_WINDOW: u64 = 3_000;
/// Orders in the window before the colonist starts to resent them.
pub const ORDER_FREE: usize = 3;
/// Resentment per order beyond [`ORDER_FREE`] while mood is under [`RESENT_MOOD`].
pub const ORDER_RESENT: f32 = 12.0;
pub const RESENT_MOOD: i32 = 0;
pub const RESENT_MAX: f32 = 100.0;
/// Resentment lost per tick at neutral mood; better mood, recreation and sleep speed it up.
pub const RESENT_DECAY: f32 = 0.002;

/// The player gave the colonist an order (a direct order, a forced activity, a priority change).
pub fn after_order(m: &mut Mind, mood: i32, now: u64) {
    m.orders.retain(|t| now.saturating_sub(*t) < ORDER_WINDOW);
    m.orders.push(now);
    if m.orders.len() > ORDER_FREE && mood < RESENT_MOOD {
        m.resentment = (m.resentment + ORDER_RESENT).min(RESENT_MAX);
    }
}

/// Resentment after `dt` ticks: it fades faster with good mood, a full recreation meter and sleep.
pub fn decay(resentment: f32, dt: f32, mood: i32, recreation: f32, asleep: bool) -> f32 {
    let mut rate = RESENT_DECAY * (1.0 + mood.max(0) as f32 / 50.0);
    if recreation >= 60.0 {
        rate *= 1.5;
    }
    if asleep {
        rate *= 2.0;
    }
    (resentment - rate * dt).max(0.0)
}

// ---------------------------------------------------------------- tiers and risk

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Tier {
    Minor,
    Major,
    Extreme,
}

impl Tier {
    pub const ALL: [Tier; 3] = [Tier::Minor, Tier::Major, Tier::Extreme];

    /// The colony sim's mean time between breaks once under the tier's threshold, in days.
    pub fn mtb_days(self) -> f32 {
        match self {
            Tier::Minor => 4.0,
            Tier::Major => 0.8,
            Tier::Extreme => 0.5,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Tier::Minor => "minor",
            Tier::Major => "major",
            Tier::Extreme => "extreme",
        }
    }
}

/// The mood under which a colonist risks a minor, a major and an extreme break. The colony sim's 35% / 20% /
/// 5% (4/7 and 1/7 of the minor one) mapped on Foundry's -100..=100; the minor threshold is the
/// colonist's own ([`super::traits::break_threshold`]), kept between 1% and 50%.
pub fn thresholds(traits: &[Trait]) -> [i32; 3] {
    let minor = super::traits::break_threshold(traits).clamp(-98, 0);
    let span = (minor + 100) as f32;
    [minor, (-100.0 + span * 4.0 / 7.0).round() as i32, (-100.0 + span / 7.0).round() as i32]
}

/// The deepest tier the mood has reached.
pub fn tier_for(mood: i32, th: [i32; 3]) -> Option<Tier> {
    if mood <= th[2] {
        Some(Tier::Extreme)
    } else if mood <= th[1] {
        Some(Tier::Major)
    } else if mood <= th[0] {
        Some(Tier::Minor)
    } else {
        None
    }
}

/// The chance of a break of `tier` at one check, after `under` ticks under the threshold: an
/// exponential wait with the tier's mean, whose rate grows by one for each day under (up to
/// [`RISE_DAYS`]).
pub fn risk_per_check(tier: Tier, under: u64) -> f32 {
    let mean = tier.mtb_days() * DAY as f32;
    let rate = 1.0 + (under as f32 / DAY as f32).min(RISE_DAYS);
    1.0 - (-(CHECK_EVERY as f32) * rate / mean).exp()
}

/// A number 0..1 from a seed.
pub fn unit(seed: u64) -> f32 {
    (roll(seed) >> 40) as f32 / (1u64 << 24) as f32
}

// ---------------------------------------------------------------- break types

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BreakKind {
    // minor
    SadWander,
    FoodBinge,
    HideInRoom,
    InsultingSpree,
    // major
    Tantrum,
    DazedWander,
    Bender,
    TonicBinge,
    // extreme
    Berserk,
    RunWild,
    FireStarting,
    GiveUp,
    MurderousRage,
    Catatonic,
}

impl BreakKind {
    pub const ALL: [BreakKind; 14] = [
        BreakKind::SadWander,
        BreakKind::FoodBinge,
        BreakKind::HideInRoom,
        BreakKind::InsultingSpree,
        BreakKind::Tantrum,
        BreakKind::DazedWander,
        BreakKind::Bender,
        BreakKind::TonicBinge,
        BreakKind::Berserk,
        BreakKind::RunWild,
        BreakKind::FireStarting,
        BreakKind::GiveUp,
        BreakKind::MurderousRage,
        BreakKind::Catatonic,
    ];

    /// The tier it belongs to (hiding in the room is also a major break).
    pub fn tier(self) -> Tier {
        use BreakKind::*;
        match self {
            SadWander | FoodBinge | HideInRoom | InsultingSpree => Tier::Minor,
            Tantrum | DazedWander | Bender | TonicBinge => Tier::Major,
            Berserk | RunWild | FireStarting | GiveUp | MurderousRage | Catatonic => Tier::Extreme,
        }
    }

    /// The word the debug command and saves use.
    pub fn word(self) -> &'static str {
        use BreakKind::*;
        match self {
            SadWander => "sad_wander",
            FoodBinge => "food_binge",
            HideInRoom => "hide",
            InsultingSpree => "insult",
            Tantrum => "tantrum",
            DazedWander => "daze",
            Bender => "bender",
            TonicBinge => "tonic_binge",
            Berserk => "berserk",
            RunWild => "run_wild",
            FireStarting => "fire",
            GiveUp => "give_up",
            MurderousRage => "rage",
            Catatonic => "catatonic",
        }
    }

    pub fn parse(s: &str) -> Option<BreakKind> {
        let s = s.to_ascii_lowercase();
        BreakKind::ALL.into_iter().find(|k| k.word() == s)
    }

    /// The break's name for status lines and chat.
    pub fn line(self) -> Line {
        use BreakKind::*;
        match self {
            SadWander => line!("mind.foundry_settlements.break_sad_wander", "sad wander"),
            FoodBinge => line!("mind.foundry_settlements.break_food_binge", "food binge"),
            HideInRoom => line!("mind.foundry_settlements.break_hide", "hiding in the room"),
            InsultingSpree => line!("mind.foundry_settlements.break_insult", "insulting spree"),
            Tantrum => line!("mind.foundry_settlements.break_tantrum", "tantrum"),
            DazedWander => line!("mind.foundry_settlements.break_daze", "dazed wander"),
            Bender => line!("mind.foundry_settlements.break_bender", "bender"),
            TonicBinge => line!("mind.foundry_settlements.break_tonic_binge", "tonic binge"),
            Berserk => line!("mind.foundry_settlements.break_berserk", "berserk"),
            RunWild => line!("mind.foundry_settlements.break_run_wild", "running wild"),
            FireStarting => line!("mind.foundry_settlements.break_fire", "fire-starting spree"),
            GiveUp => line!("mind.foundry_settlements.break_give_up", "giving up and leaving"),
            MurderousRage => line!("mind.foundry_settlements.break_rage", "murderous rage"),
            Catatonic => line!("mind.foundry_settlements.break_catatonic", "catatonic"),
        }
    }

    /// The name the client's break visual goes by (MB2): one of none, sad, tantrum, berserk,
    /// fire_starting, catatonic, binge, hiding, insulting, leaving, rage.
    pub fn visual_name(self) -> &'static str {
        use BreakKind::*;
        match self {
            SadWander | DazedWander => "sad",
            FoodBinge | Bender | TonicBinge => "binge",
            HideInRoom => "hiding",
            InsultingSpree => "insulting",
            Tantrum => "tantrum",
            Berserk => "berserk",
            FireStarting => "fire_starting",
            Catatonic => "catatonic",
            RunWild | GiveUp => "leaving",
            MurderousRage => "rage",
        }
    }

    /// How long it lasts, in ticks (the colony sim's hours, 1000 ticks each), between `lo` and `hi`: the
    /// seed picks. Leaving breaks are over at once.
    pub fn duration(self, seed: u64) -> u64 {
        use BreakKind::*;
        let (lo, hi) = match self {
            SadWander | HideInRoom | Bender | Berserk => (16_000, 24_000),
            FoodBinge | InsultingSpree | TonicBinge => (10_000, 18_000),
            Tantrum => (3_200, 4_800),
            DazedWander => (28_000, 36_000),
            FireStarting => (2_400, 4_000),
            Catatonic => (40_000, 120_000),
            MurderousRage => (40_000, 40_000),
            RunWild | GiveUp => (1, 1),
        };
        lo + roll(seed) % (hi - lo + 1)
    }
}

/// What a colonist may break into right now.
#[derive(Clone, Copy, Debug, Default)]
pub struct PickCtx {
    /// Other colonists (not prisoners) that are loaded.
    pub others: usize,
    pub drinks: bool,
    /// It is drawn to tonics and there are some.
    pub tonics: bool,
    pub pyromaniac: bool,
    /// Colonists in the camp, and how many it needs before one leaves for good.
    pub colony: usize,
    pub min_leave: usize,
    /// Someone for a murderous rage to go for (a colonist, or the leader when resentful).
    pub rage_target: bool,
    /// A prisoner: only breaks it can have in a cell.
    pub prisoner: bool,
}

/// The break types a tier offers in this situation.
pub fn candidates(tier: Tier, ctx: &PickCtx) -> Vec<BreakKind> {
    use BreakKind::*;
    let free = !ctx.prisoner;
    let mut out = Vec::new();
    match tier {
        Tier::Minor => {
            out.extend([SadWander, HideInRoom]);
            if free {
                out.push(FoodBinge);
                if ctx.others >= 2 {
                    out.push(InsultingSpree);
                }
            }
        }
        Tier::Major => {
            out.extend([Tantrum, DazedWander, HideInRoom]);
            if free && ctx.drinks {
                out.push(Bender);
            }
            if free && ctx.tonics {
                out.push(TonicBinge);
            }
        }
        Tier::Extreme => {
            out.push(Catatonic);
            if ctx.others >= 1 || ctx.prisoner {
                out.push(Berserk);
            }
            if free {
                if ctx.pyromaniac {
                    out.push(FireStarting);
                }
                if ctx.rage_target {
                    out.push(MurderousRage);
                }
                if ctx.colony >= ctx.min_leave {
                    out.extend([RunWild, GiveUp]);
                }
            }
        }
    }
    out
}

pub fn pick(tier: Tier, ctx: &PickCtx, seed: u64) -> Option<BreakKind> {
    let c = candidates(tier, ctx);
    (!c.is_empty()).then(|| c[(roll(seed) % c.len() as u64) as usize])
}

/// Items that count as drinks for a bender.
pub const DRINKS: [&str; 3] = ["minecraft:honey_bottle", "minecraft:potion", "minecraft:milk_bucket"];

/// Plain blocks and objects a tantrum may break: lights, carpets, candles, pots and shelves.
/// Never part of a building, a zone or a workplace (the camp checks), and never one of Foundry's own.
pub fn tantrum_target(id: &str) -> bool {
    if id.starts_with("foundry_settlements:") {
        return false;
    }
    let p = super::short(id);
    p.ends_with("_carpet")
        || p.ends_with("candle")
        || p.starts_with("potted_")
        || p.ends_with("torch")
        || p.ends_with("lantern")
        || matches!(p, "flower_pot" | "bookshelf" | "chiseled_bookshelf" | "decorated_pot")
}

/// Whom a murderous rage goes for: the leader once the colonist's resentment passes the threshold
/// (and the leader is around), otherwise one of the other colonists.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Target {
    Colonist(u32),
    Leader,
}

pub fn rage_target(resentment: f32, threshold: f32, leader_present: bool, others: &[u32], seed: u64) -> Option<Target> {
    if leader_present && resentment > threshold {
        Some(Target::Leader)
    } else if !others.is_empty() {
        Some(Target::Colonist(others[(roll(seed) % others.len() as u64) as usize]))
    } else {
        None
    }
}

/// How a prisoner's break moves its break-out timer: a minor one costs a tenth, a major one 30%, an
/// extreme one sets it off at once.
pub fn prisoner_break_in(break_in: f32, tier: Tier) -> f32 {
    match tier {
        Tier::Minor => break_in * 0.9,
        Tier::Major => break_in * 0.7,
        Tier::Extreme => 0.0,
    }
}

// ---------------------------------------------------------------- state

/// Why a break began.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Cause {
    Mood,
    /// The recreation meter ran out ([`super::recreation::Breakdown`]).
    Recreation,
    /// The `/foundry break` command.
    Debug,
    /// The pull or the lack of a tonic.
    Tonics,
}

/// A break under way.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ActiveBreak {
    pub kind: BreakKind,
    pub tier: Tier,
    pub cause: Cause,
    pub started: u64,
    pub until: u64,
    #[serde(default)]
    pub target: Option<Target>,
    /// What the break did so far (blocks broken, fires set, acts made).
    #[serde(default)]
    pub acts: u32,
    #[serde(default)]
    pub next: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum BuffKind {
    Catharsis,
    Insulted,
    Attacked,
    /// Thanks for decor the player gave a bedroom (RM4).
    Decor,
}

/// A timed mood change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Buff {
    pub kind: BuffKind,
    pub amount: i32,
    pub until: u64,
}

/// A colonist's mind: the break under way, how long mood has been under the threshold, timed mood
/// buffs and its resentment of the leader.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Mind {
    #[serde(default)]
    pub active: Option<ActiveBreak>,
    #[serde(default)]
    pub under_since: Option<u64>,
    #[serde(default)]
    pub last_check: u64,
    #[serde(default)]
    pub buffs: Vec<Buff>,
    #[serde(default)]
    pub resentment: f32,
    /// When the leader's recent orders came.
    #[serde(default)]
    pub orders: Vec<u64>,
}

/// The mood of `n` stacked catharses: each a little less than the one before (80, 60, 45, ...; colony-sim wiki stack factor 0.75).
pub fn catharsis_total(n: usize) -> i32 {
    (0..n.min(CATHARSIS_STACK)).map(|k| CATHARSIS * CATHARSIS_FALLOFF.powi(k as i32)).sum::<f32>().round() as i32
}

impl Mind {
    /// What the buffs add to mood now.
    pub fn mood_effect(&self, now: u64) -> i32 {
        let cath = self.buffs.iter().filter(|b| b.kind == BuffKind::Catharsis && b.until > now).count();
        let rest: i32 = self.buffs.iter().filter(|b| b.kind != BuffKind::Catharsis && b.until > now).map(|b| b.amount).sum();
        catharsis_total(cath) + rest
    }

    pub fn add_buff(&mut self, kind: BuffKind, amount: i32, now: u64, span: u64) {
        self.buffs.retain(|b| b.until > now);
        self.buffs.push(Buff { kind, amount, until: now + span });
        // Insults stack to ten like the colony sim's; the oldest of a kind falls off.
        let same = self.buffs.iter().filter(|b| b.kind == kind).count();
        let cap = if kind == BuffKind::Insulted { 10 } else { CATHARSIS_STACK * 2 };
        if same > cap {
            if let Some(p) = self.buffs.iter().position(|b| b.kind == kind) {
                self.buffs.remove(p);
            }
        }
    }
}

/// The rules, per camp (saved with it).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MindRules {
    /// A murderous rage goes for the leader above this resentment (0..=100).
    pub resentment_threshold: f32,
    /// Fewest colonists for one to give up or run wild (the colony sim: never with 7 or fewer; Foundry's
    /// camps are smaller).
    pub min_leave: usize,
}

impl Default for MindRules {
    fn default() -> Self {
        MindRules { resentment_threshold: 60.0, min_leave: 4 }
    }
}

/// What a client draws: the colonist's break (MB2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BreakView {
    pub kind: BreakKind,
    pub tier: Tier,
    /// A rage that goes for the leader.
    pub leader: bool,
}

/// The break the colonist is in, if any.
pub fn view(c: &Colonist) -> Option<BreakView> {
    c.mind.active.as_ref().map(|a| BreakView { kind: a.kind, tier: a.tier, leader: a.target == Some(Target::Leader) })
}

/// The visual name of the colonist's break, `none` when it is not in one.
pub fn visual_name(c: &Colonist) -> &'static str {
    c.mind.active.as_ref().map_or("none", |a| a.kind.visual_name())
}

/// The status line of a colonist in a break.
pub fn status_line(kind: BreakKind) -> Line {
    line!("status.foundry_settlements.mental_break", "Mental break: %s", kind.line())
}

// ---------------------------------------------------------------- the camp

fn seed_of(now: u64, id: ColonistId, salt: u64) -> u64 {
    now ^ (u64::from(id.0) << 32) ^ salt.wrapping_mul(0x9E37_79B9)
}

impl Camp {
    /// The leader (or a member) gave colonist `id` an order: orders in a short time breed resentment
    /// in a colonist that is in a bad mood.
    pub fn note_order(&mut self, id: ColonistId, now: u64) {
        if let Some(i) = self.index(id) {
            let mood = self.colonists[i].mood;
            after_order(&mut self.colonists[i].mind, mood, now);
        }
    }

    pub(crate) fn mind_ctx(&self, i: usize, w: &dyn World) -> PickCtx {
        let me = self.colonists[i].id;
        let others = self.others_loaded(me, w);
        let drinks = self.rt.stockpiles.iter().any(|p| w.container(*p).is_some_and(|c| DRINKS.iter().any(|d| c.get(*d).copied().unwrap_or(0) > 0)));
        PickCtx {
            others: others.len(),
            drinks,
            tonics: self.tonics_tempt(i, w.time()),
            pyromaniac: self.colonists[i].has(Trait::Pyromaniac),
            colony: self.colonists.iter().filter(|c| c.prisoner.is_none()).count(),
            min_leave: self.mind_rules.min_leave,
            rage_target: !others.is_empty() || (self.colonists[i].mind.resentment > self.mind_rules.resentment_threshold && w.leader_pos(self.owner).is_some()),
            prisoner: false,
        }
    }

    /// Other colonists (not prisoners, not breaking out) that are loaded.
    fn others_loaded(&self, me: ColonistId, w: &dyn World) -> Vec<u32> {
        self.colonists.iter().filter(|c| c.id != me && c.prisoner.is_none() && c.leaving.is_none() && w.colonist_pos(c.id).is_some()).map(|c| c.id.0).collect()
    }

    fn nearest_other(&self, me: ColonistId, pos: Vec3, w: &dyn World) -> Option<ColonistId> {
        self.colonists
            .iter()
            .filter(|c| c.id != me && c.prisoner.is_none() && c.leaving.is_none())
            .filter_map(|c| w.colonist_pos(c.id).map(|p| (c.id, dist2(pos, block_of(p)))))
            .filter(|(_, d)| *d <= SEEK_RANGE * SEEK_RANGE)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(id, _)| id)
    }

    /// Mind's part of a colonist's tick: the check for a new break, or the running one. True while
    /// the colonist is in a break (the rest of its tick, work and needs, is skipped).
    pub(crate) fn mind_step(&mut self, i: usize, w: &mut dyn World, pos: Vec3, now: u64) -> bool {
        if self.colonists[i].prisoner.is_some() {
            return false;
        }
        if self.colonists[i].mind.active.is_some() {
            self.mind_act(i, w, pos, now);
            return true;
        }
        let c = &mut self.colonists[i];
        if now >= c.mind.last_check && now < c.mind.last_check + CHECK_EVERY {
            return false;
        }
        c.mind.last_check = now;
        c.mind.buffs.retain(|b| b.until > now);
        c.mind.orders.retain(|t| now.saturating_sub(*t) < ORDER_WINDOW);
        c.mind.resentment = decay(c.mind.resentment, CHECK_EVERY as f32, c.mood, c.recreation.level, c.asleep);
        if c.asleep || c.sick {
            return false;
        }
        let Some(deepest) = tier_for(c.mood, thresholds(&c.traits)) else {
            c.mind.under_since = None;
            return false;
        };
        let since = *c.mind.under_since.get_or_insert(now);
        let under = now.saturating_sub(since);
        let id = c.id;
        let ctx = self.mind_ctx(i, w);
        for tier in Tier::ALL.into_iter().rev().filter(|t| *t <= deepest) {
            if unit(seed_of(now, id, tier as u64 + 1)) < risk_per_check(tier, under) {
                if let Some(kind) = pick(tier, &ctx, seed_of(now, id, 17 + tier as u64)) {
                    let cause = if self.colonists[i].recreation.breakdown.is_some() { Cause::Recreation } else { Cause::Mood };
                    return self.start_break(i, w, kind, tier, None, cause, now);
                }
            }
        }
        false
    }

    /// Starts a break (a forced one too: `target` for a rage). False when it can't (a rage with
    /// nobody to go for).
    pub fn start_break(&mut self, i: usize, w: &mut dyn World, kind: BreakKind, tier: Tier, target: Option<Target>, cause: Cause, now: u64) -> bool {
        // Out with a caravan there is nobody here to break, and a walk-out would leave them behind.
        if self.colonist_away_on_caravan(i) {
            return false;
        }
        let id = self.colonists[i].id;
        let mut target = target;
        if kind == BreakKind::MurderousRage && target.is_none() {
            let others = self.others_loaded(id, w);
            let c = &self.colonists[i];
            target = rage_target(c.mind.resentment, self.mind_rules.resentment_threshold, w.leader_pos(self.owner).is_some(), &others, seed_of(now, id, 91));
            if target.is_none() {
                return false;
            }
        }
        self.abort(i);
        w.stop(id);
        let span = kind.duration(seed_of(now, id, 5));
        let name = self.colonists[i].name.clone();
        let c = &mut self.colonists[i];
        c.inspiration = None;
        c.mind.active = Some(ActiveBreak { kind, tier, cause, started: now, until: now + span, target, acts: 0, next: now });
        c.status = status_line(kind);
        c.memory.record(now, EventKind::Broke { what: kind.word().to_owned() });
        self.rt.jail.notes.push(line!("message.foundry_settlements.break_start", "%s has a mental break: %s.", name.clone(), kind.line()));
        match kind {
            BreakKind::RunWild | BreakKind::GiveUp => self.rt.walkouts.push((id, kind)),
            BreakKind::MurderousRage if target == Some(Target::Leader) => {
                self.rt.jail.notes.push(line!("message.foundry_settlements.rage_leader_warning", "Watch out! %s has snapped and is coming for you!", name));
            }
            _ => {}
        }
        true
    }

    /// Ends colonist `i`'s break: it calms down and a catharsis lifts its mood.
    pub fn end_break(&mut self, i: usize, w: &mut dyn World, now: u64) {
        let id = self.colonists[i].id;
        let name = self.colonists[i].name.clone();
        let c = &mut self.colonists[i];
        let Some(a) = c.mind.active.take() else { return };
        c.mind.under_since = None;
        c.mind.add_buff(BuffKind::Catharsis, 0, now, CATHARSIS_FOR);
        c.status = super::camp::idle();
        w.stop(id);
        self.rt.jail.notes.push(line!("message.foundry_settlements.break_end", "%s has calmed down after the %s.", name, a.kind.line()));
    }

    /// Those who gave up or ran wild leave the camp (after the tick, so the roster is not changed
    /// under the loop).
    pub(crate) fn mind_walkouts(&mut self, w: &mut dyn World) {
        for (id, kind) in std::mem::take(&mut self.rt.walkouts) {
            let Some(i) = self.index(id) else { continue };
            let name = self.colonists[i].name.clone();
            let now = w.time();
            self.leave_goods(i, w);
            w.dismiss(id);
            self.remove(id);
            // B-4: the others mourn one who left (friends grieve, rivals rejoice).
            self.on_colonist_lost(id, &name, now);
            self.rt.last_pos.remove(&id);
            if kind == BreakKind::RunWild {
                self.rt.jail.notes.push(line!("message.foundry_settlements.ran_wild", "%s ran off into the wild and is gone.", name));
            } else {
                self.rt.jail.notes.push(line!("message.foundry_settlements.gave_up", "%s gave up and left the camp.", name));
            }
        }
    }

    /// Others react: a mood penalty for the victim and its opinion of the attacker falls.
    fn mind_hurt(&mut self, victim: ColonistId, by: ColonistId, kind: BuffKind, mood: i32, span: u64, opinion: i32, now: u64) {
        let Some(vi) = self.index(victim) else { return };
        let v = &mut self.colonists[vi];
        v.mind.add_buff(kind, mood, now, span);
        v.bonds.adjust_colonist(by.0, opinion);
        let why = if kind == BuffKind::Attacked { CauseKind::Attacked } else { CauseKind::Insulted };
        v.bonds.note(by.0, why, now);
        if kind == BuffKind::Attacked {
            let by_name = self.colonists.iter().find(|c| c.id == by).map(|c| c.name.clone()).unwrap_or_default();
            self.colonists[vi].memory.record(now, EventKind::Attacked { by: by_name });
        }
    }

    fn wander(&mut self, i: usize, w: &mut dyn World, now: u64, acts: u32) {
        if acts % 10 != 0 {
            return;
        }
        let id = self.colonists[i].id;
        let r = self.radius.clamp(4, 12);
        let s = roll(seed_of(now, id, 31));
        let dx = (s % (2 * r as u64 + 1)) as i32 - r;
        let dz = ((s >> 20) % (2 * r as u64 + 1)) as i32 - r;
        super::infest::civil_walk(self, i, w, [self.center[0] + dx, self.center[1], self.center[2] + dz], 0.5);
    }

    /// One act of the running break (every [`ACT_EVERY`] ticks).
    fn mind_act(&mut self, i: usize, w: &mut dyn World, pos: Vec3, now: u64) {
        let Some(mut a) = self.colonists[i].mind.active.clone() else { return };
        let id = self.colonists[i].id;
        let status = status_line(a.kind);
        if self.colonists[i].status != status {
            self.colonists[i].status = status;
        }
        if self.colonists[i].task.is_some() {
            self.abort(i);
        }
        if now >= a.until || matches!(a.kind, BreakKind::RunWild | BreakKind::GiveUp) {
            if now >= a.until {
                self.end_break(i, w, now);
            }
            return;
        }
        if now < a.next {
            return;
        }
        a.next = now + ACT_EVERY;
        a.acts += 1;
        let here = block_of(pos);
        let mut end = false;
        match a.kind {
            BreakKind::SadWander | BreakKind::DazedWander => self.wander(i, w, now, a.acts),
            BreakKind::HideInRoom => {
                let room = self.colonists[i].bed.unwrap_or(self.center);
                if dist2(pos, room) > 9.0 && a.acts % 5 == 1 {
                    super::infest::civil_walk(self, i, w, room, 0.6);
                }
            }
            BreakKind::Catatonic => {
                if a.acts % 5 == 1 {
                    w.stop(id);
                }
            }
            BreakKind::FoodBinge => self.binge(i, w, pos, false),
            BreakKind::Bender => self.binge(i, w, pos, true),
            BreakKind::TonicBinge => self.tonic_binge(i, w, pos, now),
            BreakKind::InsultingSpree => {
                let tid = a.target.and_then(|t| if let Target::Colonist(t) = t { Some(ColonistId(t)) } else { None }).filter(|t| self.index(*t).is_some());
                let tid = tid.or_else(|| self.nearest_other(id, pos, w));
                a.target = tid.map(|t| Target::Colonist(t.0));
                if let Some(t) = tid {
                    if let Some(tp) = w.colonist_pos(t) {
                        let tb = block_of(tp);
                        if dist2(pos, tb) > 9.0 {
                            super::infest::civil_walk(self, i, w, tb, 0.7);
                        } else if a.acts % 15 == 0 {
                            self.mind_hurt(t, id, BuffKind::Insulted, INSULT_MOOD, INSULT_FOR, INSULT_OPINION, now);
                        }
                    }
                }
            }
            BreakKind::Tantrum => {
                if a.acts % 3 == 0 && a.acts / 3 <= TANTRUM_MAX {
                    if !self.tantrum_hit(i, w, pos, here) {
                        self.mischief(i, w, pos, now);
                    }
                } else if a.acts % 10 == 0 {
                    self.wander(i, w, now, 0);
                }
            }
            BreakKind::FireStarting => {
                if a.acts % 4 == 0 && a.acts / 4 <= FIRES_MAX {
                    let spot = super::recreation::ring(here, 2).into_iter().chain(super::recreation::ring(here, 3)).find(|p| standable(w, *p) && !self.protected(*p) && Some(*p) != self.hall);
                    if let Some(p) = spot {
                        let _ = w.ignite(id, p);
                    }
                }
                if a.acts % 10 == 5 {
                    self.wander(i, w, now, 0);
                }
            }
            BreakKind::Berserk => {
                if let Some(t) = self.nearest_other(id, pos, w) {
                    self.melee(i, w, pos, t, BERSERK_DAMAGE, now);
                } else if a.acts % 10 == 0 {
                    self.wander(i, w, now, 0);
                }
            }
            BreakKind::MurderousRage => match a.target {
                Some(Target::Colonist(t)) => {
                    let t = ColonistId(t);
                    let downed = w.health(t).is_none_or(|(h, m)| prison::is_downed(h, m) || h <= 0.0);
                    if self.index(t).is_none() || downed {
                        end = true;
                    } else {
                        self.melee(i, w, pos, t, RAGE_DAMAGE, now);
                    }
                }
                Some(Target::Leader) => end = self.rage_at_leader(i, w, pos),
                None => end = true,
            },
            BreakKind::RunWild | BreakKind::GiveUp => {}
        }
        // A colonist beaten down (a third of its health) stops fighting.
        if matches!(a.kind, BreakKind::MurderousRage | BreakKind::Berserk) && w.health(id).is_some_and(|(h, m)| prison::is_downed(h, m)) {
            end = true;
        }
        if end {
            self.end_break(i, w, now);
        } else if let Some(c) = self.colonists.get_mut(i) {
            c.mind.active = Some(a);
        }
    }

    /// Walks to a colonist and hits it once in reach; the victim and its friends hold it against it.
    fn melee(&mut self, i: usize, w: &mut dyn World, pos: Vec3, target: ColonistId, damage: f32, now: u64) -> bool {
        let id = self.colonists[i].id;
        let Some(tp) = w.colonist_pos(target) else { return true };
        let tb = block_of(tp);
        if dist2(pos, tb) > HIT_REACH2 {
            super::infest::civil_walk(self, i, w, tb, 0.9);
            return false;
        }
        let Some(damage) = super::unarmed::live().strike(&self.colonists[i].body, damage) else { return false };
        if w.strike(id, target, damage) {
            self.mind_hurt(target, id, BuffKind::Attacked, ATTACKED_MOOD, ATTACKED_FOR, ATTACKED_OPINION, now);
        }
        false
    }

    /// A rage against the leader: chase, and hit under vanilla rules (no damage on peaceful). True
    /// when it ends: the leader is gone or far away.
    fn rage_at_leader(&mut self, i: usize, w: &mut dyn World, pos: Vec3) -> bool {
        let id = self.colonists[i].id;
        let Some(lp) = w.leader_pos(self.owner) else { return true };
        let lb = block_of(lp);
        if dist2(pos, lb) > LEADER_FAR * LEADER_FAR {
            return true;
        }
        if dist2(pos, lb) > HIT_REACH2 {
            super::infest::civil_walk(self, i, w, lb, 1.0);
        } else if !w.peaceful()
            && let Some(damage) = super::unarmed::live().strike(&self.colonists[i].body, LEADER_DAMAGE)
        {
            let _ = w.hit_player(id, self.owner, damage);
        }
        false
    }

    /// A tantrum breaks one plain object in reach; false when there is none.
    fn tantrum_hit(&mut self, i: usize, w: &mut dyn World, pos: Vec3, here: Pos) -> bool {
        let id = self.colonists[i].id;
        for dy in -1..=1 {
            for dx in -2..=2 {
                for dz in -2..=2 {
                    let p = [here[0] + dx, here[1] + dy, here[2] + dz];
                    if dist2(pos, p) > REACH2 || self.protected(p) || Some(p) == self.hall {
                        continue;
                    }
                    if w.block_id(p).is_some_and(|b| tantrum_target(&b)) && w.harvest(id, p).is_ok() {
                        return true;
                    }
                }
            }
        }
        false
    }

    /// Eating (or drinking) what the stockpile has, whatever the hunger: fetches one, then takes it.
    fn binge(&mut self, i: usize, w: &mut dyn World, pos: Vec3, drinks: bool) {
        let id = self.colonists[i].id;
        let wanted = |k: &str| if drinks { DRINKS.contains(&k) } else { nutrition(k).is_some() };
        if let Some(item) = w.cargo(id).keys().find(|k| wanted(k)).cloned() {
            if drinks {
                let _ = w.consume(id, &item);
            } else if let Ok(n) = w.eat(id, &item) {
                let c = &mut self.colonists[i];
                c.hunger = (c.hunger + n as f32 * 5.0).min(super::camp::FULL);
            }
            return;
        }
        let src = self.rt.stockpiles.iter().find_map(|&p| {
            let have = w.container(p)?;
            have.keys().find(|k| wanted(k) && self.seed_spare(&*w, k) > 0).map(|k| (p, k.clone()))
        });
        if let Some((p, item)) = src {
            if dist2(pos, p) > REACH2 {
                super::infest::civil_walk(self, i, w, p, 0.7);
            } else {
                let _ = w.take(id, p, Face::Up, &item, 1);
            }
        }
    }

    /// A prisoner's mind (jail pass): the check for a break from its mood and, when one starts, what
    /// it does to the break-out timer; a running break ends after its time. Prisoners stay in the cell.
    pub(crate) fn prisoner_mind(&mut self, i: usize, p: &mut Prisoner, now: u64) {
        let c = &mut self.colonists[i];
        c.mind.buffs.retain(|b| b.until > now);
        if let Some(a) = &c.mind.active {
            if now >= a.until {
                c.mind.active = None;
                c.mind.under_since = None;
                c.status = super::camp::idle();
            } else {
                c.status = status_line(a.kind);
            }
            return;
        }
        if now >= c.mind.last_check && now < c.mind.last_check + CHECK_EVERY {
            return;
        }
        c.mind.last_check = now;
        let Some(deepest) = tier_for(c.mood, thresholds(&c.traits)) else {
            c.mind.under_since = None;
            return;
        };
        let since = *c.mind.under_since.get_or_insert(now);
        let under = now.saturating_sub(since);
        let id = c.id;
        let ctx = PickCtx { others: 1, prisoner: true, colony: 0, min_leave: usize::MAX, ..PickCtx::default() };
        for tier in Tier::ALL.into_iter().rev().filter(|t| *t <= deepest) {
            if unit(seed_of(now, id, tier as u64 + 1)) < risk_per_check(tier, under) {
                if let Some(kind) = pick(tier, &ctx, seed_of(now, id, 17 + tier as u64)) {
                    self.begin_prisoner_break(i, p, kind, tier, Cause::Mood, now);
                    return;
                }
            }
        }
    }

    /// A prisoner breaks (by mood, or forced): the break-out timer shortens.
    pub(crate) fn begin_prisoner_break(&mut self, i: usize, p: &mut Prisoner, kind: BreakKind, tier: Tier, cause: Cause, now: u64) {
        let id = self.colonists[i].id;
        let span = kind.duration(seed_of(now, id, 5));
        let name = self.colonists[i].name.clone();
        let c = &mut self.colonists[i];
        c.mind.active = Some(ActiveBreak { kind, tier, cause, started: now, until: now + span, target: None, acts: 0, next: now });
        c.status = status_line(kind);
        p.break_in = prisoner_break_in(p.break_in, tier);
        self.rt.jail.notes.push(line!("message.foundry_settlements.break_start", "%s has a mental break: %s.", name, kind.line()));
    }
}
