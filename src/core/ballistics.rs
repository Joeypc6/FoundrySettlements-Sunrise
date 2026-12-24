//! HS8 (#430): the hook for future guns; a bullet takes the same hit, armour, depth and spread steps as any blow.

use super::Hit;
use super::body::{Body, Damage, Rng};
use super::body_armour::{Armour, Landed, apply_hit_profiled};
use super::damage_types::{ArmourCategory, Profile};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BallisticProfile {
    pub base_damage: f32,
    /// Lowers every armour rating on the way in.
    pub armor_penetration: f32,
    /// Extra penetration of armour-piercing ammo.
    pub ap_bonus: f32,
    /// Scales how deep what is left of the bullet travels.
    pub organ_depth_mult: f32,
    /// Share of the blow that carries on to the parent part.
    pub overpenetration_spread: f32,
}

impl BallisticProfile {
    /// `hit` supplies the source and contact point; the profile supplies the damage.
    pub fn apply(
        &self,
        body: &mut Body,
        rng: &mut Rng,
        hit: &Hit,
        armour: Option<&Armour>,
        cleanliness_factor: f32,
    ) -> Landed {
        let damage = self.base_damage.max(0.0);
        let hit = Hit {
            raw: damage,
            fin: damage,
            ..hit.clone()
        };
        let profile = Profile {
            armour: ArmourCategory::Sharp,
            injury: Damage::Bullet,
            bleed: None,
            pain: None,
            organ_reach: None,
            spread: self.overpenetration_spread.clamp(0.0, 1.0),
            destroy: 0.0,
            mechanical: 1.0,
        };
        let penetration = self.armor_penetration + self.ap_bonus;
        apply_hit_profiled(
            body,
            rng,
            &hit,
            armour,
            cleanliness_factor,
            profile.hit_kind(),
            penetration,
            self.organ_depth_mult.max(0.0),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::armour_data::ArmourEntry;
    use crate::core::body::Kind;
    use crate::core::garments::{ArmourRating, Coverage};
    use crate::core::hitboxes::{MELEE_MAX_REACH, Pose, TargetTransform, resolve_ray_hit};

    const ROUND: BallisticProfile = BallisticProfile {
        base_damage: 2.0,
        armor_penetration: 0.0,
        ap_bonus: 0.0,
        organ_depth_mult: 1.0,
        overpenetration_spread: 0.0,
    };

    fn heart_shot() -> Hit {
        let target = TargetTransform {
            pos: [0.0, 0.0, 0.0],
            yaw_deg: 0.0,
            pose: Pose::Standing,
        };
        let ray = resolve_ray_hit([0.03, 1.20, 2.0], [0.0, 0.0, -1.0], MELEE_MAX_REACH, target);
        Hit {
            raw: 0.0,
            fin: 0.0,
            source: "example:bullet".into(),
            weapon: None,
            attacker: None,
            part: None,
            ray: Some(ray),
            height: None,
            aim: None,
            from: None,
            struck_as: None,
        }
    }

    fn shoot(round: BallisticProfile, armour: Option<&Armour>) -> (Body, Landed) {
        let mut body = Body::new();
        let landed = round.apply(&mut body, &mut Rng::new(1), &heart_shot(), armour, 1.0);
        (body, landed)
    }

    #[test]
    fn ap_ammo_gets_through_armour_that_stops_part_of_a_plain_round() {
        let plate = vec![ArmourEntry {
            rating: ArmourRating {
                sharp: 1.0,
                blunt: 0.0,
                heat: 0.0,
            },
            coverage: Coverage::TORSO,
        }];
        let (_, plain) = shoot(ROUND, Some(&plate));
        let (_, piercing) = shoot(
            BallisticProfile {
                armor_penetration: 0.5,
                ap_bonus: 0.5,
                ..ROUND
            },
            Some(&plate),
        );
        assert!(plain.dealt <= ROUND.base_damage / 2.0);
        assert_eq!(piercing.dealt, ROUND.base_damage);
    }

    #[test]
    fn depth_multiplier_reaches_deeper_organs_without_adding_damage() {
        let (body, shallow) = shoot(ROUND, None);
        let (_, deep) = shoot(
            BallisticProfile {
                organ_depth_mult: 3.0,
                ..ROUND
            },
            None,
        );
        assert_eq!(body.parts[shallow.blows[0].part].kind, Kind::Torso);
        assert_eq!(body.parts[deep.blows[0].part].kind, Kind::Heart);
        assert_eq!(deep.dealt, shallow.dealt);
        assert_eq!(
            body.parts[shallow.blows[0].part].injuries[0].kind,
            Damage::Bullet
        );
    }

    #[test]
    fn overpenetration_carries_part_of_the_blow_to_the_parent() {
        let round = BallisticProfile {
            base_damage: 6.0,
            overpenetration_spread: 0.5,
            ..ROUND
        };
        let (body, landed) = shoot(round, None);
        assert_eq!(landed.blows.len(), 2);
        assert_eq!(body.parts[landed.blows[1].part].kind, Kind::Torso);
    }
}
