//! EV22/EV23 (#455, #456) and HAZARDS2 (#924): a relic crashes in the claim. A Dread Spire drones ever louder, a
//! Blight Hulk withers an ever wider ring. Damage or a player close by wakes its guards; breaking its core ends it.

use super::camp::{Camp, standable};
use super::claims::Claim;
use super::event_structures as es;
use super::event_registry::MobDisposition;
use super::events::EventMarker;
use super::recreation::roll;
use super::traders::DAY;
use super::{BlockView, Pos, World, thoughts};
use crate::line;
use serde::{Deserialize, Serialize};

pub const MIN_DISTANCE: u32 = 16;
pub const MAX_DISTANCE: u32 = 48;
pub const MARKER_ID: &str = "event-war_machine";
pub const GUARD: &str = "minecraft:vindicator";
pub const GUARDS: u32 = 3;
pub const AURA_RADIUS: i32 = 100;
/// A player this close to a sleeping relic wakes it.
pub const WAKE_RANGE: f64 = 6.0;
/// The mood of a drone by how many [`TIER_TICKS`] it has gone on.
pub const DREAD_MOODS: [i32; 4] = [-5, -10, -16, -24];
pub const TIER_TICKS: u64 = DAY / 2;
/// The withered ring around a fresh hulk, and how long it takes to reach [`AURA_RADIUS`].
pub const BLIGHT_START: i32 = 16;
pub const BLIGHT_TICKS: u64 = 2 * DAY;
/// In-circle columns a withering wreck reads per event pass, and the most plants it takes in one.
pub const WITHER_COLUMNS: u32 = 128;
pub const WITHER_WRITES: u32 = 48;
const WITHER_DOWN: i32 = 16;
const WITHER_UP: i32 = 24;
const PLANTS: [&str; 46] = [
    "allium", "attached_melon_stem", "attached_pumpkin_stem", "azalea", "azure_bluet", "bamboo", "bamboo_sapling", "blue_orchid",
    "brown_mushroom", "bush", "cactus", "cactus_flower", "cave_vines", "cave_vines_plant", "cocoa", "cornflower", "dandelion", "fern",
    "firefly_bush", "flowering_azalea", "large_fern", "lilac", "lily_of_the_valley", "lily_pad", "mangrove_propagule", "melon_stem",
    "nether_wart", "oxeye_daisy", "peony", "pink_petals", "pitcher_crop", "pitcher_plant", "poppy", "pumpkin_stem", "red_mushroom",
    "rose_bush", "short_dry_grass", "short_grass", "sugar_cane", "sunflower", "sweet_berry_bush", "tall_dry_grass", "tall_grass",
    "torchflower", "vine", "wildflowers",
];
/// Ticks between tries while some guards still have nowhere to stand.
pub const GUARD_RETRY: u64 = 200;
const GUARD_SEARCH: i32 = 4;
/// Offsets from the low corner and the block placed there, the core first. The first wrecks, still in old saves.
pub const WRECK: [(Pos, &str); 8] = [
    ([1, 0, 1], "minecraft:blast_furnace"),
    ([0, 0, 1], "minecraft:weathered_cut_copper"),
    ([2, 0, 1], "minecraft:weathered_cut_copper"),
    ([1, 0, 0], "minecraft:exposed_cut_copper"),
    ([1, 0, 2], "minecraft:exposed_cut_copper"),
    ([1, 1, 1], "minecraft:waxed_oxidized_cut_copper"),
    ([0, 1, 1], "minecraft:iron_bars"),
    ([2, 1, 1], "minecraft:iron_bars"),
];
/// A leaning-tower hull: waxed copper, so weather never passes for damage.
pub const SPIRE: [(Pos, &str); 17] = [
    ([1, 0, 1], "minecraft:amethyst_block"),
    ([0, 0, 0], "minecraft:polished_deepslate"),
    ([2, 0, 0], "minecraft:polished_deepslate"),
    ([0, 0, 2], "minecraft:polished_deepslate"),
    ([2, 0, 2], "minecraft:polished_deepslate"),
    ([0, 0, 1], "minecraft:waxed_oxidized_cut_copper"),
    ([2, 0, 1], "minecraft:waxed_oxidized_cut_copper"),
    ([1, 0, 0], "minecraft:waxed_oxidized_cut_copper"),
    ([1, 0, 2], "minecraft:waxed_oxidized_cut_copper"),
    ([1, 1, 1], "minecraft:polished_deepslate"),
    ([0, 1, 1], "minecraft:waxed_weathered_cut_copper"),
    ([2, 1, 1], "minecraft:waxed_weathered_cut_copper"),
    ([1, 1, 0], "minecraft:waxed_weathered_cut_copper"),
    ([1, 1, 2], "minecraft:waxed_weathered_cut_copper"),
    ([1, 2, 1], "minecraft:waxed_oxidized_cut_copper"),
    ([1, 3, 1], "minecraft:waxed_weathered_cut_copper"),
    ([1, 4, 1], "minecraft:end_rod"),
];
pub const HULK: [(Pos, &str); 19] = [
    ([2, 0, 2], "minecraft:blast_furnace"),
    ([1, 0, 1], "minecraft:waxed_exposed_cut_copper"),
    ([2, 0, 1], "minecraft:waxed_exposed_cut_copper"),
    ([3, 0, 1], "minecraft:waxed_exposed_cut_copper"),
    ([1, 0, 2], "minecraft:waxed_exposed_cut_copper"),
    ([3, 0, 2], "minecraft:waxed_exposed_cut_copper"),
    ([1, 0, 3], "minecraft:waxed_exposed_cut_copper"),
    ([2, 0, 3], "minecraft:waxed_exposed_cut_copper"),
    ([3, 0, 3], "minecraft:waxed_exposed_cut_copper"),
    ([0, 0, 2], "minecraft:waxed_oxidized_cut_copper"),
    ([4, 0, 2], "minecraft:waxed_oxidized_cut_copper"),
    ([2, 0, 0], "minecraft:waxed_oxidized_cut_copper"),
    ([2, 0, 4], "minecraft:waxed_oxidized_cut_copper"),
    ([2, 1, 2], "minecraft:waxed_weathered_cut_copper"),
    ([1, 1, 2], "minecraft:waxed_weathered_cut_copper"),
    ([3, 1, 2], "minecraft:waxed_weathered_cut_copper"),
    ([2, 1, 1], "minecraft:waxed_weathered_cut_copper"),
    ([2, 1, 3], "minecraft:waxed_weathered_cut_copper"),
    ([2, 2, 2], "minecraft:verdant_froglight"),
];
pub const RARE_PARTS: [(&str, u32); 2] = [
    ("foundry_settlements:plasteel", 4),
    ("foundry_settlements:steel", 12),
];
/// One of these comes out of every core.
pub const ADVANCED_PARTS: [&str; 3] = [
    "foundry_settlements:advanced_bionic_arm",
    "foundry_settlements:advanced_bionic_eye",
    "foundry_settlements:advanced_bionic_leg",
];

