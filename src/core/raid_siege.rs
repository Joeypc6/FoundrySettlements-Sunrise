//! RAID2-2 (#890): siege raids. The raiders camp out of the settlement's reach, get supplies dropped, raise sandbags
//! and mortars from them, and shell the settlement. Once the mortars or supplies are broken, the shells are spent or
//! somebody attacks them, they charge. All they built is on the raid's restore list and goes when the raid ends.

use super::body::Rng;
use super::camp::Camp;
use super::raids::{self, Active, Phase, Replaced};
use super::{BlockView, Pos, Vec3, World, raid_fate, raid_move, raid_run};
use crate::line;
use serde::{Deserialize, Serialize};

pub const MORTAR: &str = "minecraft:cauldron";
/// A crate holds nothing, so nobody can lose items stored in it when the siege is cleared away.
pub const CRATE: &str = "minecraft:hay_block";
pub const SANDBAG: &str = "minecraft:mud_bricks";
/// From the drop of the supplies to the first work on them.
pub const SUPPLY_TICKS: u64 = 200;
/// One sandbag or mortar in this time.
pub const BUILD_TICKS: u64 = 100;
/// Between two salvos: one and a half a minute.
pub const SALVO_TICKS: u64 = 800;
/// Salvos the supplies last for.
pub const SALVOS: u32 = 12;
/// How near the works a raider must be for them to go on.
const CREW_REACH: f64 = 24.0;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Piece {
    pub at: Pos,
    pub mortar: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Works {
    pub site: Pos,
    /// Supply crates not yet seen broken.
    pub crates: Vec<Pos>,
    /// The supplies are down.
    pub landed: bool,
    /// Still to be raised, in order.
    pub build: Vec<Piece>,
    /// Mortars raised and not yet seen broken.
    pub mortars: Vec<Pos>,
    /// Salvos left.
    pub shells: u32,
    /// The tick of the next piece or salvo.
    pub next: u64,
}

impl Works {
    /// Where to shell them: a mortar, before the first stands a supply crate.
    pub fn mark(&self) -> Option<Pos> {
        self.mortars.first().or(self.crates.first()).copied().filter(|_| self.landed)
    }
}

/// Whether a block is one of their mortars: buckets and rain fill a cauldron.
pub fn is_mortar(id: &str) -> bool {
    matches!(id, MORTAR | "minecraft:water_cauldron" | "minecraft:lava_cauldron" | "minecraft:powder_snow_cauldron")
}

fn centre(p: Pos) -> Vec3 {
    [f64::from(p[0]) + 0.5, f64::from(p[1]), f64::from(p[2]) + 0.5]
}

/// Finds ground for the works around the raiders' camp and has the supplies dropped; false when there is none.
pub(super) fn pitch(camp: &Camp, w: &mut dyn World, raid: &mut Active, rng: &mut Rng) -> bool {
    let heart = camp.hall.unwrap_or(camp.center);
    let Some(point) = raid.points.first() else { return false };
    let site = point.spawn;
    let ahead = raid_move::heading(centre(site), centre(heart));
    let side = raid_move::clockwise(ahead);
    let mut taken: Vec<Pos> = point.restore.iter().map(|r| r.pos).collect();
    let mut ground = |w: &dyn World, front: i32, across: i32| {
        let p = raid_move::offset(raid_move::offset(site, ahead, front, 0), side, across, 0);
        let at = raids::floor_near(w, p, 1, 3).filter(|at| !taken.contains(at) && !w.foreign_claim(*at, heart) && !camp.damage.contains(*at))?;
        taken.push(at);
        Some(at)
    };
    let tubes = (raid.initial / 10).clamp(1, 3) as usize;
    let mortars: Vec<Pos> = [0, 3, -3].into_iter().take(tubes).filter_map(|x| ground(&*w, 2, x)).collect();
    let crates: Vec<Pos> = [1, -1].into_iter().filter_map(|x| ground(&*w, -2, x)).collect();
    let bags: Vec<Pos> = (-4..=4).filter_map(|x| ground(&*w, 4, x)).collect();
    if mortars.is_empty() || crates.is_empty() {
        return false;
    }
    // The crew starts behind the first bags; which side they begin on varies.
    let mut build: Vec<Piece> = bags.into_iter().map(|at| Piece { at, mortar: false }).collect();
    if rng.chance(0.5) {
        build.reverse();
    }
    build.extend(mortars.into_iter().map(|at| Piece { at, mortar: true }));
    raid.siege = Some(Works { site, crates, build, shells: SALVOS, next: raid.started + SUPPLY_TICKS, ..Works::default() });
    true
}

fn stands(w: &dyn World, p: Pos, ours: impl Fn(&str) -> bool) -> bool {
    match w.block(p) {
        BlockView::Unloaded => true,
        BlockView::Air => false,
        BlockView::Block { id, .. } => ours(&id),
    }
}

fn manned(camp: &Camp, w: &dyn World, raid: &Active, site: Pos) -> bool {
    let near = |uuid| w.raider_pos(uuid).is_some_and(|p| (p[0] - f64::from(site[0])).hypot(p[2] - f64::from(site[2])) <= CREW_REACH);
    raid.points.iter().flat_map(|p| &p.members).any(|m| !raid_fate::out_of_action(camp, m.uuid) && near(m.uuid))
}

/// Whether anybody is there to be shelled: a settlement left alone is not taken apart.
fn somebody_home(camp: &Camp, w: &dyn World) -> bool {
    camp.colonists.iter().any(|c| c.prisoner.is_none()) && w.any_online(&camp.permissions.residents(camp.owner))
}

/// Puts a block of theirs where nothing stands, noted for the clean-up; whether it is there now.
fn put(camp: &Camp, w: &mut dyn World, raid: &mut Active, at: Pos, id: &str) -> bool {
    let Some(point) = raid.points.first_mut() else { return false };
    if w.block(at) != BlockView::Air || camp.damage.contains(at) {
        return false;
    }
    let Some((block, props)) = w.full_state(at) else { return false };
    let put = w.restore_block(at, id, &[]);
    if put {
        point.restore.push(Replaced { pos: at, block, props, placed: id.to_owned() });
    }
    put
}

/// Closes the books on works somebody broke, so what is built there next is never taken for the raiders'.
pub(super) fn settle(w: &mut dyn World, raid: &mut Active) {
    for point in &mut raid.points {
        let (mut kept, mut gone): (Vec<_>, Vec<_>) = point.restore.drain(..).partition(|r| stands(w, r.pos, |id| r.is_placed(id)));
        raid_run::put_back(w, &mut gone);
        kept.append(&mut gone);
        point.restore = kept;
    }
}

/// A shell of the settlement burst at `at`: the mortars and crates within `radius` are gone.
pub(super) fn shelled(camp: &mut Camp, w: &mut dyn World, at: Vec3, radius: f64) {
    let Some(Active { siege: Some(works), points, .. }) = camp.raids.active.as_mut() else { return };
    let Some(point) = points.first_mut() else { return };
    let struck = |p: &Pos| (works.mortars.contains(p) || works.crates.contains(p)) && super::defences::distance(at, centre(*p)) <= radius;
    let (mut gone, mut kept): (Vec<_>, Vec<_>) = point.restore.drain(..).partition(|r| struck(&r.pos));
    raid_run::put_back(w, &mut gone);
    kept.append(&mut gone);
    point.restore = kept;
}

/// The siege's next step; `raid.siege` is gone once they charge.
pub(super) fn step(camp: &mut Camp, w: &mut dyn World, raid: &mut Active) {
    let Some(mut works) = raid.siege.take() else { return };
    if raid.phase == Phase::Raiding || !go_on(camp, w, raid, &mut works) {
        raid.phase = Phase::Raiding;
        camp.rt.jail.notes.push(line!("message.foundry_settlements.raid_siege_over", "The besiegers have left their mortars and are charging!"));
        return;
    }
    raid.siege = Some(works);
}

/// False when nothing is left to do but charge.
fn go_on(camp: &mut Camp, w: &mut dyn World, raid: &mut Active, works: &mut Works) -> bool {
    let now = w.time();
    if works.landed {
        works.crates.retain(|&p| stands(w, p, |id| id == CRATE));
        works.mortars.retain(|&p| stands(w, p, is_mortar));
        if works.crates.is_empty() || (works.build.is_empty() && works.mortars.is_empty()) {
            return false;
        }
    }
    if works.shells == 0 || !camp.rt.raid_settings.break_blocks {
        return false;
    }
    if !works.landed {
        for &at in &works.crates {
            w.skyfall_smoke(at);
        }
    }
    if now < works.next || !manned(camp, w, raid, works.site) {
        return true;
    }
    if !works.landed {
        works.crates.retain(|&at| put(camp, w, raid, at, CRATE));
        works.landed = true;
        works.next = now + BUILD_TICKS;
    } else if !works.build.is_empty() {
        let piece = works.build.remove(0);
        if put(camp, w, raid, piece.at, if piece.mortar { MORTAR } else { SANDBAG }) && piece.mortar {
            works.mortars.push(piece.at);
        }
        works.next = now + if works.build.is_empty() { SALVO_TICKS } else { BUILD_TICKS };
    } else if somebody_home(camp, w) {
        let loaded: Vec<Pos> = works.mortars.iter().copied().filter(|&p| w.block(p) != BlockView::Unloaded).collect();
        if loaded.is_empty() {
            return true;
        }
        let targets = camp.shell_targets(w);
        if targets.is_empty() {
            return false;
        }
        for i in 0..loaded.len() as u32 {
            camp.mortar_shell(w, &targets, works.shells * 8 + i, now);
        }
        if works.shells == SALVOS {
            camp.rt.jail.notes.push(line!("message.foundry_settlements.raid_siege_shells", "The besiegers' mortars are shelling the settlement!"));
        }
        works.shells -= 1;
        works.next = now + SALVO_TICKS;
    }
    true
}
