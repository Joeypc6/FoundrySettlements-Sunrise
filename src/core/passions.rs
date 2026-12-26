use super::camp::{Camp, Colonist};
use super::rules::Rules;
use super::timing::MC_DAY;
use super::{Line, Work, people, traits};
use crate::line;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const MAX_PASSIONS: usize = 5;
pub const MAX_BURNING: usize = 2;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Passion {
    #[default]
    None,
    Interested,
    Burning,
}

impl Passion {
    pub fn parse(s: &str) -> Option<Passion> {
        match s.trim().to_ascii_lowercase().as_str() {
            "none" => Some(Passion::None),
            "interested" => Some(Passion::Interested),
            "burning" => Some(Passion::Burning),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Passion::None => "none",
            Passion::Interested => "interested",
            Passion::Burning => "burning",
        }
    }

    pub fn label(self) -> Line {
        match self {
            Passion::None => line!("passion.foundry_settlements.none", "none"),
            Passion::Interested => line!("passion.foundry_settlements.interested", "interested"),
            Passion::Burning => line!("passion.foundry_settlements.burning", "burning"),
        }
    }

    pub fn xp_mult(self, rules: &Rules) -> f32 {
        let pct = match self {
            Passion::None => rules.passion_xp_none_percent,
            Passion::Interested => rules.passion_xp_interested_percent,
            Passion::Burning => rules.passion_xp_burning_percent,
        };
        pct.max(0) as f32 / 100.0
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Passions {
    #[serde(default)]
    pub rolled: bool,
    #[serde(default)]
    pub levels: BTreeMap<Work, Passion>,
}

impl Passions {
    pub fn roll(seed: u128) -> Passions {
        // Distinct domain constant from Trait::pick so passions vary independently of traits.
        let mut rng = seed ^ 0x517C_C1B7_2722_0A95_9E37_79B9_7F4A_7C15;
        if rng == 0 {
            rng = 0x9E37_79B9_7F4A_7C15_517C_C1B7_2722_0A95;
        }
        let mut next_u64 = || {
            rng ^= rng << 23;
            rng ^= rng >> 17;
            rng ^= rng << 26;
            (rng >> 64) as u64
        };
        let r = next_u64() % 100;
        let count = match r {
            0..=14 => 1,
            15..=44 => 2,
            45..=74 => 3,
            75..=92 => 4,
            _ => MAX_PASSIONS,
        };
        let mut pool = Work::ALL;
        let mut levels = BTreeMap::new();
        let mut burning = 0usize;
        for i in 0..count {
            let pick = i + (next_u64() as usize % (pool.len() - i));
            pool.swap(i, pick);
            let work = pool[i];
            let level = if burning < MAX_BURNING && next_u64() % 4 == 0 {
                burning += 1;
                Passion::Burning
            } else {
                Passion::Interested
            };
            levels.insert(work, level);
        }
        Passions { rolled: true, levels }
    }

    pub fn interested_all() -> Passions {
        let levels = Work::ALL.into_iter().map(|w| (w, Passion::Interested)).collect();
        Passions { rolled: true, levels }
    }

    pub fn ensure_rolled(&mut self, seed: u128) -> bool {
        if self.rolled {
            return false;
        }
        *self = Passions::roll(seed);
        true
    }

    pub fn get(&self, work: Work) -> Passion {
        self.levels.get(&work).copied().unwrap_or(Passion::None)
    }

    pub fn set(&mut self, work: Work, level: Passion) {
        self.rolled = true;
        match level {
            Passion::None => {
                self.levels.remove(&work);
            }
            other => {
                self.levels.insert(work, other);
            }
        }
    }

    pub fn count(&self) -> usize {
        self.levels.len()
    }

    pub fn burning_count(&self) -> usize {
        self.levels.values().filter(|&&p| p == Passion::Burning).count()
    }

    pub fn interested_count(&self) -> usize {
        self.levels.values().filter(|&&p| p == Passion::Interested).count()
    }

    pub fn xp_mult(&self, work: Work, rules: &Rules) -> f32 {
        self.get(work).xp_mult(rules)
    }
}

/// PASSION3 (#870): the highest skill level that never fades.
pub const KEPT_LEVEL: u32 = 7;
/// Days a skill above it may rest before it fades.
pub const REST_DAYS: u32 = 3;

/// XP a rested skill of this level loses a day, of what it has towards the next level.
pub const fn fade_per_day(level: u32) -> u32 {
    match level {
        0..=KEPT_LEVEL => 0,
        8 | 9 => 1,
        _ => 2,
    }
}

/// The high skills a colonist does not practise, counted in days its settlement's time ran.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Fading {
    /// Hundredths of a tick since its last day was counted.
    pub part: u64,
    /// Days each high skill has rested.
    pub rested: BTreeMap<Work, u32>,
}

impl Fading {
    pub fn is_clear(&self) -> bool {
        *self == Fading::default()
    }

