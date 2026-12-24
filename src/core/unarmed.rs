//! #238: the parts a body can carry, from `foundry_body_parts` rows: what each does while fitted and the
//! fist it gives. What a colonist hits with when it holds no weapon comes from its arms.

use std::collections::BTreeMap;
use std::sync::{Arc, LazyLock, RwLock};

use serde::Deserialize;

use super::bionics;
use super::body::{Body, Kind, Rng, Side, State};
use super::weapon_profiles::NATIVE_DAMAGE_SCALE;

pub const FOLDER: &str = "foundry_body_parts";
/// The row id of an arm and hand with nothing fitted.
pub const NATURAL_ARM: &str = "foundry_settlements:natural_arm";

/// One fist attack, in the units of `foundry_weapons`.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Fist {
    pub damage: f64,
    pub damage_type: String,
    pub penetration: f64,
    pub cooldown_ticks: u64,
}

impl Fist {
    pub fn native_damage(&self) -> f32 {
        (self.damage / NATIVE_DAMAGE_SCALE) as f32
    }

    /// Ticks between blows: a body with less manipulation swings slower.
    pub fn pace(&self, manipulation: f32) -> u64 {
        (self.cooldown_ticks as f64 / f64::from(manipulation.clamp(0.1, 1.5))).round() as u64
    }
}

/// One data file; its id is the part's item.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Row {
    /// The share of a natural part this one does while fitted.
    #[serde(default)]
    pub efficiency: Option<f32>,
    /// Lets an item Foundry does not define itself be fitted in this slot.
    #[serde(default)]
    pub slot: Option<Kind>,
    /// What it punches with; absent: the part gives no fist.
    #[serde(default)]
    pub unarmed: Option<Fist>,
}

impl Row {
    fn check(&self, item: &str) -> Result<(), &'static str> {
        if self.efficiency.is_some_and(|e| !(e.is_finite() && e > 0.0)) {
            return Err("efficiency must be above 0");
        }
        if self.efficiency.is_none() && (self.slot.is_some() || bionics::def(item).is_some()) {
            return Err("a fitted part needs an efficiency");
        }
        if self.slot.is_some_and(|slot| !bionics::DEFS.iter().any(|d| d.slot == slot)) {
            return Err("nothing can be fitted in that slot");
        }
        if self.unarmed.as_ref().is_some_and(|f| {
            !(f.damage.is_finite() && f.damage > 0.0 && (0.0..=1.0).contains(&f.penetration) && f.cooldown_ticks > 0)
        }) {
            return Err("invalid fist");
        }
        if self.efficiency.is_none() && self.unarmed.is_none() {
            return Err("empty row");
        }
        Ok(())
    }
}

/// Rows by part item id.
#[derive(Clone, Debug, Default)]
pub struct Registry(BTreeMap<String, Row>);

macro_rules! shipped_rows {
    ($($name:literal),+ $(,)?) => {
        [$((
            concat!("foundry_settlements:", $name),
            include_str!(concat!("../../data/foundry_settlements/foundry_body_parts/", $name, ".json")),
        )),+]
    };
}

impl Registry {
    pub fn shipped() -> Self {
        let mut registry = Self::default();
        for (id, json) in shipped_rows![
            "natural_arm",
            "peg_leg",
            "wooden_hand",
            "simple_prosthetic_arm",
            "simple_prosthetic_leg",
            "cochlear_implant",
            "bionic_arm",
            "bionic_leg",
            "bionic_eye",
            "bionic_ear",
            "bionic_spine",
            "bionic_heart",
            "bionic_stomach",
            "advanced_bionic_arm",
            "advanced_bionic_leg",
            "advanced_bionic_eye",
            "relic_arm",
            "relic_leg",
            "relic_eye",
        ] {
            registry.insert_json(id, json).expect("shipped body part row");
        }
        registry
    }

    /// Adds or replaces a row; a bad one is refused and leaves what was there.
    pub fn insert_json(&mut self, id: &str, json: &str) -> Result<(), String> {
        let row: Row = serde_json::from_str(json).map_err(|e| e.to_string())?;
        row.check(id).map_err(|why| format!("{why}: {id}"))?;
        self.0.insert(id.to_owned(), row);
        Ok(())
    }

    pub fn efficiency(&self, item: &str) -> Option<f32> {
        self.0.get(item)?.efficiency
    }

