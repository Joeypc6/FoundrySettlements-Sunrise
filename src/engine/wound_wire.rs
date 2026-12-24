use crate::core::body::{Body, Damage, Kind, Side, State};
use crate::core::gore::MAX_WOUNDS;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum VisiblePart {
    Head = 0, Torso = 1, LeftArm = 2, RightArm = 3, LeftHand = 4, RightHand = 5,
    LeftLeg = 6, RightLeg = 7, LeftFoot = 8, RightFoot = 9, LeftEye = 10, RightEye = 11,
    LeftEar = 12, RightEar = 13, Jaw = 14, Nose = 15, LeftFinger = 16, RightFinger = 17,
    LeftToe = 18, RightToe = 19, Neck = 20,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum WireKind { Cut = 0, Burn = 1, Infection = 2, Bleeding = 3, Frostbite = 4, Scar = 5 }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WoundWire { pub part: VisiblePart, pub kind: WireKind, pub severe: bool, pub tended: bool, pub seed: u8 }

impl WoundWire {
    pub fn encode(self) -> u16 {
        self.part as u16 | ((self.kind as u16) << 5) | ((self.severe as u16) << 8)
            | ((self.tended as u16) << 9) | (((self.seed & 15) as u16) << 10)
    }
    pub fn decode(raw: u16) -> Option<Self> {
        if raw & 0xc000 != 0 { return None; }
        let part = match raw & 31 {
            0 => VisiblePart::Head, 1 => VisiblePart::Torso, 2 => VisiblePart::LeftArm, 3 => VisiblePart::RightArm,
            4 => VisiblePart::LeftHand, 5 => VisiblePart::RightHand, 6 => VisiblePart::LeftLeg, 7 => VisiblePart::RightLeg,
            8 => VisiblePart::LeftFoot, 9 => VisiblePart::RightFoot, 10 => VisiblePart::LeftEye, 11 => VisiblePart::RightEye,
            12 => VisiblePart::LeftEar, 13 => VisiblePart::RightEar, 14 => VisiblePart::Jaw, 15 => VisiblePart::Nose,
            16 => VisiblePart::LeftFinger, 17 => VisiblePart::RightFinger, 18 => VisiblePart::LeftToe, 19 => VisiblePart::RightToe, 20 => VisiblePart::Neck,
            _ => return None,
        };
        let kind = match (raw >> 5) & 7 { 0 => WireKind::Cut, 1 => WireKind::Burn, 2 => WireKind::Infection, 3 => WireKind::Bleeding, 4 => WireKind::Frostbite, 5 => WireKind::Scar, _ => return None };
        Some(Self { part, kind, severe: raw & 256 != 0, tended: raw & 512 != 0, seed: ((raw >> 10) & 15) as u8 })
    }
}

fn visible_part(kind: Kind, side: Side) -> Option<VisiblePart> {
    use VisiblePart::*;
    Some(match (kind, side) {
        (Kind::Head, Side::Center) => Head, (Kind::Torso, Side::Center) => Torso,
        (Kind::Neck, Side::Center) => Neck,
        (Kind::Arm, Side::Left) => LeftArm, (Kind::Arm, Side::Right) => RightArm,
        (Kind::Hand, Side::Left) => LeftHand, (Kind::Hand, Side::Right) => RightHand,
        (Kind::Leg, Side::Left) => LeftLeg, (Kind::Leg, Side::Right) => RightLeg,
        (Kind::Foot, Side::Left) => LeftFoot, (Kind::Foot, Side::Right) => RightFoot,
        (Kind::Eye, Side::Left) => LeftEye, (Kind::Eye, Side::Right) => RightEye,
        (Kind::Ear, Side::Left) => LeftEar, (Kind::Ear, Side::Right) => RightEar,
        (Kind::Jaw, Side::Center) => Jaw, (Kind::Nose, Side::Center) => Nose,
        (Kind::Finger, Side::Left) => LeftFinger, (Kind::Finger, Side::Right) => RightFinger,
        (Kind::Toe, Side::Left) => LeftToe, (Kind::Toe, Side::Right) => RightToe,
        _ => return None,
    })
}

pub fn encode_body(body: &Body) -> Vec<u16> {
    let mut wounds = Vec::new();
    let mut scars = Vec::new();
    let mut spent = Vec::new();
    for (index, part) in body.parts.iter().enumerate() {
        let Some(visible) = visible_part(part.kind, part.side) else { continue };
        if part.inside { continue; }
        let mut ancestor = Some(index);
        let mut valid = true;
        for _ in 0..=body.parts.len() {
            let Some(i) = ancestor else { break };
            let Some(p) = body.parts.get(i) else { valid = false; break };
            if !matches!(p.state, State::Natural) { valid = false; break; }
            ancestor = p.parent;
        }
        if !valid || ancestor.is_some() { continue; }
        if part.scar_marks != 0 {
            for (bit, seed) in [1_u8, 2].into_iter().zip(part.scar_seeds) {
                if part.scar_marks & bit != 0 {
                    scars.push(WoundWire { part: visible, kind: WireKind::Scar, severe: bit == 2, tended: false, seed }.encode());
                }
            }
        }
        let visual_seeds = part.visual_seeds();
        for (injury_index, injury) in part.injuries.iter().enumerate() {
            if !injury.hp.is_finite() || !injury.original.is_finite() || injury.original <= 0.0 || !injury.rate.is_finite() || injury.rate < 0.0 { continue; }
            // An emergency bandage is on the wound too, though it still waits for a doctor.
            let tended = injury.tended.is_some() || injury.bandaged;
            let halo = injury.infection.filter(|infection| infection.severity.is_finite()).map(|infection| (infection.severity, WoundWire {
                part: visible, kind: WireKind::Infection, severe: infection.severity >= 0.5, tended, seed: visual_seeds[injury_index],
            }.encode()));
            if injury.hp <= 0.0 {
                spent.extend(halo);
                continue;
            }
            let kind = if injury.cold_visual { WireKind::Frostbite } else if injury.age.is_finite() && injury.bleeding() > 0.0 { WireKind::Bleeding } else { match injury.kind {
                Damage::Burn | Damage::Electric => WireKind::Burn,
                Damage::Frostbite => WireKind::Frostbite,
                Damage::Cut | Damage::Stab | Damage::Bullet | Damage::Bite | Damage::Scratch | Damage::Bomb => WireKind::Cut,
                Damage::Blunt => continue,
            }};
            let wire = WoundWire { part: visible, kind, severe: injury.hp >= 5.0, tended, seed: visual_seeds[injury_index] };
            wounds.push((injury.hp, wire.encode(), halo.map(|(_, code)| code)));
        }
    }
    wounds.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    spent.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    let mut result = Vec::new();
    let mut halos = Vec::new();
    for (_, wire, halo) in wounds.into_iter().take(MAX_WOUNDS) {
        result.push(wire);
        if let Some(halo) = halo { halos.push(halo); }
    }
    halos.extend(spent.into_iter().map(|(_, code)| code));
    result.extend(halos.into_iter().take(MAX_WOUNDS - result.len()));
    result.extend(scars.into_iter().take(MAX_WOUNDS - result.len()));
    result
}

/// Gives everybody their own places for wounds: a body numbers the wounds of each part from the same start.
pub fn of_person(mut wounds: Vec<u16>, uuid: u128) -> Vec<u16> {
    for raw in &mut wounds {
        let Some(wire) = WoundWire::decode(*raw) else { continue };
        let mut h = (uuid as u64) ^ ((uuid >> 64) as u64) ^ (wire.part as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        h = (h ^ (h >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        *raw = WoundWire { seed: wire.seed.wrapping_add((h >> 60) as u8) & 15, ..wire }.encode();
    }
    wounds
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::body::{Infection, Injury};
    #[test]
    fn people_wear_the_same_wound_in_different_places() {
        let mut body = Body::new();
        let i = body.parts.iter().position(|p| p.kind == Kind::Torso).unwrap();
        body.parts[i].injuries.extend((0..3).map(|_| Injury::new(Damage::Cut, 3.0, 0.0)));
        body.parts[i].injuries[0].infection = Some(Infection { severity: 0.8, immunity: 0.0, tended_q: None, tended_left: 0.0 });
        let seeds = |who: u128| of_person(encode_body(&body), who).into_iter().map(|raw| WoundWire::decode(raw).unwrap()).map(|w| (w.kind, w.seed)).collect::<Vec<_>>();
        assert_eq!(seeds(5), seeds(5));
        let mut firsts = std::collections::BTreeSet::new();
        for who in 0..64_u128 {
            let marks = seeds(who << 64 | who * 7919);
            let cuts: std::collections::BTreeSet<u8> = marks.iter().filter(|m| m.0 == WireKind::Cut).map(|m| m.1).collect();
            assert_eq!(cuts.len(), 3, "each cut keeps its own place");
            assert!(marks.iter().filter(|m| m.0 == WireKind::Infection).all(|m| cuts.contains(&m.1)));
            firsts.insert(marks[0].1);
        }
        assert!(firsts.len() >= 12, "{firsts:?}");
    }
    #[test]
    fn layout_and_invalid_codes() {
        let w = WoundWire { part: VisiblePart::RightLeg, kind: WireKind::Burn, severe: true, tended: true, seed: 13 };
        assert_eq!(w.encode(), 7 | (1 << 5) | (1 << 8) | (1 << 9) | (13 << 10));
        assert_eq!(WoundWire::decode(w.encode()), Some(w));
        for value in [31, 21, 6 << 5, 7 << 5, 0x4000, 0x8000] { assert_eq!(WoundWire::decode(value), None); }
    }
    #[test]
    fn kinds_keep_their_codes_and_roundtrip() {
        for (kind, code) in [(WireKind::Cut, 0), (WireKind::Burn, 1), (WireKind::Infection, 2), (WireKind::Bleeding, 3), (WireKind::Frostbite, 4), (WireKind::Scar, 5)] {
            let wire = WoundWire { part: VisiblePart::Nose, kind, severe: true, tended: false, seed: 7 };
            assert_eq!((wire.encode() >> 5) & 7, code);
            assert_eq!(WoundWire::decode(wire.encode()), Some(wire));
        }
    }
    #[test]
    fn healed_scar_wire_roundtrips_after_live_wounds_and_respects_cap() {
        let mut body = Body::new();
        let i = body.parts.iter().position(|p| p.kind == Kind::Nose).unwrap();
        body.parts[i].scar_marks = 3;
        let encoded = encode_body(&body);
        assert_eq!(encoded.len(), 2);
        assert!(encoded.iter().all(|raw| WoundWire::decode(*raw).unwrap().kind == WireKind::Scar));
        body.parts[i].injuries.extend((0..MAX_WOUNDS).map(|_| Injury::new(Damage::Cut, 8.0, 0.0)));
        let encoded = encode_body(&body);
        assert_eq!(encoded.len(), MAX_WOUNDS);
        assert!(encoded.iter().all(|raw| WoundWire::decode(*raw).unwrap().kind != WireKind::Scar));
    }
    #[test]
    fn frostbite_tracks_severity_and_healing() {
        let mut body = Body::new();
        let i = body.parts.iter().position(|p| p.kind == Kind::Nose).unwrap();
        let mut injury = Injury::new(Damage::Burn, 6.0, 0.0);
        injury.cold_visual = true;
        body.parts[i].injuries.push(injury);
        let severe = WoundWire::decode(encode_body(&body)[0]).unwrap();
        assert_eq!((severe.part, severe.kind, severe.severe), (VisiblePart::Nose, WireKind::Frostbite, true));
        body.parts[i].injuries[0].hp = 2.0;
        let mild = WoundWire::decode(encode_body(&body)[0]).unwrap();
        assert_eq!(mild.kind, WireKind::Frostbite);
        assert!(!mild.severe);
        assert_eq!(mild.seed, severe.seed);
        body.parts[i].injuries[0].hp = 0.0;
        assert!(encode_body(&body).is_empty());
    }
    #[test]
    fn strongest_are_bounded_and_seed_survives_healing() {
        let mut body = Body::new();
        let i = body.parts.iter().position(|p| p.kind == Kind::Arm && p.side == Side::Left).unwrap();
        for hp in 1..=8 { body.parts[i].injuries.push(Injury::new(Damage::Cut, hp as f32, 0.002)); }
        let before = encode_body(&body);
        assert_eq!(before.len(), MAX_WOUNDS);
        assert!(before.iter().take(4).all(|w| WoundWire::decode(*w).unwrap().severe));
        let retained = before[1];
        body.parts[i].injuries.pop();
        assert!(encode_body(&body).contains(&retained));
        body.parts[i].injuries.push(Injury::new(Damage::Burn, f32::NAN, 0.0));
        assert_eq!(encode_body(&body).len(), MAX_WOUNDS);
        body.parts[i].state = State::Missing;
        assert!(encode_body(&body).is_empty());
    }
    #[test]
    fn bleeding_tracks_live_flow() {
        let mut body = Body::new();
        let i = body.parts.iter().position(|p| p.kind == Kind::Arm && p.side == Side::Left).unwrap();
        body.parts[i].injuries.push(Injury::new(Damage::Cut, 3.0, 0.002));
        assert_eq!(WoundWire::decode(encode_body(&body)[0]).unwrap().kind, WireKind::Bleeding);
        body.parts[i].injuries[0].tended = Some(1.0);
        let wound = WoundWire::decode(encode_body(&body)[0]).unwrap();
        assert_eq!(wound.kind, WireKind::Cut);
        assert!(wound.tended);
    }
    #[test]
    fn an_emergency_bandage_shows_before_a_doctor_tends() {
        let mut body = Body::new();
        let i = body.parts.iter().position(|p| p.kind == Kind::Arm && p.side == Side::Left).unwrap();
        body.parts[i].injuries.push(Injury::new(Damage::Cut, 6.0, 0.002));
        body.parts[i].injuries.push(Injury::new(Damage::Burn, 2.0, 0.0));
        let shown = |body: &Body| encode_body(body).into_iter().map(|raw| WoundWire::decode(raw).unwrap()).map(|w| (w.kind, w.tended)).collect::<Vec<_>>();
        assert_eq!(shown(&body), [(WireKind::Bleeding, false), (WireKind::Burn, false)]);
        body.bandage();
        assert!(body.parts[i].injuries.iter().all(|w| w.tended.is_none()));
        // Only what bled is under it.
        assert_eq!(shown(&body), [(WireKind::Cut, true), (WireKind::Burn, false)]);
    }
    #[test]
    fn a_neck_wound_is_sent() {
        let mut body = Body::new();
        let i = body.parts.iter().position(|p| p.kind == Kind::Neck).unwrap();
        body.parts[i].injuries.push(Injury::new(Damage::Stab, 6.0, 0.002));
        let wire = WoundWire::decode(encode_body(&body)[0]).unwrap();
        assert_eq!((wire.part, wire.kind, wire.severe), (VisiblePart::Neck, WireKind::Bleeding, true));
    }
    #[test]
    fn infection_halo_tracks_severity_and_cure_preserves_source() {
        for (damage, rate, kind) in [(Damage::Cut, 0.0, WireKind::Cut), (Damage::Burn, 0.0, WireKind::Burn), (Damage::Cut, 0.002, WireKind::Bleeding)] {
            let mut body = Body::new();
            let i = body.parts.iter().position(|p| p.kind == Kind::Arm && p.side == Side::Left).unwrap();
            let mut injury = Injury::new(damage, 6.0, rate);
            injury.infection = Some(Infection { severity: 0.1, immunity: 0.0, tended_q: None, tended_left: 0.0 });
            body.parts[i].injuries.push(injury);
            let low = encode_body(&body);
            assert_eq!(low.len(), 2);
            let source = WoundWire::decode(low[0]).unwrap();
            let halo = WoundWire::decode(low[1]).unwrap();
            assert_eq!(source.kind, kind);
            assert!(source.severe);
            assert_eq!((halo.kind, halo.severe, halo.part, halo.seed), (WireKind::Infection, false, source.part, source.seed));
            body.parts[i].injuries[0].hp = 2.0;
            body.parts[i].injuries[0].infection.as_mut().unwrap().severity = 0.8;
            let high = encode_body(&body);
            let healed_source = WoundWire::decode(high[0]).unwrap();
            let high_halo = WoundWire::decode(high[1]).unwrap();
            assert_eq!((healed_source.kind, healed_source.severe, healed_source.seed), (kind, false, source.seed));
            assert_eq!((high_halo.kind, high_halo.severe, high_halo.seed), (WireKind::Infection, true, source.seed));
            body.parts[i].injuries[0].infection = None;
            assert_eq!(encode_body(&body), [high[0]]);
        }
    }
    #[test]
    fn infection_halos_use_only_spare_slots() {
        let mut body = Body::new();
        let i = body.parts.iter().position(|p| p.kind == Kind::Arm && p.side == Side::Left).unwrap();
        for hp in 1..=5 {
            let mut injury = Injury::new(Damage::Cut, hp as f32, 0.0);
            injury.infection = Some(Infection { severity: 0.8, immunity: 0.0, tended_q: None, tended_left: 0.0 });
            body.parts[i].injuries.push(injury);
        }
        let encoded = encode_body(&body);
        assert_eq!(encoded.len(), MAX_WOUNDS);
        assert_eq!(encoded.iter().filter(|wire| WoundWire::decode(**wire).unwrap().kind == WireKind::Cut).count(), 5);
        let halo = WoundWire::decode(encoded[5]).unwrap();
        let source = WoundWire::decode(encoded[0]).unwrap();
        assert_eq!((halo.kind, halo.part, halo.seed), (WireKind::Infection, source.part, source.seed));
        body.parts[i].injuries.push(Injury::new(Damage::Burn, 10.0, 0.0));
        assert!(encode_body(&body).iter().all(|wire| WoundWire::decode(*wire).unwrap().kind != WireKind::Infection));
    }
    fn infected(hp: f32, severity: f32) -> Injury {
        let mut injury = Injury::new(Damage::Cut, 6.0, 0.0);
        injury.hp = hp;
        injury.infection = Some(Infection { severity, immunity: 0.0, tended_q: None, tended_left: 0.0 });
        injury
    }
    fn arm(body: &Body) -> usize {
        body.parts.iter().position(|p| p.kind == Kind::Arm && p.side == Side::Left).unwrap()
    }
    #[test]
    fn spent_infected_wound_keeps_its_halo_until_cured() {
        let mut body = Body::new();
        let i = arm(&body);
        for severity in [0.0, 0.2, 0.9] {
            body.parts[i].injuries = vec![infected(0.0, severity)];
            let encoded = encode_body(&body);
            assert_eq!(encoded.len(), 1);
            let halo = WoundWire::decode(encoded[0]).unwrap();
            assert_eq!((halo.part, halo.kind, halo.severe), (VisiblePart::LeftArm, WireKind::Infection, severity >= 0.5));
        }
        body.parts[i].injuries[0].infection.as_mut().unwrap().immunity = 1.0;
        assert_eq!(encode_body(&body).len(), 1);
        body.parts[i].injuries[0].infection = None;
        assert!(encode_body(&body).is_empty());
    }
    #[test]
    fn spent_wound_halo_keeps_the_seed_of_the_open_wound() {
        let mut body = Body::new();
        let i = arm(&body);
        body.parts[i].injuries = vec![Injury::new(Damage::Burn, 4.0, 0.0), infected(3.0, 0.7)];
        let open = encode_body(&body);
        body.parts[i].injuries[1].hp = 0.0;
        assert_eq!(encode_body(&body), [open[0], open[2]]);
    }
    #[test]
    fn non_finite_severity_draws_no_halo() {
        let mut body = Body::new();
        let i = arm(&body);
        for severity in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            body.parts[i].injuries = vec![infected(0.0, severity)];
            assert!(encode_body(&body).is_empty());
            body.parts[i].injuries = vec![infected(3.0, severity)];
            assert_eq!(encode_body(&body).len(), 1);
        }
    }
    #[test]
    fn spent_halos_follow_live_wounds_worst_first_within_the_cap() {
        let mut body = Body::new();
        let i = arm(&body);
        body.parts[i].scar_marks = 3;
        body.parts[i].injuries = (0..MAX_WOUNDS).map(|_| infected(0.0, 0.1)).collect();
        body.parts[i].injuries.push(infected(0.0, 0.9));
        let encoded = encode_body(&body);
        assert_eq!(encoded.len(), MAX_WOUNDS);
        let first = WoundWire::decode(encoded[0]).unwrap();
        assert_eq!((first.kind, first.severe), (WireKind::Infection, true));
        assert!(encoded.iter().all(|raw| WoundWire::decode(*raw).unwrap().kind == WireKind::Infection));
        body.parts[i].injuries.push(infected(2.0, 0.1));
        let kinds: Vec<_> = encode_body(&body).iter().map(|raw| WoundWire::decode(*raw).unwrap()).map(|w| (w.kind, w.severe)).collect();
        assert_eq!(kinds[..3], [(WireKind::Cut, false), (WireKind::Infection, false), (WireKind::Infection, true)]);
        assert_eq!(kinds.len(), MAX_WOUNDS);
        body.parts[i].injuries.extend((0..MAX_WOUNDS).map(|_| Injury::new(Damage::Cut, 8.0, 0.0)));
        assert!(encode_body(&body).iter().all(|raw| WoundWire::decode(*raw).unwrap().kind == WireKind::Cut));
    }
    #[test]
    fn invalid_injuries_and_replaced_ancestors_are_ignored() {
        let mut body = Body::new();
        let hand = body.parts.iter().position(|p| p.kind == Kind::Hand && p.side == Side::Left).unwrap();
        let arm = body.parts[hand].parent.unwrap();
        body.parts[hand].injuries.push(Injury::new(Damage::Cut, 3.0, 0.002));
        body.parts[hand].injuries.push(Injury::new(Damage::Cut, f32::NAN, 0.002));
        assert_eq!(encode_body(&body).len(), 1);
        body.parts[arm].state = State::Fitted { item: "prosthetic".into(), efficiency: 1.0 };
        assert!(encode_body(&body).is_empty());
    }
}