/// What the relic is built like.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Hull {
    /// Wrecks saved before there were two kinds.
    #[default]
    Wreck,
    Spire,
    Hulk,
}

impl Hull {
    pub fn parts(self) -> &'static [(Pos, &'static str)] {
        match self {
            Hull::Wreck => &WRECK,
            Hull::Spire => &SPIRE,
            Hull::Hulk => &HULK,
        }
    }

    pub fn size(self) -> Pos {
        match self {
            Hull::Wreck => [3, 2, 3],
            Hull::Spire => [3, 5, 3],
            Hull::Hulk => [5, 3, 5],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    Dormant,
    Awake,
}

/// The bad effect a standing wreck sends out, chosen when it falls.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Affliction {
    #[default]
    Dread,
    Wither,
}

/// A land plant: a crop, sapling, flower, grass, bush, cane or mushroom. Leaves and logs are not.
pub fn is_plant(id: &str) -> bool {
    if super::crops::def(id).is_some() {
        return true;
    }
    let name = id.rsplit(':').next().unwrap_or(id);
    !name.starts_with("potted_") && (name.ends_with("_sapling") || name.ends_with("_tulip") || PLANTS.contains(&name))
}

/// The `i`th column of the square spiral around a wreck, nearest rings first.
pub fn sweep_offset(i: u32) -> (i32, i32) {
    if i == 0 {
        return (0, 0);
    }
    let ring = (i.isqrt() + 1) / 2;
    let along = i - (2 * ring - 1) * (2 * ring - 1);
    let (side, t, k) = (along / (2 * ring), (along % (2 * ring)) as i32, ring as i32);
    match side {
        0 => (-k + t, -k),
        1 => (k, -k + t),
        2 => (k - t, k),
        _ => (-k, k - t),
    }
}

