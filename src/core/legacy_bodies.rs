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

pub fn can_create(camps: &[Camp], target: usize, body: &BodyData) -> Decision {
    if body.name.is_empty() || !body.died_day.is_finite() || body.died_day < 0.0 { return Decision::Invalid; }
    if camps.iter().any(|c| c.corpses.iter().any(|b| b.name == body.name) || c.burials.iter().any(|b| b.name == body.name)) { return Decision::Ambiguous; }
    if camps.get(target).is_none_or(|c| c.corpses.len() >= corpses::MAX_CORPSES || c.next_corpse == u32::MAX) { return Decision::Full; }
    Decision::Ready
}

pub fn create(camp: &mut Camp, token: String, body: BodyData, at: Pos, now: u64, colonist: bool) {
    let died = (body.died_day as f64 * super::thoughts::DAY as f64).min(u64::MAX as f64) as u64;
    let id = camp.add_corpse(body.name.clone(), if colonist { Origin::Colonist } else { Origin::Guest }, true, None, at, died.min(now));
    camp.migrated_bodies.push(Migration { token, corpse: id, body });
}

pub fn confirmed(camps: &[Camp], token: &str, body: &BodyData) -> bool {
    let matches: Vec<_> = camps.iter().flat_map(|c| c.migrated_bodies.iter().filter(move |m| m.token == token).map(move |m| (c, m))).collect();
    matches.len() == 1 && matches[0].1.body == *body && matches[0].0.corpses.iter().any(|c| c.id == matches[0].1.corpse && c.name == body.name)
}

pub fn can_remove(camps: &[Camp], committed: &std::collections::HashSet<String>, token: &str, body: &BodyData) -> bool {
    committed.contains(token) && confirmed(camps, token, body)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn body(name: &str) -> BodyData { BodyData { name: name.into(), parts: vec![], died_day: 1.0 } }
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
        assert_eq!(can_create(&camps, 0, &b), Decision::Ambiguous);
        let saved = super::super::camp::encode_all(&camps);
        let mut loaded = super::super::camp::decode_all(&saved).unwrap();
        let committed = ["token".to_owned()].into_iter().collect();
        assert!(can_remove(&loaded, &committed, "token", &b));
        assert!(confirmed(&loaded, "token", &b));
        assert!(!confirmed(&loaded, "other", &b));
        let duplicate = loaded[0].migrated_bodies[0].clone();
        loaded[0].migrated_bodies.push(duplicate);
        assert!(!confirmed(&loaded, "token", &b));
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
}
