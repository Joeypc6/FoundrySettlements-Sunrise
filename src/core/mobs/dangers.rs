use super::{Danger, DangerKind};
use crate::core::camp::Camp;
use crate::core::chronicle::What;
use crate::core::{Pos, World};

/// An elder monument holds this many elder guardians.
const ELDERS: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Deed {
    ElderDown(u128),
    VaultOpened(u128),
    WardenSlain(u128),
}

impl Deed {
    pub fn kind(self) -> DangerKind {
        match self {
            Deed::ElderDown(_) => DangerKind::Monument,
            Deed::VaultOpened(_) => DangerKind::TrialChambers,
            Deed::WardenSlain(_) => DangerKind::AncientCity,
        }
    }
}

impl DangerKind {
    pub fn structure(self) -> &'static str {
        match self {
            DangerKind::Monument => "minecraft:monument",
            DangerKind::TrialChambers => "minecraft:trial_chambers",
            DangerKind::AncientCity => "minecraft:ancient_city",
        }
    }

    /// Vanilla's farthest reach from the start, per axis: the monument's 58 blocks, the jigsaws' 116.
    fn reach(self) -> i64 {
        match self {
            DangerKind::Monument => 29,
            DangerKind::TrialChambers | DangerKind::AncientCity => 116,
        }
    }

    /// Buried structures leave the ground above them open to work.
    fn ceiling(self) -> i32 {
        match self {
            DangerKind::Monument => i32::MAX,
            DangerKind::TrialChambers => 16,
            DangerKind::AncientCity => 0,
        }
    }
}

fn spread(d: &Danger, p: Pos) -> i64 {
    (i64::from(p[0]) - i64::from(d.pos[0])).abs().max((i64::from(p[2]) - i64::from(d.pos[2])).abs())
}

pub(crate) fn tick(_camp: &mut Camp, _w: &mut dyn World, _now: u64) {}

pub fn in_danger(camp: &Camp, p: Pos) -> bool {
    camp.rt.rules.old_dangers
        && camp.dangers.iter().any(|d| !d.cleared && p[1] <= d.kind.ceiling() && spread(d, p) <= d.kind.reach())
}

pub fn record_danger(camp: &mut Camp, kind: DangerKind, pos: Pos) -> bool {
    if camp.dangers.iter().any(|d| d.kind == kind && d.pos == pos) {
        return false;
    }
    let Some(id) = camp.dangers.iter().map(|d| d.id).max().unwrap_or(0).checked_add(1) else { return false };
    camp.dangers.push(Danger { id, kind, pos, ..Default::default() });
    true
}

/// Counts a deed at `at` against the site it happened in; the site's id when that clears it.
pub fn progress(camp: &mut Camp, deed: Deed, at: Pos, now: u64) -> Option<u32> {
    if let Deed::VaultOpened(player) | Deed::WardenSlain(player) = deed {
        if !camp.permissions.is_member(player, camp.owner) {
            return None;
        }
    }
    let kind = deed.kind();
    let danger = camp
        .dangers
        .iter_mut()
        .filter(|d| d.kind == kind && !d.cleared && spread(d, at) <= kind.reach())
        .min_by_key(|d| spread(d, at))?;
    if let Deed::ElderDown(elder) = deed {
        if !danger.elders.contains(&elder) {
            danger.elders.push(elder);
        }
        if danger.elders.len() < ELDERS {
            return None;
        }
    }
    let id = danger.id;
    clear_danger(camp, id, now).then_some(id)
}

pub fn clear_danger(camp: &mut Camp, id: u32, now: u64) -> bool {
    let Some(danger) = camp.dangers.iter_mut().find(|d| d.id == id && !d.cleared) else { return false };
    danger.cleared = true;
    danger.elders.clear();
    let kind = danger.kind;
    camp.chronicle_add(What::OldDanger(kind), String::new(), now);
    for colonist in &mut camp.colonists {
        colonist.thoughts.add(&super::OLD_DANGER_CLEARED, now, &colonist.traits);
    }
    true
}