/// Columns in the square that holds a circle of `radius`.
pub const fn sweep_cells(radius: i32) -> u32 {
    (2 * radius as u32 + 1) * (2 * radius as u32 + 1)
}

/// A destroyed wreck is dropped from the save, so it has no phase.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WarMachine {
    pub at: Pos,
    pub phase: Phase,
    #[serde(default)]
    pub hull: Hull,
    /// When it came down; 0 in saves from before it grew stronger with time.
    #[serde(default)]
    pub landed: u64,
    /// How many times the drone has grown louder.
    #[serde(default)]
    pub tier: u8,
    /// Indices into the hull's parts not yet seen broken.
    pub intact: Vec<usize>,
    /// Guards the woken wreck still has to send.
    #[serde(default)]
    pub guards_left: u32,
    #[serde(default)]
    pub guards_retry_at: u64,
    /// Wrecks saved before there was a choice sap mood.
    #[serde(default)]
    pub affliction: Affliction,
    /// Where the withering sweep reads next.
    #[serde(default)]
    pub sweep: u32,
}

impl WarMachine {
    pub fn part_pos(&self, part: usize) -> Pos {
        let (o, _) = self.hull.parts()[part];
        [self.at[0] + o[0], self.at[1] + o[1], self.at[2] + o[2]]
    }

    pub fn centre(&self) -> Pos {
        self.part_pos(0)
    }

    fn age(&self, now: u64) -> u64 {
        now.saturating_sub(self.landed)
    }

    pub fn tier_at(&self, now: u64) -> u8 {
        (self.age(now) / TIER_TICKS).min(DREAD_MOODS.len() as u64 - 1) as u8
    }

    /// How far plants wither around it by now.
    pub fn blight_radius(&self, now: u64) -> i32 {
        BLIGHT_START + ((AURA_RADIUS - BLIGHT_START) as u64 * self.age(now).min(BLIGHT_TICKS) / BLIGHT_TICKS) as i32
    }
}

impl Camp {
    pub(super) fn land_war_machine(
        &mut self,
        w: &mut dyn World,
        now: u64,
        at: Option<Pos>,
        seed: u64,
    ) -> bool {
        if self.trade.events.war_machine.is_some() {
            return false;
        }
        let center = at.unwrap_or_else(|| self.hall.unwrap_or(self.center));
        let protected = es::protected_boxes(self);
        let affliction = if roll(seed ^ 0x817E) % 2 == 0 { Affliction::Dread } else { Affliction::Wither };
        let hull = match affliction {
            Affliction::Dread => Hull::Spire,
            Affliction::Wither => Hull::Hulk,
        };
        let size = hull.size();
        for n in 0..es::ATTEMPTS {
            let col = es::candidate(center, MIN_DISTANCE, MAX_DISTANCE, seed, n);
            let Some(spot) = super::traders::ground(w, col[0], col[2], center[1]) else {
                continue;
            };
            if !es::in_claim(self, spot, size)
                || !es::safe_volume(
                    spot,
                    size,
                    center,
                    MAX_DISTANCE as i32 + size[0],
                    &protected,
                    |_| true,
                )
                || !w.event_volume_empty(spot, size)
            {
                continue;
            }
            let machine = WarMachine {
                at: spot,
                phase: Phase::Dormant,
                hull,
                landed: now,
                tier: 0,
                intact: (0..hull.parts().len()).collect(),
                guards_left: 0,
                guards_retry_at: 0,
                affliction,
                sweep: 0,
            };
            for (i, (_, id)) in hull.parts().iter().enumerate() {
                if !w.event_set_block(machine.part_pos(i), id) {
                    for j in 0..i {
                        w.event_set_block(machine.part_pos(j), "minecraft:air");
                    }
                    return false;
                }
            }
            self.rt.jail.notes.push(match affliction {
                Affliction::Dread => line!(
                    "message.foundry_settlements.dread_spire_landed",
                    "The crash left a Dread Spire: its drone saps the mood of everyone around it, and grows louder every half day."
                ),
                Affliction::Wither => line!(
                    "message.foundry_settlements.blight_hulk_landed",
                    "The crash left a Blight Hulk: plants around it wither, in a ring that widens for two days."
                ),
            });
            self.trade.events.war_machine = Some(machine);
            self.mark_war_machine(now);
            return true;
        }
        false
    }

