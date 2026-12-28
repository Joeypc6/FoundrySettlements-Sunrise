//! HAZARDS3 (#925): sealed ruin vaults, one to every [`CELL`] of the overworld, buried ahead of whoever explores
//! there and never near a claim. Coming close feels wrong; breaking in wakes the guards; the sleepers in the
//! stasis caskets are friends, strangers or foes.

use super::camp::Camp;
use super::event_registry::MobDisposition;
use super::recreation::roll;
use super::{BlockView, Line, Pos, World};
use crate::line;
use serde::{Deserialize, Serialize};

/// Blocks along a side of the square that holds one vault, so every player has some of their own to find.
pub const CELL: i32 = 512;
/// A vault keeps this far from its square's edges, so two never touch.
const CELL_MARGIN: i32 = 64;
const ATTEMPTS: u64 = 12;
/// How far from the square's spot the attempts look for solid ground.
const JITTER: i32 = 24;
/// It is built once a player is this near, but not in front of their eyes.
pub const BUILD_NEAR: i32 = 96;
pub const BUILD_CLEAR: i32 = 24;
/// Blocks between a vault and the nearest claim.
pub const CLAIM_MARGIN: i32 = 48;
pub const WARN_RANGE: i32 = 24;
const WATCH_RANGE: i32 = 48;
/// Ticks between two passes.
pub const EVERY: u64 = 40;

pub const SIZE: Pos = [9, 5, 9];
/// Natural blocks left between the roof and the surface.
pub const COVER: i32 = 2;
pub const CASKET: &str = "minecraft:waxed_copper_bulb";
pub const CASKET_LID: &str = "minecraft:waxed_copper_grate";
pub const LOOT_TABLE: &str = "foundry_settlements:chests/ruin_vault";
/// The guards, how many, and where in the vault.
pub const GUARDS: [(&str, u32, Pos); 2] = [("minecraft:husk", 3, [3, 1, 2]), ("minecraft:stray", 2, [3, 1, 3])];
pub const HOSTILE_SLEEPER: &str = "minecraft:vindicator";
pub const GIFT: &str = "foundry_settlements:silver";
const CRATES: [Pos; 2] = [[1, 1, 1], [7, 1, 1]];
const CASKETS: [Pos; 4] = [[2, 1, 6], [6, 1, 6], [4, 1, 6], [4, 1, 5]];
/// No claim is centred here, so every claim counts as somebody else's.
const NOBODY: Pos = [i32::MIN; 3];

const NATURAL: [&str; 24] = [
    "stone", "deepslate", "granite", "diorite", "andesite", "tuff", "calcite", "dripstone_block", "dirt", "coarse_dirt", "rooted_dirt",
    "grass_block", "podzol", "mycelium", "mud", "clay", "sand", "red_sand", "sandstone", "red_sandstone", "gravel", "terracotta",
    "snow_block", "packed_ice",
];

/// The deposits of this mod whose names do not end like an ore's.
const DEPOSITS: [&str; 4] = ["compacted_steel", "deepslate_compacted_steel", "compacted_plasteel", "deepslate_compacted_plasteel"];

fn is_natural(id: &str) -> bool {
    let (space, name) = id.split_once(':').unwrap_or(("minecraft", id));
    name.ends_with("_ore") || space == "minecraft" && NATURAL.contains(&name) || space == "foundry_settlements" && DEPOSITS.contains(&name)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Vault {
    pub cell: [i32; 2],
    /// Lowest corner.
    pub at: Pos,
    #[serde(default)]
    pub opened: bool,
    /// Who has had the bad feeling.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warned: Vec<u128>,
    /// Caskets nobody has opened.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub caskets: Vec<Pos>,
    /// Crates still to be filled.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub crates: Vec<Pos>,
}

/// Every vault of the world, kept in `world.json`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Vaults {
    pub built: Vec<Vault>,
    /// Squares whose ground held no room for one.
    pub barren: Vec<[i32; 2]>,
}

/// Who sleeps in a casket.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sleeper {
    Friendly,
    Neutral,
    Hostile,
}