    pub fn slot(&self, item: &str) -> Option<Kind> {
        self.0.get(item)?.slot
    }

    /// The parts only data defines that fit `slot`.
    pub fn data_parts(&self, slot: Kind) -> impl Iterator<Item = &str> {
        self.0
            .iter()
            .filter(move |(item, row)| row.slot == Some(slot) && bionics::def(item).is_none())
            .map(|(item, _)| item.as_str())
    }

    fn fist(&self, item: &str) -> Option<&Fist> {
        self.0.get(item)?.unarmed.as_ref()
    }

    /// The hardest fist the body has; `None` with no arm that can punch.
    pub fn best(&self, body: &Body) -> Option<&Fist> {
        [Side::Left, Side::Right]
            .into_iter()
            .filter_map(|side| self.of_arm(body, side))
            .max_by(|a, b| {
                (a.damage / a.cooldown_ticks as f64)
                    .total_cmp(&(b.damage / b.cooldown_ticks as f64))
            })
    }

    /// `base`, what a natural arm's blow does in a brawl, as this body's best arm delivers it.
    pub fn strike(&self, body: &Body, base: f32) -> Option<f32> {
        let natural = self.fist(NATURAL_ARM)?;
        Some(base * (self.best(body)?.damage / natural.damage) as f32)
    }

    fn of_arm(&self, body: &Body, side: Side) -> Option<&Fist> {
        let arm = body.find(Kind::Arm, side)?;
        match &body.parts[arm].state {
            State::Missing => None,
            State::Fitted { item, .. } => (body.eff(arm) > 0.0).then(|| self.fist(item)).flatten(),
            State::Natural => {
                let hand = body
                    .children(arm)
                    .into_iter()
                    .find(|&i| body.parts[i].kind == Kind::Hand)?;
                if body.chain(arm) <= 0.0 {
                    return None;
                }
                match &body.parts[hand].state {
                    State::Missing => None,
                    State::Fitted { item, .. } => self.fist(item),
                    State::Natural => self.fist(NATURAL_ARM),
                }
            }
        }
    }
}

/// Whether a melee blow lands: a body with less manipulation misses more; a whole one never does.
pub fn melee_lands(manipulation: f32, seed: u64) -> bool {
    Rng::new(seed).chance(manipulation.max(MIN_HIT_CHANCE))
}

/// The hit chance no amount of arm damage goes below.
pub const MIN_HIT_CHANCE: f32 = 0.1;

static LIVE: LazyLock<RwLock<Arc<Registry>>> = LazyLock::new(|| RwLock::new(Arc::new(Registry::shipped())));

/// The rows in force: the shipped ones and what data packs add or replace.
pub fn live() -> Arc<Registry> {
    Arc::clone(&LIVE.read().unwrap_or_else(|e| e.into_inner()))
}

pub fn publish(registry: Registry) {
    *LIVE.write().unwrap_or_else(|e| e.into_inner()) = Arc::new(registry);
}

#[cfg(test)]
mod tests {
    use super::super::body::PartItem;
    use super::super::surgery::{self, Setting};
    use super::*;

    fn fitted(item: &str) -> State {
        State::Fitted {
            item: item.into(),
            efficiency: 1.25,
        }
    }

    fn arm(body: &Body, side: Side) -> usize {
        body.find(Kind::Arm, side).unwrap()
    }

    #[test]
    fn every_prosthetic_takes_its_efficiency_from_a_row() {
        let rows = Registry::shipped();
        for d in &bionics::DEFS {
            assert!(rows.efficiency(d.id).is_some(), "{}", d.id);
        }
    }

    #[test]
    fn one_bionic_arm_hits_harder_than_natural_ones() {
        let fists = Registry::shipped();
        let mut body = Body::new();
        let natural = fists.best(&body).unwrap().native_damage();
        body.force_state(
            arm(&body, Side::Left),
            fitted("foundry_settlements:bionic_arm"),
        );
        let bionic = fists.best(&body).unwrap();
        assert_eq!(bionic.damage, 12.0);
        assert!(bionic.native_damage() > natural);
    }