    fn mark_war_machine(&mut self, now: u64) {
        let Some(machine) = self.trade.events.war_machine.as_ref() else {
            return;
        };
        let pos = machine.centre();
        let (label_key, label_fallback) = match machine.affliction {
            Affliction::Dread => ("marker.foundry_settlements.dread_spire", "Crashed Dread Spire"),
            Affliction::Wither => ("marker.foundry_settlements.blight_hulk", "Crashed Blight Hulk"),
        };
        self.trade.events.markers.retain(|m| m.id != MARKER_ID);
        self.trade.events.markers.push(EventMarker {
            id: MARKER_ID.to_owned(),
            pos,
            dimension: "minecraft:overworld".to_owned(),
            label_key: label_key.to_owned(),
            label_fallback: label_fallback.to_owned(),
            colour: 0x7F8C8D,
            expires_at: now.saturating_add(DAY),
        });
    }

    pub(super) fn war_machine_step(&mut self, w: &mut dyn World, now: u64) {
        let Some(machine) = self.trade.events.war_machine.as_mut() else {
            return;
        };
        if machine.landed == 0 {
            machine.landed = now;
        }
        let (at, parts) = (machine.at, machine.hull.parts());
        machine.intact.retain(|&i| {
            let Some(&(o, id)) = parts.get(i) else {
                return false;
            };
            let p = [at[0] + o[0], at[1] + o[1], at[2] + o[2]];
            w.block(p) == BlockView::Unloaded || w.block_id(p).as_deref() == Some(id)
        });
        let destroyed = !machine.intact.contains(&0);
        let hurt = machine.intact.len() < parts.len();
        if machine.phase == Phase::Dormant && (hurt || w.player_near(machine.centre(), WAKE_RANGE)) {
            machine.phase = Phase::Awake;
            machine.guards_left = GUARDS;
            if !destroyed {
                self.rt.jail.notes.push(line!(
                    "message.foundry_settlements.war_machine_woke",
                    "The relic's guards have woken! Break through its hull and smash the core to silence it."
                ));
            }
        }
        let louder = !destroyed && machine.affliction == Affliction::Dread && machine.tier_at(now) > machine.tier;
        if louder {
            machine.tier = machine.tier_at(now);
            self.rt.jail.notes.push(line!("message.foundry_settlements.dread_spire_louder", "The Dread Spire's drone has grown louder."));
        }
        let (centre, affliction, tier, radius) = (machine.centre(), machine.affliction, machine.tier, machine.blight_radius(now));
        self.send_war_machine_guards(w, now);
        if !destroyed {
            self.mark_war_machine(now);
            match affliction {
                Affliction::Dread => self.war_machine_aura(w, centre, DREAD_MOODS[usize::from(tier).min(DREAD_MOODS.len() - 1)], now),
                Affliction::Wither => self.war_machine_wither(w, centre, radius),
            }
            return;
        }
        // Without its core the rest of the hull falls apart.
        if let Some(wreck) = self.trade.events.war_machine.take() {
            for &i in &wreck.intact {
                w.event_set_block(wreck.part_pos(i), "minecraft:air");
            }
        }
        self.trade.events.markers.retain(|m| m.id != MARKER_ID);
        let advanced = ADVANCED_PARTS[(roll(self.seed() ^ now ^ 0xAD7A) % ADVANCED_PARTS.len() as u64) as usize];
        w.spawn_event_items(centre, None, Some(advanced), 1, false);
        for (item, count) in RARE_PARTS {
            w.spawn_event_items(centre, None, Some(item), count, false);
        }
        self.rt.jail.notes.push(line!(
            "message.foundry_settlements.war_machine_destroyed",
            "The core is smashed and the relic falls silent. Rare parts lie in its wreckage."
        ));
    }

