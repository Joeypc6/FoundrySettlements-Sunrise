//! Personality traits after the colony sim's (the colony-sim wiki/wiki/Traits): spectrums of which a colonist has
//! one degree (natural mood, nerves, industriousness, speed, beauty, neurotic) and single traits, with
//! their numbers scaled to Foundry's mood (-100..100) and opinions (-100..100).
//!
//! Left out because Foundry has nothing for them to act on: psychic sensitivity, prosthetics,
//! cannibalism, sexuality, gender-hostile traits, ranged-aim traits, disease immunity
//! and the DLC-only traits.

use super::people::Trait;
use super::Line;

/// A trait's place in a spectrum: the group and its degree (higher is the "good" end).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spectrum {
    NaturalMood,
    Nerves,
    Industriousness,
    Speed,
    Beauty,
    Neurotic,
    Tonics,
}

/// What a trait is: its lang key and English name, a one-line effect, its spectrum, how common it is
/// and what it can't come with.
pub struct Info {
    /// The name's lang key, `trait.foundry_settlements.<id>`.
    pub key: &'static str,
    /// The effect line's lang key, `trait_desc.foundry_settlements.<id>`.
    pub desc_key: &'static str,
    pub name: &'static str,
    pub desc: &'static str,
    pub spectrum: Option<Spectrum>,
    pub commonality: f32,
    pub conflicts: &'static [Trait],
}

macro_rules! info {
    ($k:literal, $name:literal, $desc:literal, $spectrum:expr, $commonality:expr, $conflicts:expr) => {
        Info {
            key: concat!("trait.foundry_settlements.", $k),
            desc_key: concat!("trait_desc.foundry_settlements.", $k),
            name: $name,
            desc: $desc,
            spectrum: $spectrum,
            commonality: $commonality,
            conflicts: $conflicts,
        }
    };
}

use Spectrum as S;
use Trait as T;

impl Trait {
    /// Every trait a new colonist can get (the first eight variants are old saves' names, see `canonical`).
    pub const PICKABLE: [Trait; 49] = [
        T::Sanguine, T::Optimist, T::Pessimist, T::Depressive,
        T::IronWilled, T::Steadfast, T::Nervous, T::Volatile,
        T::Industrious, T::HardWorker, T::Lazy, T::Slothful,
        T::Jogger, T::FastWalker, T::Slowpoke,
        T::Beautiful, T::Pretty, T::Ugly, T::StaggeringlyUgly,
        T::Neurotic, T::VeryNeurotic,
        T::NightOwl, T::Undergrounder, T::Gourmand, T::Ascetic, T::Greedy, T::Jealous, T::Pyromaniac,
        T::Bloodlust, T::Psychopath, T::Kind, T::Abrasive, T::AnnoyingVoice, T::CreepyBreathing, T::Recluse,
        T::Nimble, T::Brawler, T::Tough, T::Wimp, T::Delicate, T::TooSmart, T::FastLearner, T::SlowLearner,
        T::QuickSleeper, T::TorturedArtist, T::GreatMemory,
        T::Abstainer, T::TonicCurious, T::TonicCraver,
    ];

    /// Old saves' traits as the trait that replaced them.
    pub fn canonical(self) -> Trait {
        match self {
            T::Diligent => T::HardWorker,
            T::Easygoing => T::QuickSleeper,
            T::BigEater => T::Gourmand,
            T::Brave => T::Brawler,
            T::Timid => T::Wimp,
            T::Friendly => T::Kind,
            T::Prickly => T::Abrasive,
            T::Quick => T::FastLearner,
            t => t,
        }
    }

