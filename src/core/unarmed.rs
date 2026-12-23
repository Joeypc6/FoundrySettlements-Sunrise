//! #238: what a colonist hits with when it holds no weapon, from the arms it has (`foundry_body_parts`).

use std::collections::BTreeMap;

use serde::Deserialize;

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

/// Whether a melee blow lands: a body with less manipulation misses more; a whole one never does.
pub fn melee_lands(manipulation: f32, seed: u64) -> bool {
    Rng::new(seed).chance(manipulation.max(MIN_HIT_CHANCE))
}

/// The hit chance no amount of arm damage goes below.
pub const MIN_HIT_CHANCE: f32 = 0.1;

/// Fist rows by part item id (the data file's id).
#[derive(Clone, Debug, Default)]
pub struct Registry(BTreeMap<String, Fist>);

impl Registry {
    pub fn shipped() -> Self {
        let mut registry = Self::default();
        for (name, json) in [
            (
                "natural_arm",
                include_str!("../../data/foundry_settlements/foundry_body_parts/natural_arm.json"),
            ),
            (
                "simple_prosthetic_arm",
                include_str!(
                    "../../data/foundry_settlements/foundry_body_parts/simple_prosthetic_arm.json"
                ),
            ),
            (
                "bionic_arm",
                include_str!("../../data/foundry_settlements/foundry_body_parts/bionic_arm.json"),
            ),
            (
                "advanced_bionic_arm",
                include_str!(
                    "../../data/foundry_settlements/foundry_body_parts/advanced_bionic_arm.json"
                ),
            ),
            (
                "relic_arm",
                include_str!("../../data/foundry_settlements/foundry_body_parts/relic_arm.json"),
            ),
        ] {
            registry
                .insert_json(&format!("foundry_settlements:{name}"), json)
                .expect("shipped fist row");
        }
        registry
    }

    pub fn insert_json(&mut self, id: &str, json: &str) -> Result<(), String> {
        let fist: Fist = serde_json::from_str(json).map_err(|e| e.to_string())?;
        if !(fist.damage.is_finite()
            && fist.damage > 0.0
            && (0.0..=1.0).contains(&fist.penetration)
            && fist.cooldown_ticks > 0)
        {
            return Err(format!("invalid fist: {id}"));
        }
        self.0.insert(id.to_owned(), fist);
        Ok(())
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

    fn of_arm(&self, body: &Body, side: Side) -> Option<&Fist> {
        let arm = body.find(Kind::Arm, side)?;
        match &body.parts[arm].state {
            State::Missing => None,
            State::Fitted { item, .. } => (body.eff(arm) > 0.0).then(|| self.0.get(item)).flatten(),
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
                    State::Fitted { item, .. } => self.0.get(item),
                    State::Natural => self.0.get(NATURAL_ARM),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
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
    fn a_data_only_arm_works_and_rows_override() {
        let mut fists = Registry::shipped();
        fists.insert_json("test:claw_arm", r#"{"damage":20,"damage_type":"foundry_settlements:cut","penetration":0.3,"cooldown_ticks":30}"#).unwrap();
        let mut body = Body::new();
        body.force_state(arm(&body, Side::Right), fitted("test:claw_arm"));
        assert_eq!(fists.best(&body).unwrap().damage, 20.0);
        assert!(
            fists
                .insert_json(
                    "test:bad",
                    r#"{"damage":0,"damage_type":"a:b","penetration":0,"cooldown_ticks":1}"#
                )
                .is_err()
        );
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
    fn low_manipulation_slows_the_fist() {
        let fists = Registry::shipped();
        let fist = fists.best(&Body::new()).unwrap();
        assert_eq!(fist.pace(1.0), 40);
        assert_eq!(fist.pace(0.5), 80);
    }
}
