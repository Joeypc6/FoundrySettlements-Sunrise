use super::camp::Camp;
use super::captivity;
use super::people::CauseKind;
use super::thoughts::{DAY, ThoughtDef};
use super::{ColonistId, Line};
use crate::line;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

pub const KIN_CAP: usize = 256;

const PURPOSE_JOIN: u64 = 11;
const PURPOSE_ROMANCE: u64 = 12;

/// Mood penalty applied to both partners when a couple breaks up (KIDNAP K3, section 5.1).
pub const BROKE_UP: ThoughtDef = ThoughtDef {
    key: "broke_up",
    lang: "thought.foundry_settlements.broke_up",
    en: "Broke up",
    raw: -8,
    span: 10 * DAY,
    stack_limit: 5,
    stack_mult: 0.75,
    nullified_by: &[],
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TieKind {
    Lover,
    ParentOf,
    Sibling,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Tie {
    pub a: ColonistId,
    pub b: ColonistId,
    pub kind: TieKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Relation {
    Lover,
    Parent,
    Child,
    Sibling,
}

fn ordered(a: ColonistId, b: ColonistId) -> (ColonistId, ColonistId) {
    if a.0 <= b.0 { (a, b) } else { (b, a) }
}

pub fn relation(ties: &[Tie], from: ColonistId, to: ColonistId) -> Option<Relation> {
    if from == to {
        return None;
    }
    for t in ties {
        match t.kind {
            TieKind::Lover if (t.a == from && t.b == to) || (t.b == from && t.a == to) => return Some(Relation::Lover),
            TieKind::ParentOf if t.a == from && t.b == to => return Some(Relation::Child),
            TieKind::ParentOf if t.b == from && t.a == to => return Some(Relation::Parent),
            TieKind::Sibling if (t.a == from && t.b == to) || (t.b == from && t.a == to) => return Some(Relation::Sibling),
            _ => {}
        }
    }
    None
}

pub fn lover_of(ties: &[Tie], id: ColonistId) -> Option<ColonistId> {
    ties.iter().find_map(|t| match t.kind {
        TieKind::Lover if t.a == id => Some(t.b),
        TieKind::Lover if t.b == id => Some(t.a),
        _ => None,
    })
}

pub fn has_lover(ties: &[Tie], id: ColonistId) -> bool {
    lover_of(ties, id).is_some()
}

fn is_ancestor(ties: &[Tie], anc: ColonistId, desc: ColonistId) -> bool {
    if anc == desc {
        return false;
    }
    let mut frontier = vec![desc];
    let mut seen = HashSet::new();
    seen.insert(desc);
    for _ in 0..8 {
        if frontier.is_empty() {
            break;
        }
        let mut next = Vec::new();
        for cur in frontier {
            for t in ties {
                if t.kind == TieKind::ParentOf && t.b == cur {
                    if t.a == anc {
                        return true;
                    }
                    if seen.insert(t.a) {
                        next.push(t.a);
                    }
                }
            }
        }
        frontier = next;
    }
    false
}

/// True when `a` and `b` are blood/family kin (parent/child, ancestor/descendant, sibling, or share a parent).
pub fn is_kin(ties: &[Tie], a: ColonistId, b: ColonistId) -> bool {
    if a == b {
        return true;
    }
    for t in ties {
        match t.kind {
            TieKind::ParentOf | TieKind::Sibling if (t.a == a && t.b == b) || (t.b == a && t.a == b) => return true,
            _ => {}
        }
    }
    // Share a parent (even without an explicit Sibling tie).
    for t in ties {
        if t.kind == TieKind::ParentOf && t.b == a && ties.iter().any(|u| u.kind == TieKind::ParentOf && u.a == t.a && u.b == b) {
            return true;
        }
    }
    is_ancestor(ties, a, b) || is_ancestor(ties, b, a)
}

pub fn has_live_tie(camp: &Camp, target: ColonistId) -> bool {
    camp.colonists.iter().any(|c| c.prisoner.is_none() && relation(&camp.kin, c.id, target).is_some())
}

pub(crate) fn ensure_min_bond(camp: &mut Camp, a: ColonistId, b: ColonistId, min: i32, why: CauseKind, now: u64) {
    let present = camp.colonists.iter_mut();
    let taken = camp.kidnapped.iter_mut().map(|r| &mut r.colonist);
    for c in present.chain(taken) {
        let other = if c.id == a {
            b
        } else if c.id == b {
            a
        } else {
            continue;
        };
        let e = c.bonds.colonists.entry(other.0).or_insert(0);
        *e = (*e).max(min);
        c.bonds.note(other.0, why, now);
    }
}

pub(crate) fn add_symmetric_tie(camp: &mut Camp, a: ColonistId, b: ColonistId, kind: TieKind) -> bool {
    if a == b || camp.kin.len() >= KIN_CAP {
        return false;
    }
    let (lo, hi) = ordered(a, b);
    if camp.kin.iter().any(|t| t.kind == kind && ((t.a == lo && t.b == hi) || (t.a == hi && t.b == lo))) {
        return true;
    }
    camp.kin.push(Tie { a: lo, b: hi, kind });
    true
}

/// Deterministic join-tie roll when a non-prisoner adult joins the camp (section 5.1).
pub fn on_join(camp: &mut Camp, joined: ColonistId, seed: u64, now: u64) {
    let Some(c) = camp.colonists.iter().find(|c| c.id == joined) else { return };
    if c.prisoner.is_some() || c.child_until.is_some() || camp.kin.len() >= KIN_CAP {
        return;
    }
    let mut adults: Vec<ColonistId> = camp
        .colonists
        .iter()
        .filter(|o| o.id != joined && o.prisoner.is_none() && o.child_until.is_none())
        .map(|o| o.id)
        .collect();
    if adults.is_empty() {
        return;
    }
    adults.sort_by_key(|id| id.0);

    let couple_p = camp.rt.rules.join_couple_percent.clamp(0, 100) as u64;
    let family_p = camp.rt.rules.join_family_percent.clamp(0, 100) as u64;
    let mut rng = captivity::roll(seed, camp.seed(), joined.0, 0, PURPOSE_JOIN, 0);
    let r = rng.next_u64() % 100;

    if r < couple_p {
        if has_lover(&camp.kin, joined) {
            return;
        }
        let free: Vec<ColonistId> = adults
            .into_iter()
            .filter(|&other| !has_lover(&camp.kin, other) && !is_kin(&camp.kin, joined, other))
            .collect();
        if free.is_empty() {
            return;
        }
        let pick = free[(rng.next_u64() as usize) % free.len()];
        if add_symmetric_tie(camp, joined, pick, TieKind::Lover) {
            ensure_min_bond(camp, joined, pick, 40, CauseKind::Couple, now);
            let (first, second) = (person_name(camp, joined), person_name(camp, pick));
            camp.rt.jail.notes.push(line!("message.foundry_settlements.social_lovers", "%s and %s became a couple.", first, second));
        }
    } else if r < couple_p.saturating_add(family_p) {
        let candidates: Vec<ColonistId> = adults
            .into_iter()
            .filter(|&other| !is_kin(&camp.kin, joined, other) && lover_of(&camp.kin, joined) != Some(other))
            .collect();
        if candidates.is_empty() {
            return;
        }
        let pick = candidates[(rng.next_u64() as usize) % candidates.len()];
        let mut group = vec![pick];
        for t in &camp.kin {
            if t.kind == TieKind::Sibling {
                let sib = if t.a == pick {
                    Some(t.b)
                } else if t.b == pick {
                    Some(t.a)
                } else {
                    None
                };
                if let Some(s) = sib {
                    if s != joined && lover_of(&camp.kin, joined) != Some(s) && !group.contains(&s) {
                        group.push(s);
                    }
                }
            }
        }
        group.sort_by_key(|id| id.0);
        for s in group {
            if camp.kin.len() >= KIN_CAP {
                break;
            }
            if add_symmetric_tie(camp, joined, s, TieKind::Sibling) {
                ensure_min_bond(camp, joined, s, 20, CauseKind::Family, now);
            }
        }
    }
}

/// Daily romance and breakup pass (section 5.1).
pub fn daily_pass(camp: &mut Camp, now: u64, seed: u64) {
    super::social_events::affairs(camp, now, seed);
    // 1. Existing couples present on the roster: break up if either falls below 0, else +1 bond each.
    let couples: Vec<(ColonistId, ColonistId)> = camp
        .kin
        .iter()
        .filter(|t| t.kind == TieKind::Lover)
        .map(|t| (t.a, t.b))
        .collect();
    let broke_raw = camp.rt.rules.mood_broke_up;
    let mut broken: Vec<(ColonistId, ColonistId)> = Vec::new();
    for (a, b) in couples {
        let ia = camp.colonists.iter().position(|c| c.id == a && c.prisoner.is_none());
        let ib = camp.colonists.iter().position(|c| c.id == b && c.prisoner.is_none());
        let (Some(ia), Some(ib)) = (ia, ib) else { continue };
        let op_ab = camp.colonists[ia].bonds.colonist(b.0);
        let op_ba = camp.colonists[ib].bonds.colonist(a.0);
        if op_ab < 0 || op_ba < 0 {
            broken.push((a, b));
            let (first, second) = (camp.colonists[ia].name.clone(), camp.colonists[ib].name.clone());
            let married = camp.social.married(a, b);
            camp.rt.jail.notes.push(if married {
                line!("message.foundry_settlements.social_divorced", "%s and %s got divorced.", first, second)
            } else {
                line!("message.foundry_settlements.social_broke_up", "%s and %s broke up.", first, second)
            });
            // A marriage weighs half again as much.
            let (def, raw) = if married { (&super::social_events::DIVORCED, broke_raw + broke_raw / 2) } else { (&BROKE_UP, broke_raw) };
            camp.give_raw(a, def, raw, Some(b.0), now);
            camp.give_raw(b, def, raw, Some(a.0), now);
        } else {
            camp.colonists[ia].bonds.adjust_colonist(b.0, 1);
            camp.colonists[ib].bonds.adjust_colonist(a.0, 1);
            camp.colonists[ia].bonds.note(b.0, CauseKind::Couple, now);
            camp.colonists[ib].bonds.note(a.0, CauseKind::Couple, now);
        }
    }
    if !broken.is_empty() {
        camp.social.couples.retain(|c| !broken.contains(&(c.a, c.b)) && !broken.contains(&(c.b, c.a)));
        camp.kin.retain(|t| {
            !(t.kind == TieKind::Lover
                && broken.iter().any(|&(a, b)| (t.a == a && t.b == b) || (t.a == b && t.b == a)))
        });
    }

    // 2. New couple formation (at most one new couple per day).
    if !camp.rt.rules.romance_enabled || camp.kin.len() >= KIN_CAP {
        return;
    }
    let pct = camp.rt.rules.romance_percent.clamp(0, 100) as u64;
    if pct == 0 {
        return;
    }
    let min_op = camp.rt.rules.romance_min_opinion;
    let mut free: Vec<ColonistId> = camp
        .colonists
        .iter()
        .filter(|c| c.prisoner.is_none() && c.child_until.is_none() && !has_lover(&camp.kin, c.id))
        .map(|c| c.id)
        .collect();
    free.sort_by_key(|id| id.0);
    let day = (now / DAY) as u32;
    let camp_seed = camp.seed();

    'outer: for i in 0..free.len() {
        for j in (i + 1)..free.len() {
            let a = free[i];
            let b = free[j];
            if is_kin(&camp.kin, a, b) {
                continue;
            }
            let Some(ia) = camp.index(a) else { continue };
            let Some(ib) = camp.index(b) else { continue };
            if camp.colonists[ia].bonds.colonist(b.0) < min_op || camp.colonists[ib].bonds.colonist(a.0) < min_op {
                continue;
            }
            let mut rng = captivity::roll(seed, camp_seed, a.0, u64::from(b.0), PURPOSE_ROMANCE, day);
            if rng.next_u64() % 100 < pct {
                add_symmetric_tie(camp, a, b, TieKind::Lover);
                let (first, second) = (camp.colonists[ia].name.clone(), camp.colonists[ib].name.clone());
                camp.rt.jail.notes.push(line!("message.foundry_settlements.social_lovers", "%s and %s became a couple.", first, second));
                break 'outer;
            }
        }
    }
}

/// Daily fading and capping of every present colonist's bonds; kin ties are exempt.
pub fn settle_bonds(camp: &mut Camp, now: u64) {
    let kin = &camp.kin;
    for c in &mut camp.colonists {
        let id = c.id;
        c.bonds.settle(now, |other| relation(kin, id, ColonistId(other)).is_some());
    }
}

pub fn on_death(camp: &mut Camp, dead: ColonistId) {
    camp.kin.retain(|t| !(t.kind == TieKind::Lover && (t.a == dead || t.b == dead)));
}

fn find_person(camp: &Camp, name: &str) -> Option<(ColonistId, String)> {
    let spaced = name.replace('_', " ");
    if let Some(c) = camp
        .colonists
        .iter()
        .find(|c| c.name.eq_ignore_ascii_case(name) || c.name.eq_ignore_ascii_case(&spaced))
    {
        return Some((c.id, c.name.clone()));
    }
    if let Some(r) = camp
        .kidnapped
        .iter()
        .find(|r| r.info.name.eq_ignore_ascii_case(name) || r.info.name.eq_ignore_ascii_case(&spaced))
    {
        return Some((ColonistId(r.info.record_id), r.info.name.clone()));
    }
    None
}

fn person_name(camp: &Camp, id: ColonistId) -> String {
    if let Some(c) = camp.colonists.iter().find(|c| c.id == id) {
        return c.name.clone();
    }
    if let Some(r) = camp.kidnapped.iter().find(|r| r.info.record_id == id.0) {
        return r.info.name.clone();
    }
    if let Some(p) = camp.past.iter().find(|p| p.id == id.0) {
        return p.name.clone();
    }
    format!("#{}", id.0)
}

/// Op-2 debug command: `foundry kin <a> <b> <lover|parent|sibling|none>`.
pub fn set_tie_by_name(camp: &mut Camp, a_name: &str, b_name: &str, tie: &str) -> Result<Line, Line> {
    let Some((a, name_a)) = find_person(camp, a_name) else {
        return Err(line!("message.foundry_settlements.kin_unknown_person", "No colonist or captive named %s in %s.", a_name.to_owned(), camp.name.clone()));
    };
    let Some((b, name_b)) = find_person(camp, b_name) else {
        return Err(line!("message.foundry_settlements.kin_unknown_person", "No colonist or captive named %s in %s.", b_name.to_owned(), camp.name.clone()));
    };
    if a == b {
        return Err(line!("message.foundry_settlements.kin_same_person", "Cannot set a tie between %s and themselves.", name_a));
    }
    match tie.to_ascii_lowercase().as_str() {
        "none" => {
            camp.kin.retain(|t| !((t.a == a && t.b == b) || (t.b == a && t.a == b)));
            Ok(line!("message.foundry_settlements.kin_cleared", "Cleared tie between %s and %s.", name_a, name_b))
        }
        "lover" => {
            let is_child = |id: ColonistId| camp.colonists.iter().any(|c| c.id == id && c.child_until.is_some());
            if is_child(a) || is_child(b) {
                return Err(line!("message.foundry_settlements.kin_child_no_lover", "Children cannot be lovers."));
            }
            if is_kin(&camp.kin, a, b) {
                return Err(line!("message.foundry_settlements.kin_already_kin", "%s and %s are kin and cannot be lovers.", name_a, name_b));
            }
            // Enforce at most one lover per colonist.
            camp.kin.retain(|t| !(t.kind == TieKind::Lover && (t.a == a || t.b == a || t.a == b || t.b == b)));
            if !add_symmetric_tie(camp, a, b, TieKind::Lover) {
                return Err(line!("message.foundry_settlements.kin_cap_reached", "Kin tie limit reached."));
            }
            Ok(line!("message.foundry_settlements.kin_set_lover", "%s and %s are now lovers.", name_a, name_b))
        }
        "parent" => {
            if is_ancestor(&camp.kin, b, a) {
                return Err(line!("message.foundry_settlements.kin_cycle", "%s is already an ancestor of %s.", name_b, name_a));
            }
            camp.kin.retain(|t| !((t.a == a && t.b == b) || (t.b == a && t.a == b)));
            if camp.kin.len() >= KIN_CAP {
                return Err(line!("message.foundry_settlements.kin_cap_reached", "Kin tie limit reached."));
            }
            camp.kin.push(Tie { a, b, kind: TieKind::ParentOf });
            Ok(line!("message.foundry_settlements.kin_set_parent", "%s is now the parent of %s.", name_a, name_b))
        }
        "sibling" => {
            camp.kin.retain(|t| !((t.a == a && t.b == b) || (t.b == a && t.a == b)));
            if !add_symmetric_tie(camp, a, b, TieKind::Sibling) {
                return Err(line!("message.foundry_settlements.kin_cap_reached", "Kin tie limit reached."));
            }
            Ok(line!("message.foundry_settlements.kin_set_sibling", "%s and %s are now siblings.", name_a, name_b))
        }
        _ => Err(line!("message.foundry_settlements.kin_invalid_tie", "Tie must be lover, parent, sibling or none.")),
    }
}

/// Short debug summary of `target`'s ties for `/foundry captive truth`.
pub fn summary(camp: &Camp, target: ColonistId) -> String {
    let mut items = Vec::new();
    for t in &camp.kin {
        let (other, label) = match t.kind {
            TieKind::Lover if t.a == target => (t.b, "lover"),
            TieKind::Lover if t.b == target => (t.a, "lover"),
            TieKind::ParentOf if t.a == target => (t.b, "child"),
            TieKind::ParentOf if t.b == target => (t.a, "parent"),
            TieKind::Sibling if t.a == target => (t.b, "sibling"),
            TieKind::Sibling if t.b == target => (t.a, "sibling"),
            _ => continue,
        };
        items.push(format!("{} ({label})", person_name(camp, other)));
    }
    if items.is_empty() { "none".to_owned() } else { items.join(", ") }
}
