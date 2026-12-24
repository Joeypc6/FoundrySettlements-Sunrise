use serde::{Deserialize, Serialize};
use super::{camp::Camp, corpses::{self, Origin}, part_items::BodyData, Pos};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Migration {
    pub token: String,
    pub corpse: u32,
    pub body: BodyData,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Decision { Ready, Ambiguous, Full, Invalid }

pub fn placement_allowed(feet_clear: Option<bool>, head_clear: Option<bool>, floor_safe: Option<bool>, floor_sturdy: Option<bool>) -> bool {
    [feet_clear, head_clear, floor_safe, floor_sturdy].into_iter().all(|value| value == Some(true))
}

pub fn managed_claim(camps: &[Camp], player: u128, at: Pos) -> Option<usize> {
    let claims: Vec<_> = camps.iter().enumerate().filter(|(_, c)| super::claims::Claim::of(c).holds(at)).collect();
    if claims.len() != 1 || claims[0].1.fully_abandoned || !claims[0].1.is_manager(player) { return None; }
    Some(claims[0].0)
}

pub fn valid_body(body: &BodyData) -> bool {
    let template = super::body::Body::new();
    body.parts.len() == template.parts.len() && template.parts.iter().all(|part| {
        let mut matches = body.parts.iter().filter(|(kind, side, index, _)| *kind == part.kind && *side == part.side && *index == part.index);
        matches.next().is_some_and(|(_, _, _, hp)| hp.is_finite() && (0.0..=1.0).contains(hp)) && matches.next().is_none()
    })
}

pub fn can_create(camps: &[Camp], target: usize, body: &BodyData) -> Decision {
    if body.name.is_empty() || !body.died_day.is_finite() || body.died_day < 0.0 || !valid_body(body) { return Decision::Invalid; }
    if camps.iter().any(|c| c.corpses.iter().any(|b| b.name == body.name) || c.burials.iter().any(|b| b.name == body.name) || c.migrated_bodies.iter().any(|m| m.body.name == body.name)) { return Decision::Ambiguous; }
    if camps.get(target).is_none_or(|c| c.corpses.len() >= corpses::MAX_CORPSES || c.next_corpse == u32::MAX) { return Decision::Full; }
    Decision::Ready
}

pub fn create(camp: &mut Camp, token: String, body: BodyData, at: Pos, now: u64, colonist: bool) {
    let died = (body.died_day as f64 * super::thoughts::DAY as f64).min(u64::MAX as f64) as u64;
    let id = camp.add_corpse(body.name.clone(), if colonist { Origin::Colonist } else { Origin::Guest }, true, None, at, died.min(now));
    if let Some(corpse) = camp.corpses.iter_mut().find(|corpse| corpse.id == id) { corpse.last = now; }
    let reconstructed = super::part_items::body_from_data(&body);
    let sig = super::body_look::limb_states(&reconstructed);
    let mut look = corpses::appearance_of_guest(&body.name, u128::from(id));
    look.limbs = if sig.is_natural() { Vec::new() } else { super::body_look::encode(&sig) };
    look.head_missing = reconstructed.find(super::body::Kind::Head, super::body::Side::Center).is_some_and(|i| matches!(reconstructed.parts[i].state, super::body::State::Missing));
    look.legacy_body = Some(body.clone());
    camp.set_corpse_look(id, look);
    camp.migrated_bodies.push(Migration { token, corpse: id, body });
}

pub fn confirmed(camps: &[Camp], token: &str, body: &BodyData) -> bool {
    let matches: Vec<_> = camps.iter().flat_map(|c| c.migrated_bodies.iter().filter(move |m| m.token == token).map(move |m| (c, m))).collect();
    matches.len() == 1 && matches[0].1.body == *body
}

pub fn can_remove(camps: &[Camp], committed: &std::collections::HashSet<String>, token: &str, body: &BodyData) -> bool {
    committed.contains(token) && confirmed(camps, token, body)
}

/// The one live claim that holds `at` (an automatic sweep has no player to ask).
pub fn claim_at(camps: &[Camp], at: Pos) -> Option<usize> {
    let claims: Vec<_> = camps.iter().enumerate().filter(|(_, c)| super::claims::Claim::of(c).holds(at)).collect();
    (claims.len() == 1 && !claims[0].1.fully_abandoned).then(|| claims[0].0)
}

/// Blocks from a colony heart within which an item outside every claim still belongs to it.
pub const NEAR_RADIUS: i64 = 128;

/// The nearest live colony to `at` when no claim holds it; none if a claim holds it or two colonies tie.
pub fn nearest_camp(camps: &[Camp], at: Pos) -> Option<usize> {
    if camps.iter().any(|c| super::claims::Claim::of(c).holds(at)) { return None; }
    let dist = |c: &Camp| {
        let h = super::claims::Claim::of(c).heart();
        let (dx, dz) = (i64::from(h[0]) - i64::from(at[0]), i64::from(h[2]) - i64::from(at[2]));
        if dx.abs() > NEAR_RADIUS || dz.abs() > NEAR_RADIUS { return None; }
        Some(dx * dx + dz * dz)
    };
    let mut live: Vec<(usize, i64)> = camps.iter().enumerate().filter(|(_, c)| !c.fully_abandoned).filter_map(|(i, c)| dist(c).map(|d| (i, d))).collect();
    live.sort_by_key(|(_, d)| *d);
    match live.as_slice() { [(i, _)] => Some(*i), [(i, a), (_, b), ..] if a != b => Some(*i), _ => None }
}

/// What an automatic sweep does with a body item it found at `at`.
#[derive(Debug, PartialEq, Eq)]
pub enum Step {
    /// Its migration record was saved: the item goes.
    Remove,
    /// Make the corpse in this camp, mark the item with the token, and remove it after a restart.
    Mark(usize),
    /// Leave it: the corpse is not safe yet or the item is uncertain.
    Retain,
}

pub fn sweep_step(camps: &[Camp], committed: &std::collections::HashSet<String>, token: Option<&str>, body: &BodyData, at: Pos) -> Step {
    match token {
        Some(token) if can_remove(camps, committed, token, body) => Step::Remove,
        Some(_) => Step::Retain,
        None => match claim_at(camps, at).or_else(|| nearest_camp(camps, at)) {
            Some(target) if can_create(camps, target, body) == Decision::Ready => Step::Mark(target),
            _ => Step::Retain,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn body(name: &str) -> BodyData { super::super::part_items::body_data(&super::super::body::Body::new(), name, 1.0) }
    fn camp() -> Camp { Camp::new(1, "test", [1, 64, 1]) }
    #[test]
    fn migration_survives_restart_and_rejects_ambiguous_copies() {
        let mut camps = vec![camp()];
        let b = body("Ada");
        assert_eq!(can_create(&camps, 0, &b), Decision::Ready);
        create(&mut camps[0], "token".into(), b.clone(), [2, 64, 2], 50000, true);
        let before_restart = std::collections::HashSet::new();
        assert!(!can_remove(&camps, &before_restart, "token", &b));
        assert!(!can_remove(&[camp()], &before_restart, "token", &b));
        camps[0].corpses[0].placed = true;
        assert_eq!(can_create(&camps, 0, &b), Decision::Ambiguous);
        let saved = super::super::camp::encode_all(&camps);
        let mut loaded = super::super::camp::decode_all(&saved).unwrap();
        let committed = ["token".to_owned()].into_iter().collect();
        assert!(can_remove(&loaded, &committed, "token", &b));
        assert!(confirmed(&loaded, "token", &b));
        assert_eq!(loaded[0].corpses[0].look.as_ref().unwrap().legacy_body.as_ref(), Some(&b));
        assert!(!confirmed(&loaded, "other", &b));
        let duplicate = loaded[0].migrated_bodies[0].clone();
        loaded[0].migrated_bodies.push(duplicate);
        assert!(!confirmed(&loaded, "token", &b));
    }
    #[test]
    fn saved_migration_removes_item_after_burial_and_reload() {
        let mut camps = vec![camp()];
        let b = body("Ada");
        create(&mut camps[0], "token".into(), b.clone(), [2, 64, 2], 50000, true);
        let died = camps[0].corpses[0].died;
        camps[0].burials.push(corpses::Burial { name: "Ada".into(), grave: [3, 64, 2], died, buried: 60000, hut: None, body: None });
        camps[0].corpses.clear();
        assert_eq!(can_create(&camps, 0, &b), Decision::Ambiguous);
        let loaded = super::super::camp::decode_all(&super::super::camp::encode_all(&camps)).unwrap();
        let committed = ["token".to_owned()].into_iter().collect();
        assert!(can_remove(&loaded, &committed, "token", &b));
        assert_eq!(sweep_step(&loaded, &committed, Some("token"), &b, [2, 64, 2]), Step::Remove);
    }
    #[test]
    fn old_body_conversion_starts_fresh_for_rot() {
        let mut c = camp();
        let b = super::super::part_items::body_data(&super::super::body::Body::new(), "Ada", 20.0);
        create(&mut c, "token".into(), b, [2, 64, 2], 700000, true);
        let corpse = &mut c.corpses[0];
        assert_eq!(corpse.last, 700000);
        assert_eq!(corpse.rot, 0.0);
        super::corpses::advance(&mut corpse.rot, 1.0, 1);
        assert!(corpse.rot < 1.0);
    }
    #[test]
    fn requires_a_managed_claim_and_complete_body() {
        let camps = vec![camp()];
        assert_eq!(managed_claim(&camps, 1, [50, 64, 1]), Some(0));
        assert_eq!(managed_claim(&camps, 2, [1, 64, 1]), None);
        assert_eq!(managed_claim(&camps, 1, [200, 64, 1]), None);
        let mut incomplete = body("Ada");
        incomplete.parts.pop();
        assert_eq!(can_create(&camps, 0, &incomplete), Decision::Invalid);
    }
    #[test]
    fn missing_parts_are_saved_and_rendered() {
        let mut c = camp();
        let mut b = body("Ada");
        let part = b.parts.iter_mut().find(|(kind, side, _, _)| *kind == super::super::body::Kind::Arm && *side == super::super::body::Side::Right).unwrap();
        part.3 = 0.0;
        create(&mut c, "token".into(), b.clone(), [2,64,2], 50000, true);
        let look = c.corpses[0].look.as_ref().unwrap();
        assert_eq!(look.legacy_body.as_ref(), Some(&b));
        assert_eq!(look.limbs[0], 1);
    }
    #[test]
    fn placement_refuses_unloaded_blocked_and_unsafe_floor() {
        assert!(placement_allowed(Some(true), Some(true), Some(true), Some(true)));
        assert!(!placement_allowed(None, Some(true), Some(true), Some(true)));
        assert!(!placement_allowed(Some(true), Some(false), Some(true), Some(true)));
        assert!(!placement_allowed(Some(true), Some(true), Some(false), Some(true)));
        assert!(!placement_allowed(Some(true), Some(true), Some(true), None));
    }
    #[test]
    fn full_list_is_never_evicted_and_similar_bodies_are_retained() {
        let mut c = camp();
        for i in 0..corpses::MAX_CORPSES { c.add_corpse(format!("body{i}"), Origin::Guest, true, None, [1,64,1], 1); }
        let camps = vec![c];
        assert_eq!(can_create(&camps, 0, &body("new")), Decision::Full);
        assert_eq!(can_create(&camps, 0, &body("body0")), Decision::Ambiguous);
        assert_eq!(camps[0].corpses.len(), corpses::MAX_CORPSES);
    }
    #[test]
    fn sweep_marks_once_then_removes_after_the_restart() {
        let mut camps = vec![camp()];
        let b = body("Ada");
        let none = std::collections::HashSet::new();
        assert_eq!(sweep_step(&camps, &none, None, &b, [2, 64, 2]), Step::Mark(0));
        assert_eq!(sweep_step(&camps, &none, None, &b, [900, 64, 900]), Step::Retain);
        create(&mut camps[0], "t".into(), b.clone(), [2, 64, 2], 50000, true);
        assert_eq!(sweep_step(&camps, &none, None, &b, [2, 64, 2]), Step::Retain);
        assert_eq!(sweep_step(&camps, &none, Some("t"), &b, [2, 64, 2]), Step::Retain);
        camps[0].corpses[0].placed = true;
        let committed = ["t".to_owned()].into_iter().collect();
        assert_eq!(sweep_step(&camps, &committed, Some("t"), &b, [2, 64, 2]), Step::Remove);
        assert_eq!(sweep_step(&camps, &committed, Some("other"), &b, [2, 64, 2]), Step::Retain);
    }
    #[test]
    fn outside_every_claim_the_nearest_colony_within_range_takes_the_body() {
        let mut first = camp();
        first.center = [1, 64, 1];
        let mut second = camp();
        second.center = [201, 64, 1];
        let mut camps = vec![first, second];
        let b = body("Ada");
        let none = std::collections::HashSet::new();
        let midpoint = [101, 64, 1];
        assert!(claim_at(&camps, midpoint).is_none());
        assert_eq!(nearest_camp(&camps, midpoint), None, "equal-distance colonies are ambiguous");
        assert_eq!(sweep_step(&camps, &none, None, &b, midpoint), Step::Retain);

        let nearer_first = [81, 64, 1];
        assert!(claim_at(&camps, nearer_first).is_none());
        assert_eq!(nearest_camp(&camps, nearer_first), Some(0));
        assert_eq!(sweep_step(&camps, &none, None, &b, nearer_first), Step::Mark(0));

        assert_eq!(nearest_camp(&camps, [30_000_000, 64, 1]), None, "supported far-world coordinates remain out of range");
        camps[0].fully_abandoned = true;
        assert_eq!(nearest_camp(&camps, nearer_first), Some(1), "an abandoned colony is not a holder");
        camps[1].fully_abandoned = true;
        assert_eq!(nearest_camp(&camps, nearer_first), None);
    }
    #[test]
    fn claim_at_needs_exactly_one_live_claim() {
        let mut camps = vec![camp()];
        assert_eq!(claim_at(&camps, [2, 64, 2]), Some(0));
        assert_eq!(claim_at(&camps, [900, 64, 900]), None);
        camps[0].fully_abandoned = true;
        assert_eq!(claim_at(&camps, [2, 64, 2]), None);
        camps[0].fully_abandoned = false;
        camps.push(camp());
        assert_eq!(claim_at(&camps, [2, 64, 2]), None);
    }
}
