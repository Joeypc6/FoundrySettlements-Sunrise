//! The camp against a mock world: colonists walk one block a tick toward their target, containers and
//! cargo are counts, placement and harvest follow the obvious rules.

use super::blueprint::{self, Blueprint};
use super::camp::*;
use super::jobs::{self, JobKey};
use super::*;
use std::collections::HashMap;

#[test]
fn shipped_native_bindings_preserve_vanilla_melee_ranking() {
    let json = include_str!("../../data/foundry_settlements/foundry_weapon_bindings/vanilla.json");
    let rows: Vec<serde_json::Value> = serde_json::from_str(json).unwrap();
    let mut world = Mock::default();
    let mut profiles = weapon_profiles::Registry::default();
    for (name, json) in [
        ("vanilla_melee_cut", include_str!("../../data/foundry_settlements/foundry_weapons/vanilla_melee_cut.json")),
        ("vanilla_melee_stab", include_str!("../../data/foundry_settlements/foundry_weapons/vanilla_melee_stab.json")),
        ("vanilla_melee_blunt", include_str!("../../data/foundry_settlements/foundry_weapons/vanilla_melee_blunt.json")),
        ("vanilla_ranged_stab", include_str!("../../data/foundry_settlements/foundry_weapons/vanilla_ranged_stab.json")),
    ] {
        profiles.insert_json(&format!("foundry_settlements:{name}"), json, |_| true).unwrap();
    }
    for row in &rows {
        assert!(profiles.for_item(row["item"].as_str().unwrap()).is_none());
    }
    let ranks = |world: &Mock| rows.iter().map(|row| camp::melee_rank(world, row["item"].as_str().unwrap())).collect::<Vec<_>>();
    let before = ranks(&world);
    profiles.insert_bindings_json(json).unwrap();
    // Composes the registry and core mock; engine resolver coverage is in weapon_profiles tests.
    for row in &rows {
        let item = row["item"].as_str().unwrap();
        assert!(profiles.raw_profile_for_item(item).is_some(), "{item}");
        if profiles.for_item(item).is_some() {
            world.melee_ranks.insert(item.to_owned(), 99);
        }
    }
    let after = ranks(&world);
    assert_eq!(before, after);
    for row in &rows {
        let item = row["item"].as_str().unwrap();
        assert!(profiles.for_item(item).is_none(), "{item}");
    }
    for (item, expected) in [("minecraft:wooden_sword", Some(1)), ("minecraft:iron_axe", Some(4)), ("minecraft:netherite_sword", Some(7)), ("minecraft:iron_pickaxe", None), ("minecraft:iron_spear", Some(4)), ("minecraft:bow", None), ("minecraft:trident", None), ("minecraft:mace", None)] {
        assert_eq!(camp::melee_rank(&world, item), expected, "{item}");
    }
    let ordered = |ranks: &[Option<u32>]| {
        let mut ranked: Vec<_> = rows.iter().zip(ranks).filter_map(|(row, rank)| rank.map(|rank| (rank, row["item"].as_str().unwrap()))).collect();
        ranked.sort_unstable();
        ranked.into_iter().map(|(_, item)| item.to_owned()).collect::<Vec<_>>()
    };
    assert_eq!(ordered(&before), ordered(&after));
}

#[derive(Default)]
struct Mock {
    /// DEF: what stands about, and the cells no sight passes through.
    bodies: Vec<defences::Body>,
    opaque: Vec<Pos>,
    /// Whether `event_set_block` writes to `blocks`.
    sets_blocks: bool,
    /// How often a save was asked for.
    persisted: u32,
    /// How often a block was read, and what was put one item to a slot.
    block_reads: std::cell::Cell<u64>,
    clock_reads: std::cell::Cell<u64>,
    apart: Vec<(String, u32)>,
    /// Pack machines with their own slot and automation rules; `containers` mirrors what they hold.
    machines: HashMap<Pos, craft_pack_tests::PackMachine>,
    registry: Option<std::sync::Arc<recipes::RecipeRegistry>>,
    block_states: HashMap<Pos, Option<String>>,
    furnace_slots: HashMap<Pos, furnace_orders::FurnaceSlots>,
    /// #706: what was put into named machine slots.
    slot_puts: Vec<(String, Vec<u32>)>,
    /// #706: machines that keep what they hold slot by slot; no face gives it up, a listed slot does.
    slotted: HashMap<Pos, std::collections::BTreeMap<u32, (String, u32)>>,
    /// #706: the server's machine rows where they differ from the recipe snapshot's.
    rows: Option<std::sync::Arc<recipes::machines::Machines>>,
    /// A `find_blocks` filter runs: it may not ask the world for more.
    searching: std::cell::Cell<bool>,
    block_searches: std::cell::Cell<u32>,
    /// #706: fuels a mod adds, with their burn times.
    burns: HashMap<String, u32>,
    /// #706: the food lying on each campfire.
    campfires: HashMap<Pos, Vec<String>>,
    traversal: HashMap<ColonistId, pathing::Traversal>,
    careful: HashMap<ColonistId, bool>,
    held: std::collections::HashSet<ColonistId>,
    totem_events: Vec<ColonistId>,
    /// What a test fixes for a colonist, whatever its body says.
    pinned_traversal: HashMap<ColonistId, pathing::Traversal>,
    allow_restore: bool,
    /// #670: no walking path leads to a cell below this height.
    walk_below: Option<i32>,
    /// #522: (item, block) pairs the game's tool rules answer for.
    tool_rules: HashMap<(String, String), bool>,
    /// Mining speed a stack states for any block, as the game answers for its tool component.
    tool_speeds: HashMap<String, f32>,
    /// #515: air cells with no open sky above them.
    roofed: std::collections::HashSet<Pos>,
    melee_ranks: HashMap<String, u32>,
    /// Item tags the test sets, as `(item, tag)`.
    tagged: std::collections::HashSet<(String, String)>,
    /// Block tags the test sets, as `(block, tag)`.
    block_tags: std::collections::HashSet<(String, String)>,
    material_rows: std::sync::Arc<materials::MaterialData>,
    /// #710: uses left on each stored stack that wears out.
    uses: HashMap<(Pos, String), Vec<u32>>,
    sculpture_crafted: Vec<String>,
    sculpture_placed_materials: Vec<String>,
    sculpture_place_attempts: Vec<String>,
    sculpture_cargo: HashMap<(ColonistId, String, String), u32>,
    refuse_sculpture_place: bool,
    melee_recipes: Vec<Recipe>,
    making: Vec<craft_permission::Candidate>,
    /// Items that leave something behind in crafting, and how often a container was read.
    leaving: Vec<String>,
    container_reads: std::cell::Cell<u32>,
    patterns: HashMap<String, Option<String>>,
    registered_recipes: HashMap<(String, String), Recipe>,
    /// Cells whose place sound the builder played.
    sounds: Vec<Pos>,
    /// Arrows loosed: who, and with what velocity.
    shots: Vec<(ColonistId, Vec3)>,
    shot_meta: Vec<(String, String)>,
    crossbow_loaded: std::collections::BTreeSet<ColonistId>,
    quick_charge: u32,
    /// Every crossbow shot is refused and the crossbow stays loaded.
    crossbow_refuses: bool,
    crossbow_tries: u32,
    /// Tells the crossbow in hand from another one.
    crossbow_stamp: u64,
    /// Shots are accepted and resolved later, as the server-tick-end queue does.
    crossbow_queues: bool,
    missing_ranged_identity: bool,
    ranged_identity_offset: u128,
    ranged_profiles: HashMap<String, weapon_profiles::Profile>,
    /// Items bound to a bow row, strongest first.
    bow_rows: Vec<String>,
    /// Villagers and wandering traders nearby; a trade counts a use.
    merchants: Vec<super::village_trade::Merchant>,
    stowed_ranged: HashMap<ColonistId, String>,
    refuse_ranged_switch: bool,
    time: u64,
    day_time: Option<u64>,
    night: bool,
    blocks: HashMap<Pos, BlockView>,
    containers: HashMap<Pos, Counts>,
    storage_pairs: HashMap<Pos, Vec<Pos>>,
    foreign_storage: Vec<Pos>,
    /// #489: powered terminals, the network's items, how many more it takes, and how often it was listed.
    net_up: std::collections::BTreeSet<Pos>,
    net_items: Counts,
    net_room: Option<u32>,
    net_reads: u32,
    pos: HashMap<ColonistId, Vec3>,
    /// Loaded pack animals, and the chunks force-loaded.
    animals_at: HashMap<u128, Vec3>,
    terrain: Option<crate::core::caravan::Terrain>,
    bags: std::collections::BTreeSet<u128>,
    held_chunks: std::collections::BTreeSet<[i32; 2]>,
    /// Colonist entities by uuid, the entities the game keeps out of the world, and chunks that need holding.
    uuid_ids: HashMap<u128, ColonistId>,
    stowed_entities: std::collections::BTreeSet<u128>,
    unloaded_chunks: std::collections::BTreeSet<[i32; 2]>,
    horse_escape_approaches: HashMap<ColonistId, crate::engine::horse_nav::EscapeApproachFixture>,
    horse_escape_queries: std::cell::RefCell<Vec<(ColonistId, Pos)>>,
    target: HashMap<ColonistId, Pos>,
    cargo: HashMap<ColonistId, Counts>,
    refuse_cargo_replacement: bool,
    /// Colonists that can't move (no path).
    frozen: Vec<ColonistId>,
    /// The reach checks read the blocks (#674); off, they stand aside.
    walk_grid: bool,
    walk_shapes: HashMap<Pos, pathing::Cell>,
    asleep: HashMap<ColonistId, Pos>,
    eaten: u32,
    effects: Vec<(String, i32, i32)>,
    stew: Vec<(String, i32)>,
    equipment: HashMap<ColonistId, std::collections::BTreeMap<Slot, String>>,
    /// #529: where colonists look, shield calls and offhand wear.
    yaw: Option<f32>,
    shield_lowered: Vec<ColonistId>,
    shield_wear: Vec<i32>,
    /// The text of each gravestone laid.
    inscribed: Vec<(String, u64)>,
    /// Tainted armour: worn slots, and counts in containers and cargo.
    tainted_slots: std::collections::BTreeSet<(ColonistId, Slot)>,
    tainted_stored: HashMap<(Pos, String), u32>,
    tainted_held: HashMap<(ColonistId, String), u32>,
    /// Stacks with component changes (patterned or named banners), counted within the container and cargo counts.
    patterned_stored: HashMap<(Pos, String), u32>,
    patterned_held: HashMap<(ColonistId, String), u32>,
    worn: HashMap<(Pos, String), u32>,
    health: HashMap<ColonistId, (f32, f32)>,
    creatures: Vec<Creature>,
    raiders_come: bool,
    guests: HashMap<u128, Vec3>,
    hp: HashMap<u64, u32>,
    fed: Vec<u64>,
    /// Blocks broken, in order.
    broken: Vec<Pos>,
    loose: Vec<Loose>,
    /// Stacks that did not fit a colonist's cargo.
    overflow: HashMap<ColonistId, Vec<(String, Option<Vec<u8>>)>>,
    /// `items` answers only what lies within the asked radius.
    ranged_loose: bool,
    /// A pickup finds no room in the colonist's cargo.
    pickup_full: bool,
    /// The world takes no item entity.
    spill_refused: bool,
    /// The biome of every block; None leaves it unknown.
    biome: Option<&'static str>,
    /// Items that stack below 64.
    stack_sizes: HashMap<String, u32>,
    installed: Vec<String>,
    /// Recreation: block-state properties, the weather, whether the sky is open, items thrown.
    props: HashMap<(Pos, String), String>,
    weather: recreation::Weather,
    sky: bool,
    thrown: Vec<String>,
    /// Fish caught.
    caught: Vec<String>,
    water_life: super::mobs::water::WaterCounts,
    /// F57: the luck of each cast, the loot the mock gives (cycled), tools worn out.
    luck: Vec<f32>,
    loot: Vec<(&'static str, u32)>,
    worn_out: Vec<String>,
    /// Damage on each colonist's tool stack (kept across ticks, as the item keeps it).
    tool_damage: HashMap<(ColonistId, String), i32>,
    max_wear: i32,
    /// B-corpses: what was dropped off bodies as (item, tainted, where), gravestones laid, gear forgotten.
    dropped_gear: Vec<(String, bool, Pos)>,
    /// The stacks still kept under a body's key, and the items the world refuses to drop.
    corpse_cargo: HashMap<u128, Vec<String>>,
    refused_drops: std::collections::BTreeSet<String>,
    /// A host transaction is open, as during the camp step in the game: nothing can be dropped.
    busy: bool,
    gravestones: Vec<(Pos, u8)>,
    /// Game light by cell (unset: unknown) and the revival bursts shown.
    light: HashMap<Pos, u8>,
    bursts: Vec<Pos>,
    /// MB1: where the leader is, peaceful difficulty, blows between colonists and on the leader,
    /// fires lit, colonists dismissed.
    leader: Option<Vec3>,
    peaceful: bool,
    /// VILLAGES-V5: the world difficulty (0 to 3) the infection roll reads; unset follows `peaceful` (else normal).
    difficulty: Option<u8>,
    /// RAIDS: the players online.
    online: Vec<u128>,
    // KIDNAP (begin)
    seed: u64,
    // KIDNAP (end)
    /// RAIDS R2: the raid runtime's side of the world.
    raid: RaidMock,
    /// GEAR: device components by item, what was shown, rockets that went off, foes of raiders and of the frenzied.
    gear_data: HashMap<String, (garments::Quality, u32)>,
    gear_fx: Vec<(utility_gear::GearFx, Vec3)>,
    blasts: Vec<utility_gear::Blast>,
    foes: HashMap<u128, (Vec3, utility_gear::Struck)>,
    bystanders: Vec<(u128, Vec3)>,
    turned: HashMap<u128, Option<u128>>,
    /// EV15: who stands in the world, and what was done to them.
    living: Vec<(u128, Vec3)>,
    crushed: Vec<(u128, f32)>,
    struck: Vec<(ColonistId, ColonistId, f32)>,
    player_hits: Vec<f32>,
    player: Option<Vec3>,
    /// #464: where a player stands to watch a battle site.
    watcher: Option<Pos>,
    fires: Vec<Pos>,
    dismissed: Vec<ColonistId>,
    /// PvP: whether cells accept a captive (the trait default refuses).
    jail_open: bool,
    /// BP1: blows queued for `drain_hits`, armour worn, health and walk speed set, colonists killed.
    hits: HashMap<ColonistId, Vec<Hit>>,
    armour: Option<crate::core::body_armour::Armour>,
    armour_wear: Vec<(ColonistId, crate::core::body::Kind, f32)>,
    set_hp: Vec<(ColonistId, f32)>,
    speeds: HashMap<ColonistId, f32>,
    health_bonus: HashMap<ColonistId, f32>,
    killed: Vec<(ColonistId, String)>,
    /// BP2: the part components of stacks in containers, and the data of the part stacks colonists carry.
    part_stacks: HashMap<Pos, Vec<part_items::StackPart>>,
    cargo_part_data: HashMap<(ColonistId, String), part_items::PartData>,
    /// BP2: part items given with their data, in order.
    parts_given: Vec<(ColonistId, String, part_items::PartData)>,
    parts_spilled: Vec<(Pos, String, part_items::PartData)>,
    refuse_surgery_part: bool,
    /// C-downed-colonists: the engine has no death hook (the fallback health band), beds colonists were
    /// laid in, poses set, colonists moved while carried.
    no_protect: bool,
    laid: Vec<(ColonistId, Pos)>,
    poses: HashMap<ColonistId, u8>,
    placed: Vec<(ColonistId, Vec3)>,
    /// Colonists gaining ground along a path of their own, and where each one's path ends.
    along: Vec<ColonistId>,
    path_ends: HashMap<ColonistId, Vec3>,
    recovery_requests: std::collections::HashSet<ColonistId>,
    passengers: std::collections::HashSet<ColonistId>,
    repaths: Vec<(ColonistId, u64)>,
    /// Crawling: the last walk order's speed, and each colonist's (prone, crawling) body.
    walk_speeds: HashMap<ColonistId, f64>,
    sprinting: HashMap<ColonistId, bool>,
    bodies_down: HashMap<ColonistId, (bool, bool)>,
    /// KIDNAP K4: last child scale flag written per colonist.
    child_scales: HashMap<ColonistId, bool>,
    /// TS1: the climate every position has (None: unknown).
    climate: Option<temperature::Climate>,
    /// How far slept-through nights put the day clock ahead.
    slept: u64,
    /// AP-quality-stack: items given with a quality (non-Normal ones), and the per-quality stock the
    /// world reports instead of the plain counts when set.
    given_quality: Vec<(ColonistId, String, garments::Quality)>,
    stock_quality: Option<Vec<(String, garments::Quality, bool, u32)>>,
    /// TS2: the non-Normal stacks each container holds.
    container_q: HashMap<Pos, Vec<(String, u8, u32)>>,
    /// TS4: the placed-part ledger.
    part_book: Vec<part_spoil::PlacedPart>,
    /// Walkers keep to the ground (one step up or down, room for head) and go one block every `n` ticks;
    /// `None` (the default) lets them move straight through anything.
    grounded: Option<u64>,
    /// Builder stall: targets no path leads to, and containers that take no more items.
    unreachable: Vec<Pos>,
    full: Vec<Pos>,
    free_slots: HashMap<ColonistId, usize>,
    /// Colonists walk like villagers (see `walk_like_a_villager`) instead of straight through blocks.
    solid_walk: bool,
    /// `kill` fails for a colonist with no position, as the game does with no entity.
    kill_needs_entity: bool,
    /// The PC's walking: ticks per block (0: 4), and the ticks a new walk target takes to get going
    /// (the villager brain's path search), with when each target was set.
    pace: u64,
    path_delay: u64,
    since: HashMap<ColonistId, u64>,
    /// Land the crew may not build on, blocks set in their exact state (not clicked), and the
    /// placements announced (`entity_place`, rooms).
    protected: Vec<Pos>,
    direct: Vec<(Pos, String)>,
    announced: Vec<Pos>,
    /// FILTH-FL1: the thickness of filth cells (1 when unset) and the plants or water that read as air.
    thickness: HashMap<Pos, u8>,
    soft: std::collections::HashSet<Pos>,
    /// Water as the game shows it: a block with an id that reads as air.
    wet: std::collections::HashSet<Pos>,
}

impl Mock {
    /// Shows what a slotted machine holds as its container.
    fn mirror_slots(&mut self, p: Pos) {
        let mut counts = Counts::new();
        for (item, n) in self.slotted.get(&p).into_iter().flat_map(|held| held.values()) {
            add(&mut counts, item, *n);
        }
        self.containers.insert(p, counts);
    }

    fn set_slot(&mut self, p: Pos, slot: u32, item: &str, n: u32) {
        let held = self.slotted.entry(p).or_default();
        if n == 0 {
            held.remove(&slot);
        } else {
            held.insert(slot, (item.to_owned(), n));
        }
        self.mirror_slots(p);
    }

    fn in_slot(&self, p: Pos, slot: u32) -> (&str, u32) {
        self.slotted.get(&p).and_then(|held| held.get(&slot)).map_or(("", 0), |(item, n)| (item.as_str(), *n))
    }

    fn take_listed(&mut self, c: ColonistId, from: Pos, slots: &[u32], item: &str, n: u32) -> u32 {
        let mut got = 0;
        if let Some(held) = self.slotted.get_mut(&from) {
            for slot in slots {
                if let Some(lies) = held.get_mut(slot).filter(|lies| lies.0 == item) {
                    let take = lies.1.min(n - got);
                    lies.1 -= take;
                    got += take;
                }
            }
            held.retain(|_, lies| lies.1 > 0);
        }
        self.mirror_slots(from);
        if got > 0 {
            add(self.cargo.entry(c).or_default(), item, got);
        }
        got
    }
}

fn add(c: &mut Counts, item: &str, n: u32) {
    *c.entry(item.to_owned()).or_default() += n;
}

fn sub(c: &mut Counts, item: &str, n: u32) -> u32 {
    let have = c.get(item).copied().unwrap_or(0);
    let k = have.min(n);
    if have == k {
        c.remove(item);
    } else {
        c.insert(item.to_owned(), have - k);
    }
    k
}

/// RAIDS R2: raiders, boss bars and horns; `on` also lets blocks be read whole and written.
#[derive(Default)]
struct RaidMock {
    on: bool,
    next: u128,
    /// The loaded raiders: entity type and position.
    raiders: std::collections::BTreeMap<u128, (&'static str, Vec3)>,
    removed: Vec<u128>,
    glowing: std::collections::BTreeSet<u128>,
    bars: std::collections::BTreeMap<(Pos, u64), f32>,
    horns: Vec<String>,
    /// R4: health (20 of 20 when unset), who lies, died by `raider_kill`, walks, burdens, buffs and rules.
    health: std::collections::BTreeMap<u128, f32>,
    hits: std::collections::BTreeMap<u128, Vec<downed_fate::HitCtx>>,
    down: std::collections::BTreeSet<u128>,
    /// Raiders their own wounds keep from standing.
    body_down: std::collections::BTreeSet<u128>,
    killed: Vec<u128>,
    walks: std::collections::BTreeMap<u128, Pos>,
    carried: Vec<(u128, u128)>,
    dismounted: Vec<u128>,
    halts: Vec<(u128, bool)>,
    sped: std::collections::BTreeSet<u128>,
    rules: std::collections::BTreeMap<u128, (bool, f32)>,
    spilled: Vec<(Pos, String, u32)>,
    /// R6: captive carries, drops and returning colonists spawned.
    kidnapped_carried: Vec<(u128, ColonistId)>,
    kidnapped_dropped: Vec<ColonistId>,
    spawned_colonists: Vec<(u128, String, Vec3)>,
    // RAIDS-R4B
    offhand: std::collections::BTreeMap<u128, Option<String>>,
    one_handed: std::collections::BTreeSet<u128>,
    // KIDNAP K10
    turned_spawns: Vec<turned::TurnedSpawn>,
    /// Doors an attacker's walk was told to leave shut.
    left_shut: Vec<(u128, Pos)>,
    /// Blocks raiders tried to break.
    broken: Vec<Pos>,
}

impl World for Mock {
    fn stew_effects(&self, _c: ColonistId, _item: &str) -> Vec<(String, i32)> {
        self.stew.clone()
    }
    fn apply_effect(&mut self, _c: ColonistId, effect: &str, ticks: i32, amplifier: i32) {
        self.effects.push((effect.to_owned(), ticks, amplifier));
    }
    fn block_tagged(&self, block: &str, tag: &str) -> bool {
        let values: &[&str] = match tag {
            "minecraft:mineable/pickaxe" => &["stone", "obsidian", "diamond_ore", "iron_door", "ender_chest", "nether_brick_fence"],
            "minecraft:mineable/axe" => &["chest", "oak_fence", "oak_stairs", "melon"],
            "minecraft:mineable/hoe" => &["hay_block"],
            "minecraft:needs_diamond_tool" => &["obsidian"],
            "minecraft:needs_iron_tool" => &["diamond_ore"],
            "minecraft:wool" => &["red_wool"],
            "foundry_settlements:road" => &["dirt_path", "gravel"],
            _ => &[],
        };
        block.strip_prefix("minecraft:").is_some_and(|path| values.contains(&path))
    }
    fn tool_harvests(&self, item: &str, block: &str) -> Option<bool> {
        self.tool_rules.get(&(item.to_owned(), block.to_owned())).copied()
    }
    fn dig_env(&self, _c: ColonistId, pos: Pos, held: Option<&str>) -> Option<super::dig_time::DigEnv> {
        let mut env = super::dig_time::DigEnv::plain(self.hardness(pos)?);
        env.tool_speed = held.and_then(|h| self.tool_speeds.get(h).copied());
        env.harvests = held.and_then(|h| self.tool_harvests(h, self.block(pos).id()?));
        Some(env)
    }
    fn requires_correct_tool(&self, block: &str) -> bool {
        ["stone", "obsidian", "diamond_ore", "iron_door", "ender_chest", "nether_brick_fence", "cobweb", "modded_gizmo"].iter().any(|p| block.strip_prefix("minecraft:") == Some(p))
    }
    fn block_state(&self, p: Pos) -> Option<String> {
        self.block_states.get(&p).cloned().unwrap_or_else(|| self.block(p).id().map(str::to_owned))
    }
    fn hardness(&self, pos: Pos) -> Option<f32> {
        match self.block(pos).id()? {
            "minecraft:stone" => Some(1.5),
            "minecraft:obsidian" => Some(50.0),
            "minecraft:ender_chest" => Some(22.5),
            "minecraft:oak_wood" => Some(10.0),
            "minecraft:test_door" => Some(3.0),
            _ => None,
        }
    }
    fn ranged_target_uuid(&self, handle: u64) -> Option<u128> {
        (!self.missing_ranged_identity && self.creatures.iter().any(|c| c.handle == handle)).then_some(u128::from(handle) + self.ranged_identity_offset)
    }
    fn item_in_tag(&self, item: &str, tag: &str) -> bool {
        (tag == crate::core::ranged::WEAPONS && matches!(item, "minecraft:bow" | "minecraft:crossbow"))
            || (tag == crate::core::ranged::CROSSBOWS && item == "minecraft:crossbow")
            || self.tagged.contains(&(item.to_owned(), tag.to_owned()))
    }
    fn ranged_profile(&self, item: &str) -> Option<weapon_profiles::Profile> {
        self.ranged_profiles.get(item).cloned()
    }
    fn bows(&self) -> Vec<String> {
        self.bow_rows.clone()
    }
    fn merchants(&self, _around: Pos, _radius: i32) -> Vec<super::village_trade::Merchant> {
        self.merchants.clone()
    }
    fn merchant_trade(&mut self, merchant: u128, deal: &super::village_trade::Deal, take: &[(Pos, String, u32)], into: &[Pos]) -> bool {
        let Some(found) = self.merchants.iter_mut().find(|m| m.uuid == merchant).and_then(|m| m.deals.iter_mut().find(|d| **d == *deal)) else { return false };
        let mut next = self.containers.clone();
        for (pos, item, n) in take {
            let Some(have) = next.get_mut(pos).and_then(|c| c.get_mut(item)).filter(|have| **have >= *n) else { return false };
            *have -= n;
        }
        let Some(dest) = into.first().and_then(|p| next.get_mut(p)) else { return false };
        *dest.entry(deal.result.0.clone()).or_default() += deal.result.1;
        found.left -= 1;
        self.containers = next;
        true
    }
    fn shoot(&mut self, c: ColonistId, _from: Vec3, velocity: Vec3, arrow: &str, weapon: &str, wear: i32) -> Result<(), Reason> {
        self.consume(c, arrow)?;
        self.shots.push((c, velocity));
        self.shot_meta.push((arrow.to_owned(), weapon.to_owned()));
        let _ = self.wear_tool(c, weapon, wear);
        Ok(())
    }
    fn crossbow_loaded(&self, c: ColonistId) -> bool { self.crossbow_loaded.contains(&c) }
    fn crossbow_quick_charge(&self, _c: ColonistId) -> u32 { self.quick_charge }
    fn crossbow_stamp(&self, _c: ColonistId) -> u64 { self.crossbow_stamp }
    fn crossbow_load(&mut self, c: ColonistId) -> Result<(), Reason> {
        let arrow = ranged::AMMO.into_iter().find(|a| self.cargo.get(&c).is_some_and(|m| m.get(*a).is_some_and(|n| *n > 0))).ok_or_else(|| Reason::WaitingFor("arrow".into()))?;
        self.consume(c, arrow)?;
        self.crossbow_loaded.insert(c);
        Ok(())
    }
    fn crossbow_shoot(&mut self, c: ColonistId, _from: Vec3, velocity: Vec3, weapon: &str, wear: i32) -> Result<(), Reason> {
        self.crossbow_tries += 1;
        if self.crossbow_refuses {
            return Err(Reason::Refused("shot refused".into()));
        }
        if self.crossbow_queues {
            return Ok(());
        }
        if !self.crossbow_loaded.remove(&c) {
            return Err(Reason::Refused("not loaded".into()));
        }
        self.shots.push((c, velocity));
        self.shot_meta.push(("minecraft:arrow".to_owned(), weapon.to_owned()));
        let _ = self.wear_tool(c, weapon, wear);
        Ok(())
    }
    fn raider_spawn(&mut self, raider: &raids::Spawn) -> Vec<u128> {
        if !self.raid.on {
            return Vec::new();
        }
        std::iter::once(raider.kind)
            .chain(raider.rider)
            .map(|kind| {
                self.raid.next += 1;
                self.raid.raiders.insert(self.raid.next, (kind, raider.at));
                self.raid.next
            })
            .collect()
    }
    fn turned_spawn(&mut self, raider: &turned::TurnedSpawn) -> Option<u128> {
        if !self.raid.on {
            return None;
        }
        self.raid.next += 1;
        self.raid.raiders.insert(self.raid.next, (turned::ENTITY, raider.at));
        self.raid.turned_spawns.push(raider.clone());
        Some(self.raid.next)
    }
    fn raider_break(&mut self, pos: Pos, _drop: bool) -> bool {
        self.raid.broken.push(pos);
        false
    }
    fn raider_pos(&self, uuid: u128) -> Option<Vec3> {
        self.raid.raiders.get(&uuid).map(|r| r.1)
    }
    fn raider_creature(&self, uuid: u128) -> Option<Creature> {
        self.raid.raiders.get(&uuid).map(|r| Creature { handle: uuid as u64, kind: r.0.to_owned(), pos: r.1, hostile: true, can_breed: false, woolly: false, ..Default::default() })
    }
    fn player_foe(&self, player: u128) -> Option<Creature> {
        self.raider_creature(player).filter(|c| c.kind == "minecraft:player")
    }
    fn raider_leaves_shut(&mut self, uuid: u128, door: Pos) {
        self.raid.left_shut.push((uuid, door));
    }
    fn raider_remove(&mut self, uuid: u128) {
        self.raid.raiders.remove(&uuid);
        self.raid.removed.push(uuid);
    }
    fn consume_gear(&mut self, c: ColonistId, item: &str) -> Result<(garments::Quality, u32), Reason> {
        self.consume(c, item)?;
        Ok(self.gear_data.get(item).copied().unwrap_or_default())
    }
    fn give_gear(&mut self, c: ColonistId, item: &str, quality: garments::Quality, used: u32) -> Result<(), Reason> {
        self.gear_data.insert(item.to_owned(), (quality, used));
        self.give(c, item, None)
    }
    fn gear_fx(&mut self, fx: utility_gear::GearFx, at: Vec3) {
        self.gear_fx.push((fx, at));
    }
    fn rocket_burst(&mut self, blast: utility_gear::Blast) {
        self.blasts.push(blast);
    }
    fn players_around(&self, at: Vec3, radius: f64) -> Vec<u128> {
        self.bystanders.iter().filter(|b| (0..3).map(|k| (b.1[k] - at[k]).powi(2)).sum::<f64>().sqrt() <= radius).map(|b| b.0).collect()
    }
    fn raider_turn_on(&mut self, uuid: u128, frenzied: bool, foe: Option<u128>) {
        if frenzied {
            self.turned.insert(uuid, foe);
        } else {
            self.turned.remove(&uuid);
        }
    }
    fn raider_mark(&self, uuid: u128) -> Option<(Vec3, utility_gear::Struck)> {
        self.foes.get(&uuid).copied()
    }
    fn raider_glow(&mut self, uuid: u128) {
        self.raid.glowing.insert(uuid);
    }
    fn raider_health(&self, uuid: u128) -> Option<(f32, f32)> {
        self.raid.raiders.contains_key(&uuid).then(|| (self.raid.health.get(&uuid).copied().unwrap_or(20.0), 20.0))
    }
    fn raider_hits(&mut self, uuid: u128) -> Vec<downed_fate::HitCtx> {
        self.raid.hits.remove(&uuid).unwrap_or_default()
    }
    fn living_in(&self, _min: Pos, _max: Pos) -> Vec<(u128, Vec3)> {
        self.living.clone()
    }
    fn raider_hurt(&mut self, uuid: u128, amount: f32) {
        self.crushed.push((uuid, amount));
    }
    fn raider_body_down(&mut self, uuid: u128) -> bool {
        self.raid.body_down.contains(&uuid)
    }
    fn raider_down(&mut self, uuid: u128, down: bool) {
        if down {
            self.raid.down.insert(uuid);
        } else {
            self.raid.down.remove(&uuid);
        }
    }
    fn raider_kill(&mut self, uuid: u128) {
        self.raid.raiders.remove(&uuid);
        self.raid.killed.push(uuid);
    }
    fn raider_walk(&mut self, uuid: u128, target: Pos, _speed: f64) {
        self.raid.walks.insert(uuid, target);
    }
    fn raider_carry(&mut self, carrier: u128, ally: u128) -> bool {
        self.raid.carried.push((carrier, ally));
        true
    }
    fn kidnap_carry(&mut self, carrier: u128, captive: ColonistId) -> bool {
        let Some(&(_, pos)) = self.raid.raiders.get(&carrier) else { return false };
        if !self.pos.contains_key(&captive) {
            return false;
        }
        self.pos.insert(captive, pos);
        self.raid.kidnapped_carried.push((carrier, captive));
        true
    }
    fn kidnap_drop(&mut self, captive: ColonistId) {
        self.raid.kidnapped_dropped.push(captive);
    }
    // KIDNAP (begin)
    fn world_seed(&self) -> u64 {
        self.seed
    }
    // KIDNAP (end)
    fn guest_spawn(&mut self, name: &str, at: Vec3) -> Result<u128, Reason> {
        if !self.raid.on {
            return Err(Reason::Refused("not now".into()));
        }
        self.raid.next += 1;
        let uuid = 0x1000_0000 + self.raid.next;
        self.raid.spawned_colonists.push((uuid, name.to_owned(), at));
        Ok(uuid)
    }
    fn construct_halt(&mut self, uuid: u128, halt: bool) {
        self.raid.halts.push((uuid, halt));
    }
    fn raider_dismount(&mut self, ally: u128) {
        self.raid.dismounted.push(ally);
    }
    fn raider_speed(&mut self, uuid: u128, _ticks: i32) {
        self.raid.sped.insert(uuid);
    }
    fn raider_rules(&mut self, uuid: u128, walking: bool, floor: f32) {
        self.raid.rules.insert(uuid, (walking, floor));
    }
    fn raider_loot(&mut self, at: Pos, stacks: usize) -> Vec<(String, u32)> {
        let Some(held) = self.containers.get_mut(&at) else { return Vec::new() };
        let items: Vec<(String, u32)> = held.iter().take(stacks).map(|(i, n)| (i.clone(), (*n).min(64))).collect();
        for (item, n) in &items {
            sub(held, item, *n);
        }
        items
    }
    fn event_set_block(&mut self, at: Pos, id: &str) -> bool {
        if self.sets_blocks {
            self.blocks.insert(at, BlockView::Block { id: id.into(), mature: false });
        }
        self.sets_blocks
    }
    fn stock_spill(&mut self, at: Pos, item: &str, n: u32) -> u32 {
        if self.spill_refused {
            return 0;
        }
        self.raid.spilled.push((at, item.to_owned(), n));
        n
    }
    // RAIDS-R4B
    fn raider_offhand(&mut self, uuid: u128, item: Option<&str>) {
        self.raid.offhand.insert(uuid, item.map(str::to_owned));
    }
    fn raider_both_hands(&self, uuid: u128) -> bool {
        !self.raid.one_handed.contains(&uuid)
    }
    fn raid_sound(&mut self, _players: &[u128], sound: &str) {
        self.raid.horns.push(sound.to_owned());
    }
    fn raid_bar(&mut self, bar: &raids::Bar) {
        self.raid.bars.insert(bar.key, bar.progress);
    }
    fn raid_bar_remove(&mut self, key: (Pos, u64)) {
        self.raid.bars.remove(&key);
    }
    fn full_state(&self, p: Pos) -> Option<(String, Vec<(String, String)>)> {
        if !self.raid.on {
            return None;
        }
        match self.block(p) {
            BlockView::Unloaded => None,
            BlockView::Air => Some(("minecraft:air".to_owned(), Vec::new())),
            BlockView::Block { id, .. } => Some((id, self.props.iter().filter(|(k, _)| k.0 == p).map(|(k, v)| (k.1.clone(), v.clone())).collect())),
        }
    }
    fn restore_block(&mut self, pos: Pos, block: &str, props: &[(String, String)]) -> bool {
        if !self.raid.on && !self.allow_restore {
            return false;
        }
        for (k, v) in props {
            self.props.insert((pos, k.clone()), v.clone());
        }
        let view = if block == "minecraft:air" { BlockView::Air } else { BlockView::Block { id: block.to_owned(), mature: false } };
        self.blocks.insert(pos, view);
        true
    }
    fn guest_pos(&self, uuid: u128) -> Option<Vec3> {
        self.guests.get(&uuid).copied()
    }
    fn time(&self) -> u64 {
        self.time
    }
    fn day_time(&self) -> u64 {
        self.clock_reads.set(self.clock_reads.get() + 1);
        self.day_time.unwrap_or(self.time % 24_000)
    }
    fn is_night(&self) -> bool {
        self.night
    }
    fn biome_is(&self, _p: Pos, selector: &str) -> Option<bool> {
        self.biome.map(|b| b == selector)
    }
    fn climate_at(&self, _p: Pos) -> Option<temperature::Climate> {
        self.climate
    }
    fn day_clock(&self) -> u64 {
        self.time + self.slept
    }
    fn colonist_pos(&self, c: ColonistId) -> Option<Vec3> {
        self.pos.get(&c).copied()
    }
    fn colonist_is_passenger(&self, c: ColonistId) -> bool {
        self.passengers.contains(&c)
    }
    fn progressing_horse_approach(&self, c: ColonistId, goal: Pos) -> bool {
        self.horse_escape_queries.borrow_mut().push((c, goal));
        !self.passengers.contains(&c) && self.horse_escape_approaches.get(&c).is_some_and(|approach|
            self.pos.get(&c).is_some_and(|&at| approach.progressing(goal, at, self.time)))
    }
    fn walk_to(&mut self, c: ColonistId, target: Pos, speed: f64) {
        self.sprinting.insert(c, false);
        self.walk_speeds.insert(c, speed);
        if self.target.insert(c, target) != Some(target) {
            self.since.insert(c, self.time);
        }
    }
    fn sprint_to(&mut self, c: ColonistId, target: Pos, speed: f64) {
        self.walk_to(c, target, speed);
        self.sprinting.insert(c, true);
    }
    fn stop(&mut self, c: ColonistId) {
        self.sprinting.insert(c, false);
        self.target.remove(&c);
    }
    fn walk_progress(&self, c: ColonistId) -> Option<u64> {
        self.along.contains(&c).then_some(self.time)
    }
    fn take_stuck_recovery_request(&mut self, c: ColonistId) -> bool {
        self.recovery_requests.remove(&c)
    }
    fn repath(&mut self, c: ColonistId) {
        self.repaths.push((c, self.time));
    }
    fn set_traversal(&mut self, c: ColonistId, traversal: pathing::Traversal) {
        self.traversal.insert(c, traversal);
    }
    fn set_careful(&mut self, c: ColonistId, careful: bool) {
        self.careful.insert(c, careful);
    }
    fn traversal(&self, c: ColonistId) -> pathing::Traversal {
        self.pinned_traversal.get(&c).or_else(|| self.traversal.get(&c)).copied().unwrap_or_default()
    }
    fn walk_cell(&self, p: Pos) -> Option<pathing::Cell> {
        if let Some(&cell) = self.walk_shapes.get(&p) { return Some(cell); }
        self.walk_grid.then(|| match self.block(p) {
            BlockView::Unloaded => pathing::Cell::UNKNOWN,
            BlockView::Air => pathing::Cell::AIR,
            BlockView::Block { id, .. } => pathing::Cell::of(&id, false, &[[0.0, 0.0, 0.0, 1.0, 1.0, 1.0]]),
        })
    }
    fn path_end(&self, c: ColonistId) -> Option<Vec3> {
        self.path_ends.get(&c).copied()
    }
    fn sky_over(&self, p: Pos) -> Option<bool> {
        self.roofed.contains(&p).then_some(false)
    }
    fn block_id(&self, p: Pos) -> Option<String> {
        if self.wet.contains(&p) {
            return Some("minecraft:water".into());
        }
        self.block(p).id().map(str::to_owned)
    }
    fn block(&self, p: Pos) -> BlockView {
        if self.wet.contains(&p) {
            return BlockView::Air;
        }
        self.block_reads.set(self.block_reads.get() + 1);
        self.blocks.get(&p).cloned().unwrap_or(if p[1] < 64 {
            BlockView::Block { id: "minecraft:dirt".into(), mature: false }
        } else {
            BlockView::Air
        })
    }
    fn spill(&mut self, pos: Pos, block: &str) -> Result<(), Reason> {
        if block != corpses::BLOCK {
            return Err(Reason::Refused("not a decal".into()));
        }
        if !super::block_sounds_tests::is_known_block(block) {
            return Err(Reason::Refused("unknown block".into()));
        }
        let at = spill_cell(self, pos).ok_or_else(|| Reason::Refused("no free floor".into()))?;
        self.blocks.insert(at, BlockView::Block { id: block.to_owned(), mature: false });
        Ok(())
    }
    fn filth_at(&self, p: Pos) -> Option<(filth::Kind, u8)> {
        let kind = self.blocks.get(&p).and_then(|b| b.id()).and_then(filth::Kind::of_block)?;
        Some((kind, self.thickness.get(&p).copied().unwrap_or(1)))
    }
    fn set_filth(&mut self, p: Pos, filth: Option<(filth::Kind, u8)>) -> Result<(), Reason> {
        if self.filth_at(p).is_none() && (filth.is_none() || !self.plain_air(p)) {
            return Err(Reason::Refused("not filth".into()));
        }
        match filth {
            Some((kind, level)) => {
                self.blocks.insert(p, BlockView::Block { id: kind.id().to_owned(), mature: false });
                self.thickness.insert(p, level);
            }
            None => {
                self.blocks.insert(p, BlockView::Air);
                self.thickness.remove(&p);
            }
        }
        Ok(())
    }
    fn plain_air(&self, p: Pos) -> bool {
        self.block(p) == BlockView::Air && !self.soft.contains(&p)
    }
    fn sturdy_top(&self, p: Pos) -> bool {
        !self.block(p).id().is_some_and(|id| id.ends_with("_fence"))
    }
    fn can_drop(&self) -> bool {
        !self.busy
    }
    fn spill_gear(&mut self, key: u128, at: Pos, apparel: &mut Vec<garments::Garment>, gear: &[corpses::Gear]) -> Result<corpses::Spilled, Reason> {
        if self.busy {
            return Err(Reason::Refused("inside a transaction".into()));
        }
        let before = self.dropped_gear.len();
        apparel.retain(|g| {
            let item = super::wardrobe::item_of(g);
            let kept = self.refused_drops.contains(&item);
            if !kept {
                self.dropped_gear.push((item, g.tainted, at));
            }
            kept
        });
        match self.corpse_cargo.get_mut(&key) {
            Some(stacks) => stacks.retain(|item| {
                let kept = self.refused_drops.contains(item);
                if !kept {
                    self.dropped_gear.push((item.clone(), false, at));
                }
                kept
            }),
            None => self.dropped_gear.extend(gear.iter().map(|g| (g.item.clone(), g.tainted, at))),
        }
        let all = apparel.is_empty() && self.corpse_cargo.get(&key).is_none_or(Vec::is_empty);
        Ok(corpses::Spilled { any: self.dropped_gear.len() > before, all })
    }
    fn light_level(&self, p: Pos) -> Option<u8> {
        self.light.get(&p).copied()
    }
    fn revival_burst(&mut self, pos: Pos) {
        self.bursts.push(pos);
    }
    fn lay_grave(&mut self, pos: Pos, facing: u8, name: &str, day: u64) -> Result<(), Reason> {
        self.inscribed.push((name.to_owned(), day));
        self.blocks.insert(pos, BlockView::Block { id: corpses::NAMED_GRAVE.to_owned(), mature: false });
        self.gravestones.push((pos, facing));
        Ok(())
    }
    fn clear_block(&mut self, pos: Pos, id: &str) -> Result<(), Reason> {
        if self.block(pos).id() != Some(id) {
            return Err(Reason::Refused("not there".into()));
        }
        self.blocks.insert(pos, BlockView::Air);
        Ok(())
    }
    fn storage_members(&self, p: Pos) -> Vec<Pos> {
        assert!(!self.searching.get(), "find_blocks' filter called back into the world");
        self.storage_pairs.get(&p).cloned().unwrap_or_else(|| vec![p])
    }
    // The engine holds the world while it filters, so the filter may not ask it for more.
    fn find_blocks(&self, lo: Pos, hi: Pos, wanted: &dyn Fn(&str) -> bool) -> Vec<Pos> {
        self.searching.set(true);
        self.block_searches.set(self.block_searches.get() + 1);
        let found = (lo[1]..=hi[1])
            .flat_map(|y| (lo[0]..=hi[0]).flat_map(move |x| (lo[2]..=hi[2]).map(move |z| [x, y, z])))
            .filter(|&p| self.block_id(p).is_some_and(|id| wanted(&id)))
            .collect();
        self.searching.set(false);
        found
    }
    fn foreign_claim(&self, p: Pos, _own: Pos) -> bool { self.foreign_storage.contains(&p) }
    fn is_colony_storage(&self, p: Pos) -> bool {
        matches!(self.block(p).id(), Some("minecraft:chest" | "minecraft:barrel"))
    }
    fn block_in_tag(&self, p: Pos, tag: &str) -> bool {
        matches!(self.blocks.get(&p), Some(BlockView::Block { id, .. }) if self.block_tags.contains(&(id.clone(), tag.to_owned())))
    }
    fn container(&self, p: Pos) -> Option<Counts> {
        assert!(!self.searching.get(), "find_blocks' filter called back into the world");
        self.container_reads.set(self.container_reads.get() + 1);
        self.containers.get(&p).cloned()
    }
    fn container_quality(&self, p: Pos) -> Vec<(String, u8, u32)> {
        self.container_q.get(&p).cloned().unwrap_or_default()
    }
    fn cargo(&self, c: ColonistId) -> Counts {
        self.cargo.get(&c).cloned().unwrap_or_default()
    }
    fn has_material_sculpture(&self, c: ColonistId, item: &str, material_id: &str) -> bool {
        self.sculpture_cargo.get(&(c, item.to_owned(), material_id.to_owned())).copied().unwrap_or(0) > 0
    }
    fn cargo_free_slots(&self, c: ColonistId) -> usize { self.free_slots.get(&c).copied().unwrap_or(usize::MAX) }
    fn max_stack(&self, item: &str) -> u32 { self.stack_sizes.get(item).copied().unwrap_or(64) }
    fn take_by_hand(&mut self, c: ColonistId, from: Pos, slots: &[u32], item: &str, n: u32) -> Result<u32, Reason> {
        if self.slotted.contains_key(&from) {
            return Ok(self.take_listed(c, from, slots, item, n));
        }
        let Some(machine) = self.machines.get_mut(&from) else { return Ok(0) };
        let got = machine.hand_take(item, n);
        self.containers.insert(from, machine.counts());
        if got > 0 {
            add(self.cargo.entry(c).or_default(), item, got);
        }
        Ok(got)
    }
    fn take(&mut self, c: ColonistId, from: Pos, _f: Face, item: &str, n: u32) -> Result<u32, Reason> {
        if self.slotted.contains_key(&from) {
            return Err(Reason::NoStation);
        }
        if let Some(machine) = self.machines.get_mut(&from) {
            let got = machine.extract(item, n);
            self.containers.insert(from, machine.counts());
            if got > 0 {
                add(self.cargo.entry(c).or_default(), item, got);
            }
            return Ok(got);
        }
        if self.cargo_free_slots(c) == 0 && !self.cargo.get(&c).is_some_and(|held| held.contains_key(item)) {
            return Ok(0);
        }
        let stock = self.containers.get_mut(&from).ok_or(Reason::NoStation)?;
        let tainted = self.tainted_stored.entry((from, item.to_owned())).or_default();
        let clean = stock.get(item).copied().unwrap_or(0).saturating_sub(*tainted);
        let got = sub(stock, item, n);
        let dirty = got.saturating_sub(clean);
        *tainted -= dirty;
        *self.tainted_held.entry((c, item.to_owned())).or_default() += dirty;
        add(self.cargo.entry(c).or_default(), item, got);
        // Patterned stacks sit in the first slots, the worst case for a take by id.
        let patterned = self.patterned_stored.entry((from, item.to_owned())).or_default();
        let moved = got.min(*patterned);
        *patterned -= moved;
        *self.patterned_held.entry((c, item.to_owned())).or_default() += moved;
        Ok(got)
    }
    fn network_ready(&self, at: Pos) -> bool {
        self.net_up.contains(&at)
    }
    fn network_items(&mut self, _at: Pos) -> Counts {
        self.net_reads += 1;
        self.net_items.clone()
    }
    fn network_take(&mut self, c: ColonistId, at: Pos, item: &str, n: u32) -> Result<u32, Reason> {
        if !self.net_up.contains(&at) {
            return Ok(0);
        }
        let got = sub(&mut self.net_items, item, n);
        add(self.cargo.entry(c).or_default(), item, got);
        Ok(got)
    }
    fn network_put(&mut self, c: ColonistId, at: Pos, item: &str, n: u32) -> Result<u32, Reason> {
        if !self.net_up.contains(&at) {
            return Ok(0);
        }
        let want = n.min(self.net_room.unwrap_or(u32::MAX));
        let got = sub(self.cargo.entry(c).or_default(), item, want);
        if let Some(room) = self.net_room.as_mut() {
            *room -= got;
        }
        add(&mut self.net_items, item, got);
        Ok(got)
    }
    fn network_remove(&mut self, _at: Pos, item: &str, n: u32) -> u32 {
        sub(&mut self.net_items, item, n)
    }
    fn network_add(&mut self, at: Pos, item: &str, n: u32) -> u32 {
        if !self.net_up.contains(&at) {
            return 0;
        }
        let got = n.min(self.net_room.unwrap_or(u32::MAX));
        if let Some(room) = self.net_room.as_mut() {
            *room -= got;
        }
        add(&mut self.net_items, item, got);
        got
    }
    fn plain_container(&self, p: Pos) -> Option<Counts> {
        let mut counts = self.container(p)?;
        for (item, n) in counts.iter_mut() {
            *n = n.saturating_sub(self.patterned_stored.get(&(p, item.clone())).copied().unwrap_or(0));
        }
        counts.retain(|_, n| *n > 0);
        Some(counts)
    }
    fn plain_cargo(&self, c: ColonistId, item: &str) -> u32 {
        let have = self.cargo(c).get(item).copied().unwrap_or(0);
        have.saturating_sub(self.patterned_held.get(&(c, item.to_owned())).copied().unwrap_or(0))
    }
    fn take_plain(&mut self, c: ColonistId, from: Pos, _f: Face, item: &str, n: u32) -> Result<u32, Reason> {
        let plain = self.plain_container(from).ok_or(Reason::NoStation)?.get(item).copied().unwrap_or(0);
        let got = sub(self.containers.get_mut(&from).ok_or(Reason::NoStation)?, item, n.min(plain));
        add(self.cargo.entry(c).or_default(), item, got);
        Ok(got)
    }
    fn durability_left(&self, p: Pos, item: &str) -> Option<u32> {
        self.uses.get(&(p, item.to_owned()))?.iter().copied().max()
    }
    fn take_sturdiest(&mut self, c: ColonistId, from: Pos, f: Face, item: &str, n: u32) -> Result<u32, Reason> {
        let got = self.take(c, from, f, item, n)?;
        if let Some(uses) = self.uses.get_mut(&(from, item.to_owned())) {
            uses.sort_unstable();
            uses.truncate(uses.len().saturating_sub(got as usize));
        }
        Ok(got)
    }
    fn worn_container(&self, p: Pos) -> Option<Counts> {
        Some(self.worn.iter().filter(|((at, _), n)| *at == p && **n > 0).map(|((_, i), n)| (i.clone(), *n)).collect())
    }
    fn take_worn(&mut self, c: ColonistId, from: Pos, f: Face, item: &str, n: u32) -> Result<u32, Reason> {
        let worn = self.worn.entry((from, item.to_owned())).or_default();
        let n = n.min(*worn);
        *worn -= n;
        self.take(c, from, f, item, n)
    }
    fn machines(&self) -> std::sync::Arc<recipes::machines::Machines> {
        self.rows.clone().unwrap_or_else(|| {
            self.recipe_registry().map_or_else(
                || recipes::machines::Machines::builtin().clone(),
                |r| r.machines().clone(),
            )
        })
    }
    fn slot_contents(&self, p: Pos, slots: &[u32]) -> Option<Counts> {
        let Some(held) = self.slotted.get(&p) else { return self.container(p) };
        let mut counts = Counts::new();
        for (item, n) in slots.iter().filter_map(|s| held.get(s)) {
            add(&mut counts, item, *n);
        }
        Some(counts)
    }
    fn put_slots(&mut self, c: ColonistId, to: Pos, slots: &[u32], face: Face, item: &str, n: u32, apart: bool) -> Result<u32, Reason> {
        self.slot_puts.push((item.to_owned(), slots.to_vec()));
        if let Some(held) = self.slotted.get_mut(&to) {
            let mut left = n.min(self.cargo.get(&c).and_then(|have| have.get(item)).copied().unwrap_or(0));
            let mut moved = 0;
            for &slot in slots {
                let lies = held.get(&slot);
                if left == 0 || lies.is_some_and(|(other, _)| apart || other != item) {
                    continue;
                }
                let into = held.entry(slot).or_insert_with(|| (item.to_owned(), 0));
                let got = if apart { 1 } else { left.min(64 - into.1) };
                into.1 += got;
                (left, moved) = (left - got, moved + got);
            }
            sub(self.cargo.entry(c).or_default(), item, moved);
            self.mirror_slots(to);
            return Ok(moved);
        }
        if apart { self.put_apart(c, to, face, item, n) } else { self.put(c, to, face, item, n) }
    }
    fn put_apart(&mut self, c: ColonistId, to: Pos, face: Face, item: &str, n: u32) -> Result<u32, Reason> {
        self.apart.push((item.to_owned(), n));
        self.put(c, to, face, item, n)
    }
    fn put(&mut self, c: ColonistId, to: Pos, _f: Face, item: &str, n: u32) -> Result<u32, Reason> {
        if part_spoil::is_loose_part(item) {
            return Err(Reason::Refused("no container takes a body part".into()));
        }
        if let Some(machine) = self.machines.get_mut(&to) {
            let held = self.cargo.entry(c).or_default();
            let got = machine.insert(item, n.min(held.get(item).copied().unwrap_or(0)));
            sub(held, item, got);
            self.containers.insert(to, machine.counts());
            return Ok(got);
        }
        let cont = self.containers.get_mut(&to).ok_or(Reason::NoStation)?;
        if self.full.contains(&to) {
            return Ok(0);
        }
        let got = sub(self.cargo.entry(c).or_default(), item, n);
        add(cont, item, got);
        let patterned = self.patterned_held.entry((c, item.to_owned())).or_default();
        let moved = got.min(*patterned);
        *patterned -= moved;
        *self.patterned_stored.entry((to, item.to_owned())).or_default() += moved;
        Ok(got)
    }
    fn place_material_sculpture(&mut self, c: ColonistId, pos: Pos, item: &str, material_id: &str, yaw: Option<f32>, props: &[(String, String)]) -> Result<(), Reason> {
        self.sculpture_place_attempts.push(material_id.to_owned());
        let key = (c, item.to_owned(), material_id.to_owned());
        if self.refuse_sculpture_place || self.sculpture_cargo.get(&key).copied().unwrap_or(0) == 0 {
            return Err(Reason::Refused("exact sculpture unavailable".into()));
        }
        self.place(c, pos, item, yaw, props)?;
        *self.sculpture_cargo.get_mut(&key).unwrap() -= 1;
        self.sculpture_placed_materials.push(material_id.to_owned());
        Ok(())
    }
    fn place(&mut self, c: ColonistId, pos: Pos, item: &str, _yaw: Option<f32>, _props: &[(String, String)]) -> Result<(), Reason> {
        if self.protected.contains(&pos) {
            return Err(Reason::Protected);
        }
        if self.block(pos) != BlockView::Air {
            return Err(Reason::Refused("occupied".into()));
        }
        let me = self.pos[&c];
        let feet = [me[0].floor() as i32, me[1].floor() as i32, me[2].floor() as i32];
        if feet == pos || [feet[0], feet[1] + 1, feet[2]] == pos {
            return Err(Reason::Refused("standing there".into()));
        }
        if !super::block_sounds_tests::is_known_block(item) {
            return Err(Reason::Refused("unknown block".into()));
        }
        // As the game: a click needs a block beside the cell to click, within a player's reach, and
        // passes otherwise.
        let beside = [[0, -1, 0], [0, 1, 0], [1, 0, 0], [-1, 0, 0], [0, 0, 1], [0, 0, -1]];
        if !beside.iter().any(|d| matches!(self.block([pos[0] + d[0], pos[1] + d[1], pos[2] + d[2]]), BlockView::Block { .. })) {
            return Err(Reason::Refused("Passed".into()));
        }
        let eye = [me[0], me[1] + 1.62, me[2]];
        if (0..3).map(|k| (pos[k] as f64 + 0.5 - eye[k]).powi(2)).sum::<f64>() > 5.0 * 5.0 {
            return Err(Reason::NoPath);
        }
        sub(self.cargo.entry(c).or_default(), item, 1);
        self.blocks.insert(pos, BlockView::Block { id: item.to_owned(), mature: false });
        self.announced.push(pos);
        Ok(())
    }
    fn set_exact(&mut self, c: ColonistId, pos: Pos, item: &str, block: &str, _yaw: Option<f32>, props: &[(String, String)]) -> Result<(), Reason> {
        if self.protected.contains(&pos) {
            return Err(Reason::Protected);
        }
        if !super::block_sounds_tests::is_known_block(block) {
            return Err(Reason::Refused("unknown block".into()));
        }
        if sub(self.cargo.entry(c).or_default(), item, 1) == 0 {
            return Err(Reason::WaitingFor(item.to_owned()));
        }
        self.blocks.insert(pos, BlockView::Block { id: block.to_owned(), mature: false });
        for (k, v) in props {
            self.props.insert((pos, k.clone()), v.clone());
        }
        self.direct.push((pos, block.to_owned()));
        self.announced.push(pos);
        Ok(())
    }
    fn place_sound(&mut self, pos: Pos) {
        self.sounds.push(pos);
    }
    fn harvest(&mut self, c: ColonistId, pos: Pos) -> Result<(), Reason> {
        let Some(BlockView::Block { id, mature: true }) = self.blocks.get(&pos).cloned() else {
            return Err(Reason::Refused("not ripe".into()));
        };
        self.blocks.insert(pos, BlockView::Air);
        let drop = crops::def(&id).map_or("minecraft:potato", |c| c.produce);
        add(self.cargo.entry(c).or_default(), drop, 2);
        if let Some(cdef) = crops::def(&id) {
            if cdef.id.starts_with("foundry_settlements:") && cdef.seed != cdef.produce {
                add(self.cargo.entry(c).or_default(), cdef.seed, 1);
            }
        }
        Ok(())
    }
    fn use_on(&mut self, c: ColonistId, pos: Pos, item: &str) -> Result<(), Reason> {
        if ToolKind::Hoe.matches(item) {
            if !matches!(self.block(pos).id(), Some("minecraft:dirt" | "minecraft:grass_block")) {
                return Err(Reason::Refused("not tillable".into()));
            }
            self.blocks.insert(pos, BlockView::Block { id: "minecraft:farmland".into(), mature: false });
            return Ok(());
        }
        if matches!(self.block(pos).id(), Some("minecraft:campfire" | "minecraft:soul_campfire")) {
            let food = self.campfires.entry(pos).or_default();
            if food.len() < 4 && sub(self.cargo.entry(c).or_default(), item, 1) > 0 {
                food.push(item.to_owned());
            }
            return Ok(());
        }
        if heating::fuel_ticks(item).is_some() && self.block(pos).id().is_some_and(|id| id.ends_with(":fireplace")) {
            sub(self.cargo.entry(c).or_default(), item, 1);
            return Ok(());
        }
        let up = [pos[0], pos[1] + 1, pos[2]];
        if self.block(up) != BlockView::Air {
            return Err(Reason::Refused("occupied".into()));
        }
        if item.ends_with("_sapling") {
            sub(self.cargo.entry(c).or_default(), item, 1);
            self.blocks.insert(up, BlockView::Block { id: item.into(), mature: false });
            return Ok(());
        }
        let crop = CROPS.iter().find(|(s, _)| *s == item).ok_or(Reason::Refused("not a seed".into()))?.1;
        sub(self.cargo.entry(c).or_default(), item, 1);
        self.blocks.insert(up, BlockView::Block { id: crop.into(), mature: false });
        Ok(())
    }
    fn eat(&mut self, c: ColonistId, item: &str) -> Result<u32, Reason> {
        if sub(self.cargo.entry(c).or_default(), item, 1) == 0 {
            return Err(Reason::NoFood);
        }
        self.eaten += 1;
        Ok(nutrition(item).unwrap_or(1))
    }
    fn sleep(&mut self, c: ColonistId, bed: Option<Pos>) -> Result<(), Reason> {
        match bed {
            Some(b) => {
                self.asleep.insert(c, b);
            }
            None => {
                self.asleep.remove(&c);
            }
        }
        Ok(())
    }
    fn stock_take(&mut self, at: Pos, item: &str, n: u32) -> u32 {
        self.containers.get_mut(&at).map_or(0, |c| sub(c, item, n))
    }
    fn stock_give(&mut self, at: Pos, item: &str, n: u32) -> u32 {
        match self.containers.get_mut(&at) {
            Some(c) => {
                add(c, item, n);
                n
            }
            None => 0,
        }
    }
    fn stock_exchange(&mut self, take: &[(Pos, String, u32)], give: &[(Pos, String, u32)]) -> bool {
        let held = |(p, item, n): &(Pos, String, u32)| self.containers.get(p).and_then(|c| c.get(item)).is_some_and(|have| have >= n);
        if !take.iter().all(held) || !give.iter().all(|(p, ..)| self.containers.contains_key(p)) {
            return false;
        }
        take.iter().for_each(|(p, item, n)| { self.stock_take(*p, item, *n); });
        give.iter().for_each(|(p, item, n)| { self.stock_give(*p, item, *n); });
        true
    }
    fn break_with(&mut self, c: ColonistId, pos: Pos, tool: Option<&str>) -> Result<(), Reason> {
        if let Some(t) = tool {
            let held = self.equipment.get(&c).and_then(|e| e.get(&Slot::MainHand)).map(String::as_str) == Some(t);
            if !held && self.cargo(c).get(t).is_none() {
                return Err(Reason::NoTool(t.into()));
            }
        }
        let BlockView::Block { id, .. } = self.block(pos) else { return Err(Reason::Refused("nothing there".into())) };
        self.blocks.insert(pos, BlockView::Air);
        self.broken.push(pos);
        let drop = if id == "minecraft:stone" { "minecraft:cobblestone".to_owned() } else { id };
        add(self.cargo.entry(c).or_default(), &drop, 1);
        Ok(())
    }
    fn facing_yaw(&self, _c: ColonistId) -> Option<f32> {
        self.yaw
    }
    fn raise_shield(&mut self, _c: ColonistId) -> bool {
        true
    }
    fn lower_shield(&mut self, c: ColonistId) -> bool {
        self.shield_lowered.push(c);
        true
    }
    fn wear_offhand(&mut self, _c: ColonistId, amount: i32) -> Result<bool, Reason> {
        self.shield_wear.push(amount);
        Ok(false)
    }
    fn equipment(&self, c: ColonistId) -> std::collections::BTreeMap<Slot, String> {
        self.equipment.get(&c).cloned().unwrap_or_default()
    }
    fn tainted_worn(&self, c: ColonistId) -> std::collections::BTreeSet<Slot> {
        self.tainted_slots.iter().filter(|(who, _)| *who == c).map(|(_, s)| *s).collect()
    }
    fn tainted_in(&self, p: Pos, item: &str) -> u32 {
        self.tainted_stored.get(&(p, item.to_owned())).copied().unwrap_or(0)
    }
    fn tainted_cargo(&self, c: ColonistId, item: &str) -> u32 {
        self.tainted_held.get(&(c, item.to_owned())).copied().unwrap_or(0)
    }
    fn equip(&mut self, c: ColonistId, slot: Slot, item: Option<&str>) -> Result<(), Reason> {
        let mut dirty = false;
        if let Some(i) = item {
            let carried = self.cargo.entry(c).or_default();
            let n = carried.get(i).copied().unwrap_or(0);
            if sub(carried, i, 1) == 0 {
                return Err(Reason::WaitingFor(i.into()));
            }
            let tainted = self.tainted_held.entry((c, i.to_owned())).or_default();
            dirty = *tainted >= n;
            *tainted -= u32::from(dirty);
        }
        let was_dirty = self.tainted_slots.remove(&(c, slot));
        if dirty {
            self.tainted_slots.insert((c, slot));
        }
        let worn = self.equipment.entry(c).or_default();
        let old = match item {
            Some(i) => worn.insert(slot, i.to_owned()),
            None => worn.remove(&slot),
        };
        if let Some(old) = old {
            *self.tainted_held.entry((c, old.clone())).or_default() += u32::from(was_dirty);
            add(self.cargo.entry(c).or_default(), &old, 1);
        }
        Ok(())
    }
    fn stow_ranged_for_melee(&mut self, c: ColonistId, melee: &str) -> Result<(), Reason> {
        if self.refuse_ranged_switch { return Err(Reason::Refused("switch refused".into())); }
        let bow = self.equipment(c).get(&Slot::MainHand).cloned().ok_or(Reason::NoStorageSpace)?;
        self.equip(c, Slot::MainHand, Some(melee))?;
        sub(self.cargo.entry(c).or_default(), &bow, 1);
        self.stowed_ranged.insert(c, bow);
        Ok(())
    }
    fn restore_stowed_ranged(&mut self, c: ColonistId) -> Result<(), Reason> {
        if self.refuse_ranged_switch { return Err(Reason::Refused("switch refused".into())); }
        let bow = self.stowed_ranged.get(&c).cloned().ok_or(Reason::NoStorageSpace)?;
        add(self.cargo.entry(c).or_default(), &bow, 1);
        self.equip(c, Slot::MainHand, Some(&bow))?;
        self.stowed_ranged.remove(&c);
        Ok(())
    }
    fn stowed_ranged(&self, c: ColonistId) -> Option<String> { self.stowed_ranged.get(&c).cloned() }
    fn release_held(&mut self, c: ColonistId, slot: Slot) -> Result<bool, Reason> {
        if !self.equipment(c).contains_key(&slot) { return Ok(false); }
        self.equip(c, slot, None)?;
        Ok(true)
    }
    fn health(&self, c: ColonistId) -> Option<(f32, f32)> {
        self.health.get(&c).copied()
    }
    fn drain_hits(&mut self, c: ColonistId) -> Vec<Hit> {
        self.hits.remove(&c).unwrap_or_default()
    }
    fn armour(&self, _c: ColonistId) -> Option<crate::core::body_armour::Armour> {
        self.armour.clone()
    }
    fn wear_armour(&mut self, c: ColonistId, part: crate::core::body::Kind, damage: f32) {
        self.armour_wear.push((c, part, damage));
    }
    fn set_health(&mut self, c: ColonistId, health: f32) -> bool {
        self.set_hp.push((c, health));
        if let Some(h) = self.health.get_mut(&c) {
            h.0 = health;
        }
        true
    }
    fn set_move_speed(&mut self, c: ColonistId, factor: f32) -> bool {
        self.speeds.insert(c, factor);
        true
    }
    fn set_health_bonus(&mut self, c: ColonistId, bonus: f32) -> bool {
        self.health_bonus.insert(c, bonus);
        true
    }
    fn show_totem(&mut self, c: ColonistId) {
        self.totem_events.push(c);
    }
    fn kill(&mut self, c: ColonistId, cause: &Line) -> Result<(), Reason> {
        if self.kill_needs_entity && !self.pos.contains_key(&c) {
            return Err(Reason::Unloaded);
        }
        self.killed.push((c, cause.to_english()));
        Ok(())
    }
    fn protect_from_death(&mut self, c: ColonistId, on: bool) -> bool {
        if on && !self.no_protect { self.held.insert(c); } else { self.held.remove(&c); }
        !self.no_protect
    }
    fn lay_in_bed(&mut self, c: ColonistId, bed: Pos) -> Result<(), Reason> {
        self.laid.push((c, bed));
        self.asleep.insert(c, bed);
        Ok(())
    }
    fn set_pose(&mut self, c: ColonistId, pose: u8) -> bool {
        self.poses.insert(c, pose);
        true
    }
    fn set_downed_body(&mut self, c: ColonistId, prone: bool, crawling: bool) {
        self.bodies_down.insert(c, (prone, crawling));
    }
    fn set_child_scale(&mut self, c: ColonistId, child: bool) {
        self.child_scales.insert(c, child);
    }
    fn place_colonist(&mut self, c: ColonistId, at: Vec3) {
        self.pos.insert(c, at);
        self.placed.push((c, at));
    }
    fn treat(&mut self, healer: ColonistId, patient: ColonistId, item: &str, amount: f32) -> Result<(), Reason> {
        self.consume(healer, item)?;
        let h = self.health.get_mut(&patient).ok_or(Reason::Unloaded)?;
        h.0 = (h.0 + amount).min(h.1);
        Ok(())
    }
    fn bodies_in(&self, min: Pos, max: Pos) -> Vec<defences::Body> {
        let inside = |b: &&defences::Body| (0..3).all(|k| (f64::from(min[k])..=f64::from(max[k]) + 1.0).contains(&b.feet[k]));
        self.bodies.iter().filter(inside).cloned().collect()
    }
    fn clear_between(&self, from: Vec3, to: Vec3) -> bool {
        (0..=200).all(|s| !self.opaque.contains(&[0, 1, 2].map(|k| (from[k] + (to[k] - from[k]) * f64::from(s) / 200.0).floor() as i32)))
    }
    fn creatures(&self, around: Pos, radius: i32) -> Vec<Creature> {
        let r = radius as f64 + 0.5;
        self.creatures.iter().filter(|c| (c.pos[0] - around[0] as f64).abs() <= r && (c.pos[2] - around[2] as f64).abs() <= r).cloned().collect()
    }
    fn attack(&mut self, _c: ColonistId, target: u64) -> Result<bool, Reason> {
        let hp = self.hp.entry(target).or_insert(3);
        *hp = hp.saturating_sub(1);
        if *hp == 0 {
            self.creatures.retain(|c| c.handle != target);
        }
        Ok(true)
    }
    fn interact(&mut self, c: ColonistId, target: u64, item: &str) -> Result<(), Reason> {
        let creature = self.creatures.iter_mut().find(|x| x.handle == target).ok_or(Reason::Refused("gone".into()))?;
        if ToolKind::Shears.matches(item) {
            if !creature.woolly {
                return Err(Reason::Refused("bare".into()));
            }
            creature.woolly = false;
            add(self.cargo.entry(c).or_default(), "minecraft:white_wool", 1);
            return Ok(());
        }
        if !creature.can_breed {
            return Err(Reason::Refused("not now".into()));
        }
        creature.can_breed = false;
        if sub(self.cargo.entry(c).or_default(), item, 1) == 0 {
            return Err(Reason::WaitingFor(item.into()));
        }
        self.fed.push(target);
        Ok(())
    }
    fn installed(&self, item: &str) -> bool {
        self.installed.iter().any(|i| i == item)
    }
    fn recipe_registry(&self) -> Option<std::sync::Arc<recipes::RecipeRegistry>> {
        self.registry.clone()
    }
    fn melee_recipes(&self) -> Vec<Recipe> {
        self.melee_recipes.clone()
    }
    fn cargo_overflow(&self, c: ColonistId) -> Vec<(String, Option<Vec<u8>>)> {
        self.overflow.get(&c).cloned().unwrap_or_default()
    }
    fn banner_pattern(&self, pattern: &str) -> Option<Option<String>> {
        self.patterns.get(pattern).cloned()
    }
    fn has_room(&self, p: Pos, _item: &str) -> bool {
        !self.full.contains(&p)
    }
    fn furnace_slots(&self, p: Pos) -> Option<furnace_orders::FurnaceSlots> {
        self.furnace_slots.get(&p).cloned()
    }
    fn burn_ticks(&self, item: &str) -> Option<u32> {
        self.burns.get(item).copied().or_else(|| recipes::fuel::vanilla_burn_ticks(item))
    }
    fn material_data(&self) -> std::sync::Arc<materials::MaterialData> {
        self.material_rows.clone()
    }
    fn recipes_making(&self, output: &str) -> Vec<craft_permission::Candidate> {
        self.making.iter().filter(|c| c.recipe.output == output).cloned().collect()
    }
    fn item_tag_exists(&self, tag: &str) -> bool {
        self.tagged.iter().any(|(_, t)| t == tag)
    }
    fn leaves_container(&self, item: &str) -> bool {
        self.leaving.iter().any(|i| i == item)
    }
    fn registered_melee_rank(&self, item: &str) -> Option<u32> {
        self.melee_ranks.get(item).copied().or_else(|| (item == "test:bronze_blade").then_some(10))
    }
    fn recipe(&self, kind: &str, inputs: &[&str], _width: u32) -> Option<Recipe> {
        if kind != "crafting" {
            return inputs.first().and_then(|input| self.registered_recipes.get(&(kind.to_owned(), (*input).to_owned()))).cloned();
        }
        if let Some((block, grid)) = blueprint::MADE.iter().find(|(_, g)| g.as_slice() == inputs) {
            let mut counts = Counts::new();
            for i in grid {
                add(&mut counts, i, 1);
            }
            return Some(Recipe { inputs: counts.into_iter().collect(), output: (*block).to_owned(), count: 4, execution: None });
        }
        // The chores' recipes (planks, sticks, torches, wool, leather clothes, pots), by input list.
        let made = |output: &str, count: u32| {
            let mut counts = Counts::new();
            for i in inputs.iter().filter(|i| !i.is_empty()) {
                add(&mut counts, i, 1);
            }
            Some(Recipe { inputs: counts.into_iter().collect(), output: output.to_owned(), count, execution: None })
        };
        let l = "minecraft:leather";
        let b = "minecraft:brick";
        match inputs {
            ["minecraft:oak_log"] => return made("minecraft:oak_planks", 4),
            ["minecraft:oak_planks", "minecraft:oak_planks"] => return made("minecraft:stick", 4),
            ["minecraft:coal" | "minecraft:charcoal", "minecraft:stick"] => return made("minecraft:torch", 4),
            ["minecraft:string", "minecraft:string", "minecraft:string", "minecraft:string"] => return made("minecraft:white_wool", 1),
            [a, "", c, d, "", f, "", "", ""] if [a, c, d, f].iter().all(|x| **x == l) => return made("minecraft:leather_boots", 1),
            [a, b2, c, d, "", f, "", "", ""] if [a, b2, c, d, f].iter().all(|x| **x == l) => return made("minecraft:leather_helmet", 1),
            ["", x, "", y, "", z, "", v, ""] if [x, y, z, v].iter().all(|q| **q == b) => return made("minecraft:decorated_pot", 1),
            _ => {}
        }
        let shape: String = inputs.iter().map(|i| if i.is_empty() { '.' } else if *i == "minecraft:stick" { 'S' } else { 'M' }).collect();
        let tool = match shape.as_str() {
            "MMM.S..S." => "pickaxe",
            "MM.MS..S." => "axe",
            ".M..S..S." => "shovel",
            "MM..S..S." => "hoe",
            ".M..M..S." => "sword",
            ".MM." => "shears",
            _ => return None,
        };
        let material = inputs.iter().find(|i| !i.is_empty() && **i != "minecraft:stick")?;
        let prefix = match *material {
            "minecraft:iron_ingot" => "iron_",
            "minecraft:cobblestone" => "stone_",
            _ => "wooden_",
        };
        let output = if tool == "shears" { "minecraft:shears".to_owned() } else { format!("minecraft:{prefix}{tool}") };
        let mut counts = Counts::new();
        for i in inputs.iter().filter(|i| !i.is_empty()) {
            add(&mut counts, i, 1);
        }
        Some(Recipe { inputs: counts.into_iter().collect(), output, count: 1, execution: None })
    }
    fn items(&self, around: Pos, radius: i32) -> Vec<Loose> {
        let near = |l: &Loose| (0..3).all(|i| (l.pos[i] - f64::from(around[i])).abs() <= f64::from(radius) + 1.0);
        self.loose.iter().filter(|l| !self.ranged_loose || near(l)).cloned().collect()
    }
    fn pick_up(&mut self, c: ColonistId, handle: u64) -> Result<u32, Reason> {
        let from = self.pos.get(&c).copied();
        self.pick_up_from(c, handle, from.unwrap_or_default())
    }
    fn pick_up_from(&mut self, c: ColonistId, handle: u64, from: Vec3) -> Result<u32, Reason> {
        // The game's reach, from where the colonist stands (or from where the caller says).
        let far = |l: &Loose| (0..3).map(|k| (l.pos[k] - from[k]).powi(2)).sum::<f64>() > 9.0;
        if self.pos.contains_key(&c) && self.loose.iter().any(|l| l.handle == handle && far(l)) {
            return Err(Reason::NoPath);
        }
        if self.pickup_full {
            return Ok(0);
        }
        let i = self.loose.iter().position(|l| l.handle == handle).ok_or(Reason::Refused("gone".into()))?;
        let l = self.loose.remove(i);
        add(self.cargo.entry(c).or_default(), &l.item, l.count);
        Ok(l.count)
    }
    fn give(&mut self, c: ColonistId, item: &str, _label: Option<&str>) -> Result<(), Reason> {
        add(self.cargo.entry(c).or_default(), item, 1);
        Ok(())
    }
    fn stack_components(&self, pos: Pos) -> Vec<part_items::StackPart> {
        self.part_stacks.get(&pos).cloned().unwrap_or_default()
    }
    fn set_stack_component(&mut self, pos: Pos, slot: usize, data: part_items::PartData) -> bool {
        let Some(s) = self.part_stacks.get_mut(&pos).and_then(|v| v.iter_mut().find(|s| s.slot == slot)) else { return false };
        s.data = Some(data);
        true
    }
    fn cargo_parts(&self, c: ColonistId) -> Vec<(String, Option<part_items::PartData>, u32)> {
        self.cargo
            .get(&c)
            .map(|cargo| cargo.iter().filter(|(k, _)| part_items::is_part_item(k)).map(|(k, n)| (k.clone(), self.cargo_part_data.get(&(c, k.clone())).copied(), *n)).collect())
            .unwrap_or_default()
    }
    fn placed_parts(&self) -> Vec<part_spoil::PlacedPart> {
        self.part_book.clone()
    }
    fn place_part(&mut self, _c: ColonistId, pos: Pos, part: &part_spoil::HeldPart) -> Result<(), Reason> {
        if self.block(pos) != BlockView::Air {
            return Err(Reason::Refused("occupied".into()));
        }
        let block = part_spoil::block_of_item(&part.item).ok_or_else(|| Reason::Refused("not a part".into()))?;
        let row = part_spoil::PlacedPart { pos, item: part.item.clone(), hp: part.hp, rot: part.rot, last: self.time, owner: None };
        if self.part_book.len() >= part_spoil::MAX_PLACED {
            return Err(Reason::Refused("no room for another part".into()));
        }
        self.part_book.push(row);
        self.blocks.insert(pos, BlockView::Block { id: block, mature: false });
        Ok(())
    }
    fn take_part(&mut self, _c: ColonistId, pos: Pos) -> Result<part_spoil::HeldPart, Reason> {
        let i = self.part_book.iter().position(|p| p.pos == pos).ok_or_else(|| Reason::Refused("no part there".into()))?;
        let p = self.part_book.remove(i);
        self.blocks.insert(pos, BlockView::Air);
        Ok(part_spoil::HeldPart { item: p.item, hp: p.hp, rot: p.rot, stamp: self.time })
    }
    fn give_part(&mut self, c: ColonistId, item: &str, data: part_items::PartData) -> Result<(), Reason> {
        self.parts_given.push((c, item.to_owned(), data));
        self.give(c, item, None)
    }
    fn can_store_part_after(&self, _c: ColonistId, _consumed: &[(&str, u32)], _item: &str, _data: part_items::PartData) -> bool {
        !self.refuse_surgery_part
    }
    fn spill_part(&mut self, at: Pos, item: &str, data: part_items::PartData) -> Result<(), Reason> {
        self.parts_spilled.push((at, item.to_owned(), data));
        self.stock_spill(at, item, 1);
        Ok(())
    }
    fn give_quality(&mut self, c: ColonistId, item: &str, quality: garments::Quality, label: Option<&str>) -> Result<(), Reason> {
        self.given_quality.push((c, item.to_owned(), quality));
        self.give(c, item, label)
    }
    fn replace_garment_quality(&mut self, c: ColonistId, item: &str, quality: garments::Quality) -> Result<(), Reason> {
        if self.cargo(c).get(item).copied().unwrap_or(0) == 0 {
            return Err(Reason::WaitingFor(item.to_owned()));
        }
        self.given_quality.push((c, item.to_owned(), quality));
        Ok(())
    }
    fn garment_stock(&self, stockpiles: &[Pos], colonists: &[ColonistId]) -> Vec<(String, garments::Quality, bool, u32)> {
        match &self.stock_quality {
            Some(v) => v.clone(),
            None => quality_stack::stock_from_counts(self, stockpiles, colonists),
        }
    }
    fn replace_cargo_item(&mut self, c: ColonistId, input: &str, output: &str) -> Result<(), Reason> {
        if self.refuse_cargo_replacement {
            return Err(Reason::NoStorageSpace);
        }
        if self.cargo(c).get(input).copied().unwrap_or(0) == 0 {
            return Err(Reason::WaitingFor(input.into()));
        }
        self.consume(c, input)?;
        add(self.cargo.entry(c).or_default(), output, 1);
        Ok(())
    }
    fn drop_cargo(&mut self, c: ColonistId, at: Pos, item: &str, n: u32) -> Result<u32, Reason> {
        let got = sub(self.cargo.entry(c).or_default(), item, n);
        if got > 0 {
            let handle = 700_000 + self.time;
            self.loose.push(Loose { handle, item: item.to_owned(), count: got, pos: at.map(f64::from) });
        }
        Ok(got)
    }
    fn consume(&mut self, c: ColonistId, item: &str) -> Result<(), Reason> {
        if sub(self.cargo.entry(c).or_default(), item, 1) == 0 {
            return Err(Reason::WaitingFor(item.into()));
        }
        Ok(())
    }
    fn craft_material_sculpture(&mut self, c: ColonistId, recipe: &Recipe, material_id: &str) -> Result<(), Reason> {
        self.craft(c, recipe)?;
        *self.sculpture_cargo.entry((c, recipe.output.clone(), material_id.to_owned())).or_default() += recipe.count;
        self.sculpture_crafted.push(material_id.to_owned());
        Ok(())
    }
    fn craft(&mut self, c: ColonistId, recipe: &Recipe) -> Result<(), Reason> {
        if matches!(recipe.execution, Some(RecipeExecution::Looming(_))) {
            if self.plain_cargo(c, &recipe.output) == 0 {
                return Err(Reason::WaitingFor(recipe.output.clone()));
            }
            *self.patterned_held.entry((c, recipe.output.clone())).or_default() += 1;
        }
        let cargo = self.cargo.entry(c).or_default();
        for (i, n) in &recipe.inputs {
            if cargo.get(i).copied().unwrap_or(0) < *n {
                return Err(Reason::WaitingFor(i.clone()));
            }
        }
        let kept = match &recipe.execution {
            Some(RecipeExecution::Looming(step)) => step.kept_items(),
            _ => Default::default(),
        };
        for (i, n) in recipe.inputs.iter().filter(|(i, _)| !kept.contains(i.as_str())) {
            sub(cargo, i, *n);
        }
        add(cargo, &recipe.output, recipe.count);
        Ok(())
    }
    fn fish(&mut self, c: ColonistId, water: Pos, luck: f32, _tool: &str) -> Result<Vec<(String, u32)>, Reason> {
        if self.block(water).id() != Some("minecraft:water") {
            return Err(Reason::Refused("no water there".into()));
        }
        let (item, n) = if self.loot.is_empty() { ("minecraft:cod", 1) } else { self.loot[self.caught.len() % self.loot.len()] };
        add(self.cargo.entry(c).or_default(), item, n);
        self.caught.push(item.to_owned());
        self.luck.push(luck);
        Ok(vec![(item.to_owned(), n)])
    }
    fn fish_ink(&mut self, c: ColonistId, water: Pos) -> Result<Vec<(String, u32)>, Reason> {
        if self.block(water).id() != Some("minecraft:water") {
            return Err(Reason::Refused("no water there".into()));
        }
        add(self.cargo.entry(c).or_default(), "minecraft:ink_sac", 1);
        self.caught.push("minecraft:ink_sac".to_owned());
        Ok(vec![("minecraft:ink_sac".to_owned(), 1)])
    }
    fn water_life_near(&self, _water: Pos) -> super::mobs::water::WaterCounts {
        self.water_life
    }
    fn wear_tool(&mut self, c: ColonistId, tool: &str, amount: i32) -> Result<bool, Reason> {
        // The stack's damage, as the real game keeps it on the item: a fishing rod has 64 durability.
        let held = self.equipment.get(&c).and_then(|e| e.get(&Slot::MainHand)).map(String::as_str) == Some(tool);
        if !held && self.cargo.get(&c).and_then(|m| m.get(tool)).copied().unwrap_or(0) == 0 {
            return Err(Reason::NoTool(tool.to_owned()));
        }
        let damage = self.tool_damage.entry((c, tool.to_owned())).or_default();
        *damage += amount;
        self.max_wear = self.max_wear.max(*damage);
        let max_durability = match tool {
            "minecraft:bow" => 384,
            "minecraft:crossbow" => 465,
            _ => 64,
        };
        if *damage < max_durability {
            return Ok(false);
        }
        self.tool_damage.remove(&(c, tool.to_owned()));
        self.worn_out.push(tool.to_owned());
        if held {
            self.equipment.entry(c).or_default().remove(&Slot::MainHand);
        } else {
            sub(self.cargo.entry(c).or_default(), tool, 1);
        }
        Ok(true)
    }
    fn property(&self, p: Pos, key: &str) -> Option<String> {
        self.rec_property(p, key)
    }
    fn weather(&self, _p: Pos) -> recreation::Weather {
        self.weather
    }
    fn open_sky(&self, _p: Pos) -> bool {
        self.sky
    }
    fn snowman(&mut self, _c: ColonistId, at: Pos) -> Result<(), Reason> {
        if self.block(at).id() != Some("minecraft:snow") {
            return Err(Reason::Refused("nothing there".into()));
        }
        for p in [at, [at[0], at[1] + 1, at[2]]] {
            self.blocks.insert(p, BlockView::Block { id: "minecraft:snow_block".into(), mature: false });
        }
        Ok(())
    }
    fn heal(&mut self, c: ColonistId, amount: f32) -> bool {
        match self.health.get_mut(&c) {
            Some(h) => {
                h.0 = (h.0 + amount).min(h.1);
                true
            }
            None => false,
        }
    }
    fn throw(&mut self, c: ColonistId, item: &str, _at: Vec3) -> Result<(), Reason> {
        if sub(self.cargo.entry(c).or_default(), item, 1) == 0 {
            return Err(Reason::WaitingFor(item.into()));
        }
        self.thrown.push(item.to_owned());
        Ok(())
    }
    fn spawn_raiders(&mut self, at: Pos, n: u32) -> u32 {
        if !self.raiders_come {
            return 0;
        }
        let pos = [at[0] as f64, at[1] as f64, at[2] as f64];
        self.creatures.push(Creature { handle: 900, kind: "minecraft:pillager".into(), pos, hostile: true, ..Default::default() });
        n
    }
    fn player_pos(&self, _player: u128) -> Option<Vec3> {
        self.player
    }
    fn player_within(&self, pos: Pos, radius: f64) -> bool {
        self.watcher.is_some_and(|at| (f64::from(at[0] - pos[0])).hypot(f64::from(at[2] - pos[2])) <= radius)
    }
    fn siege_crew(&mut self, kind: &'static str, at: Pos) -> Option<u128> {
        self.raid.next += 1;
        let uuid = 7000 + self.raid.next;
        let pos = [at[0] as f64, at[1] as f64, at[2] as f64];
        self.raid.raiders.insert(uuid, (kind, pos));
        self.creatures.push(Creature { handle: uuid as u64, kind: kind.into(), pos, hostile: true, ..Default::default() });
        Some(uuid)
    }
    fn terrain_at(&self, _p: Pos) -> Option<crate::core::caravan::Terrain> {
        self.terrain
    }
    fn set_saddlebags(&mut self, uuid: u128, on: bool) -> bool {
        if !self.animals_at.contains_key(&uuid) {
            return false;
        }
        if on {
            self.bags.insert(uuid);
        } else {
            self.bags.remove(&uuid);
        }
        true
    }
    fn animal_pos(&self, uuid: u128) -> Option<Vec3> {
        self.animals_at.get(&uuid).copied()
    }
    fn escort_animal(&mut self, uuid: u128, to: Vec3, place: bool) {
        if place {
            self.animals_at.insert(uuid, to);
        }
    }
    fn hold_chunk(&mut self, at: Pos, hold: bool) -> bool {
        let chunk = crate::core::claims::chunk(at);
        if hold { self.held_chunks.insert(chunk) } else { self.held_chunks.remove(&chunk) }
    }
    fn stow_entity(&mut self, uuid: u128) -> bool {
        let there = match self.uuid_ids.get(&uuid) {
            Some(c) => self.pos.remove(c).is_some(),
            None => self.animals_at.remove(&uuid).is_some(),
        };
        if there {
            self.stowed_entities.insert(uuid);
        }
        there
    }
    fn restore_entity(&mut self, uuid: u128, at: Vec3) -> bool {
        let chunk = crate::core::claims::chunk([at[0].floor() as i32, at[1].floor() as i32, at[2].floor() as i32]);
        if self.unloaded_chunks.contains(&chunk) {
            return false;
        }
        let kept = self.stowed_entities.contains(&uuid);
        match self.uuid_ids.get(&uuid) {
            Some(&c) if kept || self.pos.contains_key(&c) => {
                self.pos.insert(c, at);
            }
            None if kept || self.animals_at.contains_key(&uuid) => {
                self.animals_at.insert(uuid, at);
            }
            _ => return false,
        }
        self.stowed_entities.remove(&uuid);
        true
    }
    fn leader_pos(&self, _owner: u128) -> Option<Vec3> {
        self.leader
    }
    fn peaceful(&self) -> bool {
        self.peaceful
    }
    fn difficulty_id(&self) -> u8 {
        self.difficulty.unwrap_or(if self.peaceful { 0 } else { 2 })
    }
    fn any_online(&self, players: &[u128]) -> bool {
        players.iter().any(|p| self.online.contains(p))
    }
    fn strike(&mut self, c: ColonistId, victim: ColonistId, damage: f32) -> bool {
        self.struck.push((c, victim, damage));
        if let Some(h) = self.health.get_mut(&victim) {
            h.0 = (h.0 - damage).max(0.0);
        }
        true
    }
    fn hit_player(&mut self, _c: ColonistId, _owner: u128, damage: f32) -> Result<bool, Reason> {
        if self.peaceful {
            return Ok(false);
        }
        self.player_hits.push(damage);
        Ok(true)
    }
    fn ignite(&mut self, _c: ColonistId, pos: Pos) -> Result<(), Reason> {
        self.fires.push(pos);
        Ok(())
    }
    // FIRE-F4: as the engine, a flame already beside the fuel is its picture.
    fn ignite_visual(&mut self, fuel: Pos) -> Option<Pos> {
        crate::core::fire_materials::FACES.iter().map(|&d| crate::core::fire_materials::offset(fuel, d)).find(|c| self.block(*c).id() == Some("minecraft:fire"))
    }
    fn dismiss(&mut self, c: ColonistId) {
        self.dismissed.push(c);
    }
    fn see_off(&mut self, c: ColonistId, uuid: u128) {
        self.dismiss(c);
        self.pos.remove(&c);
        self.stowed_entities.remove(&uuid);
    }
    fn persist_soon(&mut self) {
        self.persisted += 1;
    }
    fn jail(&mut self, name: &str, _cot: Pos) -> Result<u128, Reason> {
        if self.jail_open { Ok(9_000 + name.len() as u128) } else { Err(Reason::Refused("not now".into())) }
    }
}

impl Mock {
    fn rec_property(&self, p: Pos, key: &str) -> Option<String> {
        self.props.get(&(p, key.to_owned())).cloned()
    }
}

impl Mock {
    /// Advances time and moves walkers one block toward their target.
    /// Whether a colonist's body fits in the cell: air, or a block villagers walk through.
    fn passable(&self, p: Pos) -> bool {
        match self.block(p) {
            BlockView::Air => true,
            BlockView::Block { id, .. } => id.ends_with("_door") || id.ends_with("torch") || id.ends_with(":ladder"),
            BlockView::Unloaded => false,
        }
    }

    fn standing(&self, p: Pos) -> bool {
        self.passable(p) && self.passable([p[0], p[1] + 1, p[2]]) && !self.passable([p[0], p[1] - 1, p[2]])
    }

    /// The cells one step from `p`: level, one up (with headroom), or a drop of up to three.
    fn steps(&self, p: Pos) -> Vec<Pos> {
        let mut out = Vec::new();
        for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            let q = [p[0] + dx, p[1], p[2] + dz];
            if self.standing(q) {
                out.push(q);
            } else if self.passable([p[0], p[1] + 2, p[2]]) && self.standing([q[0], q[1] + 1, q[2]]) {
                out.push([q[0], q[1] + 1, q[2]]);
            } else if self.passable(q) && self.passable([q[0], q[1] + 1, q[2]]) {
                if let Some(d) = (1..=3).find(|d| self.standing([q[0], q[1] - d, q[2]])) {
                    out.push([q[0], q[1] - d, q[2]]);
                }
            }
        }
        out
    }

    /// Gravity every tick, and every fourth tick (a villager's pace) one step along the way to the
    /// reachable cell nearest the target. No way closer: the colonist stays where it is.
    fn walk_like_a_villager(&mut self) {
        let ids: Vec<ColonistId> = self.pos.keys().copied().collect();
        for c in ids {
            let mut at = block_of(self.pos[&c]);
            while at[1] > 0 && self.passable([at[0], at[1] - 1, at[2]]) {
                at[1] -= 1;
                self.pos.insert(c, [at[0] as f64 + 0.5, at[1] as f64, at[2] as f64 + 0.5]);
            }
            let Some(&t) = self.target.get(&c) else { continue };
            let waiting = self.time < self.since.get(&c).copied().unwrap_or(0) + self.path_delay;
            if self.time % self.pace.max(1) != 0 && self.pace != 0 || self.pace == 0 && self.time % 4 != 0 || waiting || self.frozen.contains(&c) || self.unreachable.contains(&t) {
                continue;
            }
            let far = |p: Pos| (p[0] - t[0]).pow(2) + (p[1] - t[1]).pow(2) + (p[2] - t[2]).pow(2);
            // Breadth first, remembering each cell's first step.
            let mut queue = std::collections::VecDeque::new();
            let mut seen = std::collections::HashSet::from([at]);
            let (mut best, mut first) = (far(at), None);
            queue.push_back((at, None));
            while let Some((p, step)) = queue.pop_front() {
                if seen.len() > 3000 || best == 0 {
                    break;
                }
                for q in self.steps(p) {
                    if seen.insert(q) {
                        let step = step.or(Some(q));
                        if far(q) < best {
                            (best, first) = (far(q), step);
                        }
                        queue.push_back((q, step));
                    }
                }
            }
            if let Some(q) = first {
                self.pos.insert(c, [q[0] as f64 + 0.5, q[1] as f64, q[2] as f64 + 0.5]);
            }
        }
    }

    fn advance(&mut self) {
        self.time += 1;
        if self.solid_walk {
            self.walk_like_a_villager();
            return;
        }
        for (c, t) in self.target.clone() {
            if self.frozen.contains(&c) || self.unreachable.contains(&t) {
                continue;
            }
            if let Some(every) = self.grounded {
                if self.time % every == 0 {
                    self.step_on_ground(c, t);
                }
                continue;
            }
            let p = self.pos.get_mut(&c).unwrap();
            let goal = [t[0] as f64 + 0.5, t[1] as f64, t[2] as f64 + 0.5];
            for k in 0..3 {
                let d = goal[k] - p[k];
                p[k] += d.clamp(-1.0, 1.0);
            }
        }
    }
}

impl Mock {
    /// Feet and head free, something to stand on.
    fn standable(&self, p: Pos) -> bool {
        // Walkers pass doors (they open them) and the decals (no collision).
        let open = |q: Pos| match self.block(q) {
            BlockView::Air => true,
            BlockView::Block { id, .. } => id.ends_with("_door") || crate::core::beauty::is_filth_block(&id),
            BlockView::Unloaded => false,
        };
        open(p) && open([p[0], p[1] + 1, p[2]]) && self.block([p[0], p[1] - 1, p[2]]) != BlockView::Air
    }

    /// One step along the shortest walk to the reachable cell nearest `target` (a mob's partial path).
    fn step_on_ground(&mut self, c: ColonistId, target: Pos) {
        let at = self.pos[&c];
        let start = [at[0].floor() as i32, at[1].floor() as i32, at[2].floor() as i32];
        let away = |p: Pos| dist2([p[0] as f64 + 0.5, p[1] as f64, p[2] as f64 + 0.5], target);
        let mut first: HashMap<Pos, Pos> = HashMap::from([(start, start)]);
        let mut queue = std::collections::VecDeque::from([start]);
        let mut best = (away(start), start);
        while let Some(p) = queue.pop_front() {
            if first.len() > 6000 || best.0 == 0.0 {
                break;
            }
            for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                for dy in [0, 1, -1] {
                    let n = [p[0] + dx, p[1] + dy, p[2] + dz];
                    if first.contains_key(&n) || !self.standable(n) {
                        continue;
                    }
                    first.insert(n, if p == start { n } else { first[&p] });
                    queue.push_back(n);
                    if away(n) < best.0 {
                        best = (away(n), n);
                    }
                }
            }
        }
        let next = first[&best.1];
        self.pos.insert(c, [next[0] as f64 + 0.5, next[1] as f64, next[2] as f64 + 0.5]);
    }
}

const CENTER: Pos = [0, 64, 0];
const STOCK: Pos = [10, 64, 10];
const STAGING: Pos = [6, 64, 0];

fn camp_with(n: usize, m: &mut Mock) -> Camp {
    let mut camp = Camp::new(7, "Test", CENTER);
    for k in 0..n {
        let id = camp.recruit(100 + k as u128, &format!("C{k}"), 0).unwrap();
        m.pos.insert(id, [k as f64, 64.0, 0.0]);
        m.uuid_ids.insert(100 + k as u128, id);
    }
    // No random traits, passions or pasts in tests; tests set the ones they need.
    for c in &mut camp.colonists {
        c.traits.clear();
        c.passions = super::passions::Passions::interested_all();
        c.plain_story();
    }
    camp.rt.rules.mood_passion_interested = 0;
    m.containers.insert(STOCK, Counts::new());
    camp.add_zone(ZoneKind::Stockpile, [9, 64, 9], [11, 64, 11]).unwrap();
    camp
}

#[test]
fn research_note_stock_matches_unreserved_research_cost() {
    let mut world = Mock::default();
    let mut camp = camp_with(0, &mut world);
    camp.rt.stockpiles = vec![STOCK];
    let branches = research_tree::visible_branches(&camp);
    let (tab, index, node) = branches.iter().enumerate().flat_map(|(tab, branch)| research_tree::tree().in_branch(&branch.id).enumerate().map(move |(index, node)| (tab, index, node)))
        .find(|(_, index, node)| *index < 200 && node.costs.first().is_some_and(|c| c.item.is_some())).unwrap();
    let item = node.costs[0].item.as_ref().unwrap().clone();
    camp.research.view = (tab as u8, index as u8 + 1);
    world.containers.get_mut(&STOCK).unwrap().insert(item.clone(), 10);
    camp.rt.reserved.insert((STOCK, item), 4);
    let counts = ui::research::selected_stock(&camp, &world);
    assert_eq!(counts[0], 6);
    assert_eq!(counts[0], research_tree::have(&camp, &world, &node.costs[0]));
}

fn run(camp: &mut Camp, m: &mut Mock, ticks: u64, until: impl Fn(&Camp, &Mock) -> bool) -> bool {
    for _ in 0..ticks {
        camp.tick(m);
        if until(camp, m) {
            return true;
        }
        m.advance();
    }
    false
}

fn total(m: &Mock, item: &str) -> u32 {
    let in_containers: u32 = m.containers.values().map(|c| c.get(item).copied().unwrap_or(0)).sum();
    let carried: u32 = m.cargo.values().map(|c| c.get(item).copied().unwrap_or(0)).sum();
    let placed = m.blocks.values().filter(|b| b.id() == Some(item)).count() as u32;
    in_containers + carried + placed
}

#[test]
fn priorities_grid() {
    let mut p = Priorities::starting();
    assert_eq!(p.get(Work::Build), Some(3));
    assert_eq!(p.get(Work::Guard), None);
    assert!(p.set(Work::Haul, 1));
    assert_eq!(p.get(Work::Haul), Some(1));
    assert!(p.set(Work::Haul, 0));
    assert_eq!(p.get(Work::Haul), None);
    assert!(!p.set(Work::Haul, 5));
}

#[test]
fn workshop_bill_and_rotation() {
    let bp = blueprint::workshop();
    let bill = bp.bill();
    assert_eq!(bill["minecraft:oak_door"], 1);
    assert_eq!(bill["minecraft:oak_log"], 8);
    assert_eq!(bill[blueprint::SHINGLES], 25);
    assert_eq!(bill[blueprint::TIMBER_FRAME], 22);
    assert_eq!(bill["minecraft:oak_planks"], 25);
    assert_eq!(bill.values().sum::<u32>() as usize, bp.parts.len());
    for rot in 0..4 {
        for p in &bp.parts {
            let r = blueprint::rotate(p.at, rot);
            assert_eq!(blueprint::rotate(r, 4 - rot), p.at, "rotation {rot} round-trips");
        }
    }
}

#[test]
fn crew_builds_workshop_from_carried_materials() {
    let mut m = Mock::default();
    let mut camp = camp_with(3, &mut m);
    let bp = Blueprint::named("workshop").unwrap();
    let bill = bp.bill();
    for (item, n) in &bill {
        add(m.containers.get_mut(&STOCK).unwrap(), item, *n);
    }
    m.containers.insert(STAGING, Counts::new());
    let order = camp.add_order(bp, [0, 64, 0], 1, Some(STAGING)).unwrap();
    let done = run(&mut camp, &mut m, 20_000, |c, _| c.orders.iter().all(|o| o.done));
    assert!(done, "the workshop is finished: {:?}", camp.order_report(order, &m));
    // Every item is accounted for: nothing duplicated, nothing lost.
    for (item, n) in &bill {
        assert_eq!(total(&m, item), *n, "{item}");
    }
    // Hauling and building both earned XP.
    let xp: u32 = camp.colonists.iter().map(|c| c.xp.0[Work::Haul.index()]).sum();
    assert!(xp > 0, "someone hauled");
}

#[test]
fn builders_make_timber_frame_and_shingles_from_plain_stock() {
    let mut m = Mock::default();
    let mut camp = camp_with(3, &mut m);
    let bp = Blueprint::named("workshop").unwrap();
    // Only vanilla materials: the original blocks are made in camp.
    for (item, n) in [("minecraft:oak_planks", 25 + 12), ("minecraft:stick", 12), ("minecraft:oak_slab", 28), ("minecraft:oak_log", 8), ("minecraft:oak_door", 1), ("minecraft:crafting_table", 1), ("minecraft:chest", 1)] {
        add(m.containers.get_mut(&STOCK).unwrap(), item, n);
    }
    m.containers.insert(STAGING, Counts::new());
    let order = camp.add_order(bp.clone(), [0, 64, 0], 0, Some(STAGING)).unwrap();
    let done = run(&mut camp, &mut m, 30_000, |c, _| c.orders.iter().all(|o| o.done));
    assert!(done, "the workshop is finished: {:?}", camp.order_report(order, &m));
    let frames = bp.parts.iter().filter(|p| p.block == blueprint::TIMBER_FRAME).count();
    let placed = (0..bp.parts.len()).filter(|&i| m.block(camp.orders[0].part_pos(i)).id() == Some(blueprint::TIMBER_FRAME)).count();
    assert_eq!(placed, frames, "the walls are timber frame");
    // 22 frames take 6 crafts (24), 25 shingles 7 (28): the spares stay in stock, the inputs are gone.
    assert_eq!(total(&m, blueprint::TIMBER_FRAME), 24);
    assert_eq!(total(&m, blueprint::SHINGLES), 28);
    assert_eq!(total(&m, "minecraft:stick"), 0);
    assert_eq!(total(&m, "minecraft:oak_slab"), 0);
    assert_eq!(blueprint::made(blueprint::SHINGLES).map(|g| g.len()), Some(4));
    assert!(blueprint::made("minecraft:oak_planks").is_none());
}

#[test]
fn builder_waits_with_a_reason_when_stock_is_missing() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.add_order(Blueprint::named("workshop").unwrap(), [0, 64, 0], 0, None).unwrap();
    run(&mut camp, &mut m, 200, |_, _| false);
    assert_eq!(camp.colonists[0].status.to_english(), "Waiting for oak planks");
    assert!(camp.orders[0].blueprint.parts.iter().all(|_| true));
}

#[test]
fn reservations_never_overdraw() {
    let mut m = Mock::default();
    let mut camp = camp_with(4, &mut m);
    add(m.containers.get_mut(&STOCK).unwrap(), "minecraft:oak_planks", 1);
    let bp = Blueprint { name: "two".into(), parts: vec![
        blueprint::Part { at: [0, 0, 0], block: "minecraft:oak_planks".into(), item: "minecraft:oak_planks".into(), facing: None, props: Vec::new() },
        blueprint::Part { at: [3, 0, 0], block: "minecraft:oak_planks".into(), item: "minecraft:oak_planks".into(), facing: None, props: Vec::new() },
    ], style: None, graves: Vec::new(), volume: None };
    camp.add_order(bp, [0, 64, 0], 0, None).unwrap();
    for _ in 0..30 {
        camp.tick(&mut m);
        let reserved: u32 = camp.rt.reserved.values().sum();
        assert!(reserved <= 1, "only one plank can be reserved");
        m.advance();
    }
}

#[test]
fn priority_tiers_and_off() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let c = camp.colonists[0].id;
    m.blocks.insert([2, 63, 2], BlockView::Block { id: "minecraft:farmland".into(), mature: false });
    camp.add_zone(ZoneKind::Farm, [2, 63, 2], [2, 63, 2]).unwrap();
    add(m.containers.get_mut(&STOCK).unwrap(), "minecraft:wheat_seeds", 4);
    add(m.containers.get_mut(&STOCK).unwrap(), "minecraft:oak_planks", 4);
    camp.add_order(Blueprint::named("workshop").unwrap(), [-20, 64, 0], 0, None).unwrap();
    camp.colonists[0].priorities.set(Work::Farm, 1);
    camp.colonists[0].priorities.set(Work::Build, 4);
    camp.tick(&mut m);
    assert!(matches!(camp.colonists[0].task.as_ref().map(|t| &t.kind), Some(TaskKind::Job(JobKey::Plant { .. }))));
    // Farming off: the builder job is taken instead.
    camp.command(c, None);
    camp.colonists[0].priorities.set(Work::Farm, 0);
    m.time += DISPATCH_EVERY;
    camp.tick(&mut m);
    assert!(matches!(camp.colonists[0].task.as_ref().map(|t| &t.kind), Some(TaskKind::Job(JobKey::Place { .. }))));
}

#[test]
fn grower_plants_and_harvests() {
    plants_and_harvests(64);
}

/// The zone wand marks the soil layer only.
#[test]
fn a_farm_zone_one_layer_high_is_harvested() {
    plants_and_harvests(63);
}

fn plants_and_harvests(top: i32) {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    for x in 2..5 {
        m.blocks.insert([x, 63, 2], BlockView::Block { id: "minecraft:farmland".into(), mature: false });
    }
    camp.add_zone(ZoneKind::Farm, [2, 63, 2], [4, top, 2]).unwrap();
    add(m.containers.get_mut(&STOCK).unwrap(), "minecraft:wheat_seeds", 8);
    let planted = run(&mut camp, &mut m, 2000, |_, m| {
        (2..5).all(|x| m.blocks.get(&[x, 64, 2]).and_then(|b| b.id().map(str::to_owned)) == Some("minecraft:wheat".into()))
    });
    assert!(planted);
    for x in 2..5 {
        m.blocks.insert([x, 64, 2], BlockView::Block { id: "minecraft:wheat".into(), mature: true });
    }
    let harvested = run(&mut camp, &mut m, 3000, |_, m| m.containers[&STOCK].get("minecraft:wheat").copied() == Some(6));
    assert!(harvested, "the harvest was stored: {:?}", m.containers[&STOCK]);
    assert_eq!(camp.colonists[0].title_progress.counters.get("crops_harvested"), Some(&3));
    // Let the replanting finish: one seed per planting, no double plants.
    run(&mut camp, &mut m, 600, |_, _| false);
    assert_eq!(m.containers[&STOCK].get("minecraft:wheat_seeds"), Some(&2));
    assert!((2..5).all(|x| m.blocks.get(&[x, 64, 2]).and_then(|b| b.id()) == Some("minecraft:wheat")));
}

#[test]
fn hungry_colonist_eats_from_stockpile() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    add(m.containers.get_mut(&STOCK).unwrap(), "minecraft:bread", 2);
    camp.colonists[0].hunger = 10.0;
    let ate = run(&mut camp, &mut m, 500, |_, m| m.eaten == 1);
    assert!(ate);
    assert!(camp.colonists[0].hunger > 20.0);
    assert_eq!(m.containers[&STOCK]["minecraft:bread"], 1);
}

/// A haul the eater lately failed to walk to must not hide the camp's only food from them.
#[test]
fn a_failed_walk_to_the_only_food_chest_does_not_stop_eating() {
    for hunger in [10.0, 25.0] {
        let mut m = Mock::default();
        let mut camp = camp_with(1, &mut m);
        stock(&mut m, "minecraft:bread", 2);
        camp.colonists[0].hunger = hunger;
        camp.rt.no_path.insert((camp.colonists[0].id, STOCK), m.time + crate::core::camp::STORE_RETRY);
        let mut said_none = false;
        for _ in 0..500 {
            camp.tick(&mut m);
            said_none |= camp.colonists[0].status.to_english() == "No Food";
            if m.eaten == 1 {
                break;
            }
            m.advance();
        }
        assert!(!said_none, "the chest holds food");
        assert_eq!(m.eaten, 1, "hunger {hunger}");
    }
}

#[test]
fn a_chest_the_eater_can_get_to_is_eaten_from_first() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let far = [20, 64, 20];
    m.containers.insert(far, Counts::new());
    camp.add_zone(ZoneKind::Stockpile, far, far).unwrap();
    add(m.containers.get_mut(&far).unwrap(), "minecraft:bread", 1);
    stock(&mut m, "minecraft:bread", 1);
    camp.colonists[0].hunger = 10.0;
    camp.rt.no_path.insert((camp.colonists[0].id, STOCK), m.time + crate::core::camp::STORE_RETRY);
    assert!(run(&mut camp, &mut m, 500, |_, m| m.eaten == 1));
    assert_eq!(m.containers[&far].get("minecraft:bread").copied().unwrap_or(0), 0);
    assert_eq!(m.containers[&STOCK]["minecraft:bread"], 1);
}

/// A chest that really is walled off: tried again after a pause, not back to back, and the colonist
/// does not claim the camp has no food.
#[test]
fn a_walled_off_food_chest_is_retried_after_a_pause() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    stock(&mut m, "minecraft:bread", 1);
    m.frozen.push(camp.colonists[0].id);
    camp.colonists[0].hunger = 10.0;
    let (mut starts, mut failed_at, mut eating, mut said_none) = (Vec::new(), Vec::new(), false, false);
    for _ in 0..2000 {
        camp.tick(&mut m);
        let now_eating = matches!(camp.colonists[0].task.as_ref().map(|t| &t.kind), Some(TaskKind::Eat));
        if now_eating && !eating {
            starts.push(m.time);
        }
        if !now_eating && eating {
            failed_at.push(m.time);
        }
        eating = now_eating;
        said_none |= camp.colonists[0].status.to_english() == "No Food";
        m.advance();
    }
    assert!(starts.len() >= 2, "still tries: {starts:?}");
    for (failed, next) in failed_at.iter().zip(starts.iter().skip(1)) {
        assert!(next - failed >= crate::core::camp::BACKOFF_TICKS, "failed {failed}, again {next}");
    }
    assert!(!said_none);
    assert!(camp.rt.reserved.is_empty() || eating);
}

fn ordinary_bed(m: &mut Mock, head: Pos) {
    let foot = [head[0], head[1], head[2] - 1];
    for (pos, part) in [(foot, "foot"), (head, "head")] {
        block(m, pos, "foundry_settlements:single_bed");
        m.props.insert((pos, "part".into()), part.into());
        m.props.insert((pos, "facing".into()), "south".into());
    }
}

#[test]
fn sleeps_at_night_and_wakes_at_day() {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    ordinary_bed(&mut m, [3, 64, 3]);
    m.night = true;
    let slept = run(&mut camp, &mut m, 400, |c, _| c.colonists[0].asleep);
    assert!(slept);
    // One bed (two halves): the second colonist has none.
    run(&mut camp, &mut m, 40, |_, _| false);
    assert_eq!(camp.colonists[1].status.to_english(), "No Bed");
    m.night = false;
    camp.tick(&mut m);
    assert!(!camp.colonists[0].asleep);
    assert!(m.asleep.is_empty());
}

#[test]
fn sleeper_woken_by_game_is_laid_back_down_at_night() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let bed = [3, 64, 3];
    ordinary_bed(&mut m, bed);
    m.night = true;
    camp.colonists[0].rest = 30.0;
    let id = camp.colonists[0].id;
    assert!(run(&mut camp, &mut m, 400, |c, _| c.colonists[0].asleep));
    assert_eq!(m.asleep.get(&id), Some(&bed));
    // Vanilla villager brain wakes the entity while standing beside the bed.
    m.asleep.remove(&id);
    camp.tick(&mut m);
    assert!(camp.colonists[0].asleep);
    assert_eq!(m.asleep.get(&id), Some(&bed), "woken sleeper by bed must be laid back down");
    // Pushed off the bed and woken: walked back and laid down again.
    m.asleep.remove(&id);
    m.pos.insert(id, [7.5, 64.0, 3.5]);
    assert!(run(&mut camp, &mut m, 100, |_, w| w.asleep.get(&id) == Some(&bed)));
}

#[test]
fn work_longer_uses_day_time_not_drifted_game_time() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let bed = [3, 64, 3];
    ordinary_bed(&mut m, bed);
    let effect_id = super::research_tree::EFFECT_KEYS.iter().find(|(_, k)| *k == "WORK_LONGER").expect("WORK_LONGER key").0;
    let node = super::research_tree::tree().nodes.iter().find(|n| n.effects.iter().any(|e| e.id == effect_id)).expect("WORK_LONGER node").id.clone();
    camp.research.grant(&node);
    assert!(super::research_effects::work_longer_ticks(&camp) > 0);
    // Midnight (day_time 18_000), while game_time % 24_000 has drifted to 500.
    m.time = 24_500;
    m.day_time = Some(18_000);
    m.night = true;
    camp.colonists[0].rest = 30.0;
    assert!(run(&mut camp, &mut m, 400, |c, _| c.colonists[0].asleep));
    run(&mut camp, &mut m, 40, |_, _| false);
    assert!(camp.colonists[0].asleep, "drifted game_time must not wake sleeper at midnight");
}

#[test]
fn starving_sleeper_wakes_cleanly_to_eat_then_returns_to_bed() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let bed = [3, 64, 3];
    let chest = [4, 64, 3];
    ordinary_bed(&mut m, bed);
    m.containers.insert(chest, Counts::new());
    add(m.containers.get_mut(&chest).unwrap(), "minecraft:bread", 4);
    camp.add_zone(ZoneKind::Stockpile, chest, chest).unwrap();
    m.night = true;
    camp.colonists[0].rest = 30.0;
    let id = camp.colonists[0].id;
    assert!(run(&mut camp, &mut m, 400, |c, _| c.colonists[0].asleep));
    camp.colonists[0].hunger = STARVING - 1.0;
    let ate = run(&mut camp, &mut m, 200, |_, w| w.eaten > 0);
    assert!(ate, "starving sleeper must wake cleanly so Action::Eat is not blocked by asleep");
    assert!(run(&mut camp, &mut m, 200, |c, w| c.colonists[0].asleep && w.asleep.get(&id) == Some(&bed)));
}

#[test]
fn player_order_wakes_sleeper_at_night() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let bed = [3, 64, 3];
    let goal = [8, 64, 3];
    ordinary_bed(&mut m, bed);
    m.night = true;
    camp.colonists[0].rest = 30.0;
    let id = camp.colonists[0].id;
    assert!(run(&mut camp, &mut m, 400, |c, _| c.colonists[0].asleep));
    assert!(camp.command(id, Some(DirectOrder::MoveTo(goal))));
    let arrived = run(&mut camp, &mut m, 200, |c, w| !c.colonists[0].asleep && w.asleep.is_empty() && block_of(w.pos[&id]) == goal);
    assert!(arrived, "player MoveTo order must wake sleeper and hold against bedtime");
}

#[test]
fn sleeper_already_in_bed_never_wakes_with_no_path() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let bed = [3, 64, 3];
    ordinary_bed(&mut m, bed);
    m.night = true;
    camp.colonists[0].rest = 30.0;
    let id = camp.colonists[0].id;
    assert!(run(&mut camp, &mut m, 400, |c, _| c.colonists[0].asleep));
    assert_eq!(camp.colonists[0].status.to_english(), "Sleeping");
    // Lying offset on the far half of the bed (d2 > 2.0) and unable to walk while in sleeping pose.
    let claimed = camp.colonists[0].bed.unwrap();
    m.pos.insert(id, [claimed[0] as f64 + 2.0, claimed[1] as f64 + 0.6875, claimed[2] as f64 + 0.5]);
    m.frozen.push(id);
    for _ in 0..crate::core::camp::STUCK_TICKS + 100 {
        m.time += 1;
        camp.tick(&mut m);
        assert!(camp.colonists[0].asleep, "sleeper woke with status {}", camp.colonists[0].status.to_english());
        assert_eq!(camp.colonists[0].status.to_english(), "Sleeping");
    }
}

#[test]
fn a_colonist_on_the_foot_of_its_bed_lies_down() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let bed = [3, 64, 3];
    ordinary_bed(&mut m, bed);
    m.night = true;
    let id = camp.colonists[0].id;
    // A slab over the head: the walk ends on the foot, 1.4 blocks off, on top of the mattress.
    m.pos.insert(id, [bed[0] as f64 + 0.5 - 1.4, bed[1] as f64 + 0.5625, bed[2] as f64 + 0.13]);
    m.frozen.push(id);
    assert!(run(&mut camp, &mut m, 40, |c, _| c.colonists[0].asleep), "got {}", camp.colonists[0].status.to_english());
}

#[test]
fn unreachable_bed_no_path_backs_off_instead_of_looping() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let bed = [3, 64, 8];
    ordinary_bed(&mut m, bed);
    m.night = true;
    let id = camp.colonists[0].id;
    m.frozen.push(id);
    let failed = run(&mut camp, &mut m, crate::core::camp::STUCK_TICKS + 40, |c, _| c.colonists[0].status.to_english() == "No Path");
    assert!(failed, "expected No Path, got {}", camp.colonists[0].status.to_english());
    // Must stay backed off rather than immediately flipping back to Going to bed.
    for _ in 0..crate::core::camp::BACKOFF_TICKS - 10 {
        m.time += 1;
        camp.tick(&mut m);
        assert_eq!(camp.colonists[0].status.to_english(), "No Path");
        assert!(camp.colonists[0].task.is_none());
    }
    let retried = run(&mut camp, &mut m, 40, |c, _| c.colonists[0].status.to_english() == "Going to bed");
    assert!(retried, "expected retry after backoff, got {}", camp.colonists[0].status.to_english());
}

#[test]
fn stuck_walker_reports_no_path_and_backs_off() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    m.frozen.push(camp.colonists[0].id);
    m.containers.insert([2, 64, 40], Counts::new());
    camp.add_zone(ZoneKind::Stockpile, [2, 64, 40], [2, 64, 40]).unwrap();
    add(m.containers.get_mut(&[2, 64, 40]).unwrap(), "minecraft:oak_planks", 64);
    let bp = Blueprint { name: "one".into(), parts: vec![blueprint::Part {
        at: [0, 0, 30], block: "minecraft:oak_planks".into(), item: "minecraft:oak_planks".into(), facing: None, props: Vec::new(),
    }], style: None, graves: Vec::new(), volume: None };
    camp.add_order(bp, [0, 64, 0], 0, None).unwrap();
    let failed = run(&mut camp, &mut m, 400, |c, _| c.colonists[0].status.to_english() == "No Path");
    assert!(failed);
    let key = JobKey::Place { order: camp.orders[0].id, part: 0 };
    assert_eq!(camp.blocked(&key), Some(&Reason::NoPath));
    assert!(camp.rt.reserved.is_empty(), "the failed task released its reservation");
}

/// A builder whose colonist cannot move, sent to a far stockpile for one plank.
fn frozen_builder() -> (Camp, Mock, ColonistId) {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let id = camp.colonists[0].id;
    m.frozen.push(id);
    m.containers.insert([2, 64, 40], Counts::new());
    camp.add_zone(ZoneKind::Stockpile, [2, 64, 40], [2, 64, 40]).unwrap();
    add(m.containers.get_mut(&[2, 64, 40]).unwrap(), "minecraft:oak_planks", 64);
    let bp = Blueprint { name: "one".into(), parts: vec![blueprint::Part {
        at: [0, 0, 30], block: "minecraft:oak_planks".into(), item: "minecraft:oak_planks".into(), facing: None, props: Vec::new(),
    }], style: None, graves: Vec::new(), volume: None };
    camp.add_order(bp, [0, 64, 0], 0, None).unwrap();
    (camp, m, id)
}

#[test]
fn a_stuck_walker_searches_again_then_moves_to_the_end_of_its_path() {
    let (mut camp, mut m, id) = frozen_builder();
    let end = [2.5, 64.0, 39.5];
    m.path_ends.insert(id, end);
    let start = m.time;
    assert!(run(&mut camp, &mut m, 400, |_, m| !m.placed.is_empty()));
    assert_eq!(m.placed, [(id, end)]);
    assert!(m.repaths.first().is_some_and(|&(c, at)| c == id && at > start && at < m.time), "{:?}", m.repaths);
    assert_eq!(camp.rt.stuck_logged.len(), 1);
}

#[test]
fn requested_stuck_recovery_uses_existing_guards() {
    let (mut camp, mut m, id) = frozen_builder();
    assert!(run(&mut camp, &mut m, 40, |c, _| c.colonists[0].task.is_some()));
    let pos = m.pos[&id];
    let at = camp.colonists[0].task.as_ref().unwrap().stages.front().unwrap().at;
    let end = [at[0] as f64 + 0.5, at[1] as f64, at[2] as f64 + 0.5];
    m.path_ends.insert(id, end);
    m.recovery_requests.insert(id);
    camp.run_stage(0, &mut m, pos, 1);
    assert_eq!(m.placed, [(id, end)]);
    m.recovery_requests.insert(id);
    camp.run_stage(0, &mut m, pos, 2);
    assert_eq!(m.placed.len(), 1);
    assert!(camp.colonists[0].task.is_some());

    let (mut camp, mut m, id) = frozen_builder();
    assert!(run(&mut camp, &mut m, 40, |c, _| c.colonists[0].task.is_some()));
    let pos = m.pos[&id];
    m.recovery_requests.insert(id);
    camp.run_stage(0, &mut m, pos, 1);
    assert!(m.placed.is_empty());
    assert!(camp.colonists[0].task.as_ref().is_some_and(|task| !task.rescued));

    let (mut camp, mut m, id) = frozen_builder();
    assert!(run(&mut camp, &mut m, 40, |c, _| c.colonists[0].task.is_some()));
    let pos = m.pos[&id];
    let task = camp.colonists[0].task.as_mut().unwrap();
    let at = task.stages.front().unwrap().at;
    let work_kind = task.kind.clone();
    task.kind = TaskKind::Order;
    m.path_ends.insert(id, [at[0] as f64 + 0.5, at[1] as f64, at[2] as f64 + 0.5]);
    m.recovery_requests.insert(id);
    camp.run_stage(0, &mut m, pos, 1);
    assert!(m.placed.is_empty());
    assert!(camp.colonists[0].task.is_some());

    let task = camp.colonists[0].task.as_mut().unwrap();
    task.kind = work_kind;
    task.stages.front_mut().unwrap().action = jobs::Action::Attack { target: 77 };
    camp.rt.threats.push(Creature { handle: 77, pos: [at[0] as f64 + 0.5, at[1] as f64, at[2] as f64 + 0.5], hostile: true, ..Default::default() });
    m.recovery_requests.insert(id);
    camp.run_stage(0, &mut m, pos, 2);
    assert!(m.placed.is_empty());
    assert!(camp.colonists[0].task.is_some());
}

#[test]
fn ground_gained_along_the_path_is_not_stuck_though_no_closer() {
    let (mut camp, mut m, id) = frozen_builder();
    m.along.push(id);
    let start = m.pos[&id];
    // A limping walker on a long way round: a new cell every three seconds, each further from its goal.
    for tick in 0..600 {
        m.pos.insert(id, [start[0], start[1], start[2] - f64::from(tick / 60)]);
        camp.tick(&mut m);
        m.advance();
        assert!(m.placed.is_empty() && camp.colonists[0].status.to_english() != "No Path", "tick {tick}");
    }
    assert!(m.repaths.is_empty());
}

#[test]
fn a_walker_that_jitters_in_place_while_reporting_progress_is_given_up() {
    let (mut camp, mut m, id) = frozen_builder();
    m.along.push(id);
    let start = m.pos[&id];
    // To and fro across a cell edge.
    let jitter = |tick: u32| [start[0].floor() + if tick % 2 == 0 { 0.9 } else { 1.1 }, start[1], start[2]];
    let mut moved_by_the_mod = false;
    for tick in 0..400 {
        m.pos.insert(id, jitter(tick));
        camp.tick(&mut m);
        m.advance();
        moved_by_the_mod = !m.placed.is_empty() || camp.colonists[0].status.to_english() == "No Path";
        if moved_by_the_mod {
            break;
        }
    }
    assert!(!m.repaths.is_empty(), "the path is searched again first");
    assert!(moved_by_the_mod, "then it is helped or gives up");
}

#[test]
fn a_walker_stuck_a_storey_up_is_moved_down_to_its_work() {
    let (mut camp, mut m, id) = frozen_builder();
    m.pos.insert(id, [2.5, 68.0, 30.5]);
    assert!(run(&mut camp, &mut m, 400, |_, m| !m.placed.is_empty()));
    assert_eq!(m.placed[0].1[1], 64.0, "{:?}", m.placed);
}

#[test]
fn cook_loads_and_unloads_a_smoker() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let smoker = [4, 64, -4];
    m.blocks.insert(smoker, BlockView::Block { id: "minecraft:smoker".into(), mature: false });
    m.containers.insert(smoker, Counts::new());
    add(m.containers.get_mut(&STOCK).unwrap(), "minecraft:potato", 4);
    add(m.containers.get_mut(&STOCK).unwrap(), "minecraft:coal", 2);
    let loaded = run(&mut camp, &mut m, 1000, |_, m| m.containers[&smoker].get("minecraft:potato") == Some(&4));
    assert!(loaded, "{:?}", m.containers[&smoker]);
    // The smoker cooks.
    let s = m.containers.get_mut(&smoker).unwrap();
    s.remove("minecraft:potato");
    add(s, "minecraft:baked_potato", 4);
    let stored = run(&mut camp, &mut m, 1000, |_, m| m.containers[&STOCK].get("minecraft:baked_potato") == Some(&4));
    assert!(stored);
}

#[test]
fn cook_planner_prefers_food_recipes_and_leaves_building_materials_alone() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.meal_target = 1000;
    camp.rt.stockpiles = vec![STOCK];
    let smoker = [4, 64, -4];
    m.blocks.insert(smoker, BlockView::Block { id: "minecraft:smoker".into(), mature: false });
    m.containers.insert(smoker, Counts::new());
    add(m.containers.get_mut(&STOCK).unwrap(), "minecraft:beef", 3);
    add(m.containers.get_mut(&STOCK).unwrap(), "minecraft:carrot", 3);
    add(m.containers.get_mut(&STOCK).unwrap(), "minecraft:oak_planks", 3);
    add(m.containers.get_mut(&STOCK).unwrap(), "minecraft:coal", 2);
    m.registered_recipes.insert(("smoking".into(), "minecraft:beef".into()), Recipe {
        inputs: vec![("minecraft:beef".into(), 1)], output: "minecraft:cooked_beef".into(), count: 1, execution: None,
    });
    m.registered_recipes.insert(("smelting".into(), "minecraft:carrot".into()), Recipe {
        inputs: vec![("minecraft:carrot".into(), 1)], output: "minecraft:baked_potato".into(), count: 1, execution: None,
    });
    m.registered_recipes.insert(("smoking".into(), "minecraft:oak_planks".into()), Recipe {
        inputs: vec![("minecraft:oak_planks".into(), 1)], output: "minecraft:cooked_beef".into(), count: 1, execution: None,
    });
    camp.rt.stations = vec![smoker];
    let mut board = Vec::new();
    camp.plan_cooking(&m, &mut board);
    assert!(board.iter().any(|job| matches!(&job.detail, jobs::Detail::CookLoad { raw, .. } if raw == "minecraft:beef")));
    assert!(!board.iter().any(|job| matches!(&job.detail, jobs::Detail::CookLoad { raw, .. } if raw != "minecraft:beef")));

    m.containers.get_mut(&smoker).unwrap().insert("minecraft:coal".into(), 2);
    board.clear();
    camp.plan_cooking(&m, &mut board);
    assert!(board.iter().any(|job| matches!(&job.detail, jobs::Detail::CookLoad { raw, .. } if raw == "minecraft:beef")), "fuel left after the prior batch permits the next batch");

    m.containers.get_mut(&STOCK).unwrap().remove("minecraft:beef");
    board.clear();
    camp.plan_cooking(&m, &mut board);
    assert!(!board.iter().any(|job| matches!(&job.detail, jobs::Detail::CookLoad { .. })), "smelting recipes do not qualify for a smoker and planks stay reserved");

    stock(&mut m, "minecraft:rabbit", 3);
    m.registered_recipes.insert(("smoking".into(), "minecraft:rabbit".into()), Recipe {
        inputs: vec![("minecraft:rabbit".into(), 1)], output: "minecraft:cooked_rabbit".into(), count: 1, execution: None,
    });
    board.clear();
    camp.plan_cooking(&m, &mut board);
    assert!(!board.iter().any(|job| matches!(&job.detail, jobs::Detail::CookLoad { .. })), "an output the cook cannot collect must not be loaded");

    let furnace = [5, 64, -4];
    m.blocks.insert(furnace, BlockView::Block { id: "minecraft:furnace".into(), mature: false });
    m.containers.insert(furnace, Counts::from([("minecraft:iron_ore".into(), 1)]));
    stock(&mut m, "minecraft:beef", 3);
    camp.rt.stations = vec![furnace];
    board.clear();
    camp.plan_cooking(&m, &mut board);
    assert!(!board.iter().any(|job| matches!(&job.detail, jobs::Detail::CookLoad { .. })), "a cook must leave the smith's input slot alone");

    camp.rt.stations = vec![smoker];
    m.containers.get_mut(&smoker).unwrap().clear();
    m.containers.get_mut(&smoker).unwrap().insert("minecraft:cooked_beef".into(), 1);
    board.clear();
    camp.plan_cooking(&m, &mut board);
    assert!(board.iter().any(|job| matches!(&job.detail, jobs::Detail::CookUnload { output, .. } if output == "minecraft:cooked_beef")));
}

#[test]
fn smith_planner_reloads_with_leftover_fuel_and_keeps_cooked_food() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.rt.stockpiles = vec![STOCK];
    let furnace = [4, 64, -4];
    m.blocks.insert(furnace, BlockView::Block { id: "minecraft:furnace".into(), mature: false });
    m.containers.insert(furnace, Counts::from([("minecraft:coal".into(), 2)]));
    add(m.containers.get_mut(&STOCK).unwrap(), "minecraft:iron_ore", 3);
    m.registered_recipes.insert(("smelting".into(), "minecraft:iron_ore".into()), Recipe {
        inputs: vec![("minecraft:iron_ore".into(), 1)], output: "minecraft:iron_ingot".into(), count: 1, execution: None,
    });
    camp.rt.smelters = vec![furnace];
    let mut board = Vec::new();
    camp.plan_professions(&m, &mut board);
    assert!(board.iter().any(|job| matches!(&job.detail, jobs::Detail::SmeltLoad { ore, .. } if ore == "minecraft:iron_ore")), "leftover fuel permits the next smelt");

    m.containers.get_mut(&furnace).unwrap().clear();
    m.containers.get_mut(&furnace).unwrap().insert("minecraft:cooked_beef".into(), 2);
    board.clear();
    camp.plan_professions(&m, &mut board);
    assert!(!board.iter().any(|job| matches!(&job.detail, jobs::Detail::SmeltUnload { .. })), "smith never unloads cook output");

    m.containers.get_mut(&furnace).unwrap().clear();
    m.containers.get_mut(&furnace).unwrap().insert("minecraft:iron_ingot".into(), 2);
    board.clear();
    camp.plan_professions(&m, &mut board);
    assert!(board.iter().any(|job| matches!(&job.detail, jobs::Detail::SmeltUnload { output, .. } if output == "minecraft:iron_ingot")));
}

#[test]
fn direct_move_order_holds_until_cleared() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let c = camp.colonists[0].id;
    camp.command(c, Some(DirectOrder::MoveTo([5, 64, 5])));
    let there = run(&mut camp, &mut m, 200, |_, m| dist2(m.pos[&c], [5, 64, 5]) < 1.0);
    assert!(there);
    run(&mut camp, &mut m, 100, |_, _| false);
    assert!(dist2(m.pos[&c], [5, 64, 5]) < 1.0, "still holding");
    camp.command(c, None);
    assert!(camp.colonists[0].task.is_none());
}

#[test]
fn one_pushed_off_a_held_spot_walks_back_instead_of_failing() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let c = camp.colonists[0].id;
    camp.command(c, Some(DirectOrder::MoveTo([5, 64, 5])));
    assert!(run(&mut camp, &mut m, 200, |_, m| dist2(m.pos[&c], [5, 64, 5]) < 1.0));
    run(&mut camp, &mut m, crate::core::camp::STUCK_TICKS + 40, |_, _| false);
    m.pos.insert(c, [8.5, 64.0, 5.5]);
    assert!(run(&mut camp, &mut m, 100, |_, m| dist2(m.pos[&c], [5, 64, 5]) <= 2.0), "{:?}", m.pos[&c]);
    assert!(camp.rt.fails.is_empty(), "{:?}", camp.rt.fails);
}

#[test]
fn camp_list_keeps_full_size_uuids() {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    camp.colonists[0].uuid = 0x2523_ce18_894e_308b_9e74_ba66_e669_b672;
    camp.colonists[1].uuid = u128::MAX;
    let back = crate::core::camp::decode_all(&crate::core::camp::encode_all(std::slice::from_ref(&camp))).unwrap();
    assert_eq!(back[0].colonists[0].uuid, 0x2523_ce18_894e_308b_9e74_ba66_e669_b672);
    assert_eq!(back[0].colonists[1].uuid, u128::MAX);
}

#[test]
fn save_round_trip_keeps_people_and_orders_and_drops_runtime() {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    camp.add_order(Blueprint::named("workshop").unwrap(), [0, 64, 0], 2, Some(STAGING)).unwrap();
    camp.colonists[1].priorities.set(Work::Cook, 1);
    camp.colonists[0].order = Some(DirectOrder::MoveTo([1, 2, 3]));
    camp.tick(&mut m);
    let back = decode(&encode(&camp)).unwrap();
    assert_eq!(back.colonists.len(), 2);
    assert_eq!(back.colonists[1].priorities.get(Work::Cook), Some(1));
    assert_eq!(back.colonists[0].order, Some(DirectOrder::MoveTo([1, 2, 3])));
    assert_eq!(back.orders, camp.orders);
    assert!(back.rt.claims.is_empty() && back.rt.reserved.is_empty());
    assert!(back.colonists.iter().all(|c| c.task.is_none()));
    assert!(decode(r#"{"version":99}"#).is_err());
}

#[test]
fn camp_caps_at_eight_and_restricts_zones() {
    let mut camp = Camp::new(1, "Cap", CENTER);
    for k in 0..MAX_COLONISTS {
        assert!(camp.recruit(k as u128, "x", 0).is_some());
    }
    assert!(camp.recruit(99, "y", 0).is_none());
    camp.add_zone(ZoneKind::Restricted, [-1, 60, -1], [1, 70, 1]).unwrap();
    assert!(camp.add_order(Blueprint::named("workshop").unwrap(), [0, 64, 0], 0, None).is_err());
    assert!(camp.add_zone(ZoneKind::Farm, [0, 0, 0], [100, 10, 100]).is_err());
}


// ------------------------------------------------------------------ professions, RPG, memory

use super::people::{self, EventKind, Trait};

fn stock(m: &mut Mock, item: &str, n: u32) {
    add(m.containers.get_mut(&STOCK).unwrap(), item, n);
}

#[test]
fn smithing_registered_weapon_requires_demand_and_available_inputs() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.colonists[0].hired = Some(Work::Guard);
    camp.research.grant("Metallurgy");
    camp.rt.tables.push([0, 64, 1]);
    camp.rt.stockpiles = vec![STOCK];
    m.melee_recipes.push(Recipe { inputs: vec![("test:bronze".into(), 2)], output: "test:bronze_blade".into(), count: 1, execution: None });
    let plan = |camp: &mut Camp, m: &Mock| {
        let mut board = Vec::new();
        camp.plan_professions(m, &mut board);
        board.iter().any(|job| matches!(&job.key, JobKey::Craft { item } if item == "test:bronze_blade"))
    };
    assert!(!plan(&mut camp, &m));
    stock(&mut m, "test:bronze", 2);
    assert!(plan(&mut camp, &m));
    stock(&mut m, "test:bronze_blade", 1);
    assert!(!plan(&mut camp, &m));
    m.containers.get_mut(&STOCK).unwrap().remove("test:bronze_blade");
    m.equipment.entry(camp.colonists[0].id).or_default().insert(Slot::MainHand, "test:bronze_blade".into());
    assert!(!plan(&mut camp, &m));
}

#[test]
fn guard_equips_registered_weapon_from_stock() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let guard = camp.colonists[0].id;
    camp.colonists[0].hired = Some(Work::Guard);
    stock(&mut m, "test:bronze_blade", 1);
    assert!(run(&mut camp, &mut m, 2000, |_, m| m.equipment(guard).get(&Slot::MainHand).is_some_and(|item| item == "test:bronze_blade")));
}

#[test]
fn a_guard_arms_with_a_vanilla_spear_and_holds_on_to_it() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let guard = camp.colonists[0].id;
    camp.colonists[0].hired = Some(Work::Guard);
    stock(&mut m, "minecraft:iron_spear", 2);
    let hand = |m: &Mock| m.equipment(guard).get(&Slot::MainHand).cloned();
    assert!(run(&mut camp, &mut m, 2000, |_, m| hand(m).as_deref() == Some("minecraft:iron_spear")), "{:?}", hand(&m));
    // An idle pass stows what the work does not use: not the spear, and no second one is taken.
    run(&mut camp, &mut m, 600, |_, _| false);
    assert_eq!(hand(&m).as_deref(), Some("minecraft:iron_spear"));
    assert_eq!((in_stock(&m, "minecraft:iron_spear"), m.cargo(guard).get("minecraft:iron_spear").copied()), (1, None));
    // Off guard duty it hands the spear back, as it does an axe.
    camp.colonists[0].hired = None;
    camp.colonists[0].priorities.set(Work::Guard, 0);
    assert!(run(&mut camp, &mut m, 2000, |_, m| in_stock(m, "minecraft:iron_spear") == 2), "{:?}", hand(&m));
}

fn in_stock(m: &Mock, item: &str) -> u32 {
    m.containers[&STOCK].get(item).copied().unwrap_or(0)
}

fn remembers(c: &Colonist, pred: impl Fn(&EventKind) -> bool) -> bool {
    c.memory.recent.iter().any(|e| pred(&e.kind))
}

fn creature(handle: u64, kind: &str, pos: Vec3, hostile: bool) -> Creature {
    Creature { handle, kind: kind.into(), pos, hostile, can_breed: !hostile, woolly: kind == "minecraft:sheep", ..Default::default() }
}

#[test]
fn lumberjack_fells_whole_trunk_and_replants() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    for y in 64..67 {
        m.blocks.insert([3, y, 3], BlockView::Block { id: "minecraft:oak_log".into(), mature: false });
    }
    camp.add_zone(ZoneKind::Forest, [2, 64, 2], [4, 70, 4]).unwrap();
    stock(&mut m, "minecraft:stone_axe", 1);
    stock(&mut m, "minecraft:oak_sapling", 1);
    let done = run(&mut camp, &mut m, 4000, |_, m| m.block([3, 64, 3]).id() == Some("minecraft:oak_sapling") && in_stock(m, "minecraft:oak_log") == 3);
    assert!(done, "felled and replanted: {:?} / {:?}", m.containers[&STOCK], camp.colonists[0].status);
    assert!((65..67).all(|y| m.block([3, y, 3]) == BlockView::Air), "the trunk came down");
    assert!(camp.colonists[0].skill(Work::Lumber) >= 1 && camp.colonists[0].xp.0[Work::Lumber.index()] >= 2);
}

#[test]
fn miner_needs_a_tool_and_digs_top_layer_first() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.add_zone(ZoneKind::Mine, [2, 62, 2], [3, 63, 3]).unwrap();
    run(&mut camp, &mut m, 200, |_, _| false);
    assert_eq!(camp.colonists[0].status.to_english(), "No Tool (shovel)");
    assert!(camp.rt.tool_demand.get(&ToolKind::Shovel).is_some_and(|n| *n > 0), "the camp knows it needs a shovel");
    stock(&mut m, "minecraft:wooden_shovel", 1);
    let dug = run(&mut camp, &mut m, 8000, |_, m| m.broken.len() == 8);
    assert!(dug, "dug {} of 8: {}", m.broken.len(), camp.colonists[0].status);
    let first_low = m.broken.iter().position(|p| p[1] == 62).unwrap();
    assert!(m.broken[..first_low].iter().filter(|p| p[1] == 63).count() == 4, "the top layer went first: {:?}", m.broken);
}

fn dig_positions(camp: &mut Camp, m: &Mock) -> Vec<Pos> {
    let mut board = Vec::new();
    camp.plan_professions(m, &mut board);
    board.iter().filter_map(|j| if let JobKey::Dig { pos } = j.key { Some(pos) } else { None }).collect()
}

#[test]
fn a_marked_mine_stops_at_water_lava_and_caves_and_says_where_once() {
    for (id, at, text) in [
        ("minecraft:water", [4, 63, 2], "The miners stopped at water (4 63 2)"),
        ("minecraft:lava", [4, 63, 2], "The miners stopped at lava (4 63 2)"),
        ("minecraft:air", [3, 62, 2], "The miners stopped at a cave (3 62 2)"),
    ] {
        let mut m = Mock::default();
        let mut camp = camp_with(1, &mut m);
        let cave = id == "minecraft:air";
        if cave {
            m.blocks.insert(at, BlockView::Air);
            m.roofed.insert(at);
        } else {
            block(&mut m, at, id);
        }
        camp.add_zone(ZoneKind::Mine, [2, 63, 2], [3, 63, 2]).unwrap();
        let dug = dig_positions(&mut camp, &m);
        assert!(!dug.contains(&[3, 63, 2]), "{id}: {dug:?}");
        assert!(dug.contains(&[2, 63, 2]), "{id}: {dug:?}");
        dig_positions(&mut camp, &m);
        let said: Vec<String> = camp.rt.notices.iter().map(|l| l.to_english()).collect();
        assert_eq!(said, [text], "{id}");
    }
}

#[test]
fn a_marked_mine_digs_beside_open_air_at_the_surface() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.add_zone(ZoneKind::Mine, [2, 63, 2], [3, 63, 3]).unwrap();
    assert_eq!(dig_positions(&mut camp, &m).len(), 4);
    assert!(camp.rt.notices.is_empty());
}

#[test]
fn a_marked_mine_leaves_ore_in_place_when_ores_are_off() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let ores = [[2, 63, 2], [3, 63, 2]];
    for p in ores {
        block(&mut m, p, "minecraft:iron_ore");
    }
    camp.add_zone(ZoneKind::Mine, [2, 63, 2], [3, 63, 3]).unwrap();
    assert!(ores.iter().all(|p| dig_positions(&mut camp, &m).contains(p)));
    camp.mining.skip_ores = true;
    let dug = dig_positions(&mut camp, &m);
    assert_eq!(dug.len(), 2, "{dug:?}");
    assert!(ores.iter().all(|p| !dug.contains(p)), "{dug:?}");
}

#[test]
fn a_marked_mine_stops_at_the_cobblestone_target_only_when_ores_are_off() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.rt.stockpiles = vec![STOCK];
    camp.add_zone(ZoneKind::Mine, [2, 63, 2], [3, 63, 3]).unwrap();
    camp.mining.keep_cobblestone = 16;
    camp.mining.skip_ores = true;
    stock(&mut m, "minecraft:cobblestone", 15);
    assert_eq!(dig_positions(&mut camp, &m).len(), 4);
    stock(&mut m, "minecraft:cobblestone", 1);
    assert!(dig_positions(&mut camp, &m).is_empty());
    camp.mining.skip_ores = false;
    assert_eq!(dig_positions(&mut camp, &m).len(), 4);
    // #334: what the miners carry is the colony's stone too.
    camp.mining.skip_ores = true;
    m.containers.get_mut(&STOCK).unwrap().clear();
    assert_eq!(dig_positions(&mut camp, &m).len(), 4);
    let id = camp.colonists[0].id;
    add(m.cargo.entry(id).or_default(), "minecraft:cobblestone", 16);
    assert!(dig_positions(&mut camp, &m).is_empty());
}

#[test]
fn a_reported_mine_hazard_stays_reported_after_a_restart_until_the_zone_is_redrawn() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    block(&mut m, [4, 63, 2], "minecraft:water");
    camp.add_zone(ZoneKind::Mine, [2, 63, 2], [3, 63, 2]).unwrap();
    dig_positions(&mut camp, &m);
    assert_eq!(camp.rt.notices.len(), 1);
    let mut loaded = camp::decode(&camp::encode(&camp)).unwrap();
    dig_positions(&mut loaded, &m);
    assert!(loaded.rt.notices.is_empty(), "{:?}", loaded.rt.notices);
    let id = loaded.zones.iter().find(|z| z.kind == ZoneKind::Mine).unwrap().id;
    loaded.remove_zone(id);
    dig_positions(&mut loaded, &m);
    loaded.add_zone(ZoneKind::Mine, [2, 63, 2], [3, 63, 2]).unwrap();
    dig_positions(&mut loaded, &m);
    assert_eq!(loaded.rt.notices.len(), 1, "a redrawn mine reports again");
}

#[test]
fn a_save_without_mine_stops_loads_with_none() {
    let old = camp::encode(&Camp::new(7, "t", [0, 64, 0]));
    assert!(!old.contains("mine_stops"));
    assert!(camp::decode(&old).unwrap().mine_stops.is_empty());
}

#[test]
fn mining_targets_clicked_on_the_page_are_saved_and_followed_by_miners() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.rt.stockpiles = vec![STOCK];
    camp.add_zone(ZoneKind::Mine, [2, 63, 2], [3, 63, 3]).unwrap();
    screens::apply(&mut camp, screens::Screen::Orders, &screens::Click::MiningKeep, false);
    screens::apply(&mut camp, screens::Screen::Orders, &screens::Click::MiningOres, false);
    let mut loaded = camp::decode(&camp::encode(&camp)).unwrap();
    assert_eq!((loaded.mining.keep_cobblestone, loaded.mining.skip_ores), (mine_ask::KEEP_STEP, true));
    loaded.rt.stockpiles = vec![STOCK];
    assert_eq!(dig_positions(&mut loaded, &m).len(), 4);
    stock(&mut m, "minecraft:cobblestone", mine_ask::KEEP_STEP);
    assert!(dig_positions(&mut loaded, &m).is_empty());
}

#[test]
fn a_break_order_uses_the_pickaxe_the_colonist_already_carries() {
    use super::jobs::BlockOrderKind;
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let id = camp.colonists[0].id;
    add(m.cargo.entry(id).or_default(), "minecraft:wooden_pickaxe", 1);
    m.blocks.insert([3, 64, 3], BlockView::Block { id: "minecraft:stone".into(), mature: false });
    camp.add_block_order(&m, 7, [3, 64, 3], BlockOrderKind::Break { expect: "minecraft:stone".into() }).unwrap();
    let stocked = std::cell::Cell::new(false);
    let done = run(&mut camp, &mut m, 4000, |_, m| {
        stocked.set(stocked.get() || m.containers[&STOCK].contains_key("minecraft:wooden_pickaxe"));
        m.broken == vec![[3, 64, 3]]
    });
    assert!(done, "{:?} / {}", m.broken, camp.colonists[0].status);
    assert!(!stocked.get(), "the carried pickaxe never went through stock");
}

#[test]
fn a_break_order_takes_the_carried_tool_before_a_better_one_in_stock() {
    use super::jobs::BlockOrderKind;
    for (block, carried, stored) in [("minecraft:stone", "minecraft:wooden_pickaxe", "minecraft:diamond_pickaxe"), ("minecraft:obsidian", "minecraft:diamond_pickaxe", "minecraft:netherite_pickaxe")] {
        let mut m = Mock::default();
        let mut camp = camp_with(1, &mut m);
        let id = camp.colonists[0].id;
        let p = [3, 64, 3];
        add(m.cargo.entry(id).or_default(), carried, 1);
        stock(&mut m, stored, 1);
        m.blocks.insert(p, BlockView::Block { id: block.into(), mature: false });
        camp.add_block_order(&m, 7, p, BlockOrderKind::Break { expect: block.into() }).unwrap();
        assert!(run(&mut camp, &mut m, 4000, |_, m| m.broken == vec![p]), "{block}: {}", camp.colonists[0].status);
        assert_eq!(m.containers[&STOCK].get(stored), Some(&1), "{block}: the stockpile tool was not fetched");
    }
}

#[test]
fn a_modded_pickaxe_the_game_accepts_breaks_a_block_that_needs_a_tier() {
    use super::jobs::BlockOrderKind;
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    m.blocks.insert([3, 64, 3], BlockView::Block { id: "minecraft:obsidian".into(), mature: false });
    stock(&mut m, "minecraft:ruby_pickaxe", 1);
    camp.add_block_order(&m, 7, [3, 64, 3], BlockOrderKind::Break { expect: "minecraft:obsidian".into() }).unwrap();
    run(&mut camp, &mut m, 200, |_, _| false);
    assert!(m.broken.is_empty(), "by its name alone the pickaxe is too weak");
    m.tool_rules.insert(("minecraft:ruby_pickaxe".into(), "minecraft:obsidian".into()), true);
    let done = run(&mut camp, &mut m, 8000, |_, m| m.broken == vec![[3, 64, 3]]);
    assert!(done, "{:?} / {}", m.broken, camp.colonists[0].status);
}

#[test]
fn an_enderman_may_not_lift_the_block_a_break_order_waits_for() {
    use super::jobs::BlockOrderKind;
    use super::mobs::enderman::blocks_pickup;
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let at = [3, 64, 3];
    m.blocks.insert(at, BlockView::Block { id: "minecraft:stone".into(), mature: false });
    let refused = |camp: &Camp| blocks_pickup("minecraft:enderman", true, false, true, camp.break_ordered(at), true);
    assert!(!refused(&camp));
    let id = camp.add_block_order(&m, 7, at, BlockOrderKind::Break { expect: "minecraft:stone".into() }).unwrap();
    assert!(refused(&camp));
    camp.cancel_block_order(id);
    assert!(!refused(&camp));
}

#[test]
fn a_miner_records_an_unscanned_nest_and_mines_around_it() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let nest = [[2, 63, 2], [3, 63, 2]];
    for p in nest {
        m.blocks.insert(p, BlockView::Block { id: "minecraft:infested_stone".into(), mature: false });
    }
    camp.add_zone(ZoneKind::Mine, [2, 62, 2], [3, 63, 3]).unwrap();
    stock(&mut m, "minecraft:wooden_shovel", 1);
    stock(&mut m, "minecraft:wooden_pickaxe", 1);
    let dug = run(&mut camp, &mut m, 8000, |_, m| m.broken.len() == 6);
    assert!(dug, "dug {} of 6: {}", m.broken.len(), camp.colonists[0].status);
    run(&mut camp, &mut m, 1000, |_, _| false);
    assert!(nest.iter().all(|p| !m.broken.contains(p)), "{:?}", m.broken);
    assert_eq!(camp.infest_sites.len(), 1);
    assert!(nest.iter().all(|p| camp.infest_sites[0].cells.contains(p)));
}

#[test]
fn a_colonist_works_a_break_order_with_the_right_tool() {
    use super::jobs::BlockOrderKind;
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    m.blocks.insert([3, 64, 3], BlockView::Block { id: "minecraft:stone".into(), mature: false });
    let kind = BlockOrderKind::Break { expect: "minecraft:stone".into() };
    camp.add_block_order(&m, 7, [3, 64, 3], kind).unwrap();
    run(&mut camp, &mut m, 200, |_, _| false);
    assert!(m.broken.is_empty(), "no pickaxe yet, nothing broken");
    stock(&mut m, "minecraft:wooden_pickaxe", 1);
    let done = run(&mut camp, &mut m, 4000, |_, m| m.broken == vec![[3, 64, 3]]);
    assert!(done, "{:?} / {}", m.broken, camp.colonists[0].status);
    run(&mut camp, &mut m, 100, |c, _| c.block_orders.is_empty());
    assert!(camp.block_orders.is_empty(), "a finished order is forgotten");
}

#[test]
fn a_block_order_breaks_at_vanilla_pace_for_the_tool_in_hand() {
    use super::jobs::BlockOrderKind;
    let ticks_with = |tool: &str| {
        let mut m = Mock::default();
        let mut camp = camp_with(1, &mut m);
        m.blocks.insert([3, 64, 3], BlockView::Block { id: "minecraft:stone".into(), mature: false });
        stock(&mut m, tool, 1);
        camp.add_block_order(&m, 7, [3, 64, 3], BlockOrderKind::Break { expect: "minecraft:stone".into() }).unwrap();
        let mut n = 0u32;
        while m.broken.is_empty() && n < 3000 {
            camp.tick(&mut m);
            m.advance();
            n += 1;
        }
        assert!(!m.broken.is_empty(), "{tool} never broke it: {}", camp.colonists[0].status);
        n
    };
    let (wood, diamond) = (ticks_with("minecraft:wooden_pickaxe"), ticks_with("minecraft:diamond_pickaxe"));
    assert!(wood >= diamond + 10, "wooden {wood} ticks, diamond {diamond} ticks");
}

#[test]
fn a_cancelled_break_order_frees_the_colonist_and_leaves_the_block() {
    use super::jobs::BlockOrderKind;
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    m.blocks.insert([3, 64, 3], BlockView::Block { id: "minecraft:stone".into(), mature: false });
    stock(&mut m, "minecraft:wooden_pickaxe", 1);
    let id = camp.add_block_order(&m, 7, [3, 64, 3], BlockOrderKind::Break { expect: "minecraft:stone".into() }).unwrap();
    assert!(camp.cancel_block_order(id));
    run(&mut camp, &mut m, 600, |_, _| false);
    assert!(m.broken.is_empty(), "{:?}", m.broken);
    assert!(!matches!(camp.colonists[0].task.as_ref().map(|t| &t.kind), Some(TaskKind::Job(JobKey::BlockOrder { .. }))));
}

#[test]
fn a_break_order_is_dropped_when_another_block_stands_there() {
    use super::jobs::BlockOrderKind;
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    m.blocks.insert([3, 64, 3], BlockView::Block { id: "minecraft:granite".into(), mature: false });
    stock(&mut m, "minecraft:wooden_pickaxe", 1);
    camp.add_block_order(&m, 7, [3, 64, 3], BlockOrderKind::Break { expect: "minecraft:stone".into() }).unwrap();
    run(&mut camp, &mut m, 600, |_, _| false);
    assert!(m.broken.is_empty(), "{:?}", m.broken);
    assert!(camp.block_orders.is_empty(), "the stale order was forgotten");
}

#[test]
fn smith_crafts_a_missing_tool_after_metallurgy() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    m.blocks.insert([4, 64, -2], BlockView::Block { id: "minecraft:crafting_table".into(), mature: false });
    camp.rt.tool_demand.insert(ToolKind::Pickaxe, 1);
    stock(&mut m, "minecraft:cobblestone", 3);
    stock(&mut m, "minecraft:stick", 2);
    run(&mut camp, &mut m, 300, |_, _| false);
    assert_eq!(in_stock(&m, "minecraft:stone_pickaxe"), 0, "no crafting before Metallurgy");
    camp.research.grant("Metallurgy");
    camp.rt.tool_demand.insert(ToolKind::Pickaxe, 1);
    let made = run(&mut camp, &mut m, 3000, |_, m| in_stock(m, "minecraft:stone_pickaxe") == 1);
    assert!(made, "{:?} / {}", m.containers[&STOCK], camp.colonists[0].status);
    assert_eq!(in_stock(&m, "minecraft:cobblestone"), 0);
    assert_eq!(in_stock(&m, "minecraft:stick"), 0);
}

#[test]
fn guard_arms_up_and_fights_while_others_flee() {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    let (guard, other) = (camp.colonists[0].id, camp.colonists[1].id);
    camp.response = super::hostility::Response::Flee;
    camp.colonists[0].priorities.set(Work::Guard, 1);
    camp.colonists[1].traits = vec![Trait::Diligent, Trait::Quick];
    stock(&mut m, "minecraft:iron_sword", 1);
    stock(&mut m, "minecraft:wooden_sword", 1);
    m.creatures.push(creature(9, "minecraft:zombie", [1.5, 64.0, 3.5], true));
    camp.tick(&mut m);
    assert!(camp.colonists[1].status.to_english().starts_with("Fleeing"), "{}", camp.colonists[1].status);
    let won = run(&mut camp, &mut m, 2000, |_, m| m.creatures.is_empty());
    assert!(won);
    // The fight ends at the next threat scan (mood, hence hit speed, decides which one).
    let i = camp.index(guard).unwrap();
    run(&mut camp, &mut m, 60, |c, _| remembers(&c.colonists[i], |e| matches!(e, EventKind::Defended { .. })));
    let g = &camp.colonists[i];
    assert!(remembers(g, |e| matches!(e, EventKind::Defended { .. })));
    assert!(g.xp.0[Work::Guard.index()] > 0);
    let _ = other;
    // Afterwards the guard takes the best sword from stock.
    let armed = run(&mut camp, &mut m, 2000, |_, m| m.equipment(guard).get(&Slot::MainHand).map(String::as_str) == Some("minecraft:iron_sword"));
    assert!(armed, "{:?}", m.equipment(guard));
}

#[test]
fn colonists_wear_the_best_armour_in_stock() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let c = camp.colonists[0].id;
    for item in ["minecraft:leather_helmet", "minecraft:iron_helmet", "minecraft:iron_chestplate", "minecraft:chainmail_leggings", "minecraft:diamond_boots"] {
        stock(&mut m, item, 1);
    }
    let dressed = run(&mut camp, &mut m, 2000, |_, m| m.equipment(c).len() == 4);
    assert!(dressed, "{:?}", m.equipment(c));
    let worn = m.equipment(c);
    assert_eq!(worn[&Slot::Head], "minecraft:iron_helmet");
    assert_eq!(worn[&Slot::Chest], "minecraft:iron_chestplate");
    assert_eq!(worn[&Slot::Legs], "minecraft:chainmail_leggings");
    assert_eq!(worn[&Slot::Feet], "minecraft:diamond_boots");
    assert_eq!(in_stock(&m, "minecraft:leather_helmet"), 1, "the worse helmet stays in stock");
}

#[test]
fn what_a_player_put_on_a_colonist_stays_and_colonists_never_choose_it() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let c = camp.colonists[0].id;
    for item in ["minecraft:carved_pumpkin", "minecraft:skeleton_skull", "minecraft:elytra"] {
        stock(&mut m, item, 1);
    }
    stock(&mut m, "minecraft:iron_boots", 1);
    let shod = run(&mut camp, &mut m, 2000, |_, m| m.equipment(c).contains_key(&Slot::Feet));
    assert!(shod, "{:?}", m.equipment(c));
    run(&mut camp, &mut m, 600, |_, _| false);
    assert!(!m.equipment(c).contains_key(&Slot::Head) && !m.equipment(c).contains_key(&Slot::Chest), "{:?}", m.equipment(c));
    assert_eq!(in_stock(&m, "minecraft:carved_pumpkin"), 1);
    assert_eq!(in_stock(&m, "minecraft:elytra"), 1);

    // By hand: the pumpkin and the elytra go on, and armour in stock does not replace them.
    m.cargo.entry(c).or_default().extend([("minecraft:carved_pumpkin".to_owned(), 1), ("minecraft:elytra".to_owned(), 1)]);
    m.equip(c, Slot::Head, Some("minecraft:carved_pumpkin")).unwrap();
    m.equip(c, Slot::Chest, Some("minecraft:elytra")).unwrap();
    stock(&mut m, "minecraft:diamond_helmet", 1);
    stock(&mut m, "minecraft:diamond_chestplate", 1);
    run(&mut camp, &mut m, 1200, |_, _| false);
    assert_eq!(m.equipment(c)[&Slot::Head], "minecraft:carved_pumpkin");
    assert_eq!(m.equipment(c)[&Slot::Chest], "minecraft:elytra");
    assert_eq!(in_stock(&m, "minecraft:diamond_helmet"), 1);
}

#[test]
fn untainted_armour_is_preferred_and_tainted_armour_costs_mood() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let c = camp.colonists[0].id;
    stock(&mut m, "minecraft:diamond_helmet", 1);
    m.tainted_stored.insert((STOCK, "minecraft:diamond_helmet".into()), 1);
    stock(&mut m, "minecraft:leather_helmet", 1);
    let dressed = run(&mut camp, &mut m, 2000, |_, m| m.equipment(c).contains_key(&Slot::Head));
    assert!(dressed);
    assert_eq!(m.equipment(c)[&Slot::Head], "minecraft:leather_helmet", "clean leather beats tainted diamond");
    run(&mut camp, &mut m, 600, |_, _| false);
    assert_eq!(in_stock(&m, "minecraft:diamond_helmet"), 1);

    // Nothing clean for the chest: the tainted piece is worn, and a clean one replaces it later.
    stock(&mut m, "minecraft:iron_chestplate", 1);
    m.tainted_stored.insert((STOCK, "minecraft:iron_chestplate".into()), 1);
    let dirty = run(&mut camp, &mut m, 2000, |_, m| m.tainted_worn(c).contains(&Slot::Chest));
    assert!(dirty, "{:?}", m.equipment(c));
    camp.social(&m, m.time);
    let with = camp.colonists[0].mood;
    m.tainted_slots.clear();
    camp.social(&m, m.time);
    assert_eq!(camp.colonists[0].mood - with, -garments::TAINTED_MOOD);
    m.tainted_slots.insert((c, Slot::Chest));
    stock(&mut m, "minecraft:leather_chestplate", 1);
    let swapped = run(&mut camp, &mut m, 2000, |_, m| m.equipment(c)[&Slot::Chest] == "minecraft:leather_chestplate");
    assert!(swapped && m.tainted_worn(c).is_empty(), "{:?}", m.equipment(c));
}

#[test]
fn an_outfit_that_forbids_taint_leaves_tainted_armour_in_stock() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let c = camp.colonists[0].id;
    camp.colonists[0].outfit = garments::Policy::soldier();
    stock(&mut m, "minecraft:iron_helmet", 1);
    m.tainted_stored.insert((STOCK, "minecraft:iron_helmet".into()), 1);
    run(&mut camp, &mut m, 1000, |_, _| false);
    assert!(m.equipment(c).is_empty() && in_stock(&m, "minecraft:iron_helmet") == 1);
}

#[test]
fn doctor_treats_an_injured_colonist() {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    let (doc, patient) = (camp.colonists[0].id, camp.colonists[1].id);
    camp.colonists[1].priorities = Priorities([0; WORKS]);
    m.health.insert(patient, (5.0, 20.0));
    m.health.insert(doc, (20.0, 20.0));
    let torso = camp.colonists[1].body.find(body::Kind::Torso, body::Side::Center).unwrap();
    camp.colonists[1].body.hurt(torso, 12.0, body::Damage::Cut);
    stock(&mut m, "minecraft:golden_apple", 1);
    let healed = run(&mut camp, &mut m, 2000, |c, _| c.colonists[1].body.needing_tend().is_empty());
    assert!(healed, "{}", camp.colonists[0].status);
    assert_eq!(camp.colonists[0].title_progress.counters.get("patients_treated"), Some(&1));
    let p = &camp.colonists[1];
    assert!(remembers(p, |e| matches!(e, EventKind::Treated { .. })));
    assert!(p.bonds.colonist(doc.0) > 0, "the patient likes the doctor");
    let visit = camp.recent.visit.as_ref().expect("the finished visit is recorded");
    assert_eq!((&visit.doctor, &visit.patient), (&camp.colonists[0].name, &camp.colonists[1].name));
    assert!(camp.recent.made.is_none());
}

#[test]
fn researcher_unlocks_masonry() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    m.blocks.insert([3, 64, -3], BlockView::Block { id: "minecraft:lectern".into(), mature: false });
    stock(&mut m, "minecraft:paper", 80);
    stock(&mut m, "minecraft:stone_bricks", 32);
    camp.rt.stockpiles = vec![STOCK];
    assert!(camp.add_order(blueprint::hut(Work::Farm, 3), [30, 64, 30], 0, None).is_err(), "stone huts need Masonry");
    research_tree::start(&mut camp, &mut m, "masonry", 0).unwrap();
    assert_eq!(in_stock(&m, "minecraft:stone_bricks"), 0, "the cost left the stockpile");
    let done = run(&mut camp, &mut m, 40_000, |c, _| c.research.has("Masonry"));
    assert!(done, "{:?} / {}", camp.research, camp.colonists[0].status);
    assert!(in_stock(&m, "minecraft:paper") < 80);
    assert!(camp.add_order(blueprint::hut(Work::Farm, 3), [30, 64, 30], 0, None).is_ok());
}

#[test]
fn rancher_breeds_and_shears_in_a_pasture() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.add_zone(ZoneKind::Pasture, [5, 64, -9], [9, 65, -4]).unwrap();
    m.creatures.push(creature(1, "minecraft:cow", [6.5, 64.0, -6.5], false));
    m.creatures.push(creature(2, "minecraft:cow", [8.5, 64.0, -5.5], false));
    m.creatures.push(creature(3, "minecraft:sheep", [7.5, 64.0, -8.5], false));
    stock(&mut m, "minecraft:wheat", 4);
    stock(&mut m, "minecraft:shears", 1);
    camp.research.grant("Husbandry");
    let done = run(&mut camp, &mut m, 4000, |_, m| m.fed.len() == 2 && in_stock(m, "minecraft:white_wool") == 1);
    assert!(done, "fed {:?}, stock {:?}, {}", m.fed, m.containers[&STOCK], camp.colonists[0].status);
    assert_eq!(in_stock(&m, "minecraft:wheat"), 2);
}

#[test]
fn operator_works_only_authorized_machines() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.colonists[0].priorities.set(Work::Operate, 1);
    let at = [-5, 64, -5];
    m.containers.insert(at, Counts::new());
    stock(&mut m, "minecraft:iron_ore", 10);
    let id = camp.add_machine(at, "minecraft:iron_ore", Face::Up, "minecraft:iron_ingot", Face::Down, None);
    run(&mut camp, &mut m, 400, |_, _| false);
    assert!(m.containers[&at].is_empty(), "not authorized yet");
    camp.machines.iter_mut().find(|x| x.id == id).unwrap().authorized = true;
    let loaded = run(&mut camp, &mut m, 2000, |_, m| m.containers[&at].get("minecraft:iron_ore") == Some(&10));
    assert!(loaded, "{:?}", m.containers[&at]);
    let mach = m.containers.get_mut(&at).unwrap();
    mach.remove("minecraft:iron_ore");
    add(mach, "minecraft:iron_ingot", 3);
    let unloaded = run(&mut camp, &mut m, 2000, |_, m| in_stock(m, "minecraft:iron_ingot") == 3);
    assert!(unloaded);
    assert!(camp.colonists[0].xp.0[Work::Operate.index()] >= 2);
}

#[test]
fn hiring_needs_a_hut_and_huts_upgrade() {
    let mut m = Mock::default();
    let mut camp = camp_with(3, &mut m);
    let c = camp.colonists[0].id;
    assert!(camp.hire(c, Work::Farm).is_err(), "no farm hut yet");
    let bp = blueprint::hut(Work::Farm, 1);
    let origin = [20, 64, 20];
    let order = camp.add_order(bp.clone(), origin, 0, None).unwrap();
    let o = camp.orders.iter().find(|o| o.id == order).unwrap().clone();
    for (i, p) in bp.parts.iter().enumerate() {
        m.blocks.insert(o.part_pos(i), BlockView::Block { id: p.block.clone(), mature: false });
    }
    camp.plan(&m);
    assert_eq!(camp.workplaces.len(), 1, "the finished hut became a workplace");
    let wp = camp.workplaces[0].id;
    assert_eq!(camp.hire(c, Work::Farm), Ok(wp));
    assert_eq!(camp.colonists[0].priorities.get(Work::Farm), Some(1));
    assert_eq!(camp.colonists[0].hired, Some(Work::Farm));
    // Tier 1 has room for two.
    assert!(camp.hire(camp.colonists[1].id, Work::Farm).is_ok());
    assert!(camp.hire(camp.colonists[2].id, Work::Farm).is_err(), "full");
    let up = camp.upgrade(wp, None, |_, _, _| None).unwrap();
    assert!(camp.upgrade(wp, None, |_, _, _| None).is_err(), "already upgrading");
    let o = camp.orders.iter().find(|o| o.id == up).unwrap().clone();
    // The crew clears the old walls inside the new footprint (the board asks for it).
    let new: Vec<Pos> = (0..o.blueprint.parts.len()).map(|i| o.part_pos(i)).collect();
    camp.plan(&m);
    let clears = |camp: &Camp| camp.rt.board.iter().filter_map(|j| match j.key { JobKey::Clear { pos, .. } => Some(pos), _ => None }).collect::<Vec<Pos>>();
    assert!(clears(&camp).is_empty(), "the old hut stands while the materials are missing");
    assert!(camp.rt.build_supply.is_waiting(up));
    let bill = o.blueprint.bill();
    m.containers.insert(STOCK, bill.into_iter().map(|(k, n)| (k, n + 600)).collect());
    camp.plan(&m);
    assert!(!clears(&camp).is_empty(), "the upgrade clears the old hut once the materials are there");
    while !clears(&camp).is_empty() {
        for p in clears(&camp) {
            assert!(!new.iter().zip(&o.blueprint.parts).any(|(at, part)| *at == p && m.block(p).id() == Some(part.block.as_str())), "a block already right stays");
            m.blocks.insert(p, BlockView::Air);
        }
        camp.plan(&m);
    }
    for (i, p) in o.blueprint.parts.iter().enumerate() {
        m.blocks.insert(o.part_pos(i), BlockView::Block { id: p.block.clone(), mature: false });
    }
    camp.plan(&m);
    let w = &camp.workplaces[0];
    assert_eq!((w.tier, w.upgrading), (2, None));
    assert!(camp.hire(camp.colonists[2].id, Work::Farm).is_ok(), "tier 2 has room for three");
    assert!(camp.fire(c));
    assert_eq!(camp.colonists[0].priorities.get(Work::Farm), Some(3));
}

#[test]
fn hired_work_comes_first() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    m.blocks.insert([2, 63, 2], BlockView::Block { id: "minecraft:farmland".into(), mature: false });
    camp.add_zone(ZoneKind::Farm, [2, 63, 2], [2, 63, 2]).unwrap();
    stock(&mut m, "minecraft:wheat_seeds", 4);
    stock(&mut m, "minecraft:oak_planks", 4);
    camp.add_order(Blueprint::named("workshop").unwrap(), [-20, 64, 0], 0, None).unwrap();
    camp.colonists[0].priorities.set(Work::Build, 2);
    camp.colonists[0].priorities.set(Work::Farm, 4);
    camp.colonists[0].hired = Some(Work::Farm);
    camp.tick(&mut m);
    assert!(matches!(camp.colonists[0].task.as_ref().map(|t| &t.kind), Some(TaskKind::Job(JobKey::Plant { .. }))));
}

#[test]
fn unload_suspends_with_intent_and_load_resumes() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let c = camp.colonists[0].id;
    m.blocks.insert([2, 63, 9], BlockView::Block { id: "minecraft:farmland".into(), mature: false });
    camp.add_zone(ZoneKind::Farm, [2, 63, 9], [2, 63, 9]).unwrap();
    stock(&mut m, "minecraft:wheat_seeds", 4);
    camp.tick(&mut m);
    let key = match camp.colonists[0].task.as_ref().map(|t| t.kind.clone()) {
        Some(TaskKind::Job(k)) => k,
        other => panic!("no job: {other:?}"),
    };
    let at = m.pos.remove(&c).unwrap();
    m.time += 1;
    camp.tick(&mut m);
    assert_eq!(camp.colonists[0].intent, Some(key.clone()));
    assert!(camp.rt.claims.is_empty() && camp.rt.reserved.is_empty(), "nothing held while away");
    assert!(remembers(&camp.colonists[0], |e| *e == EventKind::Suspended));
    // It survives a save.
    let back = decode(&encode(&camp)).unwrap();
    assert_eq!(back.colonists[0].intent, Some(key.clone()));
    m.pos.insert(c, at);
    m.time += 1;
    camp.tick(&mut m);
    assert!(remembers(&camp.colonists[0], |e| *e == EventKind::Resumed));
    let resumed = matches!(camp.colonists[0].task.as_ref().map(|t| &t.kind), Some(TaskKind::Job(k)) if *k == key)
        || camp.colonists[0].order == Some(DirectOrder::Prioritize(key));
    assert!(resumed);
}

#[test]
fn death_leaves_a_memorial_and_mourners() {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    let (a, b) = (camp.colonists[0].id, camp.colonists[1].id);
    camp.gain(0, Work::Build, 12, 5);
    camp.died(a, "minecraft:zombie", [1, 64, 1], 100);
    assert_eq!(camp.colonists.len(), 1);
    let mem = &camp.memorials[0];
    assert_eq!((mem.name.as_str(), mem.cause.as_str(), mem.died), ("C0", "minecraft:zombie", 100));
    assert!(mem.remembered.iter().any(|r| r.contains("Builder level 3")), "{:?}", mem.remembered);
    let other = &camp.colonists[camp.index(b).unwrap()];
    assert!(remembers(other, |e| matches!(e, EventKind::SawDeath { name } if name == "C0")));
}

#[test]
fn new_colonists_start_in_underwear_only_and_death_leaves_it_on_the_body() {
    use super::apparel::Layer;
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    let (a, b) = (camp.colonists[0].id, camp.colonists[1].id);
    for c in &camp.colonists {
        assert_eq!(c.apparel.layers(), vec![Layer::Underwear]);
        assert!(c.apparel.underwear_only());
    }
    // Clothes put on (AP1) come off at death; the underwear stays on the memorial and cannot be removed.
    camp.colonists[0].apparel.put_on(Layer::Middle);
    camp.colonists[0].apparel.put_on(Layer::Outer);
    assert!(!camp.colonists[0].apparel.take_off(Layer::Underwear));
    camp.died(a, "minecraft:zombie", [1, 64, 1], 100);
    assert_eq!(camp.memorials[0].apparel.layers(), vec![Layer::Underwear]);
    // Stripping the living (undress paths, tainted clothes) leaves the underwear.
    let i = camp.index(b).unwrap();
    camp.colonists[i].apparel.put_on(Layer::Headgear);
    camp.colonists[i].apparel.strip();
    assert!(camp.colonists[i].apparel.wears(Layer::Underwear));
    assert!(camp.colonists[i].apparel.underwear_only());
}

#[test]
fn colonists_and_memorials_saved_before_apparel_load_as_they_looked() {
    use super::apparel::Layer;
    let mut m = Mock::default();
    let camp = camp_with(1, &mut m);
    let mut v = serde_json::to_value(&camp.colonists[0]).unwrap();
    // A new colonist saves its underwear-only state and reads it back.
    let back: Colonist = serde_json::from_value(v.clone()).unwrap();
    assert!(back.apparel.underwear_only());
    // An old save has no apparel field: the colonist keeps its job outfit over the underwear.
    v.as_object_mut().unwrap().remove("apparel");
    let old: Colonist = serde_json::from_value(v).unwrap();
    assert_eq!(old.apparel.layers(), vec![Layer::Underwear, Layer::Middle]);
    // An old memorial is only ever shown in its underwear.
    let mem: people::Memorial = serde_json::from_str(r#"{"name":"Old","died":1,"at":[0,0,0],"cause":"x","level":1,"profession":null,"remembered":[]}"#).unwrap();
    assert_eq!(mem.apparel.layers(), vec![Layer::Underwear]);
}

#[test]
fn levels_perks_and_speed() {
    assert_eq!(people::xp_for(1), 0);
    assert_eq!(people::xp_for(3), 12);
    assert_eq!(people::level_for(11), 2);
    assert_eq!(people::level_for(12), 3);
    assert_eq!(people::level_for(10_000), people::MAX_LEVEL);
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.colonists[0].traits = vec![Trait::Friendly, Trait::BigEater];
    let slow = camp.colonists[0].speed(Work::Build);
    camp.gain(0, Work::Build, 12, 1);
    let c = &camp.colonists[0];
    assert_eq!(c.skill(Work::Build), 3);
    assert!(c.has_perk("Steady Hands"));
    assert_eq!(c.memory.count("level-ups"), 2);
    assert!(c.speed(Work::Build) > slow, "skill makes work faster");
    assert!(camp.colonists[0].level() >= 2);
    // Traits never come in opposed pairs and are fixed by the UUID.
    for seed in 0..4096u128 {
        let t = Trait::pick(seed * 7919);
        assert_eq!(t.len(), 2);
        assert_ne!(t[0], t[1]);
        assert!(!(t.contains(&Trait::Brave) && t.contains(&Trait::Timid)));
        assert_eq!(t, Trait::pick(seed * 7919));
    }
}

#[test]
fn memory_keeps_recent_events_and_counts_the_rest() {
    let mut mem = people::Memory::default();
    for t in 0..100 {
        mem.record(t, EventKind::Built { what: "hut".into() });
    }
    assert_eq!(mem.recent.len(), people::MEMORY_CAP);
    assert_eq!(mem.count("buildings"), 100);
    assert_eq!(mem.recent.back().unwrap().time, 99);
}

#[test]
fn friends_rivals_and_players() {
    let mut m = Mock::default();
    let mut camp = camp_with(4, &mut m);
    let ids: Vec<ColonistId> = camp.colonists.iter().map(|c| c.id).collect();
    for c in camp.colonists.iter_mut() {
        c.traits = vec![Trait::Diligent, Trait::Quick];
    }
    camp.colonists[2].traits = vec![Trait::Prickly, Trait::Quick];
    camp.colonists[3].traits = vec![Trait::Prickly, Trait::Diligent];
    camp.bond(ids[0], ids[1], 30, super::people::CauseKind::Worked, 1);
    camp.bond(ids[0], ids[1], 30, super::people::CauseKind::Worked, 2);
    assert!(remembers(&camp.colonists[0], |e| matches!(e, EventKind::Friend { name } if name == "C1")));
    assert!(remembers(&camp.colonists[1], |e| matches!(e, EventKind::Friend { name } if name == "C0")));
    // Two prickly colonists sharing work fall out.
    for t in 0..5 {
        camp.bond(ids[2], ids[3], 10, super::people::CauseKind::Worked, t);
    }
    assert!(camp.colonists[2].bonds.colonist(ids[3].0) <= -40);
    assert!(remembers(&camp.colonists[3], |e| matches!(e, EventKind::Rival { .. })));
    // Players: gifts warm, harm cools, and a colonist won't take orders from someone it resents.
    let (friend, foe) = (11u128, 12u128);
    camp.gifted(ids[0], friend, "minecraft:bread", 3);
    assert!(camp.colonists[0].bonds.player(friend) > 0);
    assert!(camp.obeys(ids[0], foe));
    for t in 0..3 {
        camp.attacked(ids[0], "player", Some(foe), 3.0, t);
    }
    assert!(!camp.obeys(ids[0], foe));
    assert!(camp.obeys(ids[0], friend));
}

#[test]
fn working_side_by_side_builds_friendships() {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    for x in 2..8 {
        m.blocks.insert([x, 63, 2], BlockView::Block { id: "minecraft:farmland".into(), mature: false });
    }
    camp.add_zone(ZoneKind::Farm, [2, 63, 2], [7, 63, 2]).unwrap();
    stock(&mut m, "minecraft:wheat_seeds", 12);
    run(&mut camp, &mut m, 3000, |_, m| (2..8).all(|x| m.block([x, 64, 2]).id().is_some()));
    let b = camp.colonists[1].id.0;
    assert!(camp.colonists[0].bonds.colonist(b) > 0, "{:?}", camp.colonists[0].bonds);
}

#[test]
fn combined_haul_carries_several_deliveries_in_one_trip() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let bp = Blueprint { name: "mix".into(), parts: vec![
        blueprint::Part { at: [0, 0, 0], block: "minecraft:oak_planks".into(), item: "minecraft:oak_planks".into(), facing: None, props: Vec::new() },
        blueprint::Part { at: [1, 0, 0], block: "minecraft:cobblestone".into(), item: "minecraft:cobblestone".into(), facing: None, props: Vec::new() },
        blueprint::Part { at: [2, 0, 0], block: "minecraft:glass".into(), item: "minecraft:glass".into(), facing: None, props: Vec::new() },
    ], style: None, graves: Vec::new(), volume: None };
    stock(&mut m, "minecraft:oak_planks", 1);
    stock(&mut m, "minecraft:cobblestone", 1);
    stock(&mut m, "minecraft:glass", 1);
    m.containers.insert(STAGING, Counts::new());
    camp.add_order(bp, [0, 64, -10], 0, Some(STAGING)).unwrap();
    camp.colonists[0].priorities.set(Work::Build, 0);
    camp.tick(&mut m);
    let task = camp.colonists[0].task.as_ref().expect("a haul");
    assert!(matches!(task.kind, TaskKind::Job(JobKey::Deliver { .. })));
    assert_eq!(task.extra.len(), 2, "all three deliveries in one trip");
    let delivered = run(&mut camp, &mut m, 500, |_, m| m.containers[&STAGING].values().sum::<u32>() == 3);
    assert!(delivered);
}

#[test]
fn a_miner_keeps_working_until_full_then_unloads() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.rt.stockpiles = vec![STOCK];
    let id = camp.colonists[0].id;
    m.cargo.entry(id).or_default().insert("minecraft:cobblestone".into(), 200);
    stock(&mut m, "minecraft:cobblestone", camp::UNLOAD_BATCH);
    let job = jobs::Job { key: JobKey::Dig { pos: [0, 63, 0] }, at: [0, 63, 0], urgent: false, detail: jobs::Detail::Dig { tool: ToolKind::Pickaxe, ticks: 20 } };
    m.free_slots.insert(id, 3);
    let (cargo, uses) = camp.cargo_for(0, &m, &job);
    assert!(uses);
    assert_eq!(cargo.get("minecraft:cobblestone"), Some(&200));
    m.free_slots.insert(id, 0);
    let (cargo, uses) = camp.cargo_for(0, &m, &job);
    assert!(!uses);
    assert_eq!(cargo.get("minecraft:cobblestone"), Some(&200));
}

#[test]
fn a_miner_takes_a_batch_in_before_its_pack_is_full_when_the_stockpile_is_short() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.rt.stockpiles = vec![STOCK];
    let id = camp.colonists[0].id;
    m.free_slots.insert(id, 3);
    let job = jobs::Job { key: JobKey::Dig { pos: [0, 63, 0] }, at: [0, 63, 0], urgent: false, detail: jobs::Detail::Dig { tool: ToolKind::Pickaxe, ticks: 20 } };
    let uses = |camp: &Camp, m: &Mock| camp.cargo_for(0, m, &job).1;
    add(m.cargo.entry(id).or_default(), "minecraft:cobblestone", camp::UNLOAD_BATCH - 1);
    assert!(uses(&camp, &m), "less than a batch is not worth the walk");
    add(m.cargo.entry(id).or_default(), "minecraft:cobblestone", 1);
    assert!(!uses(&camp, &m), "an empty stockpile takes the batch");
    stock(&mut m, "minecraft:cobblestone", camp::UNLOAD_BATCH);
    assert!(uses(&camp, &m), "a stocked one lets it dig on");
    camp.wants.insert("minecraft:cobblestone".into(), 64);
    assert!(!uses(&camp, &m), "under the keep minimum it is still short");
    camp.wants.clear();
    m.containers.get_mut(&STOCK).unwrap().clear();
    m.cargo.entry(id).or_default().clear();
    add(m.cargo.entry(id).or_default(), "minecraft:ladder", 64);
    assert!(uses(&camp, &m), "its own supplies stay with it");
}

#[test]
fn a_load_a_digger_keeps_does_not_count_as_on_its_way_to_a_site() {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    let parts = (0..8).map(|x| blueprint::Part { at: [x, 0, 0], block: "minecraft:cobblestone".into(), item: "minecraft:cobblestone".into(), facing: None, props: Vec::new() }).collect();
    let bp = Blueprint { name: "row".into(), parts, style: None, graves: Vec::new(), volume: None };
    stock(&mut m, "minecraft:cobblestone", 8);
    m.containers.insert(STAGING, Counts::new());
    camp.add_order(bp, [0, 64, -10], 0, Some(STAGING)).unwrap();
    let miner = camp.colonists[1].id;
    m.cargo.entry(miner).or_default().insert("minecraft:cobblestone".into(), 64);
    camp.colonists[1].task = Some(Task::new(TaskKind::Job(JobKey::Dig { pos: [0, 63, 8] }), vec![jobs::Stage::new([0, 64, 8], jobs::Action::Hold)], vec![], 0));
    camp.plan(&m);
    assert!(camp.rt.board.iter().any(|j| matches!(j.key, JobKey::Deliver { .. })), "{:?}", camp.rt.board);
    // Asleep with it, the digger still keeps it.
    camp.colonists[1].task = Some(Task::new(TaskKind::Sleep, vec![jobs::Stage::new([0, 64, 8], jobs::Action::Hold)], vec![], 0));
    camp.plan(&m);
    assert!(camp.rt.board.iter().any(|j| matches!(j.key, JobKey::Deliver { .. })), "{:?}", camp.rt.board);
}

#[test]
fn food_sown_from_a_pack_takes_its_rot_record_along() {
    const POTATO: &str = "minecraft:potato";
    let (mut camp, mut m, id) = ripe_row(1, "minecraft:potatoes", 0);
    m.pos.insert(id, [2.0, 64.0, 2.0]);
    // One call of `step_carry` then ages a lot by about a day.
    camp.rt.rot_scale = 40.0;
    let recorded = |camp: &Camp| camp.rt.carry.get(&id).and_then(|c| c.get(POTATO)).map_or(0, |l| l.iter().map(|l| l.n).sum());
    for day in 1..=60u64 {
        let now = day * 24_000;
        let before = m.cargo.get(&id).cloned().unwrap_or_default();
        add(m.cargo.entry(id).or_default(), POTATO, 2);
        camp.picked_lots(id, &before, &m.cargo[&id], now);
        assert_eq!(recorded(&camp), 2, "day {day}");
        // One is sown, the other stored.
        m.cargo.get_mut(&id).unwrap().insert(POTATO.into(), 1);
        camp.step_carry(&mut m, now);
        assert_eq!(held(&m, id, POTATO), 1, "day {day}: a potato was taken as spoiled");
        m.cargo.get_mut(&id).unwrap().remove(POTATO);
        camp.ledger_put(id, STOCK, POTATO, 1, now);
    }
    assert_eq!(camp.rt.spoiled, 0);
    let stored = &camp.ledger.at(STOCK).unwrap().lots[POTATO];
    assert_eq!(stored.iter().map(|l| l.n).sum::<u32>(), 60);
    assert!(stored.iter().all(|l| l.rot < 0.1), "{stored:?}");
}

#[test]
fn food_taken_out_of_a_pack_cannot_spoil_what_comes_after() {
    const POTATO: &str = "minecraft:potato";
    let (mut camp, mut m, id) = ripe_row(1, "minecraft:potatoes", 0);
    m.pos.insert(id, [2.0, 64.0, 2.0]);
    camp.rt.rot_scale = 40.0;
    add(m.cargo.entry(id).or_default(), POTATO, 10);
    camp.picked_lots(id, &Counts::new(), &m.cargo[&id], 24_000);
    // A player takes them; later the colonist is handed ten fresh ones.
    m.cargo.get_mut(&id).unwrap().remove(POTATO);
    camp.step_carry(&mut m, 48_000);
    add(m.cargo.entry(id).or_default(), POTATO, 10);
    for day in 3..60u64 {
        camp.step_carry(&mut m, day * 24_000);
    }
    assert_eq!((held(&m, id, POTATO), camp.rt.spoiled), (10, 0));
}

#[test]
fn stone_nobody_can_bring_in_does_not_count_toward_the_target() {
    const STONE: &str = "minecraft:cobblestone";
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    camp.rt.stockpiles = vec![STOCK];
    let id = camp.colonists[1].id;
    add(m.cargo.entry(id).or_default(), STONE, 40);
    assert_eq!(camp.stock_and_packs(&m, STONE), 40);
    camp.colonists[1].drafted = true;
    assert_eq!(camp.stock_and_packs(&m, STONE), 0, "drafted");
    camp.colonists[1].drafted = false;
    camp.rt.downed.push(id);
    assert_eq!(camp.stock_and_packs(&m, STONE), 0, "downed");
    camp.rt.downed.clear();
    camp.colonists[1].prisoner = Some(prison::Prisoner { id: 1, kind: prison::Kind::Raider, resistance: 1.0, order: prison::Order::ReduceResistance, mood: 0, food: 1.0, cot: [0, 64, 0], break_in: 1.0, since_talk: 0, faction: None, guilty_until: 0, was_colonist: false, factionless: false, was_turned_captive: false });
    assert_eq!(camp.stock_and_packs(&m, STONE), 0, "jailed");
    camp.colonists[1].prisoner = None;
    camp.colonists[1].task = Some(Task::new(TaskKind::Job(JobKey::Place { order: 1, part: 0 }), vec![jobs::Stage::new([0, 64, 8], jobs::Action::Hold)], vec![], 0));
    assert_eq!(camp.stock_and_packs(&m, STONE), 0, "held for a build");
}

#[test]
fn a_miner_digs_on_when_no_stockpile_has_room_for_the_batch() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.rt.stockpiles = vec![STOCK];
    let id = camp.colonists[0].id;
    m.free_slots.insert(id, 3);
    add(m.cargo.entry(id).or_default(), "minecraft:cobblestone", camp::UNLOAD_BATCH);
    let job = jobs::Job { key: JobKey::Dig { pos: [0, 63, 0] }, at: [0, 63, 0], urgent: false, detail: jobs::Detail::Dig { tool: ToolKind::Pickaxe, ticks: 20 } };
    assert!(!camp.cargo_for(0, &m, &job).1);
    m.full.push(STOCK);
    assert!(camp.cargo_for(0, &m, &job).1);
}

#[test]
fn a_harvest_deposit_keeps_only_the_seeds_it_will_sow() {
    let (mut camp, mut m, id) = ripe_row(1, "minecraft:wheat", 64);
    add(m.cargo.entry(id).or_default(), "minecraft:wheat", camp::UNLOAD_BATCH);
    add(m.cargo.entry(id).or_default(), "minecraft:wheat_seeds", 30);
    let sow = |x: i32| jobs::Job { key: JobKey::Plant { pos: [x, 63, 2] }, at: [x, 63, 2], urgent: false, detail: jobs::Detail::Plant { seed: "minecraft:wheat_seeds".into() } };
    camp.rt.board = vec![sow(2), sow(3)];
    let (load, uses) = camp.cargo_for(0, &m, &jobs::Job { key: JobKey::Harvest { pos: [2, 64, 2] }, at: [2, 64, 2], urgent: false, detail: jobs::Detail::Harvest });
    assert!(!uses);
    assert_eq!(load.get("minecraft:wheat_seeds"), Some(&28));
}

#[test]
fn a_haul_trip_conserves_every_item_and_beats_the_old_load() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let parts = (0..40).map(|x| blueprint::Part { at: [x, 0, 0], block: "minecraft:oak_planks".into(), item: "minecraft:oak_planks".into(), facing: None, props: Vec::new() }).collect();
    let bp = Blueprint { name: "row".into(), parts, style: None, graves: Vec::new(), volume: None };
    stock(&mut m, "minecraft:oak_planks", 40);
    m.containers.insert(STAGING, Counts::new());
    camp.add_order(bp, [0, 64, -10], 0, Some(STAGING)).unwrap();
    camp.colonists[0].priorities.set(Work::Build, 0);
    camp.tick(&mut m);
    let task = camp.colonists[0].task.as_ref().expect("a haul");
    assert!(task.reserved.iter().map(|r| r.2).sum::<u32>() > people::carry(camp.colonists[0].skill(Work::Haul)));
    let total = |m: &Mock| m.containers.values().chain(m.cargo.values()).map(|c| c.get("minecraft:oak_planks").copied().unwrap_or(0)).sum::<u32>();
    let delivered = run(&mut camp, &mut m, 500, |_, m| {
        assert_eq!(total(m), 40);
        m.containers[&STAGING].get("minecraft:oak_planks") == Some(&40)
    });
    assert!(delivered);
}

#[test]
fn stand_spot_avoids_others_and_stays_in_reach() {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    let target = [0, 64, 0];
    let planned = [2, 64, 0];
    assert_eq!(camp.stand_spot(&m, target, planned, 0), planned);
    camp.colonists[1].task = Some(Task {
        kind: TaskKind::Order,
        stages: vec![jobs::Stage::new(planned, jobs::Action::Hold)].into(),
        reserved: vec![],
        extra: vec![],
        best: 0.0,
        since: 0,
        trod: vec![],
        trod_at: 0,
        walked_at: 0,
        rewalked: false,
        worked: 0,
        last_at: None,
        rescued: false, repathed: false, bench: None, dig_rate: None, dug: 0.0, stood_at: [0.0; 3], stood: 0, step_asides: 0,
    });
    let other = camp.stand_spot(&m, target, planned, 0);
    assert_ne!(other, planned);
    let (dx, dz) = (other[0] - target[0], other[2] - target[2]);
    assert!(dx * dx + dz * dz <= 10, "{other:?}");
    // Not standable (solid): somewhere else.
    m.blocks.insert(planned, BlockView::Block { id: "minecraft:stone".into(), mature: false });
    camp.colonists[1].task = None;
    assert_ne!(camp.stand_spot(&m, target, planned, 0), planned);
}

#[test]
fn research_raises_the_cap() {
    let mut camp = Camp::new(1, "Cap", CENTER);
    assert_eq!(camp.cap(), MAX_COLONISTS);
    camp.research.grant("Community");
    assert_eq!(camp.cap(), 50, "the Outpost node: cap level 2 (MineColonies' 50)");
    camp.research.grant("Township");
    assert_eq!(camp.cap(), 100, "the Hamlet node: cap level 3");
    for k in 0..100 {
        assert!(camp.recruit(k as u128, "x", 0).is_some());
    }
    assert!(camp.recruit(999, "y", 0).is_none());
}

#[test]
fn couriers_carry_surplus_to_a_sister_site() {
    let mut m = Mock::default();
    let mut home = camp_with(3, &mut m);
    for c in &mut home.colonists {
        c.priorities.set(Work::Haul, 1);
    }
    let far = [40, 64, 0];
    m.containers.insert(far, Counts::new());
    let mut other = Camp::new(7, "Far", [40, 64, 0]);
    other.add_zone(ZoneKind::Stockpile, far, far).unwrap();
    other.wants.insert("minecraft:oak_log".into(), 20);
    home.wants.insert("minecraft:oak_log".into(), 4);
    stock(&mut m, "minecraft:oak_log", 16);
    other.plan(&m);
    assert_eq!(other.rt.needs.get("minecraft:oak_log"), Some(&20));
    for _ in 0..600 {
        home.rt.sisters = other.export().into_iter().map(Into::into).collect();
        home.tick(&mut m);
        m.advance();
    }
    assert_eq!(m.containers[&far].get("minecraft:oak_log"), Some(&12), "surplus moved, the home target kept");
    assert_eq!(in_stock(&m, "minecraft:oak_log"), 4);
    // More than enough at home, three couriers: exactly the target arrives, nothing extra on the road.
    stock(&mut m, "minecraft:oak_log", 40);
    for t in 0..1200 {
        if t % 200 == 0 {
            other.plan(&m);
        }
        home.rt.sisters = other.export().into_iter().map(Into::into).collect();
        home.tick(&mut m);
        m.advance();
    }
    assert_eq!(m.containers[&far].get("minecraft:oak_log"), Some(&20), "the target, no more");
    assert_eq!(total(&m, "minecraft:oak_log"), 56, "nothing lost");
}

#[test]
fn haulers_collect_loose_items_and_idle_hands_return_tools() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let c = camp.colonists[0].id;
    m.loose.push(Loose { handle: 5, item: "minecraft:iron_pickaxe".into(), count: 1, pos: [3.5, 64.0, -4.5] });
    m.loose.push(Loose { handle: 6, item: "minecraft:bread".into(), count: 6, pos: [-2.5, 64.0, 2.5] });
    m.equipment.entry(c).or_default().insert(Slot::MainHand, "minecraft:stone_shovel".into());
    let done = run(&mut camp, &mut m, 2000, |_, m| {
        in_stock(m, "minecraft:iron_pickaxe") == 1 && in_stock(m, "minecraft:bread") == 3 && in_stock(m, "minecraft:stone_shovel") == 1
    });
    assert!(done, "{:?} / {:?}", m.containers[&STOCK], m.equipment(c));
    assert!(m.loose.is_empty());
    assert_eq!(m.cargo(c).get("minecraft:bread"), Some(&3), "three meals stay in the pack");
    // A hired miner keeps its pickaxe in hand.
    camp.colonists[0].hired = Some(Work::Mine);
    m.equipment.entry(c).or_default().insert(Slot::MainHand, "minecraft:stone_pickaxe".into());
    run(&mut camp, &mut m, 300, |_, _| false);
    assert_eq!(m.equipment(c).get(&Slot::MainHand).map(String::as_str), Some("minecraft:stone_pickaxe"));
}

#[test]
fn screens_roster_priorities_stock_research() {
    use super::screens::{self, Click, Live, Screen};
    let mut m = Mock::default();
    let mut camp = camp_with(3, &mut m);
    let live = Live { health: vec![(ColonistId(1), 15.0, 20.0)], stock: [("minecraft:oak_log".to_string(), 80)].into(), ..Default::default() };
    // The citizens tab: one row per colonist, a press opens their screen.
    let (view, targets) = super::ui::build::view(&camp, Screen::Citizens, camp.owner, &live, 0).unwrap();
    let super::ui::view::Body::Citizens(roster) = &view.body else { panic!("the citizens tab") };
    assert_eq!((roster.rows.len(), roster.more), (3, 0));
    let first = camp.colonists[0].id;
    let press = |row: u16| super::ui::build::resolve(&targets, super::ui::ids::Id::new(super::ui::ids::Act::OpenCitizen, row));
    assert_eq!(press(0), Some(Click::Open(Screen::Colonist(first))));
    assert_eq!(press(3), None, "a row the window doesn't have");
    // A colonist's level shows in the body sheet's title.
    let lvl = camp.colonists[0].level();
    use super::ui::paper_tests::{built, en};
    assert!(en(&built(&camp, Screen::Colonist(first), &live).0.title).ends_with(&format!("level {lvl}")));
    // The skills tab: a press on a skill steps its priority, left forward and right back.
    let (_, targets) = built(&camp, super::ui::body::open(first, &super::ui::body::SKILLS), &live);
    let click = targets.clicks().find(|c| **c == Click::Priority { id: first, work: Work::Guard }).cloned().unwrap();
    assert_eq!(camp.colonists[0].priorities.0[Work::Guard.index()], 0);
    assert_eq!(screens::apply(&mut camp, Screen::Colonist(first), &click, false), Some(Screen::Colonist(first)));
    assert_eq!(camp.colonists[0].priorities.0[Work::Guard.index()], 1);
    screens::apply(&mut camp, Screen::Colonist(first), &click, true);
    screens::apply(&mut camp, Screen::Colonist(first), &click, true);
    assert_eq!(camp.colonists[0].priorities.0[Work::Guard.index()], 4);
    // Stock: the window lists the real count.
    let (stock, _) = super::ui::build::view(&camp, Screen::Stock, camp.owner, &live, 0).unwrap();
    let super::ui::view::Body::Stock(stock) = stock.body else { panic!("the stock window") };
    let super::ui::paper::Row::Goods { value, .. } = stock.rows.iter().find(|r| matches!(r, super::ui::paper::Row::Goods { .. })).expect("an item row") else { unreachable!() };
    assert_eq!(super::ui::paper_tests::en(value), "80 in stock");
    // Research: choosing a topic and pressing Start asks for it to start (the camp's tick answers); close returns None.
    let targets = |camp: &Camp| super::ui::build::view(camp, Screen::Research, camp.owner, &live, 0).unwrap().1;
    let press = |camp: &Camp, act| super::ui::build::resolve(&targets(camp), super::ui::ids::Id::new(act, 0)).unwrap();
    let pick = press(&camp, super::ui::ids::Act::ResearchSelect);
    screens::apply(&mut camp, Screen::Research, &pick, false);
    let start = press(&camp, super::ui::ids::Act::ResearchStart);
    let Click::ResearchStart(t) = start else { panic!("{start:?}") };
    screens::apply(&mut camp, Screen::Research, &start, false);
    assert_eq!(camp.research.requests, vec![research_tree::Request::Start(t.to_owned())]);
    assert_eq!(screens::apply(&mut camp, Screen::Research, &Click::Close, false), None);
    // A gone colonist has no window.
    assert!(super::ui::build::view(&camp, Screen::Colonist(ColonistId(999)), camp.owner, &live, 0).is_none());
}

#[test]
fn travellers_visit_ask_a_gift_and_join_or_leave() {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    assert!(!camp.visit_due(100), "not before the first interval");
    assert!(camp.visit_due(VISIT_EVERY));
    let v = camp.visitor_arrived(0xABCD_1234, "Iris", VISIT_EVERY).clone();
    assert!(v.level >= 2 && v.level <= 5 && v.count > 0);
    assert!(!camp.visit_due(VISIT_EVERY * 3), "one at a time");
    // Nobody welcomes it: it leaves after a day, and the next comes later.
    assert!(camp.visitor_leaves(VISIT_EVERY + 100).is_none());
    let left = camp.visitor_leaves(VISIT_EVERY + VISIT_STAY).unwrap();
    assert_eq!(left.name, "Iris");
    assert!(!camp.visit_due(VISIT_EVERY + VISIT_STAY + 1));
    // The next one is welcomed: it joins with its skill, first in its work, remembering how it came.
    let at = VISIT_EVERY * 2 + VISIT_STAY;
    let v = camp.visitor_arrived(0x5555, "Jory", at).clone();
    let id = camp.welcome(at + 10).unwrap();
    let c = &camp.colonists[camp.index(id).unwrap()];
    assert_eq!(c.skill(v.skill), v.level);
    assert_eq!(c.priorities.0[v.skill.index()], 1);
    assert!(c.memory.recent.iter().any(|e| e.kind == people::EventKind::Welcomed));
    assert!(camp.visitor.is_none());
    // A full camp gets no travellers.
    let mut full = camp_with(MAX_COLONISTS, &mut m);
    full.last_visit = 0;
    assert!(!full.visit_due(VISIT_EVERY * 10));
}

#[test]
fn hazards_are_never_stood_on_or_dug_into() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    // A stand spot over magma is refused.
    let target = [0, 64, 0];
    let planned = [2, 64, 0];
    m.blocks.insert([2, 63, 0], BlockView::Block { id: "minecraft:magma_block".into(), mature: false });
    let spot = camp.stand_spot(&m, target, planned, 0);
    assert_ne!(spot, planned);
    assert!(!super::hazard(m.block([spot[0], spot[1] - 1, spot[2]]).id().unwrap_or("")));
    // A mine block next to lava stays: digging it would open the lava onto the miner.
    camp.add_zone(ZoneKind::Mine, [2, 63, 2], [3, 63, 3]).unwrap();
    m.blocks.insert([4, 63, 2], BlockView::Block { id: "minecraft:lava".into(), mature: false });
    camp.plan(&mut m);
    let digs: Vec<Pos> = camp.rt.board.iter().filter_map(|j| if let JobKey::Dig { pos } = j.key { Some(pos) } else { None }).collect();
    assert!(!digs.is_empty());
    assert!(!digs.contains(&[3, 63, 2]), "{digs:?}");
    assert!(digs.contains(&[2, 63, 2]));
}

#[test]
fn mod_buildings_load_only_with_their_mod() {
    use super::blueprint::hut;
    // Without mods: vanilla blocks.
    let plain = hut(Work::Smith, 4).with_mods(|_| false);
    assert!(plain.parts.iter().any(|p| p.block == "minecraft:blast_furnace"));
    assert!(plain.parts.iter().any(|p| p.block == "minecraft:chest"));
    // With Iron Furnaces and Iron Chests: the tier's block, and the station still found.
    let has = |id: &str| id.starts_with("ironfurnaces:") || id.starts_with("ironchest:");
    let modded = hut(Work::Smith, 4).with_mods(has);
    assert!(modded.parts.iter().any(|p| p.block == "ironfurnaces:gold_furnace" && p.item == "ironfurnaces:gold_furnace"));
    assert!(modded.parts.iter().any(|p| p.block == "ironchest:gold_chest"));
    assert_eq!(modded.station(), plain.station());
    assert!(modded.bill().contains_key("ironfurnaces:gold_furnace"));
    // A tier too low keeps vanilla; other professions' huts aren't touched by the smith's furnace.
    assert!(hut(Work::Smith, 2).with_mods(has).parts.iter().all(|p| !p.block.starts_with("ironfurnaces:")));
    assert!(hut(Work::Cook, 5).with_mods(has).parts.iter().all(|p| !p.block.starts_with("ironfurnaces:")));
    // Orders pick the mods the world has.
    let mut m = Mock::default();
    m.installed = vec!["storagedrawers:oak_full_drawers_4".into()];
    let mut camp = camp_with(1, &mut m);
    camp.plan(&mut m);
    let id = camp.add_order(hut(Work::Haul, 2), [20, 64, 20], 0, None).unwrap();
    let order = camp.orders.iter().find(|o| o.id == id).unwrap();
    assert!(order.blueprint.parts.iter().any(|p| p.block == "storagedrawers:oak_full_drawers_4"));
    // The operator's shop takes the best machine installed; the infirmary an altar; smiths a station.
    let all = |_: &str| true;
    let only = |m: &'static str| move |id: &str| id.starts_with(m);
    let station_of = |b: &super::blueprint::Blueprint| b.station().map(|s| b.parts.iter().find(|p| p.at == s).unwrap().block.clone());
    assert_eq!(station_of(&hut(Work::Operate, 2).with_mods(all)).as_deref(), Some("powah:energy_cell_basic"));
    assert_eq!(station_of(&hut(Work::Operate, 3).with_mods(only("enderio:"))).as_deref(), Some("enderio:stirling_generator"));
    assert_eq!(station_of(&hut(Work::Operate, 4).with_mods(only("gregtech:"))).as_deref(), Some("gregtech:steam_alloy_smelter"));
    assert_eq!(station_of(&hut(Work::Operate, 5).with_mods(only("ae2:"))).as_deref(), Some("ae2:controller"));
    assert_eq!(station_of(&hut(Work::Operate, 5).with_mods(only("sunnyevolution:"))).as_deref(), Some("sunnyevolution:charging_station"));
    assert_eq!(station_of(&hut(Work::Doctor, 3).with_mods(only("bloodmagic:"))).as_deref(), Some("bloodmagic:altar"));
    assert_eq!(station_of(&hut(Work::Doctor, 2).with_mods(all)).as_deref(), Some("minecraft:brewing_stand"));
    assert!(hut(Work::Smith, 2).with_mods(only("tconstruct:")).parts.iter().any(|p| p.block == "tconstruct:crafting_station"));
    // A built mod hut keeps its jobs: an iron furnace smelts, an iron chest stores, a station crafts.
    use super::blueprint::acts_as;
    assert_eq!(acts_as("ironfurnaces:gold_furnace"), "minecraft:furnace");
    assert_eq!(acts_as("ironchest:iron_chest"), "minecraft:chest");
    assert_eq!(acts_as("tconstruct:crafting_station"), "minecraft:crafting_table");
    assert_eq!(acts_as("minecraft:smoker"), "minecraft:smoker");
}

#[test]
fn lines_render_english_and_nest() {
    let l = crate::line!("x.y", "%s: %s (%s)", "Ada", Reason::WaitingFor("minecraft:wooden_hoe".into()).line(), 3u32);
    assert_eq!(l.to_english(), "Ada: Waiting for wooden hoe (3)");
    assert_eq!(Reason::NoTool("hoe".into()).to_string(), "No Tool (hoe)");
    assert_eq!(Reason::Refused("gone".into()).line().to_english(), "Refused: gone");
    assert_eq!(Line::joined(vec![Work::Farm.title_line(), Work::Cook.title_line()], ", ").to_english(), "Farmer, Cook");
    assert_eq!(people::mood_line(-50).to_english(), people::mood_word(-50));
}

#[test]
fn a_busy_colonist_hands_back_a_tool_others_wait_for() {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    let (a, b) = (camp.colonists[0].id, camp.colonists[1].id);
    // A holds the camp's only axe but only farms; B only fells trees.
    m.equipment.entry(a).or_default().insert(Slot::MainHand, "minecraft:stone_axe".into());
    camp.colonists[0].priorities = Priorities([0; super::WORKS]);
    camp.colonists[0].priorities.0[Work::Farm.index()] = 1;
    camp.colonists[1].priorities = Priorities([0; super::WORKS]);
    camp.colonists[1].priorities.0[Work::Lumber.index()] = 1;
    for x in 2..5 {
        m.blocks.insert([x, 63, -6], BlockView::Block { id: "minecraft:farmland".into(), mature: false });
    }
    camp.add_zone(ZoneKind::Farm, [2, 63, -6], [4, 64, -6]).unwrap();
    stock(&mut m, "minecraft:wheat_seeds", 64);
    for y in 64..67 {
        m.blocks.insert([3, y, 3], BlockView::Block { id: "minecraft:oak_log".into(), mature: false });
    }
    camp.add_zone(ZoneKind::Forest, [2, 64, 2], [4, 70, 4]).unwrap();
    let felled = run(&mut camp, &mut m, 4000, |_, m| m.block([3, 66, 3]) == BlockView::Air);
    assert!(felled, "B got the axe: {:?} / {:?} / {}", m.equipment(a), m.equipment(b), camp.colonists[1].status.to_english());
}

#[test]
fn orders_screen_lists_orders_zones_and_workplaces() {
    use super::screens::{self, Live};
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let id = camp.add_order(blueprint::workshop(), [20, 64, 20], 0, None).unwrap();
    let live = Live { orders: vec![(id, 10, 83)], ..Default::default() };
    let sheet = |camp: &Camp| {
        let (v, t) = super::ui::build::view(camp, screens::Screen::Orders, camp.owner, &live, 0).unwrap();
        let super::ui::view::Body::Zones(p) = v.body else { panic!("the orders and zones window") };
        (super::ui::paper_tests::texts_of(&p), t)
    };
    let (texts, targets) = sheet(&camp);
    // M1: the order rows moved to the work-order list; the orders window links to it.
    assert_eq!(targets.clicks().next(), Some(&screens::Click::Open(screens::Screen::WorkOrders(0))));
    let (list, _) = super::ui::build::view(&camp, screens::Screen::WorkOrders(0), camp.owner, &live, 0).unwrap();
    let super::ui::view::Body::Orders(list) = list.body else { panic!("the work orders window") };
    assert_eq!((list.rows[0].placed, list.rows[0].total), (10, 83));
    assert!(texts.iter().any(|t| t.contains("Stockpile")), "{texts:?}");
    // A workplace shows its tier (the building's level) and its staff.
    camp.workplaces.push(super::camp::Workplace { id: 99, work: Work::Smith, tier: 3, origin: [0, 64, 0], rot: 0, station: [0, 65, 0], upgrading: None, style: None, building: String::new() });
    let (texts, targets) = sheet(&camp);
    let at = texts.iter().position(|t| t.starts_with("#99")).unwrap();
    assert_eq!(texts[at + 1], "Level 3, staff 0/4", "{texts:?}");
    assert!(targets.offers(&screens::Click::Open(screens::Screen::Hut(99))));
    // Jade's block lines: the station names the hut; an order's block what is being built.
    let card = |pos| super::jade_view::block_card(&camp, pos, super::jade_view::BlockShow::ALL);
    let hut = card([0, 65, 0]);
    assert_eq!(hut[0].english(), format!("Smith hut of {}, tier 3", camp.name));
    assert!(hut[1].english().starts_with("0 of 4 workers"));
    let order = camp.orders.iter().find(|o| o.id == id).unwrap();
    let site = order.part_pos(0);
    assert_eq!(card(site)[0].english(), format!("Being built: workshop (order #{id})"));
    assert!(card([500, 0, 500]).is_empty());
}

#[test]
fn colonists_show_their_trade_and_sex() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let c = &mut camp.colonists[0];
    assert_eq!(Camp::trade(c), None, "nothing first yet: a plain citizen");
    c.priorities.set(Work::Mine, 1);
    assert_eq!(Camp::trade(c), Some(Work::Mine));
    c.priorities.set(Work::Farm, 1);
    assert_eq!(Camp::trade(c), None, "two firsts: no single trade");
    c.hired = Some(Work::Cook);
    assert_eq!(Camp::trade(c), Some(Work::Cook), "a hire wins");
    assert!(people::female("Ada", 1));
    assert!(!people::female("Bram", 2));
    assert!(people::female("Stranger", 4) != people::female("Stranger", 5));
}

#[test]
fn mod_armour_named_otherwise_is_worn_once_learnt() {
    assert_eq!(Slot::of_armour("minecraft:iron_helmet"), Some(Slot::Head));
    assert_eq!(Slot::of_armour("othermod:reactor_plating"), None);
    Slot::learn_armour("minecraft:carved_pumpkin", Slot::Head);
    assert_eq!(Slot::of_armour("minecraft:carved_pumpkin"), None);
    Slot::learn_armour("othermod:reactor_plating", Slot::Chest);
    assert_eq!(Slot::of_armour("othermod:reactor_plating"), Some(Slot::Chest));
    assert_eq!(Slot::of_armour("othermod:reactor_core"), None);
}

#[test]
fn imported_buildings_keep_block_states_turned_with_the_building() {
    // Two blocks, anchor at (1, 0, 1): oak stairs facing north at (1, 0, 0), a log along x at (1, 1, 1).
    let palette = r#"[["minecraft:oak_stairs",{"facing":"north","half":"top"},"minecraft:oak_stairs"],["minecraft:oak_log",{"axis":"x"},"minecraft:oak_log"]]"#;
    let bytes: [u8; 10] = [1, 0, 0, 0, 0, 1, 1, 1, 1, 0];
    let b64 = {
        const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut out = String::new();
        for c in bytes.chunks(3) {
            let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
            for i in 0..=c.len() {
                out.push(T[(n >> (18 - 6 * i)) as usize & 63] as char);
            }
        }
        out
    };
    let text = format!(r#"{{"size":[3,2,3],"anchor":[1,0,1],"palette":{palette},"parts":"{b64}"}}"#);
    let bp = Blueprint::from_import("build_hut_1", "medievaloak", &text).unwrap();
    assert_eq!(bp.parts.len(), 2);
    assert_eq!(bp.parts[0].at, [0, 0, -1]); // the hut block (anchor) stands at the origin, on the ground
    assert_eq!(bp.parts[1].at, [0, 1, 0]);
    assert_eq!(bp.workplace(), Some((Work::Build, 1)));
    assert_eq!(bp.style.as_deref(), Some("medievaloak"));
    let turned = blueprint::rotate_props(&bp.parts[0].props, 1);
    assert!(turned.contains(&("facing".into(), "east".into())) && turned.contains(&("half".into(), "top".into())));
    assert_eq!(blueprint::rotate_props(&bp.parts[1].props, 1), vec![("axis".to_owned(), "z".to_owned())]);
    assert_eq!(blueprint::rotate_props(&[("rotation".into(), "14".into())], 1), vec![("rotation".to_owned(), "2".to_owned())]);
}

#[test]
fn grass_gone_to_dirt_under_a_log_is_not_owed_again() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    m.blocks.insert([0, 64, 0], BlockView::Block { id: "minecraft:dirt".into(), mature: false });
    m.blocks.insert([0, 65, 0], BlockView::Block { id: "minecraft:oak_log".into(), mature: false });
    m.walk_shapes.insert([0, 65, 0], super::pathing::Cell::of("minecraft:oak_log", false, &[[0.0, 0.0, 0.0, 1.0, 1.0, 1.0]]));
    let part = |at: Pos, id: &str| blueprint::Part { at, block: id.into(), item: id.into(), facing: None, props: Vec::new() };
    let parts = vec![part([0, 0, 0], "minecraft:grass_block"), part([0, 1, 0], "minecraft:oak_log")];
    let bp = Blueprint { name: "path".into(), parts, style: None, graves: Vec::new(), volume: None };
    // No grass block in stock: the order finishes on what stands there.
    let order = camp.add_order(bp, [0, 64, 0], 0, None).unwrap();
    assert!(run(&mut camp, &mut m, 400, |c, _| c.orders.iter().any(|o| o.id == order && o.done)));
}

#[test]
fn a_lawn_over_dirt_still_gets_its_grass() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    add(m.containers.get_mut(&STOCK).unwrap(), "minecraft:grass_block", 4);
    m.blocks.insert([0, 64, 0], BlockView::Block { id: "minecraft:dirt".into(), mature: false });
    let parts = vec![blueprint::Part { at: [0, 0, 0], block: "minecraft:grass_block".into(), item: "minecraft:grass_block".into(), facing: None, props: Vec::new() }];
    let bp = Blueprint { name: "path".into(), parts, style: None, graves: Vec::new(), volume: None };
    camp.add_order(bp, [0, 64, 0], 0, None).unwrap();
    let grass = BlockView::Block { id: "minecraft:grass_block".into(), mature: false };
    assert!(run(&mut camp, &mut m, 3000, |_, m| m.blocks.get(&[0, 64, 0]) == Some(&grass)), "open dirt is left bare");
}

#[test]
fn imported_buildings_clear_the_ground_they_replace() {
    use super::blueprint::same_block;
    assert!(same_block("minecraft:wall_torch", "minecraft:torch") && same_block("minecraft:oak_wall_sign", "minecraft:oak_sign"));
    assert!(same_block("minecraft:grass_block", "minecraft:dirt") && !same_block("minecraft:grass_block", "minecraft:coarse_dirt"));
    assert!(!same_block("minecraft:dirt", "minecraft:grass_block"), "bare dirt is not the grass wanted");
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    add(m.containers.get_mut(&STOCK).unwrap(), "minecraft:coarse_dirt", 4);
    // Grass where the building wants coarse dirt: cleared, then placed.
    m.blocks.insert([0, 64, 0], BlockView::Block { id: "minecraft:grass_block".into(), mature: false });
    let bp = Blueprint { name: "path".into(), parts: vec![blueprint::Part {
        at: [0, 0, 0], block: "minecraft:coarse_dirt".into(), item: "minecraft:coarse_dirt".into(), facing: None, props: Vec::new(),
    }], style: Some("medievaloak".into()), graves: Vec::new(), volume: None };
    camp.add_order(bp, [0, 64, 0], 0, None).unwrap();
    let done = run(&mut camp, &mut m, 3000, |_, m| m.blocks.get(&[0, 64, 0]) == Some(&BlockView::Block { id: "minecraft:coarse_dirt".into(), mature: false }));
    assert!(done, "the grass is replaced by the building's coarse dirt");
}

#[test]
fn styled_workplaces_upgrade_to_their_styles_next_level() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.workplaces.push(super::camp::Workplace { id: 7, work: Work::Lumber, tier: 1, origin: [0, 64, 0], rot: 1, station: [0, 64, 0], upgrading: None, style: Some("nordic".into()), building: String::new() });
    let asked = std::cell::RefCell::new(None);
    let up = camp
        .upgrade(7, None, |s, w, l| {
            *asked.borrow_mut() = Some((s.to_owned(), w.to_owned(), l));
            Some(Blueprint { name: "lumber_hut_2".into(), parts: vec![blueprint::Part { at: [0, 0, 0], block: "minecraft:oak_log".into(), item: "minecraft:oak_log".into(), facing: None, props: Vec::new() }], style: Some(s.to_owned()), graves: Vec::new(), volume: None })
        })
        .unwrap();
    assert_eq!(*asked.borrow(), Some(("nordic".to_owned(), "lumber".to_owned(), 2)));
    let o = camp.orders.iter().find(|o| o.id == up).unwrap();
    assert_eq!((o.blueprint.style.as_deref(), o.rot, o.origin), (Some("nordic"), 1, [0, 64, 0]), "same style, same place and turn");
    // Without the style's building: Foundry's own hut.
    camp.workplaces.push(super::camp::Workplace { id: 8, work: Work::Farm, tier: 1, origin: [20, 64, 0], rot: 0, station: [20, 64, 0], upgrading: None, style: Some("nordic".into()), building: String::new() });
    let up = camp.upgrade(8, None, |_, _, _| None).unwrap();
    assert!(camp.orders.iter().find(|o| o.id == up).unwrap().blueprint.style.is_none());
}

#[test]
fn a_level_one_hut_keeps_its_largest_levels_plot() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.research.grant("Masonry");
    let levels: Vec<Blueprint> = (1..=blueprint::MAX_TIER).map(|l| blueprint::hut(Work::Farm, l)).collect();
    let (one, five) = (levels[0].clone(), levels[4].clone());
    let first = camp.place_order(one.clone(), [0, 64, 0], 0, None, &levels, None).unwrap();
    let o = camp.orders.iter().find(|o| o.id == first).unwrap();
    let probe = BuildOrder { blueprint: five.clone(), reserve: None, ..o.clone() };
    assert_eq!(o.plot(), union(o.bounds(), probe.bounds()), "the plot is level 5's footprint too");
    assert!(o.plot() != o.bounds() || five.parts.len() == one.parts.len());
    // A neighbour just past level 1's edge but inside level 5's plot is refused...
    let (_, max) = o.plot();
    let (_, max1) = o.bounds();
    if max[0] > max1[0] {
        assert!(camp.place_order(one.clone(), [max1[0] + 1, 64, 0], 0, None, &levels, None).is_err(), "inside the upgrade room");
    }
    // ...one past the whole plot is fine.
    let next = camp.place_order(one.clone(), [max[0] + 64, 64, 0], 0, None, &levels, None);
    assert!(next.is_ok(), "{next:?}");
    // The hut's own upgrade builds on its plot.
    camp.workplaces.push(super::camp::Workplace { id: 50, work: Work::Farm, tier: 1, origin: [0, 64, 0], rot: 0, station: [0, 64, 0], upgrading: None, style: None, building: String::new() });
    assert!(camp.upgrade(50, None, |_, _, _| None).is_ok());
}

#[test]
fn finishing_a_hut_order_registers_the_workplace_at_its_tier() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let hut = blueprint::hut(Work::Farm, 1);
    let id = camp.place_order(hut, [0, 64, 0], 1, None, &[], None).unwrap();
    assert!(camp.workplaces.is_empty());
    assert!(camp.finish_order(id, 100));
    let wp = camp.workplaces.last().expect("hut registered");
    assert_eq!((wp.work, wp.tier, wp.origin, wp.rot), (Work::Farm, 1, [0, 64, 0], 1));
    assert!(camp.orders.iter().find(|o| o.id == id).unwrap().done);
    // Already finished, or unknown: refused, and no second workplace.
    assert!(!camp.finish_order(id, 101));
    assert!(!camp.finish_order(9999, 101));
    assert_eq!(camp.workplaces.len(), 1);
}

#[test]
fn finishing_an_upgrade_order_raises_the_tier() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.research.grant("Masonry");
    let levels: Vec<Blueprint> = (1..=blueprint::MAX_TIER).map(|l| blueprint::hut(Work::Farm, l)).collect();
    let first = camp.place_order(levels[0].clone(), [0, 64, 0], 0, None, &levels, None).unwrap();
    assert!(camp.finish_order(first, 1));
    let wid = camp.workplaces[0].id;
    let up = camp.upgrade(wid, None, |_, _, _| None).unwrap();
    assert!(camp.finish_order(up, 2));
    assert_eq!(camp.workplaces.len(), 1);
    assert_eq!(camp.workplaces[0].tier, 2);
    assert_eq!(camp.workplaces[0].upgrading, None);
}

#[test]
fn nearest_open_order_skips_finished_ones() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let hut = blueprint::hut(Work::Farm, 1);
    let near = camp.place_order(hut.clone(), [0, 64, 0], 0, None, &[], None).unwrap();
    let far = camp.place_order(hut, [200, 64, 0], 0, None, &[], None).unwrap();
    assert_eq!(camp.nearest_open_order([1.0, 64.0, 1.0]), Some(near));
    assert_eq!(camp.nearest_open_order([190.0, 64.0, 0.0]), Some(far));
    camp.finish_order(near, 1);
    assert_eq!(camp.nearest_open_order([1.0, 64.0, 1.0]), Some(far));
    camp.finish_order(far, 1);
    assert_eq!(camp.nearest_open_order([1.0, 64.0, 1.0]), None);
}

#[test]
fn reference_traits_pick_and_act() {
    use super::traits::{self, MoodCtx};
    // Every colonist: 1-3 traits, one degree per spectrum, no conflicting pair.
    let mut counts = [0; 4];
    for seed in 0..2000u128 {
        let t = Trait::pick(seed.wrapping_mul(0x1234_5678_9ABC_DEF1_0FED_CBA9_8765_4321));
        assert!((1..=3).contains(&t.len()), "{t:?}");
        counts[t.len()] += 1;
        for (i, a) in t.iter().enumerate() {
            assert!(traits::fits(&t[..i], *a), "{t:?}");
        }
    }
    assert!(counts[1] > 100 && counts[2] > 500 && counts[3] > 300, "{counts:?}");
    // Old saves' names act as the traits that replaced them.
    assert_eq!(Trait::Diligent.canonical(), Trait::HardWorker);
    assert!((traits::work_mult(&[Trait::Diligent]) - 1.2).abs() < 1e-6);
    assert!((traits::work_mult(&[Trait::Industrious, Trait::VeryNeurotic]) - 1.35 * 1.4).abs() < 1e-5);
    assert_eq!(traits::break_threshold(&[Trait::IronWilled]), -68);
    assert_eq!(traits::break_threshold(&[Trait::TooSmart, Trait::Volatile]), -23);
    assert!(traits::destructive(&[Trait::Pyromaniac]) && !traits::destructive(&[Trait::Kind]));
    assert_eq!(traits::quarrel_mult(&[Trait::Kind, Trait::Abrasive]), 0.0);
    let memory = super::people::Memory::default();
    let cx = MoodCtx { night: true, awake: true, open_sky: Some(false), has_bed: false, others_have_beds: true, camp_size: 1, now: 0, memory: &memory };
    assert_eq!(traits::mood_offset(&[Trait::Sanguine, Trait::NightOwl, Trait::Undergrounder, Trait::Jealous, Trait::Recluse], &cx), 2 * (12 + 8 + 3 - 8 + 12));
    // A fast learner levels sooner than a slow one from the same work.
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    camp.colonists[0].traits = vec![Trait::FastLearner];
    camp.colonists[1].traits = vec![Trait::SlowLearner];
    for t in 0..200 {
        camp.gain(0, Work::Build, 1, t);
        camp.gain(1, Work::Build, 1, t);
    }
    let (fast, slow) = (camp.colonists[0].xp.0[Work::Build.index()], camp.colonists[1].xp.0[Work::Build.index()]);
    assert!((320..=380).contains(&fast) && (25..=75).contains(&slow), "{fast} {slow}");
}


#[test]
fn reference_work_types_have_columns_and_jobs() {
    assert_eq!(Work::ALL.len(), WORKS);
    for w in Work::ALL {
        assert_eq!(Work::parse(w.name()), Some(w));
        assert!(people::perk(w, 9).is_some(), "{w:?} has perks");
    }
    // Older saves (12 columns) load with the new columns at their defaults.
    let old: Priorities = vec![2u8; 12].into();
    assert_eq!(old.get(Work::Build), Some(2));
    assert_eq!(old.get(Work::Firefight), Some(1));
    assert_eq!(old.get(Work::Hunt), None, "hunting is opted into");
    assert_eq!(old.get(Work::Craft), Some(3));
    // Firefighting at 1 names no trade.
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.colonists[0].priorities.set(Work::Farm, 1);
    assert_eq!(Camp::trade(&camp.colonists[0]), Some(Work::Farm));
}

#[test]
fn firefighters_put_out_fires_and_cleaners_clear_cobwebs() {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    let fire = [4, 64, 3];
    let web = [-3, 65, 2];
    let snow_on_grass = [2, 64, -6];
    // FIRE-F4: the flame shows a record on the shelf beside it, which is beaten out.
    m.blocks.insert(fire, BlockView::Block { id: "minecraft:fire".into(), mature: false });
    m.blocks.insert([4, 64, 4], BlockView::Block { id: "minecraft:bookshelf".into(), mature: false });
    m.blocks.insert(web, BlockView::Block { id: "minecraft:cobweb".into(), mature: false });
    m.blocks.insert([2, 63, -6], BlockView::Block { id: "minecraft:grass_block".into(), mature: false });
    m.blocks.insert(snow_on_grass, BlockView::Block { id: "minecraft:snow".into(), mature: false });
    let done = run(&mut camp, &mut m, 600, |c, m| c.fires.fires.is_empty() && m.block(fire) == BlockView::Air && m.broken.contains(&web));
    assert!(done, "broken {:?}: {} / {}", m.broken, camp.colonists[0].status, camp.colonists[1].status);
    assert!(!m.broken.contains(&snow_on_grass), "snow on grass is weather");
    assert!(camp.colonists.iter().any(|c| c.xp.0[Work::Firefight.index()] > 0));
    assert!(camp.colonists.iter().any(|c| c.xp.0[Work::Clean.index()] > 0));
}

#[test]
fn hunters_hunt_wild_game_only_when_food_is_low_and_never_in_pastures() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.colonists[0].priorities.set(Work::Hunt, 1);
    camp.add_zone(ZoneKind::Pasture, [5, 64, -9], [9, 65, -4]).unwrap();
    m.creatures.push(creature(1, "minecraft:cow", [6.5, 64.0, -6.5], false));
    m.creatures.push(creature(2, "minecraft:pig", [-8.5, 64.0, 6.5], false));
    stock(&mut m, "minecraft:bread", 40);
    run(&mut camp, &mut m, 300, |_, _| false);
    assert_eq!(m.creatures.len(), 2, "enough food: no hunting");
    m.containers.get_mut(&STOCK).unwrap().clear();
    let hunted = run(&mut camp, &mut m, 1500, |c, _| c.colonists[0].xp.0[Work::Hunt.index()] > 0);
    assert!(hunted, "{}", camp.colonists[0].status);
    assert!(!m.creatures.iter().any(|c| c.handle == 2), "the pig was hunted");
    assert!(m.creatures.iter().any(|c| c.handle == 1), "the pasture's cow stays");
}

#[test]
fn tailors_sew_clothes_for_the_bare_and_crafters_keep_staples() {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    stock(&mut m, "minecraft:leather", 4);
    stock(&mut m, "minecraft:oak_log", 20);
    stock(&mut m, "minecraft:coal", 2);
    // The camp wants 4 torches: coal is there, sticks come from planks, planks from a log.
    camp.wants.insert("minecraft:torch".into(), 4);
    // The boots go on a bare colonist once in stock.
    let worn = |m: &Mock| m.equipment.values().any(|e| e.get(&Slot::Feet).map(String::as_str) == Some("minecraft:leather_boots"));
    let done = run(&mut camp, &mut m, 6000, |_, m| worn(m) && total(m, "minecraft:torch") >= 4);
    let board: Vec<String> = camp.rt.board.iter().map(|j| format!("{:?}", j.key)).collect();
    assert!(done, "stock {:?}: {} / {}, board {board:?}", m.containers[&STOCK], camp.colonists[0].status, camp.colonists[1].status);
    run(&mut camp, &mut m, 2000, |_, _| false);
    assert!(total(&m, "minecraft:oak_log") >= 19, "only the log the torches needed");
    assert!(total(&m, "minecraft:torch") <= 8, "no torches nobody asked for");
    assert!(camp.colonists.iter().any(|c| c.xp.0[Work::Tailor.index()] > 0));
    assert!(camp.colonists.iter().any(|c| c.xp.0[Work::Craft.index()] > 0));
}

#[test]
fn artists_set_art_around_the_camp_and_it_lifts_mood() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    for x in -12..=12 {
        for z in -12..=12 {
            m.blocks.entry([x, 63, z]).or_insert(BlockView::Block { id: "minecraft:grass_block".into(), mature: false });
        }
    }
    stock(&mut m, "minecraft:brick", 4);
    let done = run(&mut camp, &mut m, 3000, |_, m| m.blocks.values().any(|b| b.id() == Some("minecraft:decorated_pot")));
    assert!(done, "{} / {:?}", camp.colonists[0].status, m.containers[&STOCK]);
    let (at, _) = m.blocks.iter().find(|(_, b)| b.id() == Some("minecraft:decorated_pot")).unwrap();
    assert!(manhattan(*at, CENTER) >= 3, "out of the way at {at:?}");
    assert!(camp.colonists[0].xp.0[Work::Art.index()] > 0);
    run(&mut camp, &mut m, SOCIAL_EVERY * 2 + PLAN_EVERY, |_, _| false);
    assert_eq!(camp.rt.art.len(), 1);
}

// ---------------------------------------------------------------- recreation (R1)

use super::recreation::{self as rec, Activity, Breakdown, Venue};

fn block(m: &mut Mock, p: Pos, id: &str) {
    m.blocks.insert(p, BlockView::Block { id: id.into(), mature: false });
}

fn isolated_escape_deck() -> (Camp, Mock, ColonistId, Vec3) {
    let mut world = Mock::default();
    let mut camp = camp_with(1, &mut world);
    let id = camp.colonists[0].id;
    let goal = [45, 85, 0];
    assert!(camp.command(id, Some(DirectOrder::MoveTo(goal))));
    for x in 20..=45 {
        for z in -4..=4 {
            block(&mut world, [x, 84, z], "minecraft:stone");
        }
    }
    let seat = [27.5, 86.44, 0.5];
    world.pos.insert(id, seat);
    (camp, world, id, seat)
}

#[test]
fn foot_escape_waits_until_a_colonist_dismounts() {
    let (mut camp, mut world, id, seat) = isolated_escape_deck();
    assert_eq!(super::escape::judge(&world, seat, &[CENTER], None), super::escape::Verdict::Trapped);
    world.passengers.insert(id);
    for now in 0..100 {
        assert!(!camp.escape_step(0, &mut world, seat, now));
    }
    assert!(world.placed.is_empty());
    assert_eq!(world.pos[&id], seat);
    assert_eq!(camp.colonists[0].order, Some(DirectOrder::MoveTo([45, 85, 0])));

    world.passengers.remove(&id);
    let feet = [seat[0], 85.0, seat[2]];
    world.pos.insert(id, feet);
    assert!((100..200).any(|now| camp.escape_step(0, &mut world, feet, now)));
    assert_eq!(world.placed.len(), 1, "a trapped walker still uses the escape fallback");
}

#[test]
fn mounted_escape_retains_trace01_deadline_in_both_modes() {
    for enabled in [false, true] {
        let (mut camp, mut world, id, seat) = isolated_escape_deck();
        camp.rt.rules.task_queue = enabled;
        let strict = enabled.then(|| world.traversal(id));
        assert_eq!(super::escape::judge(&world, seat, &[CENTER], strict), super::escape::Verdict::Trapped);
        camp.rt.escape.next.insert(id, 200);
        camp.rt.escape.cases.insert(id, super::escape::Case {
            first: 0, step: super::escape::Step::Own, last: 0, marks: Vec::new(),
        });
        world.passengers.insert(id);
        assert!(!camp.escape_step(0, &mut world, seat, 100));
        assert!(camp.rt.escape.cases.is_empty());
        assert_eq!(camp.rt.escape.next[&id], 200);

        world.passengers.remove(&id);
        let feet = [seat[0], 85.0, seat[2]];
        world.pos.insert(id, feet);
        assert!(!camp.escape_step(0, &mut world, feet, 199));
        assert!(camp.rt.escape.cases.is_empty());
        assert!(!camp.escape_step(0, &mut world, feet, 200));
        assert_eq!(camp.rt.escape.cases[&id].first, 200);
        assert!(!camp.escape_step(0, &mut world, feet, 201));
        assert_eq!(camp.rt.escape.next[&id], if enabled { 210 } else { 211 });
    }
}

#[test]
fn an_existing_foot_escape_cannot_relocate_a_passenger() {
    let (mut camp, mut world, id, seat) = isolated_escape_deck();
    let feet = [seat[0], 85.0, seat[2]];
    world.pos.insert(id, feet);
    assert!(!camp.escape_step(0, &mut world, feet, 100));
    world.pos.insert(id, seat);
    world.passengers.insert(id);
    assert!(!camp.escape_step(0, &mut world, seat, 150));
    assert!(world.placed.is_empty());
    world.passengers.remove(&id);
    world.pos.insert(id, feet);
    assert!(!camp.escape_step(0, &mut world, feet, 151));
    assert!((152..251).any(|now| camp.escape_step(0, &mut world, feet, now)));
    assert_eq!(world.placed.len(), 1);
}

#[test]
fn mounted_escape_releases_its_helper_and_preserves_repairs_through_reload() {
    use super::escape::{Case, Mark, Repair, Step};

    let mut world = Mock::default();
    let mut camp = camp_with(2, &mut world);
    let rider = camp.colonists[0].id;
    let helper = camp.colonists[1].id;
    let rim = [1, 64, 0];
    let rider_at = [1.5, 65.44, 0.5];
    let helper_at = [0.5, 64.0, 0.5];
    world.pos.insert(rider, rider_at);
    world.pos.insert(helper, helper_at);
    let mark = |at, actor| Mark { at, dug: None, before: pathing::Cell::AIR, actor };
    let rider_mark = mark([3, 64, 0], rider);
    let helper_mark = mark([2, 64, 0], helper);
    block(&mut world, rider_mark.at, "minecraft:stone");
    block(&mut world, helper_mark.at, "minecraft:stone");
    camp.colonists[1].task = Some(Task::new(TaskKind::Order, vec![jobs::Stage::new(rim, jobs::Action::Hold)], vec![], 90));
    camp.rt.escape.cases.insert(rider, Case {
        first: 50, step: Step::Help { from: 90, helper, rim }, last: 90, marks: vec![rider_mark.clone()],
    });
    camp.escape_repairs.insert(helper, Repair { marks: vec![helper_mark.clone()], since: 90, paused_at: None });
    world.passengers.insert(rider);

    assert!(!camp.escape_step(0, &mut world, rider_at, 100));
    assert!(!camp.rt.escape.cases.contains_key(&rider));
    assert!(std::mem::take(&mut camp.rt.escape.repair_dirty));
    assert!(camp.colonists[1].task.is_none());
    assert_eq!(camp.escape_repairs[&rider].marks, vec![rider_mark.clone()]);
    assert_eq!(camp.escape_repairs[&rider].paused_at, Some(100));
    camp.escape_step(1, &mut world, helper_at, 100);
    assert!(matches!(world.block(helper_mark.at), BlockView::Air));
    assert_eq!(camp.escape_repairs[&rider].marks, vec![rider_mark.clone()]);

    let mut camp: Camp = serde_json::from_str(&serde_json::to_string(&camp).unwrap()).unwrap();
    assert!(!camp.escape_step(0, &mut world, rider_at, 10_000));
    assert_eq!(camp.escape_repairs[&rider].paused_at, Some(100));
    assert_eq!(camp.escape_repairs[&rider].marks, vec![rider_mark.clone()]);
    world.passengers.remove(&rider);
    let feet = [1.5, 64.0, 0.5];
    world.pos.insert(rider, feet);
    camp.escape_step(0, &mut world, feet, 10_001);
    assert_eq!(camp.escape_repairs[&rider].since, 10_001);
    assert_eq!(camp.escape_repairs[&rider].paused_at, None);
    assert!(std::mem::take(&mut camp.rt.escape.repair_dirty));
    let mut camp: Camp = serde_json::from_str(&serde_json::to_string(&camp).unwrap()).unwrap();
    camp.escape_step(0, &mut world, feet, 10_010);
    assert!(matches!(world.block(rider_mark.at), BlockView::Air));
}

/// Colonist `i` starts playing `activity` at `spot` (venue: the game block).
fn start_play(camp: &mut Camp, i: usize, activity: Activity, venue: Option<Pos>, spot: Pos) {
    camp.colonists[i].task = Some(Task::new(
        TaskKind::Recreate { activity, venue, spot },
        vec![jobs::Stage::new(spot, jobs::Action::Recreate { activity })],
        vec![],
        0,
    ));
}

/// Plans with a fresh scan of the recreation grounds (they are rescanned every 400 ticks).
fn replan(camp: &mut Camp, m: &Mock) {
    camp.rt.grounds.scanned = None;
    camp.plan(m);
}

fn activities(camp: &Camp, i: usize, m: &Mock) -> Vec<Activity> {
    camp.play_options(i, m).into_iter().map(|o| o.activity).collect()
}

#[test]
fn recreation_drains_awake_and_feeds_mood() {
    // A day awake and not playing costs 45; asleep or playing costs nothing.
    assert!((rec::decay(100.0, 24000.0, true, false) - 55.0).abs() < 0.01);
    assert_eq!(rec::decay(80.0, 24000.0, false, false), 80.0);
    assert_eq!(rec::decay(80.0, 24000.0, true, true), 80.0);
    assert_eq!(rec::decay(1.0, 24000.0, true, false), 0.0);
    // -15 at empty, 0 at half, +15 full.
    assert_eq!(rec::mood_bonus(0.0), -15);
    assert_eq!(rec::mood_bonus(50.0), 0);
    assert_eq!(rec::mood_bonus(100.0), 15);
    // In the camp: the meter drains tick by tick and the social pass puts it into mood.
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    camp.colonists[1].recreation.level = 0.0;
    run(&mut camp, &mut m, 10, |_, _| false);
    assert!(camp.colonists[0].recreation.level < 100.0);
    let (happy, glum) = (camp.colonists[0].mood, camp.colonists[1].mood);
    assert!(happy >= glum + 25, "{happy} vs {glum}");
}

#[test]
fn breakdown_follows_traits_and_ends_once_recovered() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let c = &mut camp.colonists[0];
    c.traits = vec![Trait::Prickly, Trait::Quick];
    assert_eq!(rec::breakdown(c), Breakdown::Destructive);
    c.traits = vec![Trait::Timid, Trait::Quick];
    assert_eq!(rec::breakdown(c), Breakdown::Refuse);
    c.traits = vec![Trait::Easygoing, Trait::BigEater];
    assert_eq!(rec::breakdown(c), Breakdown::Refuse);
    // It starts at 0 and lasts until the meter is over RECOVERED.
    assert_eq!(rec::next_breakdown(0.0, None, Breakdown::Refuse), Some(Breakdown::Refuse));
    assert_eq!(rec::next_breakdown(1.0, None, Breakdown::Refuse), None);
    assert_eq!(rec::next_breakdown(20.0, Some(Breakdown::Destructive), Breakdown::Refuse), Some(Breakdown::Destructive));
    assert_eq!(rec::next_breakdown(rec::RECOVERED + 1.0, Some(Breakdown::Refuse), Breakdown::Refuse), None);
}

#[test]
fn refusing_colonist_takes_no_work_and_plays_instead() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.colonists[0].traits = vec![Trait::Timid, Trait::Quick];
    camp.colonists[0].recreation.level = 0.0;
    add(m.containers.get_mut(&STOCK).unwrap(), "minecraft:oak_planks", 4);
    camp.tick(&mut m);
    assert_eq!(camp.colonists[0].recreation.breakdown, Some(Breakdown::Refuse));
    run(&mut camp, &mut m, 40, |_, _| false);
    let kind = camp.colonists[0].task.as_ref().map(|t| t.kind.clone());
    assert!(matches!(kind, Some(TaskKind::Recreate { .. })), "{kind:?} {}", camp.colonists[0].status);
    // Played back over RECOVERED: the breakdown is over.
    camp.colonists[0].recreation.level = rec::RECOVERED + 5.0;
    camp.tick(&mut m);
    assert_eq!(camp.colonists[0].recreation.breakdown, None);
}

#[test]
fn destructive_colonist_throws_or_tramples_but_never_a_building() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.colonists[0].traits = vec![Trait::Prickly, Trait::Quick];
    camp.colonists[0].recreation.level = 0.0;
    let id = camp.colonists[0].id;
    // A flower in reach; a stockpile zone (protected) holds another.
    block(&mut m, [1, 64, 1], "minecraft:poppy");
    block(&mut m, [10, 64, 9], "minecraft:poppy");
    add(m.cargo.entry(id).or_default(), "minecraft:dirt", 3);
    m.frozen.push(id);
    camp.tick(&mut m);
    assert_eq!(camp.colonists[0].recreation.breakdown, Some(Breakdown::Destructive));
    for k in 1..=3 {
        m.time = k * rec::MISCHIEF_EVERY;
        camp.tick(&mut m);
    }
    assert!(!m.thrown.is_empty() || m.broken.contains(&[1, 64, 1]), "{:?} {:?}", m.thrown, m.broken);
    assert!(!m.broken.contains(&[10, 64, 9]));
    assert!(rec::mild_target("minecraft:red_tulip") && rec::mild_target("minecraft:short_grass"));
    assert!(!rec::mild_target("foundry_settlements:timber_frame") && !rec::mild_target("minecraft:oak_planks"));
}

#[test]
fn swimming_and_reading_need_rest_and_food() {
    assert!(rec::may_swim(34.0, 30.0, false));
    assert!(!rec::may_swim(33.0, 30.0, false));
    assert!(!rec::may_swim(50.0, 29.0, false));
    assert!(rec::may_swim(0.0, 0.0, true), "indoor water is always allowed");
    assert!(rec::may_read(34.0, 30.0));
    assert!(!rec::may_read(33.0, 80.0) && !rec::may_read(80.0, 29.0));
    // In the camp: tired colonists skip outdoor water but still swim indoors.
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    block(&mut m, [5, 63, 5], "minecraft:water");
    m.sky = true;
    replan(&mut camp, &m);
    assert!(activities(&camp, 0, &m).contains(&Activity::Swim));
    camp.colonists[0].rest = 20.0;
    assert!(!activities(&camp, 0, &m).contains(&Activity::Swim));
    camp.rt.grounds.water = vec![([5, 63, 5], true)];
    assert!(activities(&camp, 0, &m).contains(&Activity::Swim));
}

#[test]
fn reading_follows_the_policy() {
    let mut p = rec::ReadingPolicy::default();
    assert!(p.permits("minecraft:written_book"));
    p.deny("minecraft:written_book");
    assert!(!p.permits("minecraft:written_book") && p.permits("minecraft:book"));
    p.allow("minecraft:enchanted_book");
    assert!(p.permits("minecraft:enchanted_book") && !p.permits("minecraft:book"));
    p.clear("minecraft:enchanted_book");
    assert!(p.permits("minecraft:book"));
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    add(m.containers.get_mut(&STOCK).unwrap(), "minecraft:written_book", 1);
    replan(&mut camp, &m);
    assert!(activities(&camp, 0, &m).contains(&Activity::Read));
    camp.colonists[0].recreation.reading.deny("minecraft:written_book");
    assert!(!activities(&camp, 0, &m).contains(&Activity::Read));
    camp.colonists[0].recreation.reading.clear("minecraft:written_book");
    camp.colonists[0].hunger = 10.0;
    assert!(!activities(&camp, 0, &m).contains(&Activity::Read));
}

#[test]
fn snowmen_only_in_snowy_biomes_on_snowy_days() {
    let cold = rec::Weather { temperature: -0.5, precipitation: true, raining: true };
    assert!(rec::snowy_day(cold));
    assert!(!rec::snowy_day(rec::Weather { raining: false, ..cold }));
    assert!(!rec::snowy_day(rec::Weather { temperature: 0.8, ..cold }), "rain, not snow");
    assert!(!rec::snowy_day(rec::Weather { precipitation: false, ..cold }), "a dry biome");
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    block(&mut m, [4, 64, 4], "minecraft:snow");
    replan(&mut camp, &m);
    assert!(!activities(&camp, 0, &m).contains(&Activity::Snowman));
    m.weather = cold;
    assert!(activities(&camp, 0, &m).contains(&Activity::Snowman));
    // Built from the ground snow: two snow blocks where the layer was.
    let opt = camp.play_options(0, &m).into_iter().find(|o| o.activity == Activity::Snowman).unwrap();
    camp.colonists[0].recreation.level = 10.0;
    let mut task = None;
    for k in 0..50 {
        task = camp.plan_recreation(0, &m, k, false);
        if matches!(task.as_ref().map(|t| &t.kind), Some(TaskKind::Recreate { activity: Activity::Snowman, .. })) {
            break;
        }
    }
    camp.colonists[0].task = task;
    assert_eq!(opt.more, vec![[4, 64, 4]]);
    let built = run(&mut camp, &mut m, 200, |_, m| m.block([4, 65, 4]).id() == Some("minecraft:snow_block"));
    assert!(built);
    assert_eq!(m.block([4, 64, 4]).id(), Some("minecraft:snow_block"));
}

#[test]
fn chess_and_poker_need_free_chairs() {
    let t = [0, 64, 0];
    let chairs = [[1, 64, 0], [1, 64, 1], [0, 64, 2], [1, 65, 0]];
    // Chess: any adjacent chair, corners too; never another height or further away.
    assert_eq!(rec::chess_seats(t, &chairs), vec![[1, 64, 0], [1, 64, 1]]);
    // Poker: only the sides.
    assert_eq!(rec::poker_seats(t, &chairs), vec![[1, 64, 0]]);
    assert_eq!(Venue::Chess.capacity(), 2);
    assert_eq!(Venue::Poker.capacity(), 4);
    assert_eq!(Venue::Ur.capacity(), 2);
    let mut m = Mock::default();
    let mut camp = camp_with(3, &mut m);
    let table = [5, 64, 5];
    block(&mut m, table, Venue::Chess.block());
    replan(&mut camp, &m);
    assert!(!activities(&camp, 0, &m).contains(&Activity::Chess), "no chair, no chess");
    block(&mut m, [6, 64, 6], rec::CHAIR);
    replan(&mut camp, &m);
    assert!(activities(&camp, 0, &m).contains(&Activity::Chess));
    // The one chair taken: nobody else sits down.
    start_play(&mut camp, 1, Activity::Chess, Some(table), [6, 64, 6]);
    assert!(!activities(&camp, 0, &m).contains(&Activity::Chess));
    // The game of Ur needs no chair.
    block(&mut m, [5, 64, 8], Venue::Ur.block());
    replan(&mut camp, &m);
    assert!(activities(&camp, 0, &m).contains(&Activity::Ur));
}

#[test]
fn billiards_needs_exactly_two() {
    assert!(!rec::billiards_on(1) && rec::billiards_on(2) && !rec::billiards_on(3));
    let mut m = Mock::default();
    let mut camp = camp_with(3, &mut m);
    let table = [4, 64, 0];
    block(&mut m, table, Venue::Billiards.block());
    replan(&mut camp, &m);
    start_play(&mut camp, 0, Activity::Billiards, Some(table), [5, 64, 0]);
    camp.colonists[0].recreation.level = 30.0;
    run(&mut camp, &mut m, 30, |_, _| false);
    assert_eq!(camp.colonists[0].status.to_english(), "Waiting for a billiards partner");
    assert!(camp.colonists[0].recreation.level <= 30.0, "no fun alone");
    // A third can't join a full table: the second spot is the last.
    start_play(&mut camp, 1, Activity::Billiards, Some(table), [3, 64, 0]);
    camp.colonists[1].recreation.level = 30.0;
    run(&mut camp, &mut m, 30, |_, _| false);
    assert_eq!(camp.colonists[0].status.to_english(), "Playing billiards");
    assert!(camp.colonists[0].recreation.level > 30.0);
    assert!(!activities(&camp, 2, &m).contains(&Activity::Billiards));
}

#[test]
fn hoopstone_areas_lie_across_the_line_five_out() {
    let ring = [0, 64, 0];
    let areas = rec::throw_areas(ring);
    // North: centre 5 out on -z, long side along x.
    assert_eq!(areas[0], [[0, 64, -5], [-1, 64, -5], [1, 64, -5]]);
    // East: 5 out on +x, long side along z.
    assert_eq!(areas[1], [[5, 64, 0], [5, 64, -1], [5, 64, 1]]);
    assert_eq!(areas[2], [[0, 64, 5], [-1, 64, 5], [1, 64, 5]]);
    assert_eq!(areas[3], [[-5, 64, 0], [-5, 64, -1], [-5, 64, 1]]);
    // Usable only where every cell of an area can be stood in.
    assert_eq!(rec::usable_areas(ring, |_| true), vec![0, 1, 2, 3]);
    assert_eq!(rec::usable_areas(ring, |p| p != [1, 64, -5] && p[0] > -5), vec![1, 2]);
    assert!(rec::usable_areas(ring, |_| false).is_empty());
    // In the camp: three throwers at most, each on its own area; a walled-in ring is unusable.
    let mut m = Mock::default();
    let mut camp = camp_with(4, &mut m);
    let ring = [8, 64, -8];
    block(&mut m, ring, Venue::Hoopstone.block());
    replan(&mut camp, &m);
    assert!(activities(&camp, 0, &m).contains(&Activity::Hoopstone));
    let a = rec::throw_areas(ring);
    start_play(&mut camp, 1, Activity::Hoopstone, Some(ring), a[0][0]);
    start_play(&mut camp, 2, Activity::Hoopstone, Some(ring), a[1][0]);
    let spot = camp.play_options(0, &m).into_iter().find(|o| o.activity == Activity::Hoopstone).unwrap().spot;
    assert!(spot == a[2][0] || spot == a[3][0]);
    start_play(&mut camp, 3, Activity::Hoopstone, Some(ring), a[2][0]);
    assert!(!activities(&camp, 0, &m).contains(&Activity::Hoopstone), "three already throw");
    for area in a {
        for p in area {
            block(&mut m, p, "minecraft:stone");
        }
    }
    let mut camp2 = camp_with(1, &mut m);
    replan(&mut camp2, &m);
    assert!(!activities(&camp2, 0, &m).contains(&Activity::Hoopstone));
    assert_eq!(Venue::Horseshoes.capacity(), 3);
}

#[test]
fn visitors_sit_facing_the_patient_or_stand_beside_the_bed() {
    let bed = [0, 64, 0];
    let any = |_: Pos| true;
    // A chair two blocks south, facing north (toward the bed): taken.
    assert_eq!(rec::visit_spot(bed, &[([0, 64, 2], Some([0, -1]))], &[], any), Some([0, 64, 2]));
    // Facing away, or too far (3 blocks): stand beside the bed instead.
    assert_eq!(rec::visit_spot(bed, &[([0, 64, 2], Some([0, 1]))], &[], any), Some([0, 64, -1]));
    assert_eq!(rec::visit_spot(bed, &[([0, 64, 3], Some([0, -1]))], &[], any), Some([0, 64, -1]));
    // Diagonal within 2.2 (1,2: 2.24 is too far; 1,1: 1.41 fine) facing roughly toward it.
    assert_eq!(rec::visit_spot(bed, &[([1, 64, 2], Some([0, -1]))], &[], any), Some([0, 64, -1]));
    assert_eq!(rec::visit_spot(bed, &[([1, 64, 1], Some([-1, 0]))], &[], any), Some([1, 64, 1]));
    // In the camp: a sick colonist in bed gets visited, and enjoys it at the usual rate.
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    ordinary_bed(&mut m, [3, 64, 3]);
    replan(&mut camp, &m);
    m.health.insert(camp.colonists[1].id, (4.0, 20.0));
    m.night = false;
    run(&mut camp, &mut m, 400, |c, _| c.colonists[1].asleep);
    assert!(camp.colonists[1].sick && camp.colonists[1].asleep, "{}", camp.colonists[1].status);
    // Daylight does not wake the sick.
    run(&mut camp, &mut m, 20, |_, _| false);
    assert!(camp.colonists[1].asleep);
    assert!(activities(&camp, 0, &m).contains(&Activity::VisitSick));
    let visit = camp.play_options(0, &m).into_iter().find(|o| o.activity == Activity::VisitSick).unwrap();
    camp.colonists[1].recreation.level = 20.0;
    start_play(&mut camp, 0, Activity::VisitSick, None, visit.spot);
    camp.colonists[0].recreation.session = Some(rec::Session {
        activity: Activity::VisitSick,
        started: m.time,
        until: m.time + rec::SESSION,
        playing_since: None,
        look: None,
        patient: Some(camp.colonists[1].id),
        built: false,
    });
    run(&mut camp, &mut m, 100, |_, _| false);
    assert!(camp.colonists[1].recreation.level > 20.0);
    assert_eq!(camp.colonists[1].status.to_english(), "Sick in bed");
    camp.colonists[1].exposure.hypo = 0.5;
    run(&mut camp, &mut m, 2, |_, _| false);
    assert_eq!(camp.colonists[1].status.to_english(), "Sick in bed (hypothermia)");
    camp.colonists[1].exposure.hypo = 0.0;
    run(&mut camp, &mut m, 2, |_, _| false);
    assert_eq!(camp.colonists[1].status.to_english(), "Sick in bed");
    // Bed rest heals slowly; once mostly healed it gets up.
    let before = m.health[&camp.colonists[1].id].0;
    run(&mut camp, &mut m, 2 * rec::HEAL_EVERY, |_, _| false);
    assert!(m.health[&camp.colonists[1].id].0 > before);
    m.health.insert(camp.colonists[1].id, (20.0, 20.0));
    run(&mut camp, &mut m, 250, |c, _| !c.colonists[1].sick);
    assert!(!camp.colonists[1].sick && !camp.colonists[1].asleep);
}

#[test]
fn games_train_skills_at_their_rates() {
    // Shooting trains guard work, intellectual research work.
    assert_eq!(rec::Skill::Shooting.work(), Work::Guard);
    assert_eq!(rec::Skill::Intellectual.work(), Work::Research);
    let rate = |a: Activity| a.training().unwrap().1;
    assert_eq!(rate(Activity::Poker), 2.0 * rate(Activity::Chess));
    assert!(rate(Activity::Ur) < rate(Activity::Chess));
    assert_eq!(Activity::Billiards.training().unwrap().0, rec::Skill::Shooting);
    assert_eq!(Activity::Hoopstone.training().unwrap().0, rec::Skill::Shooting);
    assert_eq!(Activity::Horseshoes.training().unwrap().0, rec::Skill::Shooting);
    assert!(Activity::Walk.training().is_none() && Activity::Read.training().is_none());
    // Fractions carry over: 400 ticks of chess is one research XP.
    let mut r = rec::Recreation::default();
    let mut whole = 0;
    for _ in 0..400 {
        whole += r.train(Work::Research, rec::CHESS_RATE);
    }
    assert_eq!(whole, 1);
    // In the camp: a long poker game earns research XP at twice the chess rate.
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let table = [3, 64, 0];
    block(&mut m, table, Venue::Poker.block());
    block(&mut m, [2, 64, 0], rec::CHAIR);
    replan(&mut camp, &m);
    camp.colonists[0].recreation.level = 0.0;
    start_play(&mut camp, 0, Activity::Poker, Some(table), [2, 64, 0]);
    run(&mut camp, &mut m, 500, |_, _| false);
    assert!(camp.colonists[0].xp.0[Work::Research.index()] >= 2, "{:?}", camp.colonists[0].xp);
}

#[test]
fn skygazing_label_changes_and_needs_open_sky() {
    let labels: Vec<String> = (0..5).map(|k| rec::skygaze_label(k * 150).to_english()).collect();
    let mut unique = labels.clone();
    unique.dedup();
    assert_eq!(unique.len(), 5, "{labels:?}");
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    replan(&mut camp, &m);
    assert!(!activities(&camp, 0, &m).contains(&Activity::Skygaze));
    m.sky = true;
    assert!(activities(&camp, 0, &m).contains(&Activity::Skygaze));
    // Walks and meditation are always open.
    let a = activities(&camp, 0, &m);
    assert!(a.contains(&Activity::Walk) && a.contains(&Activity::Meditate));
}

#[test]
fn recreation_and_reading_policy_survive_a_save() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.colonists[0].recreation.level = 42.0;
    camp.colonists[0].recreation.reading.deny("minecraft:written_book");
    camp.colonists[0].recreation.train(Work::Research, 0.5);
    let back = decode(&encode(&camp)).unwrap();
    assert_eq!(back.colonists[0].recreation.level, 42.0);
    assert!(!back.colonists[0].recreation.reading.permits("minecraft:written_book"));
    assert_eq!(back.colonists[0].recreation.training.get(&Work::Research), Some(&0.5));
    // Older saves without recreation load full.
    let old = encode(&camp).replace("\"recreation\"", "\"recreation_old\"");
    assert_eq!(decode(&old).unwrap().colonists[0].recreation.level, rec::FULL);
}

#[test]
fn a_colonist_up_from_a_chair_meditates_and_skygazes_on_free_ground() {
    // Still in the chair's block (seated colonists are put on the seat): the spot is the ground
    // beside it, never the chair.
    let mut m = Mock::default();
    m.sky = true;
    let mut camp = camp_with(1, &mut m);
    let chair = [3, 64, 3];
    block(&mut m, chair, rec::CHAIR);
    let id = camp.colonists[0].id;
    m.pos.insert(id, [3.5, 64.625, 3.5]);
    for a in [Activity::Meditate, Activity::Skygaze] {
        let o = camp.play_options(0, &m).into_iter().find(|o| o.activity == a).unwrap();
        assert_ne!(o.spot, chair, "{a:?}");
        assert!(rec::standable(&m, o.spot), "{a:?} at {:?}", o.spot);
        assert!(manhattan(o.spot, chair) <= 2, "{a:?} at {:?}", o.spot);
    }
    // On open ground it stays where it is.
    m.pos.insert(id, [6.5, 64.0, 6.5]);
    let o = camp.play_options(0, &m).into_iter().find(|o| o.activity == Activity::Meditate).unwrap();
    assert_eq!(o.spot, [6, 64, 6]);
}

#[test]
fn several_play_orders_in_one_tick_all_start() {
    let mut m = Mock::default();
    m.sky = true;
    let mut camp = camp_with(2, &mut m);
    let (a, b) = (camp.colonists[0].id, camp.colonists[1].id);
    for c in &mut camp.colonists {
        c.recreation.level = 5.0;
    }
    camp.rt.force_play.push((a, Activity::Meditate));
    camp.rt.force_play.push((b, Activity::Skygaze));
    run(&mut camp, &mut m, 1, |_, _| false);
    let kind = |i: usize| match camp.colonists[i].task.as_ref().map(|t| &t.kind) {
        Some(TaskKind::Recreate { activity, .. }) => Some(*activity),
        _ => None,
    };
    assert_eq!(kind(0), Some(Activity::Meditate));
    assert_eq!(kind(1), Some(Activity::Skygaze));
    assert!(camp.rt.force_play.is_empty());
}

#[test]
fn town_halls_found_colonies_and_claims_keep_strangers_out() {
    use super::claims::{self, Claim, Founding};
    use super::rules::Rules;
    let (me, you, guest) = (1u128, 2u128, 3u128);
    let mut camp = Camp::new(me, "Oakden", [100, 64, 100]);
    camp.permissions.set_rank(guest, super::permissions::Rank::Officer);
    let mut list = vec![Claim::of(&camp)];
    // The colony founded by command takes its town hall inside its land; a second one is refused.
    assert_eq!(claims::founding(&list, me, [110, 64, 90], &Rules::default()), Ok(Founding::Hall(0)));
    camp.hall = Some([110, 64, 90]);
    list = vec![Claim::of(&camp)];
    assert!(claims::founding(&list, me, [120, 64, 100], &Rules::default()).is_err(), "one town hall per colony");
    // Strangers can't found inside it or next to it, nor build there; the owner and guests can.
    assert!(claims::founding(&list, you, [120, 64, 100], &Rules::default()).is_err());
    assert!(claims::founding(&list, you, [110 + 16 * 8, 64, 90], &Rules::default()).is_err(), "its land would overlap");
    assert_eq!(claims::founding(&list, you, [110 + 16 * 9, 64, 90], &Rules::default()), Ok(Founding::New));
    let edge = [110 + 16 * 4, 64, 90];
    assert!(!claims::may_place(&list, you, edge) && claims::may_place(&list, me, edge) && claims::may_place(&list, guest, edge));
    assert!(claims::may_place(&list, you, [110 + 16 * 5, 64, 90]), "outside the claim");
}

#[test]
fn the_injured_lie_in_hospital_beds_where_doctors_treat_them() {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    let (doc, patient) = (camp.colonists[0].id, camp.colonists[1].id);
    camp.colonists[1].priorities = Priorities([0; WORKS]);
    // A finished hospital near the centre, with a bed inside; a plain bed outside.
    let bp = blueprint::hut(Work::Doctor, 1);
    camp.research.grant_huts("hospital");
    let id = camp.add_order(bp.clone(), [4, 64, 4], 0, None).unwrap();
    let o = camp.orders.iter().find(|o| o.id == id).unwrap().clone();
    for (i, p) in bp.parts.iter().enumerate() {
        m.blocks.insert(o.part_pos(i), BlockView::Block { id: p.block.clone(), mature: false });
    }
    camp.plan(&m);
    assert_eq!(camp.workplaces.len(), 1);
    let (lo, _) = o.bounds();
    let hb = [lo[0] + 1, lo[1] + 1, lo[2] + 1];
    block(&mut m, hb, "minecraft:white_bed");
    block(&mut m, [-6, 64, -6], "minecraft:red_bed");
    replan(&mut camp, &m);
    // The mock's hut is not roofed, so the scan finds no room; put in the hospital room it would find.
    camp.rt.rooms.rooms = vec![rooms::Room {
        building: id,
        role: rooms::Role::Hospital,
        cells: Default::default(),
        floor: 9,
        doors: vec![],
        beds: vec![hb, [hb[0] + 1, hb[1], hb[2]]],
        cots: vec![],
        tables: vec![],
        chairs: vec![],
        rec: vec![],
        cooking: vec![],
        work: vec![],
        shelves: vec![],
        filth: 0,
        stats: Default::default(),
        t_c: None,
        thermal: Default::default(),
        hint: rooms::Hint { hospital: true, prison: false },
        min: lo,
        max: o.bounds().1,
    }];
    assert_eq!(camp.hospital_beds(), vec![hb]);
    assert!(camp.has_doctor());
    // Hurt (60%: above "sick", below "injured"): to the hospital bed, by day too.
    m.night = false;
    m.health.insert(patient, (12.0, 20.0));
    m.health.insert(doc, (20.0, 20.0));
    let torso = camp.colonists[1].body.find(body::Kind::Torso, body::Side::Center).unwrap();
    camp.colonists[1].body.hurt(torso, 24.0, body::Damage::Blunt);
    run(&mut camp, &mut m, 400, |c, _| c.colonists[1].asleep);
    assert!(camp.colonists[1].sick && camp.colonists[1].asleep, "{}", camp.colonists[1].status);
    assert_eq!(camp.colonists[1].sickbed, Some(hb));
    assert_ne!(camp.colonists[1].bed, Some(hb), "a hospital bed is nobody's own");
    // The doctor treats the patient lying there.
    stock(&mut m, "minecraft:golden_apple", 1);
    let treated = run(&mut camp, &mut m, 2000, |c, _| remembers(&c.colonists[1], |e| matches!(e, EventKind::Treated { .. })));
    assert!(treated, "{}", camp.colonists[0].status);
}

// ---------------------------------------------------------------- H1 / H1a: huts apart from works

use super::building;

/// A hut of `building` (its blueprint named as the importer's buildings are) built at `origin`.
fn built_hut(camp: &mut Camp, m: &mut Mock, building: &str, work: Work, origin: Pos) -> u32 {
    let mut bp = blueprint::hut(work, 1);
    bp.name = format!("{building}_hut_1");
    let order = camp.add_order(bp.clone(), origin, 0, None).unwrap();
    let o = camp.orders.iter().find(|o| o.id == order).unwrap().clone();
    for (i, p) in bp.parts.iter().enumerate() {
        m.blocks.insert(o.part_pos(i), BlockView::Block { id: p.block.clone(), mature: false });
    }
    camp.plan(m);
    camp.workplaces.iter().find(|w| w.origin == origin).expect("the finished hut became a workplace").id
}

#[test]
fn every_extra_building_is_a_hut_of_its_work_and_knows_its_own_id() {
    for (id, work, _) in building::EXTRA {
        let bp = Blueprint { name: format!("{id}_hut_3"), parts: Vec::new(), style: None, graves: Vec::new(), volume: None };
        assert_eq!(bp.workplace(), Some((*work, 3)), "{id}");
        assert_eq!(bp.building_id().as_deref(), Some(*id), "{id}");
        assert_eq!(Blueprint::named(&format!("{id}_hut_2")).and_then(|b| b.workplace()), Some((*work, 2)), "{id} by command");
    }
    // A work's own hut keeps its older id, the warden's its `prison` files.
    let own = Blueprint { name: "cook_hut_1".into(), parts: Vec::new(), style: None, graves: Vec::new(), volume: None };
    assert_eq!(own.building_id().as_deref(), Some("cook"));
    let prison = Blueprint { name: "warden_hut_2".into(), parts: Vec::new(), style: None, graves: Vec::new(), volume: None };
    assert_eq!((prison.workplace(), prison.building_id().as_deref()), (Some((Work::Warden, 2)), Some("prison")));
    // The tavern and the residence are no workplace but are levels of a building all the same.
    let tavern = Blueprint { name: "tavern_2".into(), parts: Vec::new(), style: None, graves: Vec::new(), volume: None };
    assert_eq!((tavern.workplace(), tavern.building_id().as_deref()), (None, Some("tavern")));
}

#[test]
fn huts_of_one_work_share_its_column_and_keep_their_building() {
    let mut m = Mock::default();
    let mut camp = camp_with(5, &mut m);
    let cook = built_hut(&mut camp, &mut m, "cook", Work::Cook, [20, 64, 20]);
    let baker = built_hut(&mut camp, &mut m, "baker", Work::Cook, [30, 64, 30]);
    let kitchen = built_hut(&mut camp, &mut m, "kitchen", Work::Cook, [40, 64, 40]);
    let by = |id: u32| camp.workplaces.iter().find(|w| w.id == id).unwrap();
    assert_eq!((by(cook).work, by(cook).building_id()), (Work::Cook, "cook"));
    assert_eq!((by(baker).work, by(baker).building_id()), (Work::Cook, "baker"));
    assert_eq!((by(kitchen).work, by(kitchen).building_id()), (Work::Cook, "kitchen"));
    // One column, three huts' worth of room (two each at tier 1): five colonists hired as cooks, in any hut.
    let ids: Vec<_> = camp.colonists.iter().map(|c| c.id).collect();
    assert_eq!(camp.hire_at(ids[0], baker), Ok(()));
    assert_eq!(camp.hire_at(ids[1], baker), Ok(()));
    assert!(camp.hire_at(ids[2], baker).is_err(), "the bakery is full");
    assert_eq!(camp.hire(ids[2], Work::Cook), Ok(cook), "the column's next hut with room");
    assert!(camp.hire_at(ids[3], kitchen).is_ok());
    assert!(camp.colonists.iter().take(4).all(|c| c.hired == Some(Work::Cook)));
    assert_eq!(camp.colonists[0].workplace, Some(baker));
    assert_eq!(camp.colonists[3].workplace, Some(kitchen));
    // Each hut upgrades as its own building: the closure is asked for `baker`, not `cook`.
    let asked = std::cell::RefCell::new(Vec::new());
    camp.workplaces.iter_mut().find(|w| w.id == baker).unwrap().style = Some("medievaloak".into());
    camp.upgrade(baker, None, |s, b, l| {
        asked.borrow_mut().push((s.to_owned(), b.to_owned(), l));
        None
    })
    .unwrap();
    assert_eq!(*asked.borrow(), vec![("medievaloak".to_owned(), "baker".to_owned(), 2)]);
    // Saves from before the table (no `building`) load as the work's own hut.
    let old: super::camp::Workplace = serde_json::from_str(r#"{"id":1,"work":"Cook","tier":1,"origin":[0,0,0],"rot":0,"station":[0,0,0]}"#).unwrap();
    assert_eq!(old.building_id(), "cook");
}

#[test]
fn a_baker_hut_staff_cooks_like_any_cook() {
    // The work, not the building, decides what a hired colonist does: a cook hired at the bakery cooks.
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let baker = built_hut(&mut camp, &mut m, "baker", Work::Cook, [20, 64, 20]);
    camp.hire_at(camp.colonists[0].id, baker).unwrap();
    let smoker = [4, 64, -4];
    m.blocks.insert(smoker, BlockView::Block { id: "minecraft:smoker".into(), mature: false });
    m.containers.insert(smoker, Counts::new());
    stock(&mut m, "minecraft:potato", 4);
    stock(&mut m, "minecraft:coal", 2);
    let loaded = run(&mut camp, &mut m, 1500, |_, m| m.containers[&smoker].get("minecraft:potato") == Some(&4));
    assert!(loaded, "{} / {:?}", camp.colonists[0].status, m.containers[&smoker]);
    assert!(camp.colonists[0].xp.0[Work::Cook.index()] > 0, "the bakery's staff cooked");
}

#[test]
fn the_new_buildings_are_imported_with_hut_blocks_recipes_and_names() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let read = |p: &str| std::fs::read_to_string(root.join(p)).unwrap_or_else(|e| panic!("{p}: {e}"));
    let styles: serde_json::Value = serde_json::from_str(&read("data/foundry_settlements/foundry_blueprints/styles.json")).unwrap();
    let have = styles["styles"]["medievaloak"].as_object().unwrap();
    let en: serde_json::Value = serde_json::from_str(&read("assets/foundry_settlements/lang/en_us.json")).unwrap();
    let de: serde_json::Value = serde_json::from_str(&read("assets/foundry_settlements/lang/de_de.json")).unwrap();
    let mut imported = 0;
    for id in building::extra_ids().chain(["fish", "concretemixer"]) {
        // The hut block: block data, blockstate, model, item, recipe, loot table and both names.
        for p in [
            format!("data/foundry_settlements/sunrise/block/hut_{id}.json"),
            format!("assets/foundry_settlements/blockstates/hut_{id}.json"),
            format!("assets/foundry_settlements/models/block/hut_{id}.json"),
            format!("assets/foundry_settlements/items/hut_{id}.json"),
            format!("data/foundry_settlements/recipe/hut_{id}.json"),
            format!("data/foundry_settlements/loot_table/blocks/hut_{id}.json"),
        ] {
            assert!(root.join(&p).exists(), "{p}");
        }
        let key = format!("block.foundry_settlements.hut_{id}");
        assert!(en.get(&key).is_some() && de.get(&key).is_some(), "{key}");
        // Its blueprint in the medieval oak style: every level parses, and the building's own hut block
        // sits at its anchor (the stable is borrowed from the closest wooden style: H1-stable).
        let Some(levels) = have.get(id) else {
            assert_eq!(id, "stable", "{id} has no medievaloak blueprint");
            continue;
        };
        for level in levels.as_array().unwrap() {
            let level = level.as_u64().unwrap();
            let text = read(&format!("data/foundry_settlements/foundry_blueprints/medievaloak/{id}{level}.json"));
            let name = if building::work_of(id).is_some() { format!("{id}_hut_{level}") } else { format!("{id}_{level}") };
            let bp = Blueprint::from_import(&name, "medievaloak", &text).unwrap_or_else(|e| panic!("{id}{level}: {e}"));
            assert!(!bp.parts.is_empty(), "{id}{level}");
            let own = format!("foundry_settlements:hut_{id}");
            assert!(bp.parts.iter().any(|p| p.block == own), "{id}{level} has its hut block");
            assert_eq!(bp.workplace().map(|w| w.1), building::work_of(id).map(|_| level as u8), "{id}{level}");
        }
        imported += 1;
    }
    assert!(imported >= 30, "{imported} buildings imported");
}

// ---------------------------------------------------------------- garments (AP1-AP3 wired)

mod garment_wiring {
    use super::super::garments::{self, Garment, GarmentKind, Material, Policy, Quality};
    use super::super::permissions::Action;
    use super::super::ui::paper::Row;
    use super::*;

    fn shirt(q: Quality) -> (String, Garment) {
        (GarmentKind::Shirt.item_id(Material::Wool), Garment::new(900, GarmentKind::Shirt, Material::Wool, q))
    }

    /// Puts a garment in the stockpile and in the wardrobe ledger with its rolled quality.
    fn stock_garment(camp: &mut Camp, m: &mut Mock, g: Garment) {
        stock(m, &super::super::wardrobe::item_of(&g), 1);
        camp.next_garment = camp.next_garment.max(g.id);
        camp.wardrobe.push(g);
    }

    fn worn(camp: &Camp, i: usize) -> Vec<(GarmentKind, Quality)> {
        camp.colonists[i].apparel.worn().iter().map(|g| (g.kind, g.quality)).collect()
    }

    #[test]
    fn new_colonists_wear_only_underwear_until_clothes_exist() {
        let mut m = Mock::default();
        let mut camp = camp_with(2, &mut m);
        run(&mut camp, &mut m, 600, |_, _| false);
        for c in &camp.colonists {
            assert!(c.apparel.underwear_only() && c.apparel.worn().is_empty());
            assert_eq!(c.outfit.preset, garments::Preset::Anything);
        }
        assert!(camp.wardrobe.is_empty());
    }

    #[test]
    fn colonists_dress_from_the_stockpile_keeping_the_garments_quality() {
        let mut m = Mock::default();
        let mut camp = camp_with(1, &mut m);
        let (_, g) = shirt(Quality::Excellent);
        let item = super::super::wardrobe::item_of(&g);
        stock_garment(&mut camp, &mut m, g);
        let done = run(&mut camp, &mut m, 600, |c, _| !c.colonists[0].apparel.worn().is_empty());
        assert!(done, "{}", camp.colonists[0].status);
        assert_eq!(worn(&camp, 0), vec![(GarmentKind::Shirt, Quality::Excellent)]);
        assert_eq!(in_stock(&m, &item), 0, "the item left the stockpile");
        assert!(camp.wardrobe.is_empty(), "no longer stock");
        assert!(camp.colonists[0].apparel.wears(super::super::apparel::Layer::Middle));
        assert!(camp.colonists[0].apparel.wears(super::super::apparel::Layer::Underwear));
        // A better shirt in stock replaces it; the old one goes back to the stockpile.
        let better = Garment::new(901, GarmentKind::Shirt, Material::Leather, Quality::Masterwork);
        let better_item = super::super::wardrobe::item_of(&better);
        stock_garment(&mut camp, &mut m, better);
        let swapped = run(&mut camp, &mut m, 900, |c, _| c.colonists[0].apparel.worn().iter().any(|g| g.id == 901));
        assert!(swapped, "{:?}", worn(&camp, 0));
        run(&mut camp, &mut m, 600, |_, _| false);
        assert_eq!(in_stock(&m, &item), 1, "the old shirt was put back");
        assert_eq!(in_stock(&m, &better_item), 0);
        assert!(camp.colonists[0].apparel.wears(super::super::apparel::Layer::Underwear));
    }

    #[test]
    fn an_outfit_policy_decides_what_is_worn() {
        let mut m = Mock::default();
        let mut camp = camp_with(1, &mut m);
        let id = camp.colonists[0].id;
        assert!(camp.set_outfit(id, "Soldier"));
        assert!(!camp.set_outfit(id, "nonsense"));
        // A poor-quality shirt is below a soldier's floor; a duster is on its list.
        stock_garment(&mut camp, &mut m, Garment::new(910, GarmentKind::Shirt, Material::Cloth, Quality::Awful));
        stock_garment(&mut camp, &mut m, Garment::new(911, GarmentKind::Duster, Material::Leather, Quality::Normal));
        run(&mut camp, &mut m, 800, |c, _| !c.colonists[0].apparel.worn().is_empty());
        run(&mut camp, &mut m, 200, |_, _| false);
        assert_eq!(worn(&camp, 0), vec![(GarmentKind::Duster, Quality::Normal)]);
        // Changed to worker: a duster is not work clothes, so it comes off and is stored again.
        assert!(camp.set_outfit(id, "worker"));
        let off = run(&mut camp, &mut m, 800, |c, _| c.colonists[0].apparel.worn().iter().all(|g| g.kind != GarmentKind::Duster));
        assert!(off, "{:?}", worn(&camp, 0));
        assert!(camp.colonists[0].apparel.wears(super::super::apparel::Layer::Underwear));
        run(&mut camp, &mut m, 800, |_, _| false);
        assert_eq!(in_stock(&m, "foundry_settlements:leather_duster"), 1);
    }

    #[test]
    fn clothes_wear_out_with_time_and_hits_and_lower_the_mood() {
        let mut m = Mock::default();
        let mut camp = camp_with(1, &mut m);
        let id = camp.colonists[0].id;
        let g = Garment::new(920, GarmentKind::Jacket, Material::Cloth, Quality::Normal);
        let max = g.max_hp;
        camp.colonists[0].apparel.dress(g);
        // Time: one wear pass after a day's worth of ticks (capped per pass).
        camp.rt.last_wear = Some(0);
        camp.wear_garments(2 * SOCIAL_EVERY);
        let hp = camp.colonists[0].apparel.worn()[0].hp;
        assert!(hp < max && hp > max - 1.0, "{hp}");
        // Hits: many of them destroy it, and nothing else is worn after.
        for _ in 0..40 {
            camp.garments_hit(id, super::super::body::Kind::Torso, 10.0);
        }
        assert!(camp.colonists[0].apparel.worn().is_empty());
        assert!(camp.colonists[0].apparel.wears(super::super::apparel::Layer::Underwear));
        // A worn-out piece pulls the mood down.
        let mut tired = Garment::new(921, GarmentKind::Shirt, Material::Cloth, Quality::Normal);
        tired.hp = 1.0;
        let before = {
            camp.social(&m, 1000);
            camp.colonists[0].mood
        };
        camp.colonists[0].apparel.dress(tired);
        camp.social(&m, 1200);
        assert_eq!(camp.colonists[0].mood, before + garments::WORN_OUT_MOOD);
    }

    #[test]
    fn death_taints_the_clothes_and_the_body_keeps_its_underwear() {
        let mut m = Mock::default();
        let mut camp = camp_with(2, &mut m);
        let (a, b) = (camp.colonists[0].id, camp.colonists[1].id);
        camp.colonists[0].apparel.dress(Garment::new(930, GarmentKind::Shirt, Material::Wool, Quality::Good));
        camp.colonists[0].apparel.dress(Garment::new(931, GarmentKind::Trousers, Material::Wool, Quality::Good));
        let body = camp.died(a, "minecraft:zombie", [1, 64, 1], 50).unwrap();
        // The clothes stay on the corpse until someone strips it.
        let dropped = camp.corpses[0].apparel.clone();
        assert_eq!(dropped.len(), 2);
        assert!(camp.limbo.is_empty() && m.dropped_gear.is_empty());
        assert!(dropped.iter().all(|g| g.tainted && g.name().starts_with("tainted ")));
        assert_eq!(camp.memorials[0].apparel.layers(), vec![super::super::apparel::Layer::Underwear]);
        assert!(camp.memorials[0].apparel.worn().is_empty());
        // Stripped, the pieces are in limbo until the haulers bring the items to the stockpile.
        assert_eq!(camp.strip_body(body, &mut m), Ok(2));
        assert_eq!(camp.limbo.len(), 2);
        let item = GarmentKind::Shirt.item_id(Material::Wool);
        stock(&mut m, &item, 1);
        camp.rt.stockpiles = vec![STOCK];
        camp.sync_wardrobe(&m);
        assert_eq!(camp.limbo.len(), 1, "the shirt left limbo");
        assert!(camp.wardrobe.iter().any(|g| g.tainted && g.quality == Quality::Good && g.kind == GarmentKind::Shirt));
        // A soldier never wears it; anyone else does as a last resort and feels it.
        let i = camp.index(b).unwrap();
        assert!(camp.set_outfit(b, "soldier"));
        assert!(camp.plan_outfit(i, &m, 60).is_none());
        assert!(camp.set_outfit(b, "anything"));
        let done = run(&mut camp, &mut m, 600, |c, _| !c.colonists[0].apparel.worn().is_empty());
        assert!(done);
        assert_eq!(garments::mood_offset(camp.colonists[0].apparel.worn(), 0), garments::TAINTED_MOOD);
    }

    #[test]
    fn items_taken_from_the_stockpile_drop_out_of_the_wardrobe() {
        let mut m = Mock::default();
        let mut camp = camp_with(1, &mut m);
        let (item, g) = shirt(Quality::Good);
        stock_garment(&mut camp, &mut m, g);
        m.containers.get_mut(&STOCK).unwrap().remove(&item);
        camp.rt.stockpiles = vec![STOCK];
        camp.sync_wardrobe(&m);
        assert!(camp.wardrobe.is_empty());
        // Items put in by hand get a normal-quality record.
        stock(&mut m, &item, 2);
        camp.sync_wardrobe(&m);
        assert_eq!(camp.wardrobe.len(), 2);
        assert!(camp.wardrobe.iter().all(|g| g.quality == Quality::Normal && !g.tainted));
    }

    #[test]
    fn the_tailor_sews_garments_for_the_bare_and_rolls_their_quality() {
        let mut m = Mock::default();
        let mut camp = camp_with(1, &mut m);
        stock(&mut m, "minecraft:string", 40);
        stock(&mut m, "minecraft:white_wool", 10);
        let done = run(&mut camp, &mut m, 6000, |c, _| c.colonists[0].apparel.worn().iter().any(|g| g.kind == GarmentKind::Shirt));
        assert!(done, "stock {:?}, {}", m.containers[&STOCK], camp.colonists[0].status);
        let g = camp.colonists[0].apparel.worn().iter().find(|g| g.kind == GarmentKind::Shirt).unwrap();
        assert!(g.hp > g.max_hp - 1.0 && g.hp > 0.0);
        assert!(camp.colonists[0].xp.0[Work::Tailor.index()] > 0);
    }

    #[test]
    fn garment_state_saves_and_old_saves_load() {
        let mut m = Mock::default();
        let mut camp = camp_with(1, &mut m);
        let mut g = Garment::new(940, GarmentKind::Parka, Material::Leather, Quality::Legendary);
        g.tainted = true;
        camp.colonists[0].apparel.dress(g.clone());
        camp.colonists[0].outfit = Policy::soldier();
        camp.wardrobe.push(Garment::new(941, GarmentKind::Cap, Material::Cloth, Quality::Poor));
        camp.limbo.push(g.clone());
        camp.next_garment = 941;
        let back: Camp = serde_json::from_str(&serde_json::to_string(&camp).unwrap()).unwrap();
        assert_eq!(back.colonists[0].apparel.worn(), &[g.clone()]);
        assert_eq!(back.colonists[0].outfit, Policy::soldier());
        assert_eq!((back.wardrobe.len(), back.limbo.len(), back.next_garment), (1, 1, 941));
        // A save from before garments has none of the fields.
        let mut v = serde_json::to_value(&camp).unwrap();
        let o = v.as_object_mut().unwrap();
        o.remove("wardrobe");
        o.remove("limbo");
        o.remove("next_garment");
        let c = o.get_mut("colonists").unwrap().as_array_mut().unwrap();
        c[0].as_object_mut().unwrap().remove("outfit");
        c[0]["apparel"].as_object_mut().unwrap().remove("garments");
        let old: Camp = serde_json::from_value(v).unwrap();
        assert!(old.wardrobe.is_empty() && old.limbo.is_empty());
        assert_eq!(old.colonists[0].outfit.preset, garments::Preset::Anything);
        assert!(old.colonists[0].apparel.worn().is_empty());
    }

    #[test]
    fn the_body_sheet_shows_the_outfit_picker_and_a_click_sets_the_policy() {
        use super::super::screens::{self, Click, Screen};
        use super::super::ui::paper_tests::{built, control, texts_of};
        let mut m = Mock::default();
        let mut camp = camp_with(1, &mut m);
        let id = camp.colonists[0].id;
        camp.colonists[0].apparel.dress(Garment::new(950, GarmentKind::Hat, Material::Wool, Quality::Normal));
        let gear = super::super::ui::body::open(id, &super::super::ui::body::GEAR);
        let (tab, targets) = built(&camp, gear, &Default::default());
        let hat = camp.colonists[0].apparel.worn()[0].name();
        assert!(texts_of(&tab).contains(&hat), "{hat}: {:?}", texts_of(&tab));
        // The picker has one button per policy side by side; the chosen one is marked.
        for preset in [garments::Preset::Anything, garments::Preset::Worker, garments::Preset::Soldier] {
            let shown = control(&tab.rows, &targets, &Click::Outfit { id, preset }).unwrap_or_else(|| panic!("no button for {preset:?}"));
            assert_eq!((shown.on, shown.marked), (true, preset == garments::Preset::Anything), "{preset:?}");
            assert!(!shown.tip.is_empty(), "{preset:?} says what they wear");
        }
        assert_eq!(screens::click_needs(&Click::Outfit { id, preset: garments::Preset::Worker }), Some(Action::ManageHuts));
        for preset in [garments::Preset::Soldier, garments::Preset::Worker, garments::Preset::Anything] {
            screens::apply(&mut camp, gear, &Click::Outfit { id, preset }, false);
            assert_eq!(camp.colonists[0].outfit.preset, preset);
        }
    }

    /// A tailor's hut at level 1, with the stockpile of `camp_with`.
    fn tailor_hut(camp: &mut Camp) -> u32 {
        for n in super::super::research_tree::tree().unlockers("tailor") {
            camp.research.grant(n.id.as_str());
        }
        let order = camp.place_order(super::super::blueprint::hut(Work::Tailor, 1), [20, 64, 20], 0, None, &[], None).unwrap();
        camp.finish_order(order, 1);
        camp.workplaces.iter().find(|w| w.work == Work::Tailor).unwrap().id
    }

    #[test]
    fn a_tailor_fills_a_sewing_order_from_stock_and_stores_the_garments() {
        let mut m = Mock::default();
        let mut camp = camp_with(1, &mut m);
        // The unasked sewing never makes parkas: these two are the order's.
        assert_eq!(camp.order_garment(GarmentKind::Parka, Material::Leather, 2), 2);
        let item = GarmentKind::Parka.item_id(Material::Leather);
        let need = garments::tailor_recipes().iter().find(|r| r.output == item).unwrap().inputs[0].1;
        stock(&mut m, "minecraft:leather", 2 * need);
        // A worker may not wear parkas, so what is sewn stays in the stockpile.
        let id = camp.colonists[0].id;
        assert!(camp.set_outfit(id, "worker"));
        let done = run(&mut camp, &mut m, 6000, |c, m| c.sewing.orders.is_empty() && in_stock(m, &GarmentKind::Parka.item_id(Material::Leather)) == 2);
        assert!(done, "left {:?}, stock {:?}, {}", camp.sewing, m.containers[&STOCK], camp.colonists[0].status);
        assert_eq!(in_stock(&m, "minecraft:leather"), 0, "the materials were used");
        assert!(camp.colonists[0].xp.0[Work::Tailor.index()] > 0);
        camp.sync_wardrobe(&m);
        assert_eq!(camp.wardrobe.iter().filter(|g| g.kind == GarmentKind::Parka).count(), 2, "each piece has its quality record");
        assert!(camp.colonists[0].apparel.worn().iter().all(|g| g.kind != GarmentKind::Parka));
    }

    #[test]
    fn an_order_without_materials_keeps_them_back_from_the_unasked_sewing() {
        let mut m = Mock::default();
        let mut camp = camp_with(1, &mut m);
        let item = GarmentKind::Parka.item_id(Material::Leather);
        let need = garments::tailor_recipes().iter().find(|r| r.output == item).unwrap().inputs[0].1;
        camp.order_garment(GarmentKind::Parka, Material::Leather, 1);
        stock(&mut m, "minecraft:leather", need - 1);
        run(&mut camp, &mut m, 3000, |_, _| false);
        assert_eq!(in_stock(&m, "minecraft:leather"), need - 1, "{}", camp.colonists[0].status);
        assert_eq!(camp.sewing.ordered(&item), 1);
        // The last piece of leather arrives: the order is sewn.
        stock(&mut m, "minecraft:leather", 1);
        let done = run(&mut camp, &mut m, 3000, |c, _| c.sewing.orders.is_empty());
        assert!(done, "stock {:?}, {}", m.containers[&STOCK], camp.colonists[0].status);
    }

    #[test]
    fn sewing_orders_save_and_old_saves_have_none() {
        let mut camp = Camp::new(7, "Test", [0, 64, 0]);
        camp.order_garment(GarmentKind::Cap, Material::Wool, 3);
        let back: Camp = serde_json::from_str(&serde_json::to_string(&camp).unwrap()).unwrap();
        assert_eq!(back.sewing, camp.sewing);
        let mut v = serde_json::to_value(&camp).unwrap();
        v.as_object_mut().unwrap().remove("sewing");
        let old: Camp = serde_json::from_value(v).unwrap();
        assert!(old.sewing.orders.is_empty());
        // The count stops at the cap, and withdrawing the last piece drops the order.
        assert_eq!(camp.order_garment(GarmentKind::Cap, Material::Wool, 99), super::super::tailoring::MAX_PER_ORDER);
        assert_eq!(camp.cancel_garment(GarmentKind::Cap, Material::Wool, u32::MAX), 0);
        assert!(camp.sewing.orders.is_empty());
    }

    #[test]
    fn the_tailor_hut_window_orders_and_withdraws_garments() {
        use super::super::screens::{self, Click, Screen};
        use super::super::ui::paper_tests::{built, en, row_of};
        let mut m = Mock::default();
        let mut camp = camp_with(1, &mut m);
        let wp = tailor_hut(&mut camp);
        let click = Click::Sew { kind: GarmentKind::Shirt, material: Material::Wool };
        let (tab, targets) = built(&camp, Screen::HutTab(wp, 4), &Default::default());
        assert_eq!(targets.clicks().filter(|c| matches!(c, Click::Sew { .. })).count(), 2 * 24, "one more and one fewer of every recipe");
        let row = row_of(&targets, &click).expect("the wool shirt");
        let Row::Choice { options, .. } = &tab.rows[row] else { panic!("{:?}", tab.rows[row]) };
        // Nothing to take off yet.
        assert_eq!(options.iter().map(|o| (o.right, o.enabled)).collect::<Vec<_>>(), [(true, false), (false, true)]);
        assert_eq!(screens::click_needs(&click), Some(Action::ManageBills));
        screens::apply(&mut camp, Screen::HutTab(wp, 4), &click, false);
        screens::apply(&mut camp, Screen::HutTab(wp, 4), &click, false);
        assert_eq!(camp.sewing.ordered("foundry_settlements:wool_shirt"), 2);
        let (tab, targets) = built(&camp, Screen::HutTab(wp, 4), &Default::default());
        let Row::Choice { title, sub, options, .. } = &tab.rows[row_of(&targets, &click).unwrap()] else { panic!("the wool shirt") };
        assert_eq!((en(title).as_str(), en(sub).contains('2'), options[0].enabled), ("Wool Shirt", true, true), "{sub:?}");
        screens::apply(&mut camp, Screen::HutTab(wp, 4), &click, true);
        assert_eq!(camp.sewing.ordered("foundry_settlements:wool_shirt"), 1);
        // Another hut's window has no sewing rows.
        let order = camp.place_order(super::super::blueprint::hut(Work::Farm, 1), [40, 64, 40], 0, None, &[], None).unwrap();
        camp.finish_order(order, 1);
        let farm = camp.workplaces.iter().find(|w| w.work == Work::Farm).unwrap().id;
        let (_, targets) = built(&camp, Screen::HutTab(farm, 4), &Default::default());
        assert!(!targets.clicks().any(|c| matches!(c, Click::Sew { .. })));
    }
}

// ---------------------------------------------------------------- sculptures (RM5)

#[path = "sculpture_tests.rs"]
mod sculpture_tests;
mod mind_tests;
mod body_wiring_tests;
mod damage_kinds_tests;
mod hit_height_tests;
mod raider_body_tests;
mod medical_tests;
mod disease_camp_tests;
mod passing_meal_tests;
mod medicine_policy_tests;
mod loadout_tests;
mod medicine_pack_tests;
mod guest_care_tests;
mod self_tend_tests;
mod cold_camp_tests;
mod body_look_camp_tests;

mod room_mood_tests;
mod faction_build_tests;
mod caravan_point_tests;
mod player_recipe_tests;
mod decor_tests;
mod downed_fate_tests;
mod downed_camp_tests;
mod shield_tests;
mod gear_tests;
mod crawl_tests;
mod escape_tests;
mod carried_tests;
mod journal_tests;
mod mentor_tests;
mod bed_feeding_tests;
#[path = "tests/infest_clear.rs"]
mod infest_clear;
#[path = "tests/roof_collapse_tests.rs"]
mod roof_collapse_tests;

mod fishing_tests;
mod h1_stable;
#[path = "construction_tests.rs"]
mod construction_tests;
#[path = "work_orders_ui_tests.rs"]
mod work_orders_ui_tests;
#[path = "hut_ui_tests.rs"]
mod hut_ui_tests;
mod mine_shaft_tests;
mod quarry_tests;
mod h1_styles;
mod raid_ai_tests;
mod pvp_raid_tests;
mod pvp_battle_tests;
mod thoughts_tests;
mod death_thought_tests;
mod heating_camp_tests;
mod icebox_camp_tests;
#[path = "tests/room_scan_tests.rs"]
mod room_scan_tests;
mod builder_stall_tests;
mod reach_tests;
mod site_tests;
mod cleaning_tests;
mod areas_tests;
mod rot_camp_tests;
mod spill_tests;
mod filth_tests;
mod filth_sources_tests;
mod filth_effects_tests;
mod fire_fighting_tests;
mod build_supply_tests;
mod cable_order_tests;
mod store_route_tests;
mod benefit_tests;
mod craft_fuel_tests;
mod craft_gather_tests;
mod craft_planning_tests;
mod craft_station_tests;
mod craft_table_tests;
mod craft_job_tests;
mod craft_machine_tests;
mod craft_pack_tests;
mod craft_reusable_tests;
mod craft_orders_tests;
mod armour_orders_tests;
mod material_data_tests;
mod material_goods_tests;
mod furnace_orders_tests;
mod station_contention_tests;
mod schedule_tests;
mod loom_orders_tests;
mod arcana_orders_tests;
mod smith_orders_tests;
mod weapon_choice_tests;
mod bow_data_tests;
mod village_trade_tests;
mod diet_tests;
mod overview_tests;
mod quality_stack_tests;
mod event_tick_tests;
#[path = "tests/tutorial_mock_tests.rs"]
mod tutorial_mock_tests;

#[test]
fn taint_stays_with_its_quality() {
    use garments::Quality;
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.rt.stockpiles = vec![STOCK];
    let shirt = "foundry_settlements:wool_shirt".to_owned();
    m.stock_quality = Some(vec![(shirt.clone(), Quality::Poor, true, 1), (shirt, Quality::Good, false, 1)]);
    camp.sync_wardrobe(&m);
    camp.sync_wardrobe(&m);
    let mut got: Vec<(Quality, bool)> = camp.wardrobe.iter().map(|g| (g.quality, g.tainted)).collect();
    got.sort();
    assert_eq!(got, vec![(Quality::Poor, true), (Quality::Good, false)]);
}
mod research_queue_tests;
mod research_tests;
mod net_cable_tests;
mod net_hub_tests;
mod net_stock_tests;
mod net_road_tests;
mod surgery_tests;
mod part_items_tests;
mod operations_tests;
mod corpse_tests;
mod corpse_ops_tests;
#[path = "tests/triage6_tests.rs"]
mod triage6_tests;
mod triage7_tests;
mod ai_counters_tests;
mod part_spoil_camp_tests;
mod bench_tests;
mod alchemy_tests;
mod alchemy_treatment_tests;
mod advanced_medicine_tests;
mod loiter_tests;
mod idle_work_tests;
mod work_spot_tests;
mod relic_tests;
mod bleeding_tests;
mod raids_tests;
mod raid_tactics_tests;
#[path = "tests/storyteller_tests.rs"]
mod storyteller_tests;
#[path = "tests/endgame_tests.rs"]
mod endgame_tests;
#[path = "tests/faction_demand_tests.rs"]
mod faction_demand_tests;
mod defence_tests;
mod hostility_tests;
mod draft_tests;
mod damage_repair_tests;
mod raid_fate_tests;
mod kidnap_tests;
// RAIDS-R4B
mod raid_fire_units_tests;
// VILLAGES-V2: filled by V5.
mod infected_tests;
// KIDNAP (begin)
mod births_tests;
pub(crate) mod captive_quests_tests;
mod quests_tests;
mod captive_thoughts_tests;
mod captivity_tests;
mod kinship_tests;
mod markers_tests;
mod prison_camp_tests;
mod ransom_tests;
mod rumour_tests;
mod turned_tests;
// KIDNAP (end)
mod revival_tests;
mod food_rebalance_tests;
mod haul_trip_tests;
mod pack_food_tests;
mod pack_gear_tests;
mod net_cells_tests;
mod bed_convert_tests;
mod bed_definition_tests;
mod hospital_bed_tests;
mod crops_tests;
mod seasons_tests;
mod care_scenario_tests;
mod friend_visit_tests;
mod mob_parity_tests;
mod tool_tests;
mod bills_tests;
mod defences_tests;
mod construct_tests;

#[test]
fn by_name_matches_underscore_for_spaced_captive_name() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.colonists[0].name = "Pillager 6".into();
    let id = camp.colonists[0].id;
    assert_eq!(camp.by_name("Pillager 6"), Some(id));
    assert_eq!(camp.by_name("Pillager_6"), Some(id));
    assert_eq!(camp.by_name("pillager_6"), Some(id));
}

#[test]
fn title_progress_survives_colonist_save_and_defaults_for_old_saves() {
    let mut world = Mock::default();
    let mut camp = camp_with(1, &mut world);
    camp.colonists[0].title_progress.record("blocks_built", 7, 4);
    let mut saved = serde_json::to_value(&camp.colonists[0]).unwrap();
    let loaded: camp::Colonist = serde_json::from_value(saved.clone()).unwrap();
    assert_eq!(loaded.title_progress, camp.colonists[0].title_progress);
    saved.as_object_mut().unwrap().remove("title_progress");
    let old: camp::Colonist = serde_json::from_value(saved).unwrap();
    assert_eq!(old.title_progress, titles::TitleProgress::default());
}

#[test]
fn survivor_counts_only_observed_living_ticks_and_keeps_partial_days() {
    let mut world = Mock::default();
    let mut camp = camp_with(1, &mut world);
    let id = camp.colonists[0].id;
    camp.colonists[0].title_progress.survival_ticks = 23_998;
    camp.tick(&mut world);
    assert_eq!(camp.colonists[0].title_progress.survival_ticks, 23_998);
    world.advance();
    camp.tick(&mut world);
    assert_eq!(camp.colonists[0].title_progress.survival_ticks, 23_999);
    camp.tick(&mut world);
    assert_eq!(camp.colonists[0].title_progress.survival_ticks, 23_999);
    let saved = serde_json::to_string(&camp.colonists[0]).unwrap();
    let restored: camp::Colonist = serde_json::from_str(&saved).unwrap();
    assert_eq!(restored.title_progress.survival_ticks, 23_999);
    world.advance();
    camp.tick(&mut world);
    assert_eq!(camp.colonists[0].title_progress.counters.get("days_survived"), Some(&1));
    assert_eq!(camp.colonists[0].title_progress.survival_ticks, 0);
    world.pos.remove(&id);
    world.advance();
    camp.tick(&mut world);
    assert_eq!(camp.colonists[0].title_progress.survival_ticks, 0);
    world.pos.insert(id, [1000.0, 64.0, 0.0]);
    world.advance();
    camp.tick(&mut world);
    assert_eq!(camp.colonists[0].title_progress.survival_ticks, 0);
    world.pos.insert(id, [0.0, 64.0, 0.0]);
    world.time += 200;
    camp.tick(&mut world);
    assert_eq!(camp.colonists[0].title_progress.survival_ticks, 0);
    camp.rt.body_dead.push(id);
    world.advance();
    camp.tick(&mut world);
    assert_eq!(camp.colonists[0].title_progress.survival_ticks, 0);
}

#[test]
fn recruiting_credits_the_talking_warden_else_any_warden() {
    let mut world = Mock::default();
    let mut camp = camp_with(3, &mut world);
    let prisoner = camp.colonists[0].id;
    camp.colonists[2].hired = Some(Work::Warden);
    camp.credit_recruiter(prisoner, 48_000);
    assert_eq!(camp.colonists[2].title_progress.counters["prisoners_recruited"], 1);
    camp.colonists[1].duty = Some(jail::Duty::Talk { prisoner, since: 0 });
    camp.credit_recruiter(prisoner, 48_000);
    assert_eq!(camp.colonists[1].title_progress.counters["prisoners_recruited"], 1);
    assert_eq!(camp.colonists[2].title_progress.counters["prisoners_recruited"], 1);
    assert!(camp.colonists[0].title_progress.counters.is_empty());
}

#[test]
fn every_built_in_title_counter_has_a_place_that_records_it() {
    let sources = [
        include_str!("camp.rs"), include_str!("jail.rs"), include_str!("journal.rs"), include_str!("raid_fate.rs"), include_str!("animals/jobs.rs"), include_str!("titles.rs"),
    ].concat();
    for title in titles::built_in_titles() {
        let call = format!("record(\"{}\"", title.condition.counter);
        assert!(sources.contains(&call), "nothing records {}", title.condition.counter);
    }
}
mod task_queue_tests;
mod inspiration_tests;
mod social_events_tests;
mod tonic_tests;
mod caravan_field_tests;
mod caravan_rescue_tests;
mod caravan_tests;
mod caravan_trade_tests;
mod caravan_travel_tests;

#[test]
fn a_busy_worker_eats_at_hungry_not_only_at_starving() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    m.blocks.insert([2, 63, 2], BlockView::Block { id: "minecraft:farmland".into(), mature: false });
    camp.add_zone(ZoneKind::Farm, [2, 63, 2], [2, 63, 2]).unwrap();
    add(m.containers.get_mut(&STOCK).unwrap(), "minecraft:wheat_seeds", 4);
    add(m.containers.get_mut(&STOCK).unwrap(), "minecraft:bread", 2);
    camp.tick(&mut m);
    assert!(matches!(camp.colonists[0].task.as_ref().map(|t| &t.kind), Some(TaskKind::Job(_))));
    camp.colonists[0].hunger = 30.0;
    camp.tick(&mut m);
    assert!(matches!(camp.colonists[0].task.as_ref().map(|t| &t.kind), Some(TaskKind::Eat)));
}

fn stone_at(m: &mut Mock, p: Pos) {
    m.blocks.insert(p, BlockView::Block { id: "minecraft:stone".into(), mature: false });
}

#[test]
fn block_orders_check_rank_claim_and_duplicates() {
    use super::jobs::BlockOrderKind;
    let mut m = Mock::default();
    let mut camp = camp_with(0, &mut m);
    let brk = || BlockOrderKind::Break { expect: "minecraft:stone".into() };
    let put = || BlockOrderKind::Place { item: "minecraft:cobblestone".into(), block: String::new() };
    stone_at(&mut m, [1, 64, 1]);
    stone_at(&mut m, [2, 64, 1]);
    let id = camp.add_block_order(&m, 7, [1, 64, 1], brk()).unwrap();
    assert!(matches!(camp.add_block_order(&m, 7, [1, 64, 1], put()), Err(Reason::Refused(_))));
    assert!(matches!(camp.add_block_order(&m, 2, [2, 64, 1], brk()), Err(Reason::Protected)));
    assert!(matches!(camp.add_block_order(&m, 7, [100_000, 64, 0], brk()), Err(Reason::Protected)));
    assert!(matches!(camp.add_block_order(&m, 7, [3, 64, 1], BlockOrderKind::Break { expect: "minecraft:bedrock".into() }), Err(Reason::Refused(_))));
    assert!(camp.cancel_block_order(id) && !camp.cancel_block_order(id));
}

#[test]
fn old_saves_without_block_orders_load_empty() {
    use super::jobs::BlockOrderKind;
    let m = Mock::default();
    let mut camp = Camp::new(7, "t", [0, 64, 0]);
    camp.add_block_order(&m, 7, [1, 64, 1], BlockOrderKind::Place { item: "minecraft:cobblestone".into(), block: String::new() }).unwrap();
    let loaded = camp::decode(&camp::encode(&camp)).unwrap();
    assert_eq!(loaded.block_orders, camp.block_orders);
    let old = camp::encode(&Camp::new(7, "t", [0, 64, 0])).replace(",\"block_orders\":[]", "");
    assert!(!old.contains("block_orders"));
    assert!(camp::decode(&old).unwrap().block_orders.is_empty());
}

#[test]
fn legacy_break_order_without_state_is_retired_even_when_unloaded() {
    use super::jobs::BlockOrderKind;
    let mut m = Mock::default();
    let mut camp = camp_with(0, &mut m);
    let p = [3, 64, 3];
    stone_at(&mut m, p);
    let kind = || BlockOrderKind::Break { expect: "minecraft:stone".into() };
    let id = camp.add_block_order(&m, 7, p, kind()).unwrap();
    let mut saved: serde_json::Value = serde_json::from_str(&camp::encode(&camp)).unwrap();
    saved["block_orders"][0].as_object_mut().unwrap().remove("expected_state");
    let mut camp = camp::decode(&saved.to_string()).unwrap();
    assert!(camp.block_order_open(id, &m).is_err());
    m.blocks.insert(p, BlockView::Unloaded);
    camp.plan_professions(&m, &mut Vec::new());
    assert!(camp.block_orders.is_empty());
    stone_at(&mut m, p);
    assert!(camp.add_block_order(&m, 7, p, kind()).is_ok());
}

#[test]
fn block_orders_refuse_huts_halls_storage_and_staged_cells() {
    use super::jobs::BlockOrderKind;
    let mut m = Mock::default();
    let mut camp = camp_with(0, &mut m);
    let brk = |id: &str| BlockOrderKind::Break { expect: id.into() };
    for (p, id) in [([2, 64, 2], "foundry_settlements:hut_builder"), ([2, 64, 3], "foundry_settlements:town_hall"), ([3, 64, 2], "minecraft:stone"), ([3, 64, 3], "minecraft:stone"), ([4, 64, 2], "minecraft:stone")] {
        m.blocks.insert(p, BlockView::Block { id: id.into(), mature: false });
    }
    camp.workplaces.push(Workplace { id: 1, work: Work::Build, tier: 1, origin: [3, 64, 2], rot: 0, station: [3, 64, 2], upgrading: None, style: None, building: String::new() });
    camp.rt.stockpiles.push([3, 64, 3]);
    camp.hall = Some([4, 64, 2]);
    for p in [[2, 64, 2], [2, 64, 3], [3, 64, 2], [3, 64, 3], [4, 64, 2]] {
        assert!(matches!(camp.add_block_order(&m, 7, p, brk("minecraft:stone")), Err(Reason::Refused(_))), "{p:?} must be refused");
    }
    camp.workplaces.clear();
    camp.rt.stockpiles.clear();
    camp.hall = None;
    camp.add_block_order(&m, 7, [3, 64, 3], brk("minecraft:stone")).expect("plain stone is fine once nothing claims it");
    m.blocks.insert([2, 64, 2], BlockView::Block { id: "foundry_settlements:hut_builder".into(), mature: false });
    camp.block_orders.push(super::jobs::BlockOrder { id: 9, issuer: 7, pos: [2, 64, 2], kind: brk("foundry_settlements:hut_builder"), expected_state: None });
    let mut board = Vec::new();
    camp.plan_professions(&m, &mut board);
    assert!(camp.block_orders.iter().all(|o| o.id != 9), "a saved order on a colony block is dropped");
}

#[test]
fn a_filled_container_needs_the_open_container_right() {
    use super::jobs::BlockOrderKind;
    use super::permissions::{Action, Rank};
    let mut m = Mock::default();
    let mut camp = camp_with(0, &mut m);
    m.blocks.insert([3, 64, 3], BlockView::Block { id: "minecraft:chest".into(), mature: false });
    let mut held = Counts::new();
    held.insert("minecraft:diamond".into(), 3);
    m.containers.insert([3, 64, 3], held);
    camp.permissions.set_rank(2, Rank::Friend);
    camp.permissions.set(Rank::Friend, Action::BreakBlocks, true).unwrap();
    camp.permissions.set(Rank::Friend, Action::OpenContainer, false).unwrap();
    let kind = || BlockOrderKind::Break { expect: "minecraft:chest".into() };
    assert!(matches!(camp.add_block_order(&m, 2, [3, 64, 3], kind()), Err(Reason::Protected)));
    camp.permissions.set(Rank::Friend, Action::OpenContainer, true).unwrap();
    assert!(camp.add_block_order(&m, 2, [3, 64, 3], kind()).is_ok());
}

#[test]
fn a_slow_dig_still_finishes() {
    use super::jobs::BlockOrderKind;
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    m.blocks.insert([3, 64, 3], BlockView::Block { id: "minecraft:oak_wood".into(), mature: false });
    camp.add_block_order(&m, 7, [3, 64, 3], BlockOrderKind::Break { expect: "minecraft:oak_wood".into() }).unwrap();
    let done = run(&mut camp, &mut m, 3000, |_, m| m.broken == vec![[3, 64, 3]]);
    assert!(done, "bare hands on wood never broke it: {}", camp.colonists[0].status);
}

#[test]
fn a_cancelled_order_stops_the_colonist_mid_walk_and_stores_the_fetched_item() {
    use super::jobs::BlockOrderKind;
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    stock(&mut m, "minecraft:cobblestone", 1);
    let id = camp.add_block_order(&m, 7, [3, 64, 3], BlockOrderKind::Place { item: "minecraft:cobblestone".into(), block: String::new() }).unwrap();
    let cid = camp.colonists[0].id;
    let fetched = run(&mut camp, &mut m, 600, |_, m| m.cargo.get(&cid).is_some_and(|c| c.get("minecraft:cobblestone").copied().unwrap_or(0) == 1));
    assert!(fetched, "{}", camp.colonists[0].status);
    assert!(camp.cancel_block_order(id));
    let replacement = camp.add_block_order(&m, 7, [3, 64, 3], BlockOrderKind::Place { item: "minecraft:cobblestone".into(), block: String::new() }).unwrap();
    assert_ne!(id, replacement);
    camp.tick(&mut m);
    assert!(!matches!(camp.colonists[0].task.as_ref().map(|t| &t.kind), Some(TaskKind::Job(JobKey::BlockOrder { order })) if *order == id));
    assert!(camp.cancel_block_order(replacement));
    run(&mut camp, &mut m, 600, |_, _| false);
    assert!(!matches!(m.blocks.get(&[3, 64, 3]), Some(BlockView::Block { .. })), "nothing placed after the cancel");
    assert_eq!(in_stock(&m, "minecraft:cobblestone"), 1, "the fetched item went back to stock");
}

#[test]
fn block_order_ids_are_not_reused_after_cancel_or_reload() {
    use super::jobs::BlockOrderKind;
    let m = Mock::default();
    let mut camp = Camp::new(7, "t", [0, 64, 0]);
    let kind = || BlockOrderKind::Place { item: "minecraft:stone".into(), block: String::new() };
    let old = camp.add_block_order(&m, 7, [1, 64, 1], kind()).unwrap();
    assert!(camp.cancel_block_order(old));
    let mut camp = camp::decode(&camp::encode(&camp)).unwrap();
    let new = camp.add_block_order(&m, 7, [1, 64, 1], kind()).unwrap();
    assert_ne!(old, new);
    assert!(camp.block_order_open(old, &m).is_err());
}

#[test]
fn block_order_rechecks_restrictions_and_full_state() {
    use super::jobs::BlockOrderKind;
    let mut m = Mock::default();
    let mut camp = camp_with(0, &mut m);
    let p = [3, 64, 3];
    stone_at(&mut m, p);
    m.block_states.insert(p, Some("minecraft:stone[axis=x]".into()));
    let kind = || BlockOrderKind::Break { expect: "minecraft:stone".into() };
    let id = camp.add_block_order(&m, 7, p, kind()).unwrap();
    assert!(camp.block_order_open(id, &m).is_ok());
    m.block_states.insert(p, Some("minecraft:stone[axis=y]".into()));
    assert!(camp.block_order_open(id, &m).is_err());
    let mut board = Vec::new();
    camp.plan_professions(&m, &mut board);
    assert!(camp.block_orders.iter().all(|order| order.id != id));
    m.block_states.insert(p, Some("minecraft:stone[axis=x]".into()));
    let id = camp.add_block_order(&m, 7, p, kind()).unwrap();
    m.block_states.insert(p, None);
    assert!(camp.block_order_open(id, &m).is_err());
    m.block_states.insert(p, Some("minecraft:stone[axis=x]".into()));
    camp.add_zone(ZoneKind::Restricted, p, p).unwrap();
    assert!(camp.block_order_open(id, &m).is_err());
    assert!(camp.cancel_block_order(id));
    camp.zones.clear();
    m.block_states.insert(p, None);
    assert!(camp.add_block_order(&m, 7, p, kind()).is_err());
}

#[test]
fn restricted_zone_stops_an_active_block_order() {
    use super::jobs::BlockOrderKind;
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let p = [3, 64, 3];
    stock(&mut m, "minecraft:cobblestone", 1);
    let id = camp.add_block_order(&m, 7, p, BlockOrderKind::Place { item: "minecraft:cobblestone".into(), block: String::new() }).unwrap();
    let cid = camp.colonists[0].id;
    assert!(run(&mut camp, &mut m, 600, |_, m| m.cargo.get(&cid).is_some_and(|c| c.get("minecraft:cobblestone").copied().unwrap_or(0) == 1)));
    camp.add_zone(ZoneKind::Restricted, p, p).unwrap();
    camp.tick(&mut m);
    assert!(!matches!(camp.colonists[0].task.as_ref().map(|t| &t.kind), Some(TaskKind::Job(JobKey::BlockOrder { order })) if *order == id));
    run(&mut camp, &mut m, 600, |_, _| false);
    assert_eq!(m.block(p), BlockView::Air);
    assert_eq!(in_stock(&m, "minecraft:cobblestone"), 1);
}

#[test]
fn a_huge_area_order_is_refused_before_any_cell_is_made() {
    use super::work::order_area;
    let (min, max) = (i32::MIN, i32::MAX);
    assert_eq!(order_area([min, min, min], [max, max, max]), Err(i64::MAX));
    // Extents of 2^32 by 2^32: the unchecked product wrapped to 0.
    assert_eq!(order_area([min, min, 0], [max, max, 0]), Err(i64::MAX));
    assert_eq!(order_area([min, 0, 0], [max, 0, 0]), Err(1 << 32));
    assert_eq!(order_area([0, 0, 0], [64, 0, 0]), Err(65));
    assert_eq!(order_area([3, 3, 3], [0, 0, 0]).map(|c| c.len()), Ok(64));
    assert_eq!(order_area([max, max, max], [max, max, max]), Ok(vec![[max, max, max]]));
}

#[test]
fn break_rules_give_each_block_its_tool_and_tier() {
    use super::dig_time::{BreakRule, break_rule};
    use super::ores::ToolTier::{Diamond, Iron, Wood};
    let m = Mock::default();
    let rule = |block: &str| break_rule(&m, &format!("minecraft:{block}"));
    let is = |tool, drop_tier| BreakRule { tool, drop_tier };
    let pick = Some(ToolKind::Pickaxe);
    for block in ["stone", "iron_door", "ender_chest", "nether_brick_fence"] {
        assert_eq!(rule(block), is(pick, Some(Wood)), "{block}");
    }
    assert_eq!(rule("obsidian"), is(pick, Some(Diamond)));
    assert_eq!(rule("diamond_ore"), is(pick, Some(Iron)));
    for block in ["chest", "oak_fence", "oak_stairs", "melon"] {
        assert_eq!(rule(block), is(Some(ToolKind::Axe), None), "{block}");
    }
    assert_eq!(rule("hay_block"), is(Some(ToolKind::Hoe), None));
    assert_eq!(rule("cobweb"), is(Some(ToolKind::Shears), Some(Wood)));
    assert_eq!(rule("white_wool"), is(None, None));
    assert_eq!(rule("red_wool"), is(Some(ToolKind::Shears), None));
    assert_eq!(rule("modded_gizmo"), is(None, Some(Wood)));
}

#[test]
fn a_break_order_uses_the_tool_the_colonist_carries() {
    use super::jobs::BlockOrderKind;
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let p = [3, 64, 3];
    m.blocks.insert(p, BlockView::Block { id: "minecraft:obsidian".into(), mature: false });
    m.cargo.entry(camp.colonists[0].id).or_default().insert("minecraft:diamond_pickaxe".into(), 1);
    camp.add_block_order(&m, 7, p, BlockOrderKind::Break { expect: "minecraft:obsidian".into() }).unwrap();
    let done = run(&mut camp, &mut m, 4000, |_, m| m.broken == vec![p]);
    assert!(done, "{}", camp.colonists[0].status);
}

#[test]
fn a_colonist_digs_with_a_modded_tools_own_speed() {
    use super::jobs::BlockOrderKind;
    let took = |speed: Option<f32>| {
        let mut m = Mock::default();
        let mut camp = camp_with(1, &mut m);
        let p = [3, 64, 3];
        m.blocks.insert(p, BlockView::Block { id: "minecraft:obsidian".into(), mature: false });
        m.cargo.entry(camp.colonists[0].id).or_default().insert("mod:drill_pickaxe".into(), 1);
        m.tool_rules.insert(("mod:drill_pickaxe".into(), "minecraft:obsidian".into()), true);
        if let Some(speed) = speed {
            m.tool_speeds.insert("mod:drill_pickaxe".into(), speed);
        }
        camp.add_block_order(&m, 7, p, BlockOrderKind::Break { expect: "minecraft:obsidian".into() }).unwrap();
        let start = m.time;
        assert!(run(&mut camp, &mut m, 6000, |_, m| m.broken == vec![p]), "{}", camp.colonists[0].status);
        m.time - start
    };
    let (by_hand, by_drill) = (took(None), took(Some(100.0)));
    assert!(by_hand >= by_drill + 1000, "{by_hand} against {by_drill}");
}

#[test]
fn a_place_order_uses_the_block_the_colonist_carries() {
    use super::jobs::BlockOrderKind;
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let p = [3, 64, 3];
    let id = camp.colonists[0].id;
    m.cargo.entry(id).or_default().insert("minecraft:cobblestone".into(), 1);
    camp.add_block_order(&m, 7, p, BlockOrderKind::Place { item: "minecraft:cobblestone".into(), block: String::new() }).unwrap();
    let done = run(&mut camp, &mut m, 4000, |_, m| matches!(m.blocks.get(&p), Some(BlockView::Block { .. })));
    assert!(done, "{}", camp.colonists[0].status);
    assert_eq!(m.cargo.get(&id).and_then(|c| c.get("minecraft:cobblestone")).copied().unwrap_or(0), 0);
}

#[test]
fn orders_stop_when_the_issuer_loses_the_right() {
    use super::jobs::BlockOrderKind;
    use super::permissions::Rank;
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let (dig, put) = ([3, 64, 3], [5, 64, 3]);
    stone_at(&mut m, dig);
    let held = m.cargo.entry(camp.colonists[0].id).or_default();
    held.insert("minecraft:wooden_pickaxe".into(), 1);
    held.insert("minecraft:cobblestone".into(), 1);
    camp.permissions.set_rank(2, Rank::Officer);
    camp.add_block_order(&m, 2, dig, BlockOrderKind::Break { expect: "minecraft:stone".into() }).unwrap();
    camp.add_block_order(&m, 2, put, BlockOrderKind::Place { item: "minecraft:cobblestone".into(), block: String::new() }).unwrap();
    camp.permissions.set_rank(2, Rank::Neutral);
    run(&mut camp, &mut m, 1000, |_, _| false);
    assert!(m.broken.is_empty() && !matches!(m.blocks.get(&put), Some(BlockView::Block { .. })));
    assert!(camp.block_orders.is_empty());
}

#[test]
fn a_block_needing_an_unknown_tool_is_refused_not_waited_for() {
    use super::jobs::BlockOrderKind;
    let mut m = Mock::default();
    let mut camp = camp_with(0, &mut m);
    let p = [3, 64, 3];
    m.blocks.insert(p, BlockView::Block { id: "minecraft:modded_gizmo".into(), mature: false });
    let kind = BlockOrderKind::Break { expect: "minecraft:modded_gizmo".into() };
    assert_eq!(camp.add_block_order(&m, 7, p, kind), Err(Reason::Refused("no known tool".into())));
    assert!(camp.block_orders.is_empty());
}

#[test]
fn an_obsidian_order_waits_for_a_diamond_pickaxe() {
    use super::jobs::BlockOrderKind;
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    m.blocks.insert([3, 64, 3], BlockView::Block { id: "minecraft:obsidian".into(), mature: false });
    stock(&mut m, "minecraft:stone_pickaxe", 1);
    camp.add_block_order(&m, 7, [3, 64, 3], BlockOrderKind::Break { expect: "minecraft:obsidian".into() }).unwrap();
    run(&mut camp, &mut m, 600, |_, _| false);
    assert!(m.broken.is_empty(), "a stone pickaxe broke obsidian");
    stock(&mut m, "minecraft:diamond_pickaxe", 1);
    let done = run(&mut camp, &mut m, 4000, |_, m| m.broken == vec![[3, 64, 3]]);
    assert!(done, "{}", camp.colonists[0].status);
}

#[test]
fn an_order_needing_no_tool_for_drops_does_not_wait_for_one() {
    use super::jobs::BlockOrderKind;
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    m.blocks.insert([3, 64, 3], BlockView::Block { id: "minecraft:hay_block".into(), mature: false });
    camp.add_block_order(&m, 7, [3, 64, 3], BlockOrderKind::Break { expect: "minecraft:hay_block".into() }).unwrap();
    let done = run(&mut camp, &mut m, 4000, |_, m| m.broken == vec![[3, 64, 3]]);
    assert!(done, "{}", camp.colonists[0].status);
}

#[test]
fn a_fence_line_order_survives_a_neighbour_break() {
    use super::jobs::BlockOrderKind;
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let line: [Pos; 3] = [[3, 64, 3], [4, 64, 3], [5, 64, 3]];
    let fence = |east: bool, west: bool| Some(format!("minecraft:oak_fence[east={east},north=false,south=false,waterlogged=false,west={west}]"));
    for (p, (e, w)) in line.into_iter().zip([(true, false), (true, true), (false, true)]) {
        m.blocks.insert(p, BlockView::Block { id: "minecraft:oak_fence".into(), mature: false });
        m.block_states.insert(p, fence(e, w));
    }
    let ids: Vec<u32> = line.into_iter().map(|p| camp.add_block_order(&m, 7, p, BlockOrderKind::Break { expect: "minecraft:oak_fence".into() }).unwrap()).collect();
    m.blocks.insert(line[0], BlockView::Air);
    m.block_states.remove(&line[0]);
    m.block_states.insert(line[1], fence(true, false));
    assert!(camp.block_order_open(ids[1], &m).is_ok() && camp.block_order_open(ids[2], &m).is_ok());
    let done = run(&mut camp, &mut m, 4000, |c, _| c.block_orders.is_empty());
    assert!(done && m.broken.contains(&line[1]) && m.broken.contains(&line[2]), "{:?} / {}", m.broken, camp.colonists[0].status);
}

#[test]
fn a_block_order_ignores_state_that_neighbours_and_time_change() {
    use super::jobs::BlockOrderKind;
    let mut m = Mock::default();
    let mut camp = camp_with(0, &mut m);
    let p = [3, 64, 3];
    let mut survives = |before: &str, after: &str| {
        let id = before.split('[').next().unwrap().to_owned();
        m.blocks.insert(p, BlockView::Block { id: id.clone(), mature: false });
        m.block_states.insert(p, Some(before.into()));
        let order = camp.add_block_order(&m, 7, p, BlockOrderKind::Break { expect: id }).unwrap();
        m.block_states.insert(p, Some(after.into()));
        let open = camp.block_order_open(order, &m).is_ok();
        camp.cancel_block_order(order);
        open
    };
    assert!(survives("minecraft:oak_door[facing=east,half=lower,open=false]", "minecraft:oak_door[facing=east,half=lower,open=true]"));
    assert!(survives("minecraft:wheat[age=2]", "minecraft:wheat[age=7]"));
    assert!(survives("minecraft:redstone_ore[lit=false]", "minecraft:redstone_ore[lit=true]"));
    assert!(survives("minecraft:oak_leaves[distance=1,persistent=true]", "minecraft:oak_leaves[distance=7,persistent=true]"));
    assert!(survives("minecraft:oak_stairs[facing=east,half=bottom,shape=straight]", "minecraft:oak_stairs[facing=east,half=bottom,shape=inner_left]"));
    assert!(survives("minecraft:chest[facing=east,type=left]", "minecraft:chest[facing=east,type=single]"));
    assert!(!survives("minecraft:oak_slab[type=bottom]", "minecraft:oak_slab[type=double]"));
    assert!(!survives("minecraft:furnace[facing=east,lit=false]", "minecraft:furnace[facing=west,lit=false]"));
}

/// #93: a colonist's blow through the crew's hand has no contact point, so its own Guard skill picks the part.
#[test]
fn a_skilled_colonists_blow_seeks_the_head_and_neck() {
    use super::body::{Body, Damage, HitKind, Kind, Rng};
    use super::body_armour::{aimed, colonist_aim};
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    for (i, level) in [(0, 1), (1, 10)] {
        camp.colonists[i].set_skill(Work::Guard, level);
        camp.colonists[i].set_skill(Work::Hunt, 1);
    }
    let camps = [camp];
    let body = Body::new();
    let mut rng = Rng::new(93);
    let mut share = |uuid: u128| {
        let aim = colonist_aim(&camps, uuid);
        let hit = Hit { raw: 4.0, fin: 4.0, source: "minecraft:player_attack".into(), weapon: None, attacker: None, part: None, ray: None, height: None, aim, from: None, struck_as: None };
        let high = (0..600)
            .filter(|_| {
                let part = aimed(&body, &mut rng, &hit, HitKind::Wound(Damage::Cut), None).and_then(|h| h.part);
                matches!(part, Some((Kind::Head | Kind::Neck | Kind::Brain, _)))
            })
            .count();
        high as f32 / 600.0
    };
    let (low, high) = (share(100), share(101));
    assert!(low < 0.15 && high > 0.35, "skill 1: {low}, skill 10: {high}");
}

/// #867: the survey learns which blocks it has no use for; what it does use must still be found on every pass.
#[test]
fn the_survey_passes_over_plain_ground_and_finds_every_new_station() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let put = |m: &mut Mock, p: Pos, id: &str| {
        m.blocks.insert(p, BlockView::Block { id: id.into(), mature: false });
    };
    let base = CENTER;
    let at = |x: i32, y: i32, z: i32| [base[0] + x, base[1] + y, base[2] + z];
    for x in 5..9 {
        put(&mut m, at(x, 0, 5), "minecraft:stone_bricks");
    }
    camp.scan(&m);
    assert!(camp.rt.dull.contains("minecraft:stone_bricks"));
    let tables = camp.rt.tables.len();
    put(&mut m, at(6, 0, 5), "minecraft:crafting_table");
    put(&mut m, at(7, 1, 5), "minecraft:snow");
    put(&mut m, at(8, 1, 5), "minecraft:cobweb");
    camp.scan(&m);
    assert_eq!(camp.rt.tables.len(), tables + 1);
    assert!(camp.rt.litter.iter().any(|l| l.0 == at(7, 1, 5)), "snow on a built floor");
    assert!(camp.rt.litter.iter().any(|l| l.0 == at(8, 1, 5)));
    put(&mut m, at(7, 0, 5), "minecraft:grass_block");
    camp.scan(&m);
    assert!(!camp.rt.litter.iter().any(|l| l.0 == at(7, 1, 5)), "snow on grass is weather");
    assert!(!camp.rt.dull.contains("minecraft:snow") && !camp.rt.dull.contains("minecraft:crafting_table"));
    // What the events ask for is looked at anew when that changes.
    camp.rt.dull_for = ["mymod:other".to_owned()].into();
    camp.rt.dull = ["minecraft:crafting_table".to_owned()].into();
    camp.scan(&m);
    assert_eq!(camp.rt.tables.len(), tables + 1);
}

// --- A farmer gathers what is near in one go, then stores it ----------------------------------------

/// `n` ripe `crop` blocks in a farm row, one farmer, `meals` bread in stock.
fn ripe_row(n: i32, crop: &str, meals: u32) -> (Camp, Mock, ColonistId) {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.rt.stockpiles = vec![STOCK];
    for x in 2..2 + n {
        m.blocks.insert([x, 63, 2], BlockView::Block { id: "minecraft:farmland".into(), mature: false });
        m.blocks.insert([x, 64, 2], BlockView::Block { id: crop.into(), mature: true });
    }
    camp.add_zone(ZoneKind::Farm, [2, 63, 2], [1 + n, 63, 2]).unwrap();
    if meals > 0 {
        stock(&mut m, "minecraft:bread", meals);
    }
    let id = camp.colonists[0].id;
    (camp, m, id)
}

fn held(m: &Mock, id: ColonistId, item: &str) -> u32 {
    m.cargo.get(&id).and_then(|c| c.get(item)).copied().unwrap_or(0)
}

fn stored(m: &Mock, item: &str) -> u32 {
    m.containers[&STOCK].get(item).copied().unwrap_or(0)
}

/// Runs until `want` wheat is stored; what each delivery brought.
fn deliveries(camp: &mut Camp, m: &mut Mock, want: u32) -> Vec<u32> {
    let mut brought = Vec::new();
    let mut before = stored(m, "minecraft:wheat");
    for _ in 0..4000 {
        camp.tick(m);
        let now = stored(m, "minecraft:wheat");
        if now > before {
            brought.push(now - before);
        }
        before = now;
        if now >= want {
            break;
        }
        m.advance();
    }
    brought
}

#[test]
fn a_fed_colonys_farmer_brings_a_whole_row_in_one_trip() {
    let (mut camp, mut m, id) = ripe_row(6, "minecraft:wheat", 64);
    assert_eq!(deliveries(&mut camp, &mut m, 12), vec![12]);
    assert_eq!(held(&m, id, "minecraft:wheat"), 0);
}

#[test]
fn a_hungry_colonys_farmer_stores_each_harvest_at_once() {
    let (mut camp, mut m, _) = ripe_row(6, "minecraft:wheat", 0);
    assert_eq!(deliveries(&mut camp, &mut m, 12).first(), Some(&2));
}

#[test]
fn a_harvest_still_reaches_the_stockpile_after_a_night_or_a_draft() {
    for night in [true, false] {
        let (mut camp, mut m, id) = ripe_row(6, "minecraft:wheat", 64);
        ordinary_bed(&mut m, [3, 64, 4]);
        assert!(run(&mut camp, &mut m, 1000, |_, m| held(m, id, "minecraft:wheat") > 0));
        if night {
            m.night = true;
        } else {
            camp.draft(1, id, true, true).unwrap();
        }
        run(&mut camp, &mut m, 400, |_, _| false);
        if night {
            m.night = false;
        } else {
            camp.draft(1, id, false, true).unwrap();
        }
        assert!(run(&mut camp, &mut m, 4000, |_, m| stored(m, "minecraft:wheat") == 12), "night {night}: {} stored", stored(&m, "minecraft:wheat"));
        assert_eq!(held(&m, id, "minecraft:wheat"), 0);
    }
}

#[test]
fn a_gatherer_keeps_its_load_only_while_more_is_near_and_nobody_waits_for_it() {
    let (mut camp, mut m, id) = ripe_row(1, "minecraft:wheat", 64);
    add(m.cargo.entry(id).or_default(), "minecraft:wheat", 4);
    add(m.cargo.entry(id).or_default(), "minecraft:wheat_seeds", 3);
    let harvest = |at: Pos| jobs::Job { key: JobKey::Harvest { pos: at }, at, urgent: false, detail: jobs::Detail::Harvest };
    assert!(camp.cargo_for(0, &m, &harvest([2, 64, 2])).1);
    // The next ripe crop is out of reach.
    m.blocks.insert([60, 64, 2], BlockView::Block { id: "minecraft:wheat".into(), mature: true });
    assert!(!camp.cargo_for(0, &m, &harvest([60, 64, 2])).1);
    // A batch the stockpile lacks goes in, and the seeds stay to be sown.
    camp.rt.board = (10..13).map(|x| jobs::Job { key: JobKey::Plant { pos: [x, 63, 2] }, at: [x, 63, 2], urgent: false, detail: jobs::Detail::Plant { seed: "minecraft:wheat_seeds".into() } }).collect();
    add(m.cargo.entry(id).or_default(), "minecraft:wheat", camp::UNLOAD_BATCH);
    let (load, uses) = camp.cargo_for(0, &m, &harvest([2, 64, 2]));
    assert!(!uses);
    assert_eq!(load.keys().collect::<Vec<_>>(), ["minecraft:wheat"]);
    m.cargo.get_mut(&id).unwrap().remove("minecraft:wheat");
    assert!(camp.cargo_for(0, &m, &harvest([60, 64, 2])).1, "seeds alone are not worth a trip");
    // A shearer goes on while another sheep waits near.
    add(m.cargo.entry(id).or_default(), "minecraft:white_wool", 2);
    let shear = |at: Pos| jobs::Job { key: JobKey::Harvest { pos: at }, at, urgent: false, detail: jobs::Detail::Shear };
    camp.rt.board.clear();
    assert!(camp.cargo_for(0, &m, &shear([3, 64, 3])).1);
    assert!(!camp.cargo_for(0, &m, &shear([60, 64, 3])).1);
}

#[test]
fn food_picked_into_a_pack_starts_to_rot_there() {
    let (mut camp, mut m, id) = ripe_row(2, "foundry_settlements:strawberry", 64);
    assert!(run(&mut camp, &mut m, 1000, |_, m| held(m, id, "foundry_settlements:strawberry") > 0));
    let lots = &camp.rt.carry[&id]["foundry_settlements:strawberry"];
    assert_eq!(lots.iter().map(|l| l.n).sum::<u32>(), held(&m, id, "foundry_settlements:strawberry"));
}
