//! QUESTS (#913, #914): where a quest's place in the wild may stand, what it looks like and how it is guarded.
//!
//! A place keeps [`BUFFER`] blocks from the land of every settlement and [`SPACING`] from every other quest
//! place on the server. It is built when a player comes near, only on untouched ground, and goes back to
//! what was there once the quest is over (`prison_camp::restore_ruins`).

use super::camp::Camp;
use super::prison_camp::{self, OutpostSite, SavedBlock};
use super::quests::State;
use super::recreation::roll;
use super::{BlockView, Pos, World};
use serde::{Deserialize, Serialize};
use std::f64::consts::TAU;

/// Marks the `OutpostSite.record_id` of a quest place; a captive's record id has neither of the two top bits.
pub const SITE_MASK: u32 = 0x4000_0000;
/// Blocks between a place and the nearest edge of any settlement's land.
pub const BUFFER: i32 = 96;
pub const SPACING: i32 = 128;
/// How much farther out than the buffer the first and the widest search go.
const RING: i32 = 256;
const WIDEST: i32 = 1_280;
const TRIES: u64 = 24;
/// Half the footprint's width.
pub const HALF: i32 = 4;
/// Places tried before a quest is called off.
pub const MOVES: u8 = 8;
pub const CORE: &str = "minecraft:lodestone";

type Layout = Vec<(Pos, &'static str, Vec<(String, String)>)>;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Site {
    pub pos: Pos,
    #[serde(default)]
    pub built: bool,
    #[serde(default)]
    pub moved: u8,
    /// The blocks that end the quest once gone: a mast's core, a vein's ore.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub marks: Vec<(Pos, String)>,
}

/// What one settlement has standing, or is to have standing, in the wild.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Places {
    pub colony: u32,
    pub paused: bool,
    pub quests: Vec<Pos>,
    /// Built places and the camps that hold its captives.
    pub camps: Vec<Pos>,
}

impl Places {
    /// The faction sites, which quest places keep off like another settlement's camps.
    pub fn faction_sites(spots: Vec<Pos>) -> Self {
        Places { colony: u32::MAX, paused: true, quests: Vec::new(), camps: spots }
    }

    pub fn of(camp: &Camp) -> Self {
        Places { colony: camp.colony_id, paused: camp.clock.paused(), quests: camp.quest_board.spots(), camps: camps(camp).collect() }
    }
}

fn camps(camp: &Camp) -> impl Iterator<Item = Pos> + '_ {
    camp.outpost_sites.iter().map(|s| s.origin).chain(camp.kidnapped.iter().filter_map(|k| k.reveal.as_ref()).map(|r| r.pos))
}

/// What the other settlements have standing in the wild, set by the engine before each tick.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Elsewhere {
    pub spots: Vec<Pos>,
    /// Quest places that count against the server's cap; a paused settlement's do not.
    pub counted: usize,
}

