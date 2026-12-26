//! KIDNAP K4: births and children (`specs/KIDNAP.md` section 10).
//!
//! Pure core logic:
//! - Births (`children_enabled`): needs 2+ free adults, a free home bed within 50 blocks of a
//!   man/woman lover couple's home, and room under the population cap. Checked every `birth_days`
//!   days with `birth_percent` chance.
//! - Children (`Colonist.child_until`): scale 0.5 via `World::set_child_scale`, no work/jobs,
//!   no combat (shelter in raids), eat and sleep, count against the cap, excluded from raid level,
//!   never kidnapped, never lovers. Grow up after `child_days` days.

use super::camp::Camp;
use super::captivity;
use super::kinship::{self, KIN_CAP, Tie, TieKind};
use super::people::CauseKind;
use super::thoughts::DAY;
use super::{BlockView, ColonistId, Line, Pos, Work, World, people, traders};
use crate::line;

/// Maximum Euclidean distance (in blocks) from a couple's home to a free home bed (MineColonies).
pub const HOME_BED_RANGE: i32 = 50;

const PURPOSE_BIRTH: u64 = 13;
const PURPOSE_BIRTH_SKILLS: u64 = 14;

/// Home beds that are neither hospital beds nor claimed by any colonist.
pub fn free_home_beds(camp: &Camp) -> Vec<Pos> {
    let hospital = camp.hospital_beds();
    camp.rt
        .home_beds
        .iter()
        .copied()
        .filter(|b| camp.rt.beds.contains(b) && !hospital.contains(b) && !camp.colonists.iter().any(|c| c.bed == Some(*b)))
        .filter(|b| !camp.rt.bed_mates.iter().any(|(h, m)| h == b && camp.colonists.iter().any(|c| c.bed == Some(*m))))
        .collect()
}

fn dist_sq(a: Pos, b: Pos) -> i64 {
    let dx = i64::from(a[0] - b[0]);
    let dy = i64::from(a[1] - b[1]);
    let dz = i64::from(a[2] - b[2]);
    dx * dx + dy * dy + dz * dz
}

fn nearest_free_bed(anchors: &[Pos], free_beds: &[Pos]) -> Option<Pos> {
    let limit = i64::from(HOME_BED_RANGE) * i64::from(HOME_BED_RANGE);
    free_beds
        .iter()
        .copied()
        .filter_map(|bed| {
            let best = anchors.iter().map(|&a| dist_sq(a, bed)).min()?;
            (best <= limit).then_some((best, bed))
        })
        .min_by_key(|&(d, bed)| (d, bed[0], bed[1], bed[2]))
        .map(|(_, bed)| bed)
}

/// All lover couples of a man and a woman who are both free adults on the roster and have a free
/// home bed within [`HOME_BED_RANGE`] blocks of their home (either parent's bed, or the hall/center
/// if neither has claimed a bed yet). Sorted deterministically by `(min_id, max_id)`.
pub fn qualifying_couples(camp: &Camp, now: u64) -> Vec<(ColonistId, ColonistId, Pos)> {
    let free_beds = free_home_beds(camp);
    if free_beds.is_empty() {
        return Vec::new();
    }
    let fallback = camp.hall.unwrap_or(camp.center);
    let mut out = Vec::new();
    for t in &camp.kin {
        if t.kind != TieKind::Lover {
            continue;
        }
        let (a, b) = if t.a.0 <= t.b.0 { (t.a, t.b) } else { (t.b, t.a) };
        let Some(ca) = camp.colonists.iter().find(|c| c.id == a && c.prisoner.is_none() && !c.is_child(now)) else {
            continue;
        };
        let Some(cb) = camp.colonists.iter().find(|c| c.id == b && c.prisoner.is_none() && !c.is_child(now)) else {
            continue;
        };
        if people::female(&ca.name, ca.look_id()) == people::female(&cb.name, cb.look_id()) {
            continue;
        }
        let mut anchors = Vec::with_capacity(2);
        if let Some(p) = ca.bed {
            anchors.push(p);
        }
        if let Some(p) = cb.bed {
            anchors.push(p);
        }
        if anchors.is_empty() {
            anchors.push(fallback);
        }
        let Some(bed) = nearest_free_bed(&anchors, &free_beds) else {
            continue;
        };
        out.push((a, b, bed));
    }
    out.sort_by_key(|&(a, b, _)| (a.0, b.0));
    out.dedup_by_key(|&mut (a, b, _)| (a.0, b.0));
    out
}

