//! RAID2-2 (#890): siege raids. The raiders camp out of the settlement's reach, get supplies dropped, raise sandbags
//! and mortars from them, and shell the settlement. Once the mortars or supplies are broken, the shells are spent or
//! somebody attacks them, they charge. All they built is on the raid's restore list and goes when the raid ends.

use super::body::Rng;
use super::camp::Camp;
use super::raids::{self, Active, Phase, Replaced};
use super::siege_camp::SUPPLY;
use super::{BlockView, Pos, Vec3, World, raid_fate, raid_move};
use crate::line;
use serde::{Deserialize, Serialize};

pub const MORTAR: &str = "minecraft:cauldron";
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
const DROP_HEIGHT: i32 = 20;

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

fn centre(p: Pos) -> Vec3 {
    [f64::from(p[0]) + 0.5, f64::from(p[1]), f64::from(p[2]) + 0.5]
}

/// Finds ground for the works around the raiders' camp and has the supplies dropped; false when there is none.
pub(super) fn pitch(camp: &Camp, w: &mut dyn World, raid: &mut Active, rng: &mut Rng) -> bool {
    let heart = camp.hall.unwrap_or(camp.center);
    let Some(point) = raid.points.first_mut() else { return false };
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
    let mut down = Vec::new();
    for at in crates {
        let Some((block, props)) = w.full_state(at) else { continue };
        point.restore.push(Replaced { pos: at, block, props, placed: SUPPLY.to_owned() });
        let above = [at[0], at[1] + DROP_HEIGHT, at[2]];
        if w.open_sky(at) {
            w.event_falling_crate(above);
        }
        down.push(at);
    }
    // The crew starts behind the first bags; which side they begin on varies.
    let mut build: Vec<Piece> = bags.into_iter().map(|at| Piece { at, mortar: false }).collect();
    if rng.chance(0.5) {
        build.reverse();
    }
    build.extend(mortars.into_iter().map(|at| Piece { at, mortar: true }));
    raid.siege = Some(Works { site, crates: down, build, shells: SALVOS, next: raid.started + SUPPLY_TICKS, ..Works::default() });
    true
}

fn stands(w: &dyn World, p: Pos, id: &str) -> bool {
    match w.block(p) {
        BlockView::Unloaded => true,
        BlockView::Air => false,
        BlockView::Block { id: found, .. } => found == id,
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

fn raise(camp: &Camp, w: &mut dyn World, raid: &mut Active, works: &mut Works, piece: Piece) {
    let Some(point) = raid.points.first_mut() else { return };
    if w.block(piece.at) != BlockView::Air || camp.damage.contains(piece.at) {
        return;
    }
    let Some((block, props)) = w.full_state(piece.at) else { return };
    let id = if piece.mortar { MORTAR } else { SANDBAG };
    if w.restore_block(piece.at, id, &[]) {
        point.restore.push(Replaced { pos: piece.at, block, props, placed: id.to_owned() });
        if piece.mortar {
            works.mortars.push(piece.at);
        }
    }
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
        works.crates.retain(|&p| stands(w, p, SUPPLY));
        works.mortars.retain(|&p| stands(w, p, MORTAR));
        if works.crates.is_empty() || (works.build.is_empty() && works.mortars.is_empty()) {
            return false;
        }
    }
    if works.shells == 0 || !camp.rt.raid_settings.break_blocks {
        return false;
    }
    if now < works.next || !manned(camp, w, raid, works.site) {
        return true;
    }
    if !works.landed {
        for &at in &works.crates {
            if w.block(at) == BlockView::Air {
                w.restore_block(at, SUPPLY, &[]);
            }
        }
        works.landed = true;
        works.next = now + BUILD_TICKS;
    } else if !works.build.is_empty() {
        let piece = works.build.remove(0);
        raise(camp, w, raid, works, piece);
        works.next = now + if works.build.is_empty() { SALVO_TICKS } else { BUILD_TICKS };
    } else if somebody_home(camp, w) {
        let loaded: Vec<Pos> = works.mortars.iter().copied().filter(|&p| w.block(p) != BlockView::Unloaded).collect();
        if loaded.is_empty() {
            return true;
        }
        let mut hit = false;
        for i in 0..loaded.len() as u32 {
            hit |= camp.mortar_shell(w, works.shells * 8 + i, now);
        }
        if !hit {
            return false;
        }
        if works.shells == SALVOS {
            camp.rt.jail.notes.push(line!("message.foundry_settlements.raid_siege_shells", "The besiegers' mortars are shelling the settlement!"));
        }
        works.shells -= 1;
        works.next = now + SALVO_TICKS;
    }
    true
}
