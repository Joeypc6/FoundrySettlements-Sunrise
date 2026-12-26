//! KIDNAP K2: captivity moods — taken, held refresh, home again, confirmed death, and turned (`KIDNAP.md` 4).

use super::camp::Camp;
use super::captivity::HOURS_PER_DAY;
use super::death_thoughts::MY_RIVAL_LOST;
use super::kidnap::{COLONIST_THOUGHT_CAP, HOME_COLONIST, HOME_FRIEND, KIDNAPPED_COLONIST, KIDNAPPED_FRIEND, NewsKind};
use super::kinship::{self, Relation};
use super::people::{self, Memorial, Standing, Trait};
use super::thoughts::{DAY, ThoughtDef};
use super::ColonistId;

/// Span of the "while held" kidnapped thoughts before the social pass refreshes them.
const HELD_SPAN: u64 = 2 * DAY;
/// Max captive days the colonist-tier kidnapped thought is extended.
const COLONIST_CAP_DAYS: u32 = 6;

const fn def(key: &'static str, lang: &'static str, en: &'static str, raw: i32, days: u64, nullified_by: &'static [Trait]) -> ThoughtDef {
    ThoughtDef { key, lang, en, raw, span: days * DAY, stack_limit: 5, stack_mult: 0.75, nullified_by }
}

pub const KIDNAPPED_FAMILY: ThoughtDef = def(
    "kidnapped_family",
    "thought.foundry_settlements.kidnapped_family",
    "My family member was kidnapped",
    -12,
    2,
    &[Trait::Psychopath],
);
pub const KIDNAPPED_LOVER: ThoughtDef = def(
    "kidnapped_lover",
    "thought.foundry_settlements.kidnapped_lover",
    "My lover was kidnapped",
    -14,
    2,
    &[Trait::Psychopath],
);
pub const HOME_FAMILY: ThoughtDef = def(
    "home_family",
    "thought.foundry_settlements.home_family",
    "My family member came home",
    12,
    6,
    &[Trait::Psychopath],
);
pub const HOME_LOVER: ThoughtDef = def(
    "home_lover",
    "thought.foundry_settlements.home_lover",
    "My lover came home",
    15,
    6,
    &[Trait::Psychopath],
);
pub const RESCUED_FROM_CAPTIVITY: ThoughtDef = def(
    "rescued_from_captivity",
    "thought.foundry_settlements.rescued_from_captivity",
    "Rescued from captivity",
    18,
    30,
    &[],
);
pub const TURNED_COLONIST: ThoughtDef = def(
    "turned_colonist",
    "thought.foundry_settlements.turned_colonist",
    "Former colonist joined the enemy",
    -3,
    10,
    &[Trait::Psychopath],
);
pub const TURNED_FRIEND: ThoughtDef = def(
    "turned_friend",
    "thought.foundry_settlements.turned_friend",
    "My friend joined the enemy",
    -8,
    10,
    &[Trait::Psychopath],
);
pub const TURNED_FAMILY: ThoughtDef = def(
    "turned_family",
    "thought.foundry_settlements.turned_family",
    "My family member joined the enemy",
    -12,
    10,
    &[Trait::Psychopath],
);
pub const TURNED_LOVER: ThoughtDef = def(
    "turned_lover",
    "thought.foundry_settlements.turned_lover",
    "My lover joined the enemy",
    -12,
    10,
    &[Trait::Psychopath],
);

pub const THOUGHT_DEFS: [&ThoughtDef; 9] = [
    &KIDNAPPED_FAMILY,
    &KIDNAPPED_LOVER,
    &HOME_FAMILY,
    &HOME_LOVER,
    &RESCUED_FROM_CAPTIVITY,
    &TURNED_COLONIST,
    &TURNED_FRIEND,
    &TURNED_FAMILY,
    &TURNED_LOVER,
];

const TAKEN_KEYS: [&str; 5] = [
    "kidnapped_colonist",
    "kidnapped_friend",
    "kidnapped_family",
    "kidnapped_lover",
    "my_rival_lost",
];