    pub fn info(self) -> Info {
        match self.canonical() {
            T::Sanguine => info!("sanguine", "Sanguine", "Always in high spirits (+12 mood).", Some(S::NaturalMood), 0.5, &[]),
            T::Optimist => info!("optimist", "Optimist", "Looks on the bright side (+6 mood).", Some(S::NaturalMood), 1.0, &[]),
            T::Pessimist => info!("pessimist", "Pessimist", "Expects the worst (-6 mood).", Some(S::NaturalMood), 1.0, &[]),
            T::Depressive => info!("depressive", "Depressive", "Gloomy at the best of times (-12 mood).", Some(S::NaturalMood), 0.5, &[]),
            T::IronWilled => info!("iron_willed", "Iron-willed", "Breaks down only when truly miserable (break threshold -18).", Some(S::Nerves), 0.5, &[T::TooSmart]),
            T::Steadfast => info!("steadfast", "Steadfast", "Hard to shake (break threshold -9).", Some(S::Nerves), 1.0, &[T::TooSmart]),
            T::Nervous => info!("nervous", "Nervous", "Cracks under pressure (break threshold +8).", Some(S::Nerves), 1.0, &[T::TooSmart]),
            T::Volatile => info!("volatile", "Volatile", "Snaps easily (break threshold +15).", Some(S::Nerves), 0.5, &[T::TooSmart]),
            T::Industrious => info!("industrious", "Industrious", "Works 35% faster; dislikes the lazy.", Some(S::Industriousness), 0.5, &[]),
            T::HardWorker => info!("hard_worker", "Hard Worker", "Works 20% faster; dislikes the lazy.", Some(S::Industriousness), 1.0, &[]),
            T::Lazy => info!("lazy", "Lazy", "Works 20% slower.", Some(S::Industriousness), 1.0, &[]),
            T::Slothful => info!("slothful", "Slothful", "Works 35% slower.", Some(S::Industriousness), 0.5, &[]),
            T::Jogger => info!("jogger", "Jogger", "Moves 25% faster.", Some(S::Speed), 0.5, &[]),
            T::FastWalker => info!("fast_walker", "Fast Walker", "Moves 12% faster.", Some(S::Speed), 1.0, &[]),
            T::Slowpoke => info!("slowpoke", "Slowpoke", "Moves 12% slower.", Some(S::Speed), 1.0, &[]),
            T::Beautiful => info!("beautiful", "Beautiful", "Others warm to them quickly (+2 beauty).", Some(S::Beauty), 0.5, &[]),
            T::Pretty => info!("pretty", "Pretty", "Others warm to them (+1 beauty).", Some(S::Beauty), 1.0, &[]),
            T::Ugly => info!("ugly", "Ugly", "Others cool to them (-1 beauty).", Some(S::Beauty), 1.0, &[]),
            T::StaggeringlyUgly => info!("staggeringly_ugly", "Staggeringly Ugly", "Others cool to them quickly (-2 beauty).", Some(S::Beauty), 0.5, &[]),
            T::Neurotic => info!("neurotic", "Neurotic", "Works 20% faster from worry; break threshold +8.", Some(S::Neurotic), 1.0, &[]),
            T::VeryNeurotic => info!("very_neurotic", "Very Neurotic", "Works 40% faster from worry; break threshold +14.", Some(S::Neurotic), 0.5, &[]),
            T::NightOwl => info!("night_owl", "Night Owl", "Sleeps by day and works by night (+8 mood awake at night, -5 awake by day).", None, 1.3, &[]),
            T::Undergrounder => info!("undergrounder", "Undergrounder", "Happy under a roof (+3), uneasy under the open sky (-3).", None, 0.2, &[]),
            T::Gourmand => info!("gourmand", "Gourmand", "Gets hungry 50% faster.", None, 1.0, &[T::Ascetic]),
            T::Ascetic => info!("ascetic", "Ascetic", "Content without a bed of their own (+3 mood).", None, 0.7, &[T::Greedy, T::Gourmand, T::Jealous]),
            T::Greedy => info!("greedy", "Greedy", "Unhappy without a bed of their own (-8 mood).", None, 1.0, &[T::Ascetic, T::Jealous]),
            T::Jealous => info!("jealous", "Jealous", "Unhappy when others have beds and they don't (-8 mood).", None, 1.0, &[T::Ascetic, T::Greedy]),
            T::Pyromaniac => info!("pyromaniac", "Pyromaniac", "Sets fires when they break down.", None, 0.8, &[]),
            T::Bloodlust => info!("bloodlust", "Bloodlust", "Enjoys a fight (+12 mood for 4 days after one); never flees; quarrels four times as often.", None, 0.8, &[T::Wimp]),
            T::Psychopath => info!("psychopath", "Psychopath", "Feels nothing for others: friendships don't touch their mood.", None, 1.0, &[T::Kind]),
            T::Kind => info!("kind", "Kind", "Says kind words: others think better of them; never insults.", None, 2.0, &[T::Abrasive, T::Psychopath]),
            T::Abrasive => info!("abrasive", "Abrasive", "Insults people 2.3 times as often.", None, 1.0, &[T::Kind]),
            T::AnnoyingVoice => info!("annoying_voice", "Annoying Voice", "Others slowly sour on them.", None, 0.5, &[]),
            T::CreepyBreathing => info!("creepy_breathing", "Creepy Breathing", "Others slowly sour on them.", None, 0.5, &[]),
            T::Recluse => info!("recluse", "Recluse", "Likes a small camp (+12 alone, -8 with sixteen or more).", None, 0.5, &[]),
            T::Nimble => info!("nimble", "Nimble", "Dodges one hit in seven.", None, 1.0, &[]),
            T::Brawler => info!("brawler", "Brawler", "Stands and fights instead of fleeing.", None, 1.0, &[T::Wimp]),
            T::Tough => info!("tough", "Tough", "Takes half damage.", None, 1.1, &[T::Delicate]),
            T::Wimp => info!("wimp", "Wimp", "Flees from danger sooner.", None, 1.0, &[T::Brawler, T::Bloodlust]),
            T::Delicate => info!("delicate", "Delicate", "Takes 15% more damage.", None, 1.0, &[T::Tough]),
            T::TooSmart => info!("too_smart", "Too Smart", "Learns 75% faster; break threshold +12.", None, 1.0, &[T::IronWilled, T::Steadfast, T::Nervous, T::Volatile, T::SlowLearner]),
            T::FastLearner => info!("fast_learner", "Fast Learner", "Learns 75% faster.", None, 1.0, &[T::SlowLearner]),
            T::SlowLearner => info!("slow_learner", "Slow Learner", "Learns 75% slower.", None, 1.0, &[T::FastLearner, T::TooSmart]),
            T::QuickSleeper => info!("quick_sleeper", "Quick Sleeper", "Rests 50% faster.", None, 1.1, &[]),
            T::TorturedArtist => info!("tortured_artist", "Tortured Artist", "Always a little troubled (-8 mood).", None, 0.6, &[]),
            T::GreatMemory => info!("great_memory", "Great Memory", "Unpractised skills fade half as fast.", None, 1.0, &[]),
            T::Abstainer => info!("abstainer", "Abstainer", "Touches nothing but medicine, whatever the tonic policy says.", Some(S::Tonics), 0.8, &[]),
            T::TonicCurious => info!("tonic_curious", "Tonic-curious", "Reaches for a drink sooner and now and then goes on a binge.", Some(S::Tonics), 0.5, &[]),
            T::TonicCraver => info!("tonic_craver", "Tonic Craver", "Often goes on a binge and becomes dependent twice as easily.", Some(S::Tonics), 0.25, &[]),
            // `canonical` never gives an old name.
            _ => info!("unknown", "?", "", None, 0.0, &[]),
        }
    }