    fn send_war_machine_guards(&mut self, w: &mut dyn World, now: u64) {
        let Some(machine) = self.trade.events.war_machine.as_mut() else {
            return;
        };
        if machine.guards_left == 0 || now < machine.guards_retry_at {
            return;
        }
        for spot in guard_spots(&*w, machine.at, machine.hull.size(), machine.guards_left as usize) {
            let came = w.spawn_event_mobs(GUARD, spot, 1, MobDisposition::Hostile);
            machine.guards_left = machine.guards_left.saturating_sub(came);
        }
        machine.guards_retry_at = now.saturating_add(GUARD_RETRY);
    }

    fn war_machine_wither(&mut self, w: &mut dyn World, centre: Pos, radius: i32) {
        let heart = Claim::of(self).heart();
        let Some(machine) = self.trade.events.war_machine.as_mut() else {
            return;
        };
        let (mut columns, mut writes) = (0, 0);
        let cells = sweep_cells(radius);
        for _ in 0..cells {
            if columns == WITHER_COLUMNS {
                return;
            }
            let (dx, dz) = sweep_offset(machine.sweep % cells);
            if dx * dx + dz * dz <= radius * radius {
                // Top down, so a stalk goes before what holds it up.
                for dy in (-WITHER_DOWN..=WITHER_UP).rev() {
                    let p = [centre[0] + dx, centre[1] + dy, centre[2] + dz];
                    if !w.block_id(p).is_some_and(|id| is_plant(&id)) || w.foreign_claim(p, heart) {
                        continue;
                    }
                    // Out of writes mid-column: the next pass reads it again.
                    if writes == WITHER_WRITES {
                        return;
                    }
                    w.event_set_block(p, "minecraft:air");
                    writes += 1;
                }
                columns += 1;
            }
            machine.sweep = (machine.sweep + 1) % cells;
        }
    }

    fn war_machine_aura(&mut self, w: &dyn World, centre: Pos, mood: i32, now: u64) {
        let range = f64::from(AURA_RADIUS);
        let heart = Claim::of(self).heart();
        for c in self.colonists.iter_mut().filter(|c| c.prisoner.is_none()) {
            let near = w.colonist_pos(c.id).is_some_and(|p| {
                let (dx, dz) = (p[0] - f64::from(centre[0]), p[2] - f64::from(centre[2]));
                dx * dx + dz * dz <= range * range && !w.foreign_claim(p.map(|v| v.floor() as i32), heart)
            });
            if near {
                c.thoughts.add_def(&thoughts::WAR_MACHINE_DREAD, mood, now, &c.traits, None);
            }
        }
    }
}

/// Up to `want` places to stand in the rings around a wreck of `size`, one to a column.
fn guard_spots(w: &dyn World, at: Pos, size: Pos, want: usize) -> Vec<Pos> {
    let mut spots = Vec::new();
    for ring in 1..=GUARD_SEARCH {
        let (x_end, z_end) = (size[0] - 1 + ring, size[2] - 1 + ring);
        for dx in -ring..=x_end {
            for dz in -ring..=z_end {
                if spots.len() == want {
                    return spots;
                }
                if dx != -ring && dx != x_end && dz != -ring && dz != z_end {
                    continue;
                }
                spots.extend(
                    [0, -1, 1, -2, 2]
                        .into_iter()
                        .map(|dy| [at[0] + dx, at[1] + dy, at[2] + dz])
                        .find(|&p| standable(w, p)),
                );
            }
        }
    }
    spots
}
