//! Debug (op): puts wounds in a state that otherwise takes days or luck, for looking at how they are drawn.

use super::body::{Body, Damage, Infection};
use super::chronic::ConditionKind;
use super::disease_outbreak::Disease;
use super::health::{CreatureBody, MARK_BURN, MARK_CUT, MARK_FROST, MARK_SCAR, MARK_SCAR_BURN};

/// Gives the worst open wound an infection of `severity`; 0 cures it. False without an open wound.
pub fn infect(body: &mut Body, severity: f32) -> bool {
    let open = body
        .parts
        .iter_mut()
        .filter(|p| !p.inside)
        .flat_map(|p| p.injuries.iter_mut())
        .filter(|i| i.kind != Damage::Blunt && i.hp > 0.0);
    let Some(worst) = open.max_by(|a, b| a.hp.total_cmp(&b.hp)) else {
        return false;
    };
    worst.infection = (severity > 0.0).then_some(Infection {
        severity,
        immunity: 0.0,
        tended_q: None,
        tended_left: 0.0,
    });
    true
}

/// Dresses every wound as a good doctor would; how many it dressed.
pub fn tend(body: &mut Body) -> usize {
    let mut dressed = 0;
    for injury in body
        .parts
        .iter_mut()
        .flat_map(|p| p.injuries.iter_mut())
        .filter(|i| i.tended.is_none())
    {
        injury.tended = Some(1.0);
        dressed += 1;
    }
    dressed
}

/// Heals every wound to the scar it can leave; how many scars there are.
pub fn scar(body: &mut Body) -> usize {
    let mut scars = 0;
    for part in &mut body.parts {
        let seeds = part.visual_seeds();
        for (injury, seed) in std::mem::take(&mut part.injuries).into_iter().zip(seeds) {
            let slot = match injury.kind {
                Damage::Burn | Damage::Electric if !injury.cold_visual => 1,
                Damage::Cut | Damage::Bomb => 0,
                _ => continue,
            };
            if part.scar_marks & (1 << slot) == 0 {
                part.scar_marks |= 1 << slot;
                part.scar_seeds[slot] = seed;
                scars += usize::from(!part.inside);
            }
        }
    }
    scars
}

/// Makes the body ill: an illness or a lasting condition by its saved name, `none` cures all of them. False for an unknown
/// name, or a condition it already has.
pub fn sicken(body: &mut Body, kind: &str) -> bool {
    let name = || serde_json::Value::from(kind);
    if kind == "none" {
        body.disease = None;
        body.conditions.clear();
        true
    } else if let Ok(disease) = serde_json::from_value(name()) {
        body.disease = Some(Disease::new(disease));
        true
    } else {
        serde_json::from_value::<ConditionKind>(name())
            .is_ok_and(|k| body.catch(k, if k.passes() { 1.0 } else { 0.5 }, 0))
    }
}

/// What [`mark`] can do to a mob's part.
pub const KINDS: [&str; 11] = [
    "cut",
    "deep_cut",
    "burn",
    "deep_burn",
    "frost",
    "deep_frost",
    "bleed",
    "bandage",
    "lame",
    "scar",
    "burn_scar",
];

/// Wounds a part of a mob the way `kind` says; false for an unknown kind or part.
pub fn mark(body: &mut CreatureBody, kind: &str, part: &str) -> bool {
    let Some(index) = body
        .parts
        .iter()
        .position(|p| p.name == part && !p.inside && !p.missing)
    else {
        return false;
    };
    let mark = match kind {
        "cut" | "deep_cut" | "bleed" => MARK_CUT,
        "burn" | "deep_burn" => MARK_BURN,
        "frost" | "deep_frost" => MARK_FROST,
        "bandage" | "lame" | "scar" | "burn_scar" => 0,
        _ => return false,
    };
    if mark != 0 {
        body.mark(mark, kind.starts_with("deep_"), part);
    }
    let part = &mut body.parts[index];
    match kind {
        "scar" => part.marks |= MARK_SCAR,
        "burn_scar" => part.marks |= MARK_SCAR | MARK_SCAR_BURN,
        "bandage" => (part.dressed, part.bleed) = (true, 0.0),
        "bleed" => part.bleed = part.bleed.max(0.4),
        _ => {}
    }
    // An unharmed part closes its marks once the mob is at full health.
    let least = if kind == "lame" { 0.8 } else { 0.1 };
    part.damage = part.damage.max(part.max_hp * least);
    true
}

impl super::camp::Camp {
    /// Changes the body of colonist `i` with one of the functions above; the camp reads it at once.
    pub fn debug_wounds<R>(
        &mut self,
        i: usize,
        w: &mut dyn super::World,
        now: u64,
        change: impl FnOnce(&mut Body) -> R,
    ) -> R {
        let done = change(&mut self.colonists[i].body);
        self.sync_body(i, w, now);
        done
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::body::{Injury, Kind, Side};
    use crate::core::health::{HUMANOID, HealthData};

    fn wounded() -> (Body, usize) {
        let mut body = Body::new();
        let arm = body.find(Kind::Arm, Side::Left).unwrap();
        body.parts[arm].injuries = vec![
            Injury::new(Damage::Cut, 3.0, 0.002),
            Injury::new(Damage::Burn, 6.0, 0.0),
            Injury::new(Damage::Blunt, 9.0, 0.0),
        ];
        (body, arm)
    }

    #[test]
    fn infection_goes_on_the_worst_open_wound_and_off_again() {
        let (mut body, arm) = wounded();
        assert!(infect(&mut body, 0.8));
        let severity = |body: &Body| {
            body.parts[arm]
                .injuries
                .iter()
                .map(|i| i.infection.map(|f| f.severity))
                .collect::<Vec<_>>()
        };
        assert_eq!(severity(&body), [None, Some(0.8), None]);
        assert!(infect(&mut body, 0.0));
        assert_eq!(severity(&body), [None, None, None]);
        assert!(!infect(&mut Body::new(), 0.8));
    }

    #[test]
    fn tending_stops_the_bleeding_and_scars_replace_the_wounds() {
        let (mut body, arm) = wounded();
        assert!(body.bleed_rate() > 0.0);
        assert_eq!((tend(&mut body), tend(&mut body)), (3, 0));
        assert_eq!(body.bleed_rate(), 0.0);
        let seeds = body.parts[arm].visual_seeds();
        assert_eq!(scar(&mut body), 2);
        assert!(body.parts[arm].injuries.is_empty());
        assert_eq!(
            (body.parts[arm].scar_marks, body.parts[arm].scar_seeds),
            (3, [seeds[0], seeds[1]])
        );
    }

    #[test]
    fn a_mobs_part_is_marked_and_keeps_its_mark_at_full_health() {
        for kind in KINDS {
            let mut body =
                CreatureBody::from_plan("test", HealthData::builtin().plan(HUMANOID).unwrap(), 1.0);
            assert!(mark(&mut body, kind, "left_arm"), "{kind}");
            let part = body.parts.iter().find(|p| p.name == "left_arm").unwrap();
            assert!(part.marks != 0 || part.dressed || kind == "lame", "{kind}");
            let before = body.clone();
            body.close_wounds(true, 1);
            assert_eq!(body, before, "{kind}");
            assert!(!mark(&mut body, kind, "left_wing"));
        }
        let mut body =
            CreatureBody::from_plan("test", HealthData::builtin().plan(HUMANOID).unwrap(), 1.0);
        assert!(!mark(&mut body, "tickle", "left_arm"));
    }
}