fn free_adults(camp: &Camp, now: u64) -> usize {
    camp.colonists.iter().filter(|c| c.prisoner.is_none() && !c.is_child(now)).count()
}

fn population(camp: &Camp) -> usize {
    camp.colonists.iter().filter(|c| c.prisoner.is_none()).count()
}

fn child_duration_ticks(camp: &Camp) -> u64 {
    (camp.rt.rules.child_days.max(1) as u64).saturating_mul(DAY)
}

/// Spawns and enlists a child of `parent_a` and `parent_b` at `bed`, recording `ParentOf` and
/// `Sibling` ties and averaging parental skills (+/-2 levels).
pub fn birth_from_couple(
    camp: &mut Camp,
    w: &mut dyn World,
    parent_a: ColonistId,
    parent_b: ColonistId,
    bed: Pos,
    now: u64,
    world_seed: u64,
) -> Option<ColonistId> {
    if population(camp) >= camp.cap() {
        return None;
    }
    let ia = camp.index(parent_a)?;
    let ib = camp.index(parent_b)?;
    let name_a = camp.colonists[ia].name.clone();
    let name_b = camp.colonists[ib].name.clone();
    let skills_a: [u32; super::WORKS] = Work::ALL.map(|work| camp.colonists[ia].skill(work));
    let skills_b: [u32; super::WORKS] = Work::ALL.map(|work| camp.colonists[ib].skill(work));

    let spawn_pos = if w.block(bed) != BlockView::Unloaded {
        bed
    } else {
        let fallback = camp.hall.unwrap_or(camp.center);
        if w.block(fallback) != BlockView::Unloaded {
            fallback
        } else {
            return None;
        }
    };

    let mut rng = captivity::roll(world_seed, camp.seed(), parent_a.0, u64::from(parent_b.0), PURPOSE_BIRTH_SKILLS, camp.next_id);
    let child_name = traders::pick_name(camp, rng.next_u64());
    let Ok(uuid) = w.guest_spawn(&child_name, traders::centre(spawn_pos)) else {
        return None;
    };

    let child_id = camp.enlist(uuid, &child_name, now);
    let until = now.saturating_add(child_duration_ticks(camp));
    if let Some(ic) = camp.index(child_id) {
        let c = &mut camp.colonists[ic];
        c.begin_with(super::backstories::Backstory::of_newborn());
        c.child_until = Some(until);
        c.birth_day = Some((now / DAY % super::social_days::YEAR) as u32);
        c.bed = Some(bed);
        for work in Work::ALL {
            let avg = (skills_a[work.index()] + skills_b[work.index()]) / 2;
            let delta = (rng.next_u64() % 5) as i32 - 2;
            let lvl = (avg as i32 + delta).clamp(1, people::MAX_LEVEL as i32) as u32;
            c.xp.0[work.index()] = people::xp_for(lvl);
        }
        camp.bring_conditions(ic);
    }

    // Collect existing children of either parent before adding the new ParentOf ties.
    let mut siblings: Vec<ColonistId> = camp
        .kin
        .iter()
        .filter(|t| t.kind == TieKind::ParentOf && (t.a == parent_a || t.a == parent_b))
        .map(|t| t.b)
        .filter(|&id| id != child_id)
        .collect();
    siblings.sort_by_key(|id| id.0);
    siblings.dedup();

    for parent in [parent_a, parent_b] {
        if camp.kin.len() < KIN_CAP && !camp.kin.iter().any(|t| t.kind == TieKind::ParentOf && t.a == parent && t.b == child_id) {
            camp.kin.push(Tie { a: parent, b: child_id, kind: TieKind::ParentOf });
        }
        kinship::ensure_min_bond(camp, parent, child_id, 40, CauseKind::Family, now);
    }
    for sib in siblings {
        if kinship::add_symmetric_tie(camp, child_id, sib, TieKind::Sibling) {
            kinship::ensure_min_bond(camp, child_id, sib, 20, CauseKind::Family, now);
        }
    }

    w.set_child_scale(child_id, true);
    camp.rt.jail.notes.push(line!(
        "message.foundry_settlements.child_born",
        "%s was born to %s and %s!",
        child_name,
        name_a,
        name_b
    ));
    Some(child_id)
}