    pub fn name(self) -> &'static str {
        self.info().name
    }

    pub fn name_line(self) -> Line {
        let i = self.info();
        Line::new(i.key, i.name)
    }

    pub fn desc_line(self) -> Line {
        let i = self.info();
        Line::new(i.desc_key, i.desc)
    }

    /// One to three traits from a seed (the entity UUID, so a colonist keeps them): weighted by
    /// commonality, one degree per spectrum, no conflicting pair.
    pub fn pick(seed: u128) -> Vec<Trait> {
        let mut rng = seed ^ 0x9E37_79B9_7F4A_7C15_F39C_C060_5CED_C834;
        let mut next = || {
            // xorshift128 on the seed: deterministic per colonist.
            rng ^= rng << 23;
            rng ^= rng >> 17;
            rng ^= rng << 26;
            ((rng >> 64) as u64 as f64 / u64::MAX as f64) as f32
        };
        let count = match next() {
            r if r < 0.2 => 1,
            r if r < 0.7 => 2,
            _ => 3,
        };
        let mut got: Vec<Trait> = Vec::new();
        for _ in 0..count {
            let ok: Vec<Trait> = Trait::PICKABLE.iter().copied().filter(|t| fits(&got, *t)).collect();
            let total: f32 = ok.iter().map(|t| t.info().commonality).sum();
            let mut r = next() * total;
            let Some(t) = ok.iter().copied().find(|t| {
                r -= t.info().commonality;
                r <= 0.0
            }).or(ok.last().copied()) else { break };
            got.push(t);
        }
        got
    }
}