impl Sleeper {
    pub fn rolled(seed: u64) -> Sleeper {
        match roll(seed ^ 0x57A5_15) % 20 {
            0..8 => Sleeper::Friendly,
            8..13 => Sleeper::Neutral,
            _ => Sleeper::Hostile,
        }
    }
}

fn hash(seed: u64, p: Pos) -> u64 {
    p.iter().fold(seed, |h, &v| roll(h ^ v as u32 as u64))
}

fn add(a: Pos, b: Pos) -> Pos {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

/// The larger of the distances along x and z.
fn away(a: Pos, x: i32, z: i32) -> i32 {
    (a[0] - x).abs().max((a[2] - z).abs())
}

/// The middle column of the `n`th place to try in a square.
pub fn site(seed: u64, cell: [i32; 2], n: u64) -> [i32; 2] {
    let h = hash(seed ^ 0x52D1_9A17, [cell[0], 0, cell[1]]);
    let width = (CELL - 2 * CELL_MARGIN) as u64;
    let r = roll(h ^ n.wrapping_mul(0x9E37_79B9));
    let shift = |bits: u32| if n == 0 { 0 } else { ((r >> bits) % (2 * JITTER as u64 + 1)) as i32 - JITTER };
    [cell[0] * CELL + CELL_MARGIN + (h % width) as i32 + shift(0), cell[1] * CELL + CELL_MARGIN + ((h >> 32) % width) as i32 + shift(32)]
}

fn cells(at: Pos) -> impl Iterator<Item = Pos> {
    (0..SIZE[0]).flat_map(move |x| (0..SIZE[1]).flat_map(move |y| (0..SIZE[2]).map(move |z| add(at, [x, y, z]))))
}

/// Every cell of the shell with the block it is built from.
pub fn shell(at: Pos) -> impl Iterator<Item = (Pos, &'static str)> {
    cells(at).filter(move |p| (0..3).any(|i| p[i] == at[i] || p[i] == at[i] + SIZE[i] - 1)).map(|p| {
        (p, match hash(0, p) % 6 {
            0 => "minecraft:cracked_stone_bricks",
            1 | 2 => "minecraft:mossy_stone_bricks",
            _ => "minecraft:stone_bricks",
        })
    })
}

enum Ground {
    At(i32),
    Unloaded,
    /// Nothing solid in the whole column.
    Missing,
    Unfit,
}

/// The natural surface block of a column; tree trunks, water and buildings are unfit.
fn surface(w: &dyn World, x: i32, z: i32) -> Ground {
    let Some(y) = w.surface_y(x, z) else { return Ground::Unloaded };
    match w.block([x, y, z]) {
        BlockView::Unloaded => Ground::Unloaded,
        BlockView::Air if w.is_water([x, y, z]) => Ground::Unfit,
        BlockView::Air => Ground::Missing,
        BlockView::Block { id, .. } if is_natural(&id) => Ground::At(y),
        BlockView::Block { .. } => Ground::Unfit,
    }
}

fn near_a_claim(w: &dyn World, x: i32, z: i32) -> bool {
    let steps = CLAIM_MARGIN / 16;
    (-steps..=steps).any(|dx| (-steps..=steps).any(|dz| w.foreign_claim([x + dx * 16, 64, z + dz * 16], NOBODY)))
}

enum Dig {
    Built(Box<Vault>),
    /// Not decided yet: ground out of sight, or a player too close.
    Wait,
    Barren,
}

fn dig(w: &mut dyn World, cell: [i32; 2], seed: u64, players: &[(u128, Pos)]) -> Dig {
    let mut seen = false;
    for n in 0..ATTEMPTS {
        let [x, z] = site(seed, cell, n);
        let ground = surface(w, x, z);
        seen |= !matches!(ground, Ground::Missing);
        let y = match ground {
            Ground::Unloaded => return Dig::Wait,
            Ground::Missing | Ground::Unfit => continue,
            Ground::At(y) => y,
        };
        if players.iter().any(|(_, p)| away(*p, x, z) < BUILD_CLEAR) {
            return Dig::Wait;
        }
        if near_a_claim(w, x, z) {
            continue;
        }
        let at = [x - SIZE[0] / 2, y - COVER - SIZE[1] + 1, z - SIZE[2] / 2];
        // One more layer than the vault, so its roof never shows.
        let mut room = true;
        for p in cells(at).chain(cells(add(at, [0, 1, 0]))) {
            match w.block(p) {
                BlockView::Unloaded => return Dig::Wait,
                BlockView::Block { id, .. } if is_natural(&id) => {}
                _ => room = false,
            }
        }
        if room {
            return Dig::Built(Box::new(build(w, cell, at, seed)));
        }
    }
    if seen { Dig::Barren } else { Dig::Wait }
}

fn build(w: &mut dyn World, cell: [i32; 2], at: Pos, seed: u64) -> Vault {
    for p in cells(at) {
        w.event_set_block(p, "minecraft:air");
    }
    for (p, id) in shell(at) {
        w.event_set_block(p, id);
    }
    let sleepers = 2 + (hash(seed, at) % 3) as usize;
    let caskets: Vec<Pos> = CASKETS[..sleepers].iter().map(|&o| add(at, o)).collect();
    for &p in &caskets {
        w.event_set_block(p, CASKET);
        w.event_set_block(add(p, [0, 1, 0]), CASKET_LID);
    }
    // Broken pillars on the surface give the place away.
    for (i, o) in [[1, 1], [7, 1], [1, 7], [7, 7]].into_iter().enumerate() {
        let (x, z) = (at[0] + o[0], at[2] + o[1]);
        if let Ground::At(y) = surface(w, x, z) {
            for dy in 1..=1 + (roll(hash(seed, at) ^ i as u64) % 3) as i32 {
                w.event_set_block([x, y + dy, z], "minecraft:mossy_stone_bricks");
            }
        }
    }
    let mut vault = Vault { cell, at, opened: false, warned: Vec::new(), caskets, crates: CRATES.iter().map(|&o| add(at, o)).collect() };
    fill(&mut vault, w);
    vault
}

fn fill(vault: &mut Vault, w: &mut dyn World) -> bool {
    let before = vault.crates.len();
    vault.crates.retain(|&p| !w.event_crate(p, LOOT_TABLE));
    vault.crates.len() < before
}

impl Vault {
    fn middle(&self) -> Pos {
        add(self.at, [SIZE[0] / 2, SIZE[1] / 2, SIZE[2] / 2])
    }

    fn breached(&self, w: &dyn World) -> bool {
        shell(self.at).any(|(p, id)| w.block(p) != BlockView::Unloaded && w.block_id(p).as_deref() != Some(id))
    }
}

/// What one pass did: messages by player, and whether anything changed that must be saved.
#[derive(Debug, Default)]
pub struct Pass {
    pub notes: Vec<(u128, Line)>,
    pub changed: bool,
}

impl Vaults {
    pub fn is_empty(&self) -> bool {
        self.built.is_empty() && self.barren.is_empty()
    }

    /// Jade's line on an unopened casket.
    pub fn casket_line(&self, pos: Pos) -> Option<Line> {
        self.built.iter().any(|v| v.caskets.contains(&pos)).then(|| line!("message.foundry_settlements.jade_casket", "Stasis casket: someone sleeps inside"))
    }

    /// One pass for the overworld `players`; `bury` is the server rule for new vaults.
    pub fn step(&mut self, camps: &mut [Camp], w: &mut dyn World, players: &[(u128, Pos)], bury: bool) -> Pass {
        let mut pass = Pass::default();
        if bury {
            pass.changed |= self.explore(w, players);
        }
        for vault in &mut self.built {
            pass.watch(vault, camps, w, players);
        }
        pass
    }

    /// Builds at most one vault ahead of a player.
    fn explore(&mut self, w: &mut dyn World, players: &[(u128, Pos)]) -> bool {
        let seed = w.world_seed();
        for &(_, p) in players {
            let home = [p[0].div_euclid(CELL), p[2].div_euclid(CELL)];
            for (dx, dz) in (-1..=1).flat_map(|dx| (-1..=1).map(move |dz| (dx, dz))) {
                let cell = [home[0] + dx, home[1] + dz];
                let [x, z] = site(seed, cell, 0);
                if away(p, x, z) > BUILD_NEAR || self.barren.contains(&cell) || self.built.iter().any(|v| v.cell == cell) {
                    continue;
                }
                match dig(w, cell, seed, players) {
                    Dig::Wait => {}
                    Dig::Barren => {
                        self.barren.push(cell);
                        return true;
                    }
                    Dig::Built(vault) => {
                        self.built.push(*vault);
                        return true;
                    }
                }
            }
        }
        false
    }
}

impl Pass {
    fn watch(&mut self, vault: &mut Vault, camps: &mut [Camp], w: &mut dyn World, players: &[(u128, Pos)]) {
        let middle = vault.middle();
        let near = |range: i32| players.iter().filter(move |(_, p)| away(*p, middle[0], middle[2]) <= range && (p[1] - middle[1]).abs() <= range);
        if near(WATCH_RANGE).next().is_none() {
            return;
        }
        self.changed |= fill(vault, w);
        if !vault.opened {
            for &(player, _) in near(WARN_RANGE) {
                if !vault.warned.contains(&player) {
                    vault.warned.push(player);
                    self.changed = true;
                    self.notes.push((player, line!("message.foundry_settlements.ruin_vault_near", "A chill runs down your spine. Something old lies sealed beneath these ruins, and it should perhaps stay that way.")));
                }
            }
            if !vault.breached(w) {
                return;
            }
            vault.opened = true;
            self.changed = true;
            for (guard, count, o) in GUARDS {
                w.spawn_event_mobs(guard, add(vault.at, o), count, MobDisposition::Hostile);
            }
            self.notes.extend(near(WATCH_RANGE).map(|&(p, _)| (p, line!("message.foundry_settlements.ruin_vault_opened", "The sealed vault is breached, and its guards stir. Stasis caskets still hum in the dark."))));
        }
        let seed = w.world_seed();
        for spot in vault.caskets.clone() {
            if w.block(spot) == BlockView::Unloaded || w.block_id(spot).as_deref() == Some(CASKET) {
                continue;
            }
            vault.caskets.retain(|&p| p != spot);
            self.changed = true;
            let lid = add(spot, [0, 1, 0]);
            if w.block_id(lid).as_deref() == Some(CASKET_LID) {
                w.event_set_block(lid, "minecraft:air");
            }
            let opener = near(WATCH_RANGE).min_by_key(|(_, p)| (0..3).map(|i| (p[i] - spot[i]).abs()).sum::<i32>()).map(|&(p, _)| p);
            if let Some(player) = opener {
                self.notes.push((player, wake(camps, w, spot, player, Sleeper::rolled(hash(seed, spot)))));
            }
        }
    }
}

/// Wakes the sleeper of the casket at `spot`, opened by `player`.
fn wake(camps: &mut [Camp], w: &mut dyn World, spot: Pos, player: u128, who: Sleeper) -> Line {
    let home = camps.iter_mut().find(|c| c.permissions.residents(c.owner).contains(&player));
    match (who, home) {
        (Sleeper::Hostile, _) => {
            w.spawn_event_mobs(HOSTILE_SLEEPER, spot, 1, MobDisposition::Hostile);
            line!("message.foundry_settlements.casket_hostile", "The casket opens and its sleeper wakes in a rage!")
        }
        (Sleeper::Friendly, Some(camp)) => {
            camp.trade.events.sleepers += 1;
            line!("message.foundry_settlements.casket_friendly", "The sleeper wakes, thanks you and sets out for %s, hoping to join.", camp.name.clone())
        }
        // A friend with no settlement to go to thanks its rescuer like a stranger.
        (Sleeper::Friendly | Sleeper::Neutral, _) => {
            w.spawn_event_items(spot, None, Some(GIFT), 20 + (hash(1, spot) % 41) as u32, false);
            line!("message.foundry_settlements.casket_neutral", "The sleeper wakes, presses some silver into your hands and walks off into the wild.")
        }
    }
}