impl Elsewhere {
    pub fn of(all: &[Places], colony: u32) -> Self {
        let others = move || all.iter().filter(move |p| p.colony != colony);
        Elsewhere {
            spots: others().flat_map(|p| p.quests.iter().chain(&p.camps)).copied().collect(),
            counted: others().filter(|p| !p.paused).map(|p| p.quests.len()).sum(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    Stash,
    Camp,
    Mast,
    Vein(&'static str),
}

pub fn site_id(quest: u32) -> u32 {
    SITE_MASK | (quest & (SITE_MASK - 1))
}

fn apart(a: Pos, b: Pos) -> i32 {
    (a[0] - b[0]).abs().max((a[2] - b[2]).abs())
}

/// Blocks from `p` to the claim of `radius` chunks around `heart`; 0 inside.
fn from_land(heart: Pos, radius: i32, p: Pos) -> i32 {
    let out = |heart: i32, p: i32| {
        let chunk = heart.div_euclid(16);
        ((chunk - radius) * 16 - p).max(p - ((chunk + radius) * 16 + 15)).max(0)
    };
    out(heart[0], p[0]).max(out(heart[2], p[2]))
}

/// Whether a place at `p` keeps `margin` blocks from the land of every settlement, this one's included.
pub fn clear_of_land(camp: &Camp, p: Pos, margin: i32) -> bool {
    let own = (camp.hall.unwrap_or(camp.center), camp.claim_radius);
    std::iter::once(&own).chain(&camp.rt.caravan.claims).all(|(heart, radius)| from_land(*heart, *radius, p) >= margin + HALF)
}

/// `quest` is the one the place is for; its own spot does not count.
fn clear_of_sites(camp: &Camp, p: Pos, quest: Option<u32>) -> bool {
    let own = camp.quest_board.list.iter().filter(|q| Some(q.id) != quest && matches!(q.state, State::Offered | State::Active)).filter_map(|q| q.site.as_ref()).map(|s| s.pos);
    camp.rt.quests.elsewhere.spots.iter().copied().chain(own).chain(camps(camp)).all(|s| apart(s, p) >= SPACING)
}

/// Whether a faction piece reaching `radius` blocks from `at` would stand on or beside one of the `places`
/// held in the wild. A quest place may still shift by the 24 blocks `ground` tries.
pub fn crowds(places: &[Pos], at: [i32; 2], radius: i32) -> bool {
    places.iter().any(|p| (p[0] - at[0]).abs().max((p[2] - at[1]).abs()) <= radius + HALF + 24)
}

/// Whether an unbuilt place of `quest` may stand at `p`: far enough from all land and from every other place.
pub fn free(camp: &Camp, p: Pos, quest: Option<u32>) -> bool {
    clear_of_land(camp, p, BUFFER) && clear_of_sites(camp, p, quest)
}

/// Whether the server's cap leaves room for one more place.
pub fn server_has_room(camp: &Camp) -> bool {
    let standing = camp.rt.quests.elsewhere.counted + camp.quest_board.spots().len();
    standing < camp.rt.rules.cap_quest_sites.max(0) as usize
}

/// A free spot in the wild around the settlement; farther out the more crowded the land is.
pub fn pick(camp: &Camp, seed: u64) -> Option<Pos> {
    let heart = camp.hall.unwrap_or(camp.center);
    let near = (camp.claim_radius + 1) * 16 + BUFFER + HALF;
    let mut ring = RING;
    let mut salt = seed;
    while ring <= WIDEST {
        for _ in 0..TRIES {
            salt = roll(salt);
            let angle = (salt % 3_600) as f64 / 3_600.0 * TAU;
            // The square around the land is left on every bearing.
            let reach = f64::from(near) * std::f64::consts::SQRT_2 + ((salt >> 16) % ring as u64) as f64;
            let p = [heart[0] + (angle.cos() * reach).round() as i32, heart[1], heart[2] + (angle.sin() * reach).round() as i32];
            if free(camp, p, None) {
                return Some(p);
            }
        }
        ring *= 2;
    }
    None
}

fn untouched(id: &str) -> bool {
    prison_camp::is_replaceable_natural(id)
        || prison_camp::is_foliage(id)
        || prison_camp::is_natural_ground(id)
        || (id.starts_with("minecraft:") && (id.ends_with("_log") && !id.contains("stripped") || id.ends_with("_ore")))
        || matches!(id, "minecraft:granite" | "minecraft:diorite" | "minecraft:andesite" | "minecraft:deepslate" | "minecraft:tuff" | "minecraft:sandstone" | "minecraft:red_sandstone" | "minecraft:terracotta" | "minecraft:ice" | "minecraft:packed_ice")
}

/// Whether nobody has built on or dug into the ground of a place at `at`.
fn wild(w: &dyn World, at: Pos) -> bool {
    (-HALF..=HALF).all(|dx| {
        (-HALF..=HALF).all(|dz| {
            (-1..=4).all(|dy| {
                let p = [at[0] + dx, at[1] + dy, at[2] + dz];
                !w.has_block_entity(p) && w.full_state(p).is_some_and(|(id, _)| untouched(&id))
            })
        })
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ground {
    At(Pos),
    /// Its chunks are not all loaded yet.
    Wait,
    Unfit,
}

/// Flat, dry, untouched ground at or next to `pos` where a place of `quest` may stand.
pub fn ground(camp: &Camp, w: &dyn World, quest: u32, pos: Pos) -> Ground {
    let mut waiting = false;
    for (dx, dz) in [(0, 0), (24, 0), (-24, 0), (0, 24), (0, -24), (24, 24), (-24, -24)] {
        for y in [pos[1], 64, 112, 160] {
            let p = [pos[0] + dx, y, pos[2] + dz];
            let corners = [[-HALF, -HALF], [HALF, -HALF], [-HALF, HALF], [HALF, HALF]];
            if corners.iter().any(|c| w.block([p[0] + c[0], y, p[2] + c[1]]) == BlockView::Unloaded) {
                waiting = true;
                break;
            }
            if !free(camp, p, Some(quest)) || w.foreign_claim(p, camp.center) {
                break;
            }
            if let Some(at) = prison_camp::valid_surface(w, p).filter(|at| wild(w, *at)) {
                return Ground::At(at);
            }
        }
    }
    if waiting { Ground::Wait } else { Ground::Unfit }
}

fn layout(look: Look) -> Layout {
    let plain = |at: Pos, block: &'static str| (at, block, Vec::new());
    match look {
        // The prison camp without its cage.
        Look::Camp => prison_camp::outpost_layout().into_iter().filter(|(o, ..)| !((-3..=-1).contains(&o[0]) && (1..=3).contains(&o[2]))).collect(),
        Look::Stash => {
            let mut out = vec![plain([0, 0, 0], "minecraft:hay_block"), plain([1, 0, 0], "minecraft:hay_block"), plain([0, 1, 0], "minecraft:hay_block"), plain([-2, 0, 1], "minecraft:campfire")];
            for dz in -2..=1 {
                for dx in [-1, 2] {
                    out.push(plain([dx, 0, dz - 1], "minecraft:oak_fence"));
                    out.push(plain([dx, 1, dz - 1], "minecraft:brown_wool"));
                }
            }
            out
        }
        Look::Mast => {
            let mut out = vec![plain([0, 0, 0], CORE)];
            out.extend((1..=6).map(|y| plain([0, y, 0], if y == 6 { "minecraft:lightning_rod" } else { "minecraft:iron_bars" })));
            for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                out.push(plain([dx, 0, dz], "minecraft:cut_copper"));
            }
            out
        }
        Look::Vein(ore) => {
            let mut out = Vec::new();
            for dx in -2i32..=2 {
                for dz in -2i32..=2 {
                    for dy in 0i32..=2 {
                        let far = dx * dx + dz * dz + dy * dy;
                        if far <= 6 {
                            out.push(plain([dx, dy, dz], if (dx + 2 * dz + dy).rem_euclid(3) == 0 { ore } else { "minecraft:stone" }));
                        }
                    }
                }
            }
            out
        }
    }
}

pub struct Built {
    pub marks: Vec<(Pos, String)>,
    pub guards: usize,
}

/// Builds the place at `at` with `guards` raiders around it.
#[allow(clippy::too_many_arguments)]
pub fn build(camp: &mut Camp, w: &mut dyn World, quest: u32, look: Look, foe: u8, level: u32, guards: u8, at: Pos) -> Built {
    let blocks = prison_camp::place_layout(w, at, layout(look), look == Look::Camp);
    let wanted = match look {
        Look::Mast => Some(CORE),
        Look::Vein(ore) => Some(ore),
        Look::Stash | Look::Camp => None,
    };
    let marks = blocks.iter().filter(|b: &&SavedBlock| Some(b.placed.as_str()) == wanted).map(|b| (b.pos, b.placed.clone())).collect();
    let id = site_id(quest);
    let guard_entities = prison_camp::spawn_guards(camp, w, id, foe, level, guards, at);
    let guards = guard_entities.len();
    camp.outpost_sites.retain(|s| s.record_id != id);
    camp.outpost_sites.push(OutpostSite { record_id: id, origin: at, blocks, captive_entity: None, guard_entities });
    Built { marks, guards }
}

/// Sends the guards away and gives the ground back.
pub fn clear(camp: &mut Camp, w: &mut dyn World, quest: u32) {
    if let Some(site) = prison_camp::detach_site_to_ruins(camp, site_id(quest)) {
        for guard in site.guard_entities {
            w.raider_remove(guard);
        }
    }
}

pub fn guards_left(camp: &Camp, quest: u32) -> usize {
    camp.outpost_sites.iter().find(|s| s.record_id == site_id(quest)).map_or(0, |s| s.guard_entities.len())
}