const TURNED_KEYS: [&str; 4] = [
    "turned_colonist",
    "turned_friend",
    "turned_family",
    "turned_lover",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TieTier {
    Lover,
    Family,
    Friend,
    Rival,
    Colonist,
}

/// Strongest tie from `observer` to `target`: lover > family > friend (Friend/Friendly) > rival > colonist.
fn strongest_tie(camp: &Camp, observer_idx: usize, target: ColonistId) -> TieTier {
    let observer = &camp.colonists[observer_idx];
    match kinship::relation(&camp.kin, observer.id, target) {
        Some(Relation::Lover) => return TieTier::Lover,
        Some(Relation::Parent | Relation::Child | Relation::Sibling) => return TieTier::Family,
        None => {}
    }
    let score = observer.bonds.colonists.get(&target.0).copied().unwrap_or(0);
    match people::standing(score) {
        Standing::Friend | Standing::Friendly => TieTier::Friend,
        Standing::Rival => TieTier::Rival,
        _ => TieTier::Colonist,
    }
}

fn remove_by_keys(camp: &mut Camp, record_id: u32, keys: &[&str]) {
    let source = Some(record_id);
    for c in &mut camp.colonists {
        c.thoughts.list.retain(|t| !(t.source == source && keys.contains(&t.key.as_str())));
    }
}

/// Applies the strongest-tie kidnapped thought (`KIDNAP.md` 4.1) to every non-prisoner observer.
pub fn on_taken(camp: &mut Camp, taken: ColonistId, now: u64) {
    let source = Some(taken.0);
    let rules = camp.rt.rules.clone();
    let tiers: Vec<(usize, TieTier)> = (0..camp.colonists.len())
        .filter(|&i| camp.colonists[i].id != taken && camp.colonists[i].prisoner.is_none())
        .map(|i| (i, strongest_tie(camp, i, taken)))
        .collect();
    for (i, tier) in tiers {
        let (def, raw) = match tier {
            TieTier::Lover => (&KIDNAPPED_LOVER, rules.mood_kidnapped_lover),
            TieTier::Family => (&KIDNAPPED_FAMILY, rules.mood_kidnapped_family),
            TieTier::Friend => (&KIDNAPPED_FRIEND, rules.mood_kidnapped_friend),
            TieTier::Rival => (&MY_RIVAL_LOST, MY_RIVAL_LOST.raw),
            TieTier::Colonist => (&KIDNAPPED_COLONIST, rules.mood_kidnapped_colonist),
        };
        let c = &mut camp.colonists[i];
        c.thoughts.add_def(def, raw, now, &c.traits, source);
    }
}

/// Extends active "while held" kidnapped thoughts in place on the social pass (`KIDNAP.md` 4.1).
pub fn refresh_held(camp: &mut Camp, now: u64) {
    if camp.kidnapped.is_empty() {
        return;
    }
    let open: Vec<(u32, u64, u32)> = camp
        .kidnapped
        .iter()
        .filter(|r| !matches!(r.news.what, NewsKind::Dead | NewsKind::Joined))
        .map(|r| (r.info.record_id, r.info.since, r.hours))
        .collect();
    for c in &mut camp.colonists {
        if c.prisoner.is_some() {
            continue;
        }
        for t in &mut c.thoughts.list {
            let Some(src) = t.source else { continue };
            let Some(&(_, since, hours)) = open.iter().find(|(id, _, _)| *id == src) else { continue };
            match t.key.as_str() {
                "kidnapped_friend" | "kidnapped_family" | "kidnapped_lover" => {
                    t.until = t.until.max(now + HELD_SPAN);
                }
                "kidnapped_colonist" => {
                    let cap = since.saturating_add(COLONIST_THOUGHT_CAP);
                    if hours < COLONIST_CAP_DAYS * HOURS_PER_DAY && now < cap {
                        t.until = t.until.max((now + HELD_SPAN).min(cap));
                    }
                }
                _ => {}
            }
        }
    }
}

/// Removes kidnapped thoughts for `id`, rewards the returnee, and cheers the colony (`KIDNAP.md` 4.2).
pub fn on_home(camp: &mut Camp, id: ColonistId, now: u64, from_outpost: bool) {
    let source = Some(id.0);
    remove_by_keys(camp, id.0, &TAKEN_KEYS);
    let rules = camp.rt.rules.clone();
    if from_outpost {
        camp.note_rescue(id, super::journal::Rescuer::Unknown, now);
        if let Some(i) = camp.index(id) {
            let c = &mut camp.colonists[i];
            c.thoughts.add_def(&RESCUED_FROM_CAPTIVITY, rules.mood_rescued_from_captivity, now, &c.traits, source);
            c.thoughts.add_def(&HOME_COLONIST, rules.mood_home_colonist, now, &c.traits, source);
        }
    } else {
        camp.on_colonist_rescued(id, now);
    }
    let tiers: Vec<(usize, TieTier)> = (0..camp.colonists.len())
        .filter(|&i| camp.colonists[i].id != id && camp.colonists[i].prisoner.is_none())
        .map(|i| (i, strongest_tie(camp, i, id)))
        .collect();
    for (i, tier) in tiers {
        let pick = match tier {
            TieTier::Lover => Some((&HOME_LOVER, rules.mood_home_lover)),
            TieTier::Family => Some((&HOME_FAMILY, rules.mood_home_family)),
            TieTier::Friend => Some((&HOME_FRIEND, rules.mood_home_friend)),
            TieTier::Rival => None,
            TieTier::Colonist => Some((&HOME_COLONIST, rules.mood_home_colonist)),
        };
        if let Some((def, raw)) = pick {
            let c = &mut camp.colonists[i];
            c.thoughts.add_def(def, raw, now, &c.traits, source);
        }
    }
}

/// Confirmed captivity death (`KIDNAP.md` 4.3): removes taken thoughts, adds a memorial (no corpse),
/// applies death mourning without witness thoughts, and ends the lover tie afterwards.
pub fn on_learned_death(camp: &mut Camp, record_id: u32, name: &str, now: u64) {
    remove_by_keys(camp, record_id, &TAKEN_KEYS);
    remove_by_keys(camp, record_id, &TURNED_KEYS);
    let (level, profession, remembered, apparel) = camp
        .kidnapped
        .iter()
        .find(|r| r.info.record_id == record_id)
        .map(|r| {
            let mem = r.colonist.memory.recent.iter().rev().take(5).map(|e| e.kind.describe().to_english()).collect();
            (r.colonist.level(), r.colonist.hired, mem, r.colonist.apparel.clone())
        })
        .unwrap_or_else(|| (0, None, Vec::new(), Default::default()));
    camp.memorials.push(Memorial {
        name: name.to_owned(),
        died: now,
        at: camp.hall.unwrap_or(camp.center),
        cause: "died in captivity".to_owned(),
        level,
        profession,
        remembered,
        apparel,
        buried: None,
        revived: None,
        funeral: false,
    });
    camp.apply_death_mourning(ColonistId(record_id), None, now);
    kinship::on_death(camp, ColonistId(record_id));
}

/// Learned the captive joined the enemy (`KIDNAP.md` 4.4): replaces taken thoughts with turned thoughts.
pub fn on_learned_turned(camp: &mut Camp, record_id: u32, now: u64) {
    remove_by_keys(camp, record_id, &TAKEN_KEYS);
    let target = ColonistId(record_id);
    let source = Some(record_id);
    let rules = camp.rt.rules.clone();
    let tiers: Vec<(usize, TieTier)> = (0..camp.colonists.len())
        .filter(|&i| camp.colonists[i].id != target && camp.colonists[i].prisoner.is_none())
        .map(|i| (i, strongest_tie(camp, i, target)))
        .collect();
    for (i, tier) in tiers {
        let (def, raw) = match tier {
            TieTier::Lover => (&TURNED_LOVER, rules.mood_turned_lover),
            TieTier::Family => (&TURNED_FAMILY, rules.mood_turned_family),
            TieTier::Friend => (&TURNED_FRIEND, rules.mood_turned_friend),
            TieTier::Rival | TieTier::Colonist => (&TURNED_COLONIST, rules.mood_turned_colonist),
        };
        let c = &mut camp.colonists[i];
        c.thoughts.add_def(def, raw, now, &c.traits, source);
    }
}

/// Removes turned thoughts for `record_id` (e.g. when a turned captive is captured as a prisoner).
pub fn clear_turned(camp: &mut Camp, record_id: u32) {
    remove_by_keys(camp, record_id, &TURNED_KEYS);
}

/// Recruited turned captive comes home (`KIDNAP.md` 2.5): section 4.2 cheer without `RESCUED`.
pub fn on_home_recruited(camp: &mut Camp, id: ColonistId, now: u64) {
    let source = Some(id.0);
    remove_by_keys(camp, id.0, &TAKEN_KEYS);
    remove_by_keys(camp, id.0, &TURNED_KEYS);
    let rules = camp.rt.rules.clone();
    let tiers: Vec<(usize, TieTier)> = (0..camp.colonists.len())
        .filter(|&i| camp.colonists[i].id != id && camp.colonists[i].prisoner.is_none())
        .map(|i| (i, strongest_tie(camp, i, id)))
        .collect();
    for (i, tier) in tiers {
        let pick = match tier {
            TieTier::Lover => Some((&HOME_LOVER, rules.mood_home_lover)),
            TieTier::Family => Some((&HOME_FAMILY, rules.mood_home_family)),
            TieTier::Friend => Some((&HOME_FRIEND, rules.mood_home_friend)),
            TieTier::Rival => None,
            TieTier::Colonist => Some((&HOME_COLONIST, rules.mood_home_colonist)),
        };
        if let Some((def, raw)) = pick {
            let c = &mut camp.colonists[i];
            c.thoughts.add_def(def, raw, now, &c.traits, source);
        }
    }
}
