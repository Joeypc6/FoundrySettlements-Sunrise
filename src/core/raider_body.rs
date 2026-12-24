//! #218: raid units (raiders, faction people, turned raiders) carry a colonist's body with parts, bleeding,
//! pain and limp. Vanilla health owns death: the body never takes health, it only puts its unit down
//! (specs/DAMAGE-DATA.md).

use super::Hit;
use super::body::{Body, Damage, HitKind, Rest, Rng};
use super::body_armour::{HitReport, apply_hit_kind};
use super::hitboxes::HitRay;
use serde::{Deserialize, Serialize};

/// The vanilla health a colonist's body stands for; a tougher raider's blows are scaled down to it.
pub const BASE_HEALTH: f32 = 20.0;
/// Ticks in one of the body's hours.
const HOUR: f32 = 1000.0;

/// What is saved on a raid unit once it has been hurt.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Wounds {
    pub body: Body,
    /// When a fatal wound first laid it down.
    #[serde(default)]
    pub mortal_since: Option<u64>,
}

impl Wounds {
    pub fn new() -> Wounds {
        Wounds {
            body: Body::new(),
            mortal_since: None,
        }
    }

    /// Puts a blow of `amount` vanilla damage, already past armour, on a unit of `max_health`.
    pub fn strike(
        &mut self,
        rng: &mut Rng,
        amount: f32,
        max_health: f32,
        kind: Damage,
        height: Option<f32>,
        ray: Option<HitRay>,
    ) -> Option<HitReport> {
        if !(amount > 0.0 && amount.is_finite() && max_health > 0.0) {
            return None;
        }
        let fin = amount * BASE_HEALTH / max_health;
        let hit = Hit {
            raw: fin,
            fin,
            source: "minecraft:mob_attack".into(),
            weapon: None,
            attacker: None,
            part: None,
            ray,
            height,
            aim: None,
            from: None,
        };
        let landed = apply_hit_kind(
            &mut self.body,
            rng,
            &hit,
            None,
            1.0,
            HitKind::Wound(kind),
            0.0,
        );
        landed.report(&self.body)
    }

    /// `ticks` of bleeding and healing.
    pub fn pass(&mut self, rng: &mut Rng, ticks: u64) {
        self.body.tick(rng, ticks as f32 / HOUR, Rest::Active);
    }

    /// Too hurt to stand: a fatal wound, pain or blood loss, or no leg to walk on.
    pub fn is_down(&self) -> bool {
        if self.body.death().is_some() {
            return true;
        }
        let capacities = self.body.capacities();
        capacities.is_downed() || capacities.moving <= 0.0
    }
}

impl Default for Wounds {
    fn default() -> Wounds {
        Wounds::new()
    }
}