    pub fn practised(&mut self, work: Work) {
        self.rested.remove(&work);
    }
}

impl Colonist {
    /// `ticks` of its settlement's running time pass at `percent` speed (rule `skill_decay_percent`). Paused time and
    /// slept-away nights never get here. A level once reached is never lost.
    pub(crate) fn fade_skills(&mut self, ticks: u64, percent: u64) {
        self.fading.part += ticks * percent;
        let day = MC_DAY * 100 * traits::memory_mult(&self.traits);
        while self.fading.part >= day {
            self.fading.part -= day;
            for work in Work::ALL {
                let level = self.skill(work);
                let loss = fade_per_day(level);
                if loss == 0 {
                    self.fading.rested.remove(&work);
                    continue;
                }
                let rested = self.fading.rested.entry(work).or_default();
                *rested = (*rested + 1).min(REST_DAYS + 1);
                if *rested > REST_DAYS {
                    let xp = &mut self.xp.0[work.index()];
                    *xp -= loss.min(*xp - people::xp_for(level));
                }
            }
        }
    }
}

impl Camp {
    /// The skills of the adults at home fade; children learn, and prisoners and travellers cannot practise.
    pub(crate) fn fade_pass(&mut self, ticks: u64, percent: u64, now: u64) {
        for c in self.colonists.iter_mut().filter(|c| !c.is_child(now) && c.prisoner.is_none() && c.on_caravan.is_none()) {
            c.fade_skills(ticks, percent);
        }
    }
}

pub fn set_by_name(camp: &mut Camp, name: &str, skill: &str, level: &str) -> Result<Line, Line> {
    let Some(i) = camp.colonists.iter().position(|c| c.name.eq_ignore_ascii_case(name)) else {
        return Err(line!(
            "message.foundry_settlements.passion_unknown_colonist",
            "No colonist named %s in %s.",
            name.to_owned(),
            camp.name.clone()
        ));
    };
    let Some(work) = Work::parse(skill) else {
        return Err(line!(
            "message.foundry_settlements.passion_unknown_skill",
            "Unknown skill %s.",
            skill.to_owned()
        ));
    };
    let Some(passion) = Passion::parse(level) else {
        return Err(line!(
            "message.foundry_settlements.passion_unknown_level",
            "Unknown passion %s. Use none, interested or burning.",
            level.to_owned()
        ));
    };
    camp.colonists[i].passions.set(work, passion);
    let col_name = camp.colonists[i].name.clone();
    Ok(line!(
        "message.foundry_settlements.passion_set",
        "Set %s's %s passion to %s.",
        col_name,
        work.title_line(),
        passion.label()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::camp::{self, Camp};
    use crate::core::rules::Rules;
    use std::collections::HashSet;

    #[test]
    fn roll_respects_limits_is_deterministic_and_covers_all_skills_and_levels() {
        let mut seen_work = HashSet::new();
        let mut seen_interested = false;
        let mut seen_burning = false;
        let mut seen_none = false;
        for s in 0..2048u128 {
            let seed = s.wrapping_mul(0x9E37_79B9_7F4A_7C15).wrapping_add(1);
            let p = Passions::roll(seed);
            assert!(p.rolled);
            assert!((1..=MAX_PASSIONS).contains(&p.count()), "count {}", p.count());
            assert!(p.burning_count() <= MAX_BURNING, "burning {}", p.burning_count());
            assert_eq!(p, Passions::roll(seed));
            for w in Work::ALL {
                match p.get(w) {
                    Passion::None => seen_none = true,
                    Passion::Interested => {
                        seen_interested = true;
                        seen_work.insert(w);
                    }
                    Passion::Burning => {
                        seen_burning = true;
                        seen_work.insert(w);
                    }
                }
            }
        }
        assert!(seen_none && seen_interested && seen_burning);
        assert_eq!(seen_work.len(), Work::ALL.len());
    }

    #[test]
    fn xp_multipliers_use_defaults_and_config_overrides() {
        let mut camp = Camp::new(1, "PassXP", [0, 64, 0]);
        camp.enlist(101, "Ada", 0);
        camp.colonists[0].traits.clear();

        let rules = Rules::default();
        assert!((Passion::None.xp_mult(&rules) - 0.35).abs() < 1e-6);
        assert!((Passion::Interested.xp_mult(&rules) - 1.0).abs() < 1e-6);
        assert!((Passion::Burning.xp_mult(&rules) - 1.5).abs() < 1e-6);

        let measure = |camp: &mut Camp, level: Passion| -> u32 {
            camp.colonists[0].passions.set(Work::Cook, level);
            camp.colonists[0].xp.0[Work::Cook.index()] = 0;
            for t in 0..200 {
                camp.gain(0, Work::Cook, 1, t);
            }
            camp.colonists[0].xp.0[Work::Cook.index()]
        };

        let none_xp = measure(&mut camp, Passion::None);
        let int_xp = measure(&mut camp, Passion::Interested);
        let burn_xp = measure(&mut camp, Passion::Burning);
        assert!((55..=85).contains(&none_xp), "none_xp={none_xp}");
        assert_eq!(int_xp, 200);
        assert!((280..=320).contains(&burn_xp), "burn_xp={burn_xp}");

        camp.rt.rules.set("passion_xp_none_percent", "50").unwrap();
        camp.rt.rules.set("passion_xp_interested_percent", "120").unwrap();
        camp.rt.rules.set("passion_xp_burning_percent", "200").unwrap();
        let none_cfg = measure(&mut camp, Passion::None);
        let int_cfg = measure(&mut camp, Passion::Interested);
        let burn_cfg = measure(&mut camp, Passion::Burning);
        assert!((85..=115).contains(&none_cfg), "none_cfg={none_cfg}");
        assert!((220..=260).contains(&int_cfg), "int_cfg={int_cfg}");
        assert_eq!(burn_cfg, 400);
    }

    /// #871: work at a steady pace must not get the same roll time after time.
    #[test]
    fn a_burning_passion_pays_at_every_working_rhythm() {
        let mut camp = Camp::new(1, "PassRhythm", [0, 64, 0]);
        camp.enlist(101, "Ada", 0);
        camp.colonists[0].traits.clear();
        camp.colonists[0].passions.set(Work::Craft, Passion::Burning);
        for rhythm in (20..400).step_by(4) {
            let unlucky = (0..100u64)
                .filter(|start| {
                    camp.colonists[0].xp.0[Work::Craft.index()] = 4;
                    for k in 0..12 {
                        camp.gain(0, Work::Craft, 1, 1000 + start * 37 + k * rhythm);
                    }
                    camp.colonists[0].xp.0[Work::Craft.index()] == 4 + 12
                })
                .count();
            assert!(unlucky <= 3, "every {rhythm} ticks: {unlucky} of 100 runs of 12 without one bonus point");
        }
    }

    #[test]
    fn save_load_preserves_passions_and_old_saves_roll_once() {
        let mut camp = Camp::new(1, "PassSave", [0, 64, 0]);
        camp.enlist(0xABCD_1234, "Ada", 0);
        camp.enlist(0xDEAD_BEEF, "Bram", 0);
        camp.colonists[0].passions = Passions { rolled: true, levels: BTreeMap::new() };
        camp.colonists[1].passions.set(Work::Mine, Passion::Burning);

        let saved = camp::encode_all(&[camp.clone()]);
        let loaded = camp::decode_all(&saved).unwrap();
        assert_eq!(loaded[0].colonists[0].passions, camp.colonists[0].passions);
        assert_eq!(loaded[0].colonists[0].passions.count(), 0);
        assert_eq!(loaded[0].colonists[1].passions.get(Work::Mine), Passion::Burning);

        let mut raw: serde_json::Value = serde_json::from_str(&serde_json::to_string(&camp).unwrap()).unwrap();
        for c in raw["colonists"].as_array_mut().unwrap() {
            c.as_object_mut().unwrap().remove("passions");
        }
        let migrated = camp::decode(&raw.to_string()).unwrap();
        for c in &migrated.colonists {
            assert!(c.passions.rolled);
            assert!((1..=MAX_PASSIONS).contains(&c.passions.count()));
            assert!(c.passions.burning_count() <= MAX_BURNING);
            assert_eq!(c.passions, Passions::roll(c.uuid));
        }
        // Modifying after migration and reloading must keep the saved passions without re-rolling.
        let mut edited = migrated;
        edited.colonists[0].passions.set(Work::Build, Passion::Burning);
        let again = camp::decode(&serde_json::to_string(&edited).unwrap()).unwrap();
        assert_eq!(again.colonists[0].passions, edited.colonists[0].passions);
    }

    #[test]
    fn visitor_welcome_and_revival_preserve_passions() {
        let mut camp = Camp::new(1, "PassKeep", [0, 64, 0]);
        let v_uuid = 0x7777_8888u128;
        camp.visitor_arrived(v_uuid, "Cora", 10);
        let expected_v = camp.visitor.as_ref().unwrap().passions.clone();
        assert!(expected_v.rolled);
        assert!((1..=MAX_PASSIONS).contains(&expected_v.count()));
        let vid = camp.welcome(20).unwrap();
        let vi = camp.index(vid).unwrap();
        assert_eq!(camp.colonists[vi].passions, expected_v);

        camp.colonists[vi].passions.set(Work::Smith, Passion::Burning);
        let before_death = camp.colonists[vi].passions.clone();
        let corpse_id = camp.died(vid, "minecraft:zombie", [1, 64, 1], 100).unwrap();
        camp.revive_corpse_record(corpse_id, 0x9999_AAAA, 200).unwrap();
        let ri = camp.index(vid).unwrap();
        assert_eq!(camp.colonists[ri].passions, before_death);
    }

    #[test]
    fn command_helper_sets_and_validates_passions() {
        let mut camp = Camp::new(1, "PassCmd", [0, 64, 0]);
        camp.enlist(42, "Ada", 0);

        let ok = set_by_name(&mut camp, "ada", "cooking", "burning");
        assert!(ok.is_err());
        let ok = set_by_name(&mut camp, "ada", "cook", "burning").unwrap();
        assert_eq!(camp.colonists[0].passions.get(Work::Cook), Passion::Burning);
        assert!(ok.to_english().contains("Ada") && ok.to_english().contains("burning"));

        set_by_name(&mut camp, "Ada", "cook", "interested").unwrap();
        assert_eq!(camp.colonists[0].passions.get(Work::Cook), Passion::Interested);

        set_by_name(&mut camp, "Ada", "cook", "none").unwrap();
        assert_eq!(camp.colonists[0].passions.get(Work::Cook), Passion::None);

        assert!(set_by_name(&mut camp, "Nobody", "cook", "burning").is_err());
        assert!(set_by_name(&mut camp, "Ada", "notaskill", "burning").is_err());
        assert!(set_by_name(&mut camp, "Ada", "cook", "extreme").is_err());
    }

    /// A camp of one with every skill at this level.
    /// One adult with every skill at `level` and `spare` XP over it.
    fn skilled(level: i64, spare: u32) -> Camp {
        let mut camp = Camp::new(1, "Fade", [0, 64, 0]);
        camp.enlist(42, "Ada", 0);
        camp.colonists[0].traits.clear();
        for work in Work::ALL {
            camp.colonists[0].set_skill(work, level);
            camp.colonists[0].xp.0[work.index()] += spare;
        }
        camp
    }

    fn days(c: &mut Colonist, n: u64) {
        for _ in 0..n * 24 {
            c.fade_skills(MC_DAY / 24, 100);
        }
    }

    #[test]
    fn only_rested_skills_above_level_seven_fade_and_never_below_their_level() {
        let mut low = skilled(KEPT_LEVEL as i64, 5);
        let before = low.colonists[0].xp;
        days(&mut low.colonists[0], 200);
        assert_eq!(low.colonists[0].xp, before);

        let mut camp = skilled(10, 5);
        let c = &mut camp.colonists[0];
        let before = c.xp;
        days(c, REST_DAYS as u64);
        assert_eq!(c.xp, before, "a few days off cost nothing");
        days(c, 1);
        assert_eq!(c.xp.0[0], people::xp_for(10) + 3);
        days(c, 500);
        assert!(Work::ALL.into_iter().all(|w| c.xp.0[w.index()] == people::xp_for(10)), "the level itself stays");
    }

    #[test]
    fn a_newcomer_keeps_the_level_they_came_with() {
        for level in 8..=10 {
            let mut camp = skilled(1, 0);
            camp.colonists[0].begin_offering(Work::Cook, level);
            assert_eq!(camp.colonists[0].xp.0[Work::Cook.index()], people::xp_for(level));
            days(&mut camp.colonists[0], 400);
            assert_eq!(camp.colonists[0].skill(Work::Cook), level);
        }
    }

    #[test]
    fn children_prisoners_and_caravan_members_do_not_fade() {
        let faded = |change: fn(&mut Camp)| {
            let mut camp = skilled(8, 20);
            change(&mut camp);
            let before = camp.colonists[0].xp;
            for day in 0..30 {
                camp.fade_pass(MC_DAY, 100, day * MC_DAY);
            }
            camp.colonists[0].xp != before
        };
        assert!(faded(|_| {}));
        assert!(!faded(|c| c.colonists[0].child_until = Some(u64::MAX)));
        assert!(!faded(|c| c.colonists[0].on_caravan = Some(1)));
        assert!(!faded(|c| assert!(c.imprison(0, [0, 64, 0], 0))));
    }

    #[test]
    fn practice_keeps_a_skill_and_great_memory_halves_the_fading() {
        let mut camp = skilled(10, 100);
        let full = camp.colonists[0].xp.0[0];
        for day in 0..30 {
            days(&mut camp.colonists[0], 1);
            camp.gain(0, Work::Cook, 1, day * MC_DAY);
        }
        assert!(camp.colonists[0].xp.0[Work::Cook.index()] >= full);
        let lost = |c: &Colonist| full - c.xp.0[Work::Mine.index()];
        assert_eq!(lost(&camp.colonists[0]), 2 * 27);

        let mut keen = skilled(10, 100);
        keen.colonists[0].traits = vec![crate::core::people::Trait::GreatMemory];
        days(&mut keen.colonists[0], 30);
        assert_eq!(lost(&keen.colonists[0]), 2 * 12);
        assert!(crate::core::people::Trait::PICKABLE.contains(&crate::core::people::Trait::GreatMemory));
    }

    #[test]
    fn nothing_fades_while_the_settlement_stands_still_and_the_count_is_saved() {
        let mut camp = skilled(10, 100);
        let before = camp.colonists[0].xp;
        camp.set_running(false, 10);
        for day in 1..60 {
            camp.tick_paused(day * MC_DAY);
        }
        assert!(camp.colonists[0].fading.is_clear() && camp.colonists[0].xp == before);
        camp.set_running(true, 60 * MC_DAY);
        assert!(camp.colonists[0].fading.is_clear());

        days(&mut camp.colonists[0], 2);
        camp.colonists[0].fade_skills(500, 100);
        let loaded = camp::decode(&camp::encode(&camp)).unwrap();
        assert_eq!(loaded.colonists[0].fading, camp.colonists[0].fading);
        assert_eq!(loaded.colonists[0].fading.rested[&Work::Mine], 2);
        camp.colonists[0].fade_skills(MC_DAY * 50, 0);
        assert_eq!(loaded.colonists[0].fading, camp.colonists[0].fading, "the rule at 0 turns it off");
    }
}
