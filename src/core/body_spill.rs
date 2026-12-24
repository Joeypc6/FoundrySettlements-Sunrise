//! Damage beyond a destroyed part spills to its parent and, for blunt and burn, its neighbours.

use super::body::{Blow, Body, Damage, HurtCtx, Kind, Side};

/// Share of the excess that carries on.
const SHARE: f32 = 0.35;
const WIDE_SHARE: f32 = 0.6;
/// Most body points one blow can spill.
pub const SPILL_CAP: f32 = 9.0;
/// Smaller portions make no wound.
const MIN_PORTION: f32 = 1.0;

fn is_wide(kind: Damage) -> bool {
    matches!(kind, Damage::Blunt | Damage::Burn | Damage::Bomb)
}

impl Body {
    /// The parent (the torso for an arm or leg), then the outer parts next to a wide blow.
    fn spill_targets(&self, idx: usize, wide: bool) -> Vec<usize> {
        let part = &self.parts[idx];
        let parent = part.parent.or_else(|| matches!(part.kind, Kind::Arm | Kind::Leg).then(|| self.find(Kind::Torso, Side::Center)).flatten());
        let Some(parent) = parent.filter(|&p| !self.is_missing(p)) else { return Vec::new() };
        let mut out = vec![parent];
        if wide && !part.inside && part.parent.is_some() {
            let digit = matches!(part.kind, Kind::Finger | Kind::Toe);
            out.extend(self.children(parent).into_iter().filter(|&i| {
                let other = &self.parts[i];
                i != idx
                    && !other.inside
                    && !self.is_missing(i)
                    && (part.side == Side::Center || other.side == Side::Center || other.side == part.side)
                    && (!digit || other.index.abs_diff(part.index) == 1)
            }));
        }
        out
    }

    /// [`Body::hurt_ctx_profile`] plus the spill of a destroying blow; the aimed blow comes first.
    pub fn hurt_spill(&mut self, idx: usize, amount: f32, kind: Damage, ctx: HurtCtx, bleed: Option<f32>, pain: Option<f32>) -> Vec<Blow> {
        let idx = self.landing(idx);
        let left = self.parts[idx].hp();
        let first = self.hurt_ctx_profile(idx, amount, kind, ctx, bleed, pain);
        let destroyed = !first.destroyed.is_empty() && first.death.is_none();
        let mut blows = vec![first];
        if !destroyed {
            return blows;
        }
        let wide = is_wide(kind);
        let total = ((amount - left) * if wide { WIDE_SHARE } else { SHARE }).min(SPILL_CAP);
        let targets = self.spill_targets(idx, wide);
        let Some((&parent, near)) = targets.split_first() else { return blows };
        let split = !near.is_empty() && total * 0.5 / near.len() as f32 >= MIN_PORTION;
        let mut portions = vec![(parent, if split { total * 0.5 } else { total })];
        if split {
            portions.extend(near.iter().map(|&i| (i, total * 0.5 / near.len() as f32)));
        }
        for (target, portion) in portions {
            if portion >= MIN_PORTION && !self.is_missing(target) {
                blows.push(self.hurt_ctx_profile(target, portion, kind, ctx, bleed, pain));
            }
        }
        blows
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::body::{Death, Rng};

    fn at(b: &Body, kind: Kind, side: Side) -> usize {
        b.find(kind, side).unwrap()
    }

    fn spill(b: &mut Body, idx: usize, amount: f32, kind: Damage) -> Vec<Blow> {
        b.hurt_spill(idx, amount, kind, HurtCtx::default(), None, None)
    }

    #[test]
    fn a_part_that_survives_spills_nothing() {
        let mut b = Body::new();
        let hand = at(&b, Kind::Hand, Side::Left);
        assert_eq!(spill(&mut b, hand, 19.0, Damage::Blunt).len(), 1);
    }

    #[test]
    fn excess_goes_to_the_parent_capped() {
        let mut b = Body::new();
        let hand = at(&b, Kind::Hand, Side::Left);
        let blows = spill(&mut b, hand, 30.0, Damage::Cut);
        assert_eq!(blows.len(), 2);
        assert_eq!(blows[1].part, at(&b, Kind::Arm, Side::Left));
        assert!((blows[1].damage - 10.0 * SHARE).abs() < 1e-3);

        let arm = at(&b, Kind::Arm, Side::Right);
        let blows = spill(&mut b, arm, 200.0, Damage::Stab);
        assert_eq!(blows[1].part, at(&b, Kind::Torso, Side::Center));
        assert_eq!(blows[1].damage, SPILL_CAP);
    }

    #[test]
    fn blunt_and_burn_spread_wider() {
        for kind in [Damage::Blunt, Damage::Burn] {
            let mut b = Body::new();
            let finger = at(&b, Kind::Finger, Side::Left);
            let blows = spill(&mut b, finger, 20.0, kind);
            assert_eq!(blows.len(), 3);
            assert_eq!(blows[1].part, at(&b, Kind::Hand, Side::Left));
            assert_eq!((b.parts[blows[2].part].kind, b.parts[blows[2].part].index), (Kind::Finger, 1));
            assert!((blows[1].damage + blows[2].damage - 12.0 * WIDE_SHARE).abs() < 1e-3);
        }
        let mut b = Body::new();
        let finger = at(&b, Kind::Finger, Side::Left);
        assert_eq!(spill(&mut b, finger, 20.0, Damage::Cut).len(), 2);
    }

    #[test]
    fn a_tiny_excess_and_a_vital_part_spill_nothing() {
        let mut b = Body::new();
        let hand = at(&b, Kind::Hand, Side::Left);
        assert_eq!(spill(&mut b, hand, 21.0, Damage::Cut).len(), 1);
        let torso = at(&b, Kind::Torso, Side::Center);
        let blows = spill(&mut b, torso, 100.0, Damage::Blunt);
        assert_eq!((blows.len(), blows[0].death), (1, Some(Death::Torso)));
    }

    #[test]
    fn a_combat_hit_spills() {
        let mut b = Body::new();
        let hit = crate::core::Hit {
            height: None,
            aim: None,
            raw: 10.0,
            fin: 10.0,
            source: "minecraft:player_attack".into(),
            weapon: Some("minecraft:iron_sword".into()),
            attacker: None,
            part: Some((Kind::Hand, Side::Left)),
            ray: None,
            from: None,
            struck_as: None,
        };
        let landed = crate::core::body_armour::apply_hit(&mut b, &mut Rng::new(1), &hit, None);
        assert_eq!(landed.blows.len(), 2);
        assert_eq!(landed.blows[1].part, at(&b, Kind::Arm, Side::Left));
    }
}