/// Whether `t` can join `have`: not already there, no other degree of its spectrum, no conflict
/// either way.
pub fn fits(have: &[Trait], t: Trait) -> bool {
    let i = t.info();
    !have.iter().any(|h| {
        let h = h.canonical();
        let hi = h.info();
        h == t.canonical() || (i.spectrum.is_some() && hi.spectrum == i.spectrum) || i.conflicts.contains(&h) || hi.conflicts.contains(&t.canonical())
    })
}

fn has(traits: &[Trait], t: Trait) -> bool {
    traits.iter().any(|x| x.canonical() == t)
}

/// Work speed multiplier from industriousness and neurosis.
pub fn work_mult(traits: &[Trait]) -> f32 {
    let mut m = 1.0;
    for t in traits {
        m *= match t.canonical() {
            T::Industrious => 1.35,
            T::HardWorker => 1.2,
            T::Lazy => 0.8,
            T::Slothful => 0.65,
            T::Neurotic => 1.2,
            T::VeryNeurotic => 1.4,
            _ => 1.0,
        };
    }
    m
}

/// Walking speed multiplier.
pub fn move_mult(traits: &[Trait]) -> f64 {
    if has(traits, T::Jogger) {
        1.25
    } else if has(traits, T::FastWalker) {
        1.12
    } else if has(traits, T::Slowpoke) {
        0.88
    } else {
        1.0
    }
}

/// Learning multiplier (XP gained per point of work).
pub fn learn_mult(traits: &[Trait]) -> f32 {
    if has(traits, T::FastLearner) || has(traits, T::TooSmart) {
        1.75
    } else if has(traits, T::SlowLearner) {
        0.25
    } else {
        1.0
    }
}

/// How many times longer an unpractised skill keeps.
pub fn memory_mult(traits: &[Trait]) -> u64 {
    if has(traits, T::GreatMemory) { 2 } else { 1 }
}

/// Hunger rate multiplier.
pub fn hunger_mult(traits: &[Trait]) -> f32 {
    if has(traits, T::Gourmand) { 1.5 } else { 1.0 }
}

/// Rest recovery multiplier while asleep (and slower tiring while awake).
pub fn rest_mult(traits: &[Trait]) -> f32 {
    if has(traits, T::QuickSleeper) { 1.5 } else { 1.0 }
}

/// The mood under which a colonist breaks down: -50, moved by nerves, neurosis and Too Smart (the colony sim's
/// threshold percentages as mood points).
pub fn break_threshold(traits: &[Trait]) -> i32 {
    let mut t = -50;
    for x in traits {
        t += match x.canonical() {
            T::IronWilled => -18,
            T::Steadfast => -9,
            T::Nervous => 8,
            T::Volatile => 15,
            T::Neurotic => 8,
            T::VeryNeurotic => 14,
            T::TooSmart => 12,
            _ => 0,
        };
    }
    t
}

/// A breakdown turns destructive (rather than a refusal to work) for these.
pub fn destructive(traits: &[Trait]) -> bool {
    [T::Pyromaniac, T::Bloodlust, T::Abrasive, T::Volatile, T::Psychopath].iter().any(|t| has(traits, *t))
}

/// Never flees from a fight.
pub fn stands_ground(traits: &[Trait]) -> bool {
    has(traits, T::Brawler) || has(traits, T::Bloodlust)
}

/// Extra blocks of distance at which a colonist flees (Wimps run early).
pub fn flee_extra(traits: &[Trait]) -> f64 {
    if has(traits, T::Wimp) { 4.0 } else { 0.0 }
}

