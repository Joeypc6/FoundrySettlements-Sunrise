//! #218: raid units (raiders, faction people, turned raiders) carry a colonist's body with parts, bleeding,
//! pain and limp. Vanilla health owns death: the body never takes health, it only puts its unit down
//! (specs/DAMAGE-DATA.md).

use super::body::{Body, Damage, HitKind, Rest, Rng};
use super::body_armour::{Armour, HitReport, aimed, apply_hit_kind};
use super::hand_use::{can_hold, working_hands};
use super::hitboxes::HitRay;
use super::{Hit, Slot};
use serde::{Deserialize, Serialize};

/// The vanilla health a colonist's body stands for; a tougher raider's blows are scaled down to it.
pub const BASE_HEALTH: f32 = 20.0;
/// Of the brain's 10 hit points.
const BRAIN_BURN: f32 = 2.0;
/// Ticks in one of the body's hours.
const HOUR: f32 = 1000.0;

/// One blow on a raid unit, as the damage hooks saw it.
#[derive(Clone, Copy, Debug)]
pub struct Strike {
    /// Vanilla damage, already past armour.
    pub amount: f32,
    pub kind: Damage,
    pub height: Option<f32>,
    pub ray: Option<HitRay>,
    /// An NPC attacker's aim skill: it picks the part when no contact point does.
    pub aim: Option<u32>,
}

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

    /// Puts a blow on a unit of `max_health`; an aiming attacker knows the `armour` worn.
    pub fn strike(
        &mut self,
        rng: &mut Rng,
        max_health: f32,
        blow: Strike,
        armour: Option<&Armour>,
    ) -> Option<HitReport> {
        if !(blow.amount > 0.0 && blow.amount.is_finite() && max_health > 0.0) {
            return None;
        }
        let fin = blow.amount * BASE_HEALTH / max_health;
        let hit = Hit {
            raw: fin,
            fin,
            source: "minecraft:mob_attack".into(),
            weapon: None,
            attacker: None,
            part: None,
            ray: blow.ray,
            height: blow.height,
            aim: blow.aim,
            from: None,
            struck_as: None,
        };
        let kind = HitKind::Wound(blow.kind);
        let chosen = aimed(&self.body, rng, &hit, kind, armour);
        let landed = apply_hit_kind(
            &mut self.body,
            rng,
            chosen.as_ref().unwrap_or(&hit),
            None,
            1.0,
            kind,
            0.0,
        );
        landed.report(&self.body)
    }

    /// A small burn on the brain, never a deadly one.
    pub fn burn_brain(&mut self) {
        for part in self.body.all(super::body::Kind::Brain) {
            self.body.hurt(part, BRAIN_BURN, Damage::Electric);
        }
    }

    /// `ticks` of bleeding and healing.
    pub fn pass(&mut self, rng: &mut Rng, ticks: u64) {
        self.body.tick(rng, ticks as f32 / HOUR, Rest::Active);
    }

    /// #582: whether the unit's hands can keep an item in `slot`; `two_handed` is a bow or a crossbow.
    pub fn may_hold(&self, slot: Slot, two_handed: bool, min_efficiency: f32) -> bool {
        can_hold(working_hands(&self.body, min_efficiency), slot, two_handed)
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
