use super::{Danger, DangerKind};
use crate::core::camp::Camp;
use crate::core::chronicle::What;
use crate::core::{Pos, World};
use serde::{Deserialize, Serialize};

/// An elder monument holds this many elder guardians.
const ELDERS: usize = 3;

/// Kept for the world, so an elder that falls before its monument is recorded still counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ElderDeath {
    pub uuid: u128,
    pub pos: Pos,
}

pub fn encode_elders(fallen: &[ElderDeath]) -> String {
    serde_json::to_string(fallen).unwrap_or_default()
}

pub fn decode_elders(text: &str) -> Result<Vec<ElderDeath>, serde_json::Error> {
    serde_json::from_str(text)
}

pub fn record_elder(fallen: &mut Vec<ElderDeath>, death: ElderDeath) -> bool {
    if fallen.iter().any(|d| d.uuid == death.uuid) {
        return false;
    }
    fallen.push(death);
    true
}

/// Clears every recorded monument whose elders have all fallen; the ids it cleared.
pub fn count_elders(camp: &mut Camp, fallen: &[ElderDeath], now: u64) -> Vec<u32> {
    let done: Vec<u32> = camp
        .dangers
        .iter()
        .filter(|d| d.kind == DangerKind::Monument && !d.cleared)
        .filter(|d| fallen.iter().filter(|f| spread(d, f.pos) <= d.kind.reach()).count() >= ELDERS)
        .map(|d| d.id)
        .collect();
    done.into_iter().filter(|id| clear_danger(camp, *id, now)).collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Deed {
    VaultOpened(u128),
    WardenSlain(u128),
}

impl Deed {
    pub fn kind(self) -> DangerKind {
        match self {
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

    /// Farthest reach from the located corner, per axis: half the monument's 58; the jigsaws' 116 from their start piece, plus its offset.
    fn reach(self) -> i64 {
        match self {
            DangerKind::Monument => 29,
            DangerKind::TrialChambers | DangerKind::AncientCity => 140,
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
    let (Deed::VaultOpened(player) | Deed::WardenSlain(player)) = deed;
    if !camp.permissions.is_member(player, camp.owner) {
        return None;
    }
    let kind = deed.kind();
    let id = camp
        .dangers
        .iter()
        .filter(|d| d.kind == kind && !d.cleared && spread(d, at) <= kind.reach())
        .min_by_key(|d| spread(d, at))?
        .id;
    clear_danger(camp, id, now).then_some(id)
}

pub fn clear_danger(camp: &mut Camp, id: u32, now: u64) -> bool {
    let Some(danger) = camp.dangers.iter_mut().find(|d| d.id == id && !d.cleared) else { return false };
    danger.cleared = true;
    let kind = danger.kind;
    camp.chronicle_add(What::OldDanger(kind), String::new(), now);
    for colonist in &mut camp.colonists {
        colonist.thoughts.add(&super::OLD_DANGER_CLEARED, now, &colonist.traits);
    }
    true
}
