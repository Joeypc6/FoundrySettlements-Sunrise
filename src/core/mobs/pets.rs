use crate::core::animals::data::{AnimalDef, WardKind};
use crate::core::camp::{Camp, standable};
use crate::core::{BlockView, Pos, World};
use crate::line;
use serde::{Deserialize, Serialize};

const DAY: u64 = 24_000;
const DUSK: std::ops::Range<u64> = 12_000..13_000;
const CAT: &str = "minecraft:cat";
pub const STRAY_PERCENT: u64 = 25;
pub const BEDS_PER_CAT: u32 = 4;
pub const MAX_STRAY_CATS: u32 = 3;
const SPOT_REACH: i32 = 3;
const SPOT_RISE: i32 = 1;
// World::creatures looks this far above and below its centre.
const SEEN_HEIGHT: i32 = 8;
pub const PARROT_SOUND: &str = "minecraft:entity.parrot.imitate.pillager";

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PetState {
    pub stray_rolled: Option<u64>,
    pub parrot_warned: Option<u64>,
}

pub(crate) fn tick(camp: &mut Camp, w: &mut dyn World, now: u64) {
    companionship(camp, w, now);
    parrot_warning(camp, w, now);
    stray_cat(camp, w, now);
}

fn companionship(camp: &mut Camp, w: &mut dyn World, now: u64) {
    for c in &mut camp.colonists {
        let Some(pos) = w.colonist_pos(c.id) else { continue };
        let around = [pos[0].floor() as i32, pos[1].floor() as i32, pos[2].floor() as i32];
        let mut cat = false;
        let mut parrot = false;
        for animal in w.creatures(around, 8) {
            if !animal.tamed || animal.corpse || distance_squared(pos, animal.pos) > 64.0 { continue; }
            match w.animal_def(&animal.kind).and_then(|d| d.mood().map(str::to_owned)).as_deref() {
                Some("pet_cat") => cat = true,
                Some("pet_parrot") => parrot = true,
                _ => {}
            }
        }
        if cat { c.thoughts.add(&super::PET_CAT, now, &c.traits); }
        if parrot { c.thoughts.add(&super::PET_PARROT, now, &c.traits); }
    }
}

pub fn distance_squared(a: [f64; 3], b: [f64; 3]) -> f64 {
    (a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)
}

fn mix(seed: u64) -> u64 {
    let mut x = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

/// 1-based index into `def.breeds()`, equal odds; 0 when the kind has none.
pub fn pick_breed(def: &AnimalDef, seed: u64) -> u8 {
    match def.breeds().len() as u64 {
        0 => 0,
        n => (mix(seed) % n) as u8 + 1,
    }
}

pub fn training_steps(base: u8, def: &AnimalDef, breed: u8) -> u8 {
    let bonus = breed.checked_sub(1).and_then(|i| def.breeds().get(usize::from(i))).map_or(0, |b| b.train_bonus);
    (i16::from(base) + i16::from(bonus)).clamp(1, i16::from(u8::MAX)) as u8
}

fn elapsed(last: Option<u64>, now: u64, every: u64) -> bool {
    last.is_none_or(|t| now >= t + every || now < t)
}

fn parrot_warning(camp: &mut Camp, w: &mut dyn World, now: u64) {
    let raid_coming = camp.raids.next.as_ref().is_some_and(|p| p.forced || (camp.rt.raid_settings.enabled && camp.raids.enabled));
    let coming = raid_coming || super::events::threat_due_tonight(camp, now);
    if !coming || w.peaceful() || !DUSK.contains(&(w.day_time() % DAY)) {
        return;
    }
    if !elapsed(camp.pets.parrot_warned, now, DAY / 2) {
        return;
    }
    let parrot = w.creatures(camp.center, camp.radius).into_iter().any(|a| {
        a.tamed && !a.corpse && !a.downed && w.animal_def(&a.kind).and_then(|d| d.ward()) == Some(WardKind::Raid)
    });
    if !parrot {
        return;
    }
    camp.pets.parrot_warned = Some(now);
    w.raid_sound(&crate::core::raid_run::receivers(camp), PARROT_SOUND);
    camp.rt.jail.notes.push(line!("message.foundry_settlements.mobs_parrot_restless", "Your parrot is restless. Something is coming."));
}

pub fn stray_cap(beds: u32) -> u32 {
    (beds / BEDS_PER_CAT).min(MAX_STRAY_CATS)
}

/// Vanilla's cat spawner needs occupied home points of interest, which colonist beds never are.
fn stray_cat(camp: &mut Camp, w: &mut dyn World, now: u64) {
    // Beds are empty until the first plan after a restart: do not spend the day's roll then.
    if camp.rt.home_beds.is_empty() || !camp.rt.animal_rules.animals || !elapsed(camp.pets.stray_rolled, now, DAY) || w.block(camp.center) == BlockView::Unloaded {
        return;
    }
    camp.pets.stray_rolled = Some(now);
    let seed = mix(camp.owner as u64 ^ now);
    if seed % 100 >= STRAY_PERCENT {
        return;
    }
    let cap = stray_cap(crate::core::colonist_requests::measure::beds(camp));
    let loaded: Vec<u64> = w.creatures(camp.center, camp.radius).into_iter().filter(|a| a.kind == CAT && !a.corpse).map(|a| a.handle).collect();
    let away = camp
        .herd
        .iter()
        .filter(|r| r.kind == CAT && r.data.corpse.is_none() && !loaded.contains(&crate::core::animals::handle_of(r.uuid)))
        .count();
    if loaded.len() + away >= cap as usize {
        return;
    }
    let beds: Vec<Pos> = camp.rt.home_beds.iter().copied().filter(|&b| is_counted(camp, b)).collect();
    let Some(&bed) = beds.get((seed >> 8) as usize % beds.len().max(1)) else { return };
    let Some(spot) = spot_beside(w, bed) else { return };
    w.spawn_event_mobs(CAT, spot, 1, crate::core::event_registry::MobDisposition::Hostile);
}

/// Whether every spot beside `bed` lies where the cat count can see it.
fn is_counted(camp: &Camp, bed: Pos) -> bool {
    let across = camp.radius - SPOT_REACH;
    (bed[0] - camp.center[0]).abs() <= across && (bed[2] - camp.center[2]).abs() <= across && (bed[1] - camp.center[1]).abs() <= SEEN_HEIGHT - SPOT_RISE
}

fn spot_beside(w: &dyn World, at: Pos) -> Option<Pos> {
    (1..=SPOT_REACH)
        .flat_map(|r| [[r, 0], [-r, 0], [0, r], [0, -r]])
        .flat_map(|[dx, dz]| [0, -SPOT_RISE, SPOT_RISE].map(|dy| [at[0] + dx, at[1] + dy, at[2] + dz]))
        .find(|&p| standable(w, p))
}