    #[test]
    fn no_arms_or_bare_wooden_hands_have_no_fist() {
        let fists = Registry::shipped();
        let mut body = Body::new();
        for side in [Side::Left, Side::Right] {
            let hand = body.find(Kind::Hand, side).unwrap();
            body.force_state(hand, fitted("foundry_settlements:wooden_hand"));
        }
        assert!(fists.best(&body).is_none());
        let mut body = Body::new();
        body.force_state(arm(&body, Side::Left), State::Missing);
        assert!(fists.best(&body).is_some());
        body.force_state(arm(&body, Side::Right), State::Missing);
        assert!(fists.best(&body).is_none());
    }

    #[test]
    fn rows_override_and_bad_ones_keep_the_row_before() {
        let mut rows = Registry::shipped();
        rows.insert_json("foundry_settlements:bionic_arm", r#"{"efficiency":1.6}"#).unwrap();
        assert_eq!(rows.efficiency("foundry_settlements:bionic_arm"), Some(1.6));
        for bad in [
            r#"{"efficiency":0}"#,
            r#"{"unarmed":{"damage":9,"damage_type":"a:b","penetration":0,"cooldown_ticks":1}}"#,
            r#"{"efficiency":1,"unarmed":{"damage":0,"damage_type":"a:b","penetration":0,"cooldown_ticks":1}}"#,
            r#"{"efficiency":1,"colour":"red"}"#,
        ] {
            assert!(rows.insert_json("foundry_settlements:bionic_arm", bad).is_err(), "{bad}");
        }
        assert_eq!(rows.efficiency("foundry_settlements:bionic_arm"), Some(1.6));
        assert!(rows.insert_json("test:slot", r#"{"slot":"Arm"}"#).is_err());
        assert!(rows.insert_json("test:slot", r#"{"efficiency":1,"slot":"Torso"}"#).is_err());
        assert!(rows.insert_json("test:empty", "{}").is_err());
    }

    #[test]
    fn a_part_that_exists_only_in_data_is_fitted_and_punches() {
        // A hand slot: no other test lists what fits a hand, and every test shares the rows in force.
        let item = "test_fixture:claw_hand";
        let mut rows = Registry::shipped();
        rows.insert_json(item, r#"{"efficiency":1.4,"slot":"Hand","unarmed":{"damage":20,"damage_type":"foundry_settlements:cut","penetration":0.3,"cooldown_ticks":30}}"#).unwrap();
        assert_eq!(rows.data_parts(Kind::Hand).collect::<Vec<_>>(), [item]);
        publish(rows);

        let whole = Body::new();
        let hand = whole.find(Kind::Hand, Side::Right).unwrap();
        let part = PartItem::artificial(item, 1.0);
        let body = (0..500)
            .find_map(|seed| {
                let mut body = whole.clone();
                let done = surgery::install(&mut body, &mut Rng::new(seed), hand, &part, &Setting::good(10));
                done.is_ok_and(|r| r.success).then_some(body)
            })
            .expect("the install succeeds");
        assert_eq!(body.parts[hand].state, State::Fitted { item: item.into(), efficiency: 1.4 });
        assert_eq!(live().best(&body).unwrap().damage, 20.0);
    }

    #[test]
    fn damaged_arms_miss_and_whole_ones_never_do() {
        let lands = |m: f32| (0..1000).filter(|&seed| melee_lands(m, seed)).count();
        let mut body = Body::new();
        assert_eq!(lands(body.capacities().manipulation), 1000);
        body.force_state(arm(&body, Side::Left), State::Missing);
        let one_armed = lands(body.capacities().manipulation);
        assert!((400..600).contains(&one_armed), "{one_armed}");
        assert!((50..150).contains(&lands(0.0)));
    }

    #[test]
    fn a_brawl_blow_follows_the_arms() {
        let rows = Registry::shipped();
        let mut body = Body::new();
        assert_eq!(rows.strike(&body, 2.0), Some(2.0));
        body.force_state(arm(&body, Side::Left), fitted("foundry_settlements:bionic_arm"));
        assert!(rows.strike(&body, 2.0).unwrap() > 2.9);
        for side in [Side::Left, Side::Right] {
            body.force_state(arm(&body, side), State::Missing);
        }
        assert_eq!(rows.strike(&body, 2.0), None);
    }

    #[test]
    fn low_manipulation_slows_the_fist() {
        let fists = Registry::shipped();
        let fist = fists.best(&Body::new()).unwrap();
        assert_eq!(fist.pace(1.0), 40);
        assert_eq!(fist.pace(0.5), 80);
    }
}