/// Incoming damage multiplier.
pub fn damage_mult(traits: &[Trait]) -> f32 {
    if has(traits, T::Tough) {
        0.5
    } else if has(traits, T::Delicate) {
        1.15
    } else {
        1.0
    }
}

/// Chance to dodge a hit outright.
pub fn dodge(traits: &[Trait]) -> f32 {
    if has(traits, T::Nimble) { 0.15 } else { 0.0 }
}

/// How others' opinion of this colonist drifts per chat: beauty, voice, breathing and kind words.
pub fn appeal(traits: &[Trait]) -> i32 {
    let mut a = 0;
    for t in traits {
        a += match t.canonical() {
            T::Beautiful => 2,
            T::Pretty => 1,
            T::Ugly => -1,
            T::StaggeringlyUgly => -2,
            T::AnnoyingVoice | T::CreepyBreathing => -2,
            T::Kind => 2,
            _ => 0,
        };
    }
    a
}

/// What a hard worker thinks of a slacker, per chat.
pub fn work_ethic_opinion(of: &[Trait], by: &[Trait]) -> i32 {
    if !(has(by, T::Industrious) || has(by, T::HardWorker)) {
        return 0;
    }
    if has(of, T::Slothful) {
        -3
    } else if has(of, T::Lazy) {
        -2
    } else {
        0
    }
}

/// How much more often a chat turns sour (Abrasive 2.3x, Bloodlust 4x; Kind never insults).
pub fn quarrel_mult(traits: &[Trait]) -> f32 {
    if has(traits, T::Kind) {
        return 0.0;
    }
    let mut m = 1.0;
    if has(traits, T::Abrasive) {
        m *= 2.3;
    }
    if has(traits, T::Bloodlust) {
        m *= 4.0;
    }
    m
}

/// Friendships don't touch a psychopath's mood.
pub fn feels_bonds(traits: &[Trait]) -> bool {
    !has(traits, T::Psychopath)
}

/// Sleeps by day (night owls).
pub fn night_owl(traits: &[Trait]) -> bool {
    has(traits, T::NightOwl)
}

/// What the colonist's surroundings and history are, for the trait moods.
pub struct MoodCtx<'a> {
    pub night: bool,
    pub awake: bool,
    /// Open sky above the colonist (None: not known).
    pub open_sky: Option<bool>,
    pub has_bed: bool,
    pub others_have_beds: bool,
    pub camp_size: usize,
    pub now: u64,
    pub memory: &'a super::people::Memory,
}

/// Four in-game days.
const FOUR_DAYS: u64 = 4 * 24_000;

/// The mood points traits give now: the wiki's numbers (the match arms) times [`super::thoughts::SCALE`].
pub fn mood_offset(traits: &[Trait], cx: &MoodCtx<'_>) -> i32 {
    let mut m = 0;
    for t in traits {
        m += match t.canonical() {
            T::Sanguine => 12,
            T::Optimist => 6,
            T::Pessimist => -6,
            T::Depressive => -12,
            T::TorturedArtist => -8,
            T::NightOwl if cx.awake => {
                if cx.night {
                    8
                } else {
                    -5
                }
            }
            T::Undergrounder => match cx.open_sky {
                Some(true) => -3,
                Some(false) => 3,
                None => 0,
            },
            T::Ascetic if !cx.has_bed => 3,
            T::Greedy if !cx.has_bed => -8,
            T::Jealous if !cx.has_bed && cx.others_have_beds => -8,
            T::Recluse => match cx.camp_size {
                0..=1 => 12,
                2 => 8,
                3 => 6,
                4 => 4,
                5..=10 => 0,
                11 => -2,
                12 => -3,
                13 => -4,
                14 => -5,
                15 => -6,
                _ => -8,
            },
            T::Bloodlust => {
                let fought = cx.memory.recent.iter().any(|e| matches!(e.kind, super::people::EventKind::Defended { .. }) && cx.now.saturating_sub(e.time) < FOUR_DAYS);
                if fought { 12 } else { 0 }
            }
            _ => 0,
        };
    }
    m * super::thoughts::SCALE
}