/// Grows up children whose childhood duration has elapsed and syncs child scale for loaded children.
pub fn grow_up_pass(camp: &mut Camp, w: &mut dyn World, now: u64) {
    let max_span = child_duration_ticks(camp);
    let mut grown = Vec::new();
    let mut still_child = Vec::new();
    for c in &mut camp.colonists {
        let Some(until) = c.child_until else { continue };
        // Respect a lowered `child_days` rule immediately on existing children.
        let effective = until.min(c.joined.saturating_add(max_span));
        if now >= effective {
            c.child_until = None;
            c.backstory.adulthood.get_or_insert_with(|| super::backstories::COLONY_GROWN.to_owned());
            grown.push((c.id, c.name.clone()));
        } else {
            if effective != until {
                c.child_until = Some(effective);
            }
            still_child.push(c.id);
        }
    }
    for id in still_child {
        w.set_child_scale(id, true);
    }
    for (id, name) in grown {
        w.set_child_scale(id, false);
        camp.rt.jail.notes.push(line!(
            "message.foundry_settlements.child_grew_up",
            "%s has grown up!",
            name
        ));
    }
}

/// Social-pass entry point: grows up ready children, syncs child scale, and runs the periodic birth check.
pub fn pass(camp: &mut Camp, w: &mut dyn World, now: u64) {
    grow_up_pass(camp, w, now);

    if !camp.rt.rules.children_enabled {
        return;
    }
    let today = now / DAY;
    let interval = camp.rt.rules.birth_days.max(1) as u64;
    if today < camp.last_birth_day.saturating_add(interval) {
        return;
    }
    camp.last_birth_day = today;

    if free_adults(camp, now) < 2 || population(camp) >= camp.cap() {
        return;
    }
    let couples = qualifying_couples(camp, now);
    if couples.is_empty() {
        return;
    }
    let pct = camp.rt.rules.birth_percent.clamp(0, 100) as u64;
    let world_seed = w.world_seed();
    let mut rng = captivity::roll(world_seed, camp.seed(), 0, today, PURPOSE_BIRTH, 0);
    if rng.next_u64() % 100 >= pct {
        return;
    }
    let (a, b, bed) = couples[(rng.next_u64() as usize) % couples.len()];
    let _ = birth_from_couple(camp, w, a, b, bed, now, world_seed);
}

/// Op-2 debug command: `foundry birth` (triggers a birth immediately for a qualifying couple).
pub fn force_birth(camp: &mut Camp, w: &mut dyn World, now: u64) -> Result<Line, Line> {
    if !camp.rt.rules.children_enabled {
        return Err(line!("error.foundry_settlements.birth_disabled", "Births are disabled."));
    }
    if population(camp) >= camp.cap() {
        return Err(line!("error.foundry_settlements.birth_cap_full", "The camp is at its population cap."));
    }
    if free_adults(camp, now) < 2 {
        return Err(line!("error.foundry_settlements.birth_needs_adults", "A birth needs at least two adult colonists."));
    }
    if free_home_beds(camp).is_empty() {
        return Err(line!("error.foundry_settlements.birth_no_bed", "A birth needs a free home bed."));
    }
    let couples = qualifying_couples(camp, now);
    let Some(&(a, b, bed)) = couples.first() else {
        return Err(line!(
            "error.foundry_settlements.birth_no_couple",
            "No man-and-woman lover couple has a free home bed within 50 blocks."
        ));
    };
    let world_seed = w.world_seed();
    let Some(child_id) = birth_from_couple(camp, w, a, b, bed, now, world_seed) else {
        return Err(line!("error.foundry_settlements.birth_spawn_failed", "Could not spawn the child here."));
    };
    let child_name = camp.colonists.iter().find(|c| c.id == child_id).map(|c| c.name.clone()).unwrap_or_default();
    let name_a = camp.colonists.iter().find(|c| c.id == a).map(|c| c.name.clone()).unwrap_or_default();
    let name_b = camp.colonists.iter().find(|c| c.id == b).map(|c| c.name.clone()).unwrap_or_default();
    Ok(line!(
        "message.foundry_settlements.child_born",
        "%s was born to %s and %s!",
        child_name,
        name_a,
        name_b
    ))
}
