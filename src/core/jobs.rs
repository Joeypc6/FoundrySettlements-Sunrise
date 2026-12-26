//! The job board: what can be done, keyed so that a job derived again from the world keeps its claim,
//! and the stages a claimed job runs as.

use super::animals::Trainable;
use super::{Face, Pos, Recipe, Slot, ToolKind, Work};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct BatterySwap {
    pub source: Pos,
    pub source_slot: usize,
    pub target: Pos,
    pub target_slot: usize,
    pub tier: super::power::VoltageTier,
}

impl BatterySwap {
    pub fn conflicts(self, other: Self) -> bool {
        let a = [(self.source, self.source_slot), (self.target, self.target_slot)];
        let b = [(other.source, other.source_slot), (other.target, other.target_slot)];
        a.iter().any(|slot| b.contains(slot))
    }
}

#[cfg(test)]
mod battery_swap_tests {
    use super::*;

    #[test]
    fn reservations_cover_both_slots_in_either_role() {
        let swap = BatterySwap { source: [0, 0, 0], source_slot: 0, target: [1, 0, 0], target_slot: 1, tier: super::super::power::VoltageTier::Lv };
        assert!(swap.conflicts(swap));
        assert!(swap.conflicts(BatterySwap { source: swap.target, source_slot: swap.target_slot, target: [2, 0, 0], target_slot: 0, ..swap }));
        assert!(swap.conflicts(BatterySwap { source: [2, 0, 0], source_slot: 0, target: swap.source, target_slot: swap.source_slot, ..swap }));
        assert!(!swap.conflicts(BatterySwap { source_slot: 1, target_slot: 0, ..swap }));
    }
}

/// A job's identity. Jobs are derived from orders and the world on each planning pass; the key is what
/// claims, backoff and pinned chains refer to.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum JobKey {
    BatterySwap { swap: BatterySwap },
    /// Place blueprint part `part` of build order `order`.
    Place { order: u32, part: u32 },
    /// Carry `item` to build order `order`'s staging container (`batch` distinguishes parallel loads).
    Deliver { order: u32, item: String, batch: u32 },
    /// Clear a block inside build order `order`'s footprint that the blueprint doesn't have (an upgrade
    /// replacing a smaller building).
    Clear { order: u32, pos: Pos },
    /// Till the dirt at `pos` in a farm zone.
    Till { pos: Pos },
    /// Plant a seed on the farmland at `pos`.
    Plant { pos: Pos },
    /// Harvest the mature crop at `pos`.
    Harvest { pos: Pos },
    /// Load a cooking station.
    CookLoad { station: Pos },
    /// Take a cooking station's output to the stockpile.
    CookUnload { station: Pos },
    /// Fell the log at `pos` in a forest zone.
    Chop { pos: Pos },
    /// Plant a sapling where a felled tree stood.
    Replant { pos: Pos },
    /// Dig out the block at `pos` in a mine zone or a mine building's tunnels.
    Dig { pos: Pos },
    /// #687: put up the ladder, frame or torch the mine plan wants at `pos`.
    MineSet { pos: Pos },
    /// #687: carry `item` from a mine building's chest to a stockpile.
    MineHaul { chest: Pos, item: String },
    /// Load ore into a smelting station; take its ingots out.
    SmeltLoad { station: Pos },
    SmeltUnload { station: Pos },
    /// Craft `item` (a tool the camp lacks) at a crafting table.
    Craft { item: String },
    /// Make building blocks (`item`: timber frame, shingles) for unfinished orders.
    Prepare { item: String },
    /// Fight the creature with this handle.
    Defend { target: u64 },
    /// Walk the camp's patrol post `post`.
    Patrol { post: u8 },
    /// Treat injured colonist `patient`.
    Treat { patient: u32 },
    Revive { corpse: u32 },
    /// Study at the research desk at `desk`.
    Study { desk: Pos },
    /// Feed two animals of `kind` in pasture zone `zone` so they breed.
    Breed { zone: u32, kind: String },
    /// Shear the sheep with this handle.
    Shear { target: u64 },
    /// Carry `item` to sister site `site`'s stockpile.
    Courier { site: String, item: String },
    /// Pick up an item lying in the camp (a dead colonist's things, drops) for the stockpile.
    Collect { handle: u64 },
    /// Load or unload a registered machine.
    MachineLoad { machine: u32 },
    MachineUnload { machine: u32 },
    /// FIRE-F4: beat out the fire on the block at `pos`; a big one takes two (`hand` 0 and 1).
    Extinguish {
        pos: Pos,
        #[serde(default)]
        hand: u8,
    },
    /// FIRE-F4: beat the flames off colonist `who`.
    BeatOut {
        who: u32,
        #[serde(default)]
        hand: u8,
    },
    /// Hunt the wild animal with this handle for its meat.
    Hunt { target: u64 },
    /// Clear litter (cobwebs, snow on floors) at `pos`.
    Tidy { pos: Pos },
    /// Sew `item` (leather clothes, wool) from stock.
    Sew { item: String },
    /// Sew one piece of the player's sewing order `order` (see `tailoring`).
    SewOrder { order: u32 },
    /// One layer of the player's loom order `order` (see `loom_orders`).
    LoomOrder { order: u32 },
    /// One brew of the potion order `order` (see `arcana_orders`).
    BrewOrder { order: u32 },
    /// One piece of the enchanting order `order`.
    EnchantOrder { order: u32 },
    /// One repair or upgrade of the smith order `order` (see `smith_orders`).
    SmithOrder { order: u32 },
    /// Craft a staple (`item`: planks, sticks, torches) from stock.
    Make { item: String },
    /// Make a work of art and set it at `pos`.
    Decorate { pos: Pos },
    /// Cast a line into the water at `pos` (H1: the fisherman).
    Fish { pos: Pos },
    /// Carve sculpture order `order` at the sculptor's table (RM5).
    Sculpt { order: u32 },
    /// Set decor request order `order` down in its bedroom (RM4).
    Furnish { order: u32 },
    /// Top up the fireplace at `pos` with fuel (TS1).
    Refuel { pos: Pos },
    /// Operate on colonist `patient` for bill `bill` (BP2).
    Operate { patient: u32, bill: u32 },
    /// Operate on the body `corpse` for bill `bill` (#329).
    OperateCorpse { corpse: u32, bill: u32 },
    /// Carry `item` (ice) from a stockpile to the station block at `station` (TS3).
    Supply { station: Pos, item: String },
    /// Move `item` from the container at `from` into the freezer at `to` (TS3; TS4 reshapes this key).
    Chill { from: Pos, to: Pos, item: String },
    /// Carry the downed colonist `patient` to a bed (C-downed-colonists).
    Rescue { patient: u32 },
    /// Bring a meal to the bedded patient `patient`.
    FeedPatient { patient: u32 },
    /// Carry corpse `corpse` to `to`: a grave to bury it in, or a dump cell outside the camp (B-corpses).
    Bury { corpse: u32, to: Pos },
    /// The graveyard Undertaker's burial of corpse `corpse` on the named-grave spot `to`.
    Undertake { corpse: u32, to: Pos },
    /// Take everything off the body `corpse` before it is buried.
    Strip { corpse: u32 },
    /// TS4: carry a body part from `from` to the free freezer cell `to` and set it down there.
    ChillPart { from: super::part_spoil::PartSource, to: Pos },
    /// BN1: make a prosthetic or bionic at the fabrication bench `bench`.
    Fabricate { bench: Pos },
    // ---- ANIMALS
    Tame { target: u64 },
    Train { target: u64 },
    FeedAnimal { target: u64 },
    FillTrough { pos: Pos },
    DropFeed { pos: Pos },
    Gather { target: u64, product: u8 },
    Rope { target: u64, pen: u32 },
    Slaughter { target: u64 },
    RescueAnimal { target: u64, bed: Pos },
    Butcher { target: u64, table: Pos },
    ClearSite { site: u32, slot: u8 },
    PackHaul { animal: u64 },
    PackCaravan { caravan: u32, item: String },
    HiveHarvest { pos: Pos },
    Cure { target: u64 },
    RepairGolem { golem: u64 },
    BuildGolem { order: u32 },
    RepairPower { pos: Pos },
    /// DEF: arm, fill or load the device at `pos`.
    RearmDefence { pos: Pos, work: Work },
    /// DEF3: load, aim and fire the mortar at `pos`.
    FireMortar { pos: Pos },
    /// Lay cable at `pos` under a road or terminal, or put the floor back where a terminal moved from.
    Cable { pos: Pos },
    Trade { trader: u128 },
    /// Fill hollow ground under a blueprint cell before building.
    Fill { order: u32, pos: Pos },
    /// A player's targeted block order (see [`BlockOrder`]).
    BlockOrder { order: u32 },
    /// #709: carry out machine batch `run`.
    MachineRun { run: u32 },
    /// #711: a hand step of colony craft job `job`.
    CraftStep { job: u32, step: u32, work: Work },
    /// #849: one trip for production bill `bill`.
    Bill { bill: u32, work: Work },
}

impl JobKey {
    pub fn work(&self) -> Work {
        match self {
            JobKey::BatterySwap { .. } => Work::Haul,
            JobKey::CraftStep { work, .. } | JobKey::Bill { work, .. } | JobKey::RearmDefence { work, .. } => *work,
            JobKey::Place { .. } | JobKey::Clear { .. } | JobKey::Fill { .. } | JobKey::Prepare { .. } | JobKey::Cable { .. } => Work::Build,
            JobKey::Deliver { .. } | JobKey::Courier { .. } | JobKey::Collect { .. } => Work::Haul,
            JobKey::Till { .. } | JobKey::Plant { .. } | JobKey::Harvest { .. } => Work::Farm,
            JobKey::CookLoad { .. } | JobKey::CookUnload { .. } => Work::Cook,
            JobKey::Chop { .. } | JobKey::Replant { .. } => Work::Lumber,
            JobKey::Dig { .. } | JobKey::MineSet { .. } => Work::Mine,
            JobKey::MineHaul { .. } => Work::Haul,
            JobKey::SmeltLoad { .. } | JobKey::SmeltUnload { .. } | JobKey::Craft { .. } | JobKey::Fabricate { .. } => Work::Smith,
            JobKey::Defend { .. } | JobKey::Patrol { .. } | JobKey::ClearSite { .. } | JobKey::FireMortar { .. } => Work::Guard,
            JobKey::Treat { .. } | JobKey::Revive { .. } => Work::Doctor,
            JobKey::Study { .. } => Work::Research,
            JobKey::Breed { .. } | JobKey::Shear { .. } => Work::Ranch,
            JobKey::MachineLoad { .. } | JobKey::MachineUnload { .. } | JobKey::MachineRun { .. } => Work::Operate,
            JobKey::Extinguish { .. } | JobKey::BeatOut { .. } => Work::Firefight,
            JobKey::Hunt { .. } => Work::Hunt,
            JobKey::Tidy { .. } | JobKey::Undertake { .. } => Work::Clean,
            JobKey::Sew { .. } | JobKey::SewOrder { .. } | JobKey::LoomOrder { .. } => Work::Tailor,
            JobKey::Make { .. } | JobKey::BrewOrder { .. } | JobKey::EnchantOrder { .. } | JobKey::SmithOrder { .. } => Work::Craft,
            JobKey::Decorate { .. } => Work::Art,
            JobKey::Fish { .. } => Work::Fish,
            JobKey::Sculpt { .. } => Work::Art,
            JobKey::Furnish { .. } => Work::Build,
            JobKey::Refuel { .. } | JobKey::Supply { .. } | JobKey::Chill { .. } | JobKey::ChillPart { .. } => Work::Haul,
            JobKey::Rescue { .. } | JobKey::Bury { .. } | JobKey::Strip { .. } => Work::Haul,
            JobKey::Operate { .. } | JobKey::OperateCorpse { .. } | JobKey::FeedPatient { .. } => Work::Doctor,
            JobKey::Tame { .. } | JobKey::Train { .. } | JobKey::FeedAnimal { .. } | JobKey::FillTrough { .. } | JobKey::DropFeed { .. } => Work::Ranch,
            JobKey::Gather { .. } | JobKey::Rope { .. } | JobKey::Slaughter { .. } | JobKey::RescueAnimal { .. } => Work::Ranch,
            JobKey::Butcher { .. } => Work::Cook,
            JobKey::PackHaul { .. } | JobKey::PackCaravan { .. } => Work::Haul,
            JobKey::HiveHarvest { .. } => Work::Ranch,
            JobKey::Cure { .. } => Work::Doctor,
            JobKey::RepairGolem { .. } => Work::Smith,
            JobKey::BuildGolem { .. } => Work::Build,
            JobKey::RepairPower { .. } => Work::Electrician,
            JobKey::Trade { .. } => Work::Haul,
            JobKey::BlockOrder { .. } => Work::Build,
        }
    }
}

/// What a targeted block order does at its position.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum BlockOrderKind {
    /// Break the block `expect` that stands there now.
    Break { expect: String },
    /// Set `item` down as `block` (empty: the item's own block) in the empty cell.
    Place { item: String, block: String },
}

/// A player's order for one block at one position, kept until it is done or no longer fits the world.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlockOrder {
    pub id: u32,
    /// Who gave it: their rank must still allow the work when it is staged.
    pub issuer: u128,
    pub pos: Pos,
    pub kind: BlockOrderKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_state: Option<String>,
}

/// A job on the board.
#[derive(Clone, Debug, PartialEq)]
pub struct Job {
    pub key: JobKey,
    /// Where the work happens, for distance ranking.
    pub at: Pos,
    /// Urgent orders rank first within a priority tier.
    pub urgent: bool,
    /// Extra data the planner needs to stage it.
    pub detail: Detail,
}

/// What a job needs, beyond its key.
#[derive(Clone, Debug, PartialEq)]
pub enum Detail {
    BatterySwap { swap: BatterySwap },
    Trade { trader: u128, item: String, count: u32, buy: bool },
    /// Swap the block under a road or terminal for `block`, made from one `item`.
    Cable { item: String, block: String, yaw: Option<f32>, props: Vec<(String, String)>, tool: Option<ToolKind> },
    /// `props`: the block-state properties the builder sets after placing (rotated already).
    Place { pos: Pos, item: String, block: String, yaw: Option<f32>, stand: Pos, props: Vec<(String, String)> },
    /// Dig the block out; `tool`: what it needs to drop itself.
    Clear { tool: Option<ToolKind> },
    /// A targeted block order; the world is rechecked when it is staged and again when it runs.
    BlockOrder { kind: BlockOrderKind, tool: Option<ToolKind> },
    /// Set the block at `pos` back the way it stood (a repair order's turned block; no item).
    Turn { pos: Pos },
    Deliver { item: String, count: u32, to: Pos },
    Till,
    Plant { seed: String },
    Harvest,
    CookLoad { raw: String, fuel: String },
    CookUnload { output: String, count: u32 },
    Chop { sapling: Option<String> },
    Replant { sapling: String },
    /// Dig with `tool`, taking `ticks` at base speed.
    Dig { tool: ToolKind, ticks: u32 },
    SmeltLoad { ore: String, fuel: String, blast: bool },
    SmeltUnload { output: String, count: u32 },
    /// Craft `recipe` `times` times from stock and store the output.
    Prepare { recipe: Recipe, times: u32 },
    Defend { kind: String, pos: Pos },
    Patrol,
    /// Tend a patient's wounds; `medicine` is the stock item used ("" for none).
    Treat { medicine: String },
    Revive,
    Study,
    Breed { food: String, pair: [u64; 2] },
    Shear,
    Collect { item: String },
    MachineLoad { item: String, face: Face, count: u32 },
    MachineUnload { item: String, face: Face, count: u32 },
    MachineRun { run: u32 },
    CraftStep { job: u32, step: u32, item: String },
    Hunt { kind: String },
    /// Litter of this block id, in a place of cleaning rank `rank` (`chores::clean_rank`).
    Tidy { block: String, rank: u8 },
    /// Craft `recipe` from stock and set its output at the job's position.
    Decorate { recipe: Recipe },
    /// Fish the water at the job's position from `stand`, a shore block beside it.
    Fish { stand: Pos },
    /// Carve sculpture order `order` at `table` (RM5).
    Sculpt { order: u32, table: Pos },
    /// Place `item` at the job's position for decor order `order` (RM4).
    Furnish { order: u32, item: String },
    /// Put one `fuel` item into the fireplace at the job's position (TS1).
    Refuel { fuel: String },
    /// Operate for bill `bill` (BP2): the part item to fit (an install) and the medicine item.
    Operate { bill: u32, item: Option<String>, medicine: String },
    /// Take a part out of a body (#329).
    OperateCorpse { bill: u32 },
    /// Bring `count` of `item` to the station block at the job's position (TS3).
    Supply { item: String, count: u32 },
    /// Move `count` of `item` from the job's position into a freezer (TS3).
    Chill { item: String, count: u32 },
    /// Carry a downed colonist to the bed at `to` (C-downed-colonists).
    Rescue { to: Pos },
    /// Bring the patient called `name` a meal in bed.
    FeedPatient { name: String },
    /// Carry the corpse to `to`: a grave (buried there) or a dump cell (set down) (B-corpses).
    Bury { to: Pos, grave: bool },
    Strip,
    /// TS4: carry the part `item` from the job's position to the freezer cell `to`.
    ChillPart { item: String, to: Pos },
    /// BN1: one piece of `item` for fabrication order `bill`, at the job's position.
    Fabricate { bill: u32, item: String },
    Bill { work: super::bills::BillWork },
    // ---- ANIMALS
    Tame { kind: String, food: String },
    Train { kind: String, food: String, trainable: Trainable },
    FeedAnimal { kind: String, food: String },
    FillTrough { item: String, count: u32 },
    DropFeed { item: String, count: u32 },
    /// `item` is what the product is taken with ("" for an empty hand).
    Gather { kind: String, item: String, product: u8 },
    Rope { kind: String, to: Pos },
    Slaughter { kind: String },
    RescueAnimal { kind: String, to: Pos },
    Butcher { kind: String, table: Pos },
    ClearSite { site: u32, slot: u8 },
    PackHaul { animal: u64, from: Pos, to: Pos, item: String, count: u32 },
    PackCaravan { caravan: u32, item: String, count: u32, assembly: Pos },
    HiveHarvest { tool: String },
    Cure { kind: String, bed: Pos },
    RepairGolem { kind: String },
    BuildGolem { kind: super::mobs::GolemKind, pos: Pos },
    RepairPower { block: String, props: Vec<(String, String)>, clear_burnt: bool },
    ServiceConverter,
    RearmDefence { items: Option<(String, u32)>, ticks: u32 },
    FireMortar { shell: super::mortars::Shell },
    MineSet { want: super::mine_site::Want },
    MineHaul { item: String, to: Pos, count: u32 },
}

/// One thing a colonist does where it stands.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Action {
    TendGuest { guest: u128, item: String },
    BatterySwapPickup { swap: BatterySwap },
    BatterySwap { swap: BatterySwap },
    BatterySwapReturn { swap: BatterySwap },
    ServiceConverter { pos: Pos },
    RearmDefence { pos: Pos },
    FireMortar { pos: Pos, shell: super::mortars::Shell },
    Trade { trader: u128, item: String, count: u32, buy: bool },
    /// Load, watch and empty the machine at the stage's position.
    MachineRun { run: u32 },
    CraftDone { job: u32, step: u32 },
    Take {
        from: Pos,
        face: Face,
        item: String,
        count: u32,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        plain: bool,
    },
    Put { to: Pos, face: Face, item: String, count: u32 },
    /// Take one damaged piece of `item`.
    TakeWorn { from: Pos, item: String },
    /// `Take`, the stacks with the most uses left first.
    TakeSturdiest { from: Pos, item: String, count: u32 },
    PutOverflow { to: Pos, item: String, #[serde(default)] index: usize, #[serde(default)] identity: Vec<u8> },
    Place {
        pos: Pos,
        item: String,
        /// The blueprint's block when it is not the item's own (a wall torch); empty otherwise.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        block: String,
        yaw: Option<f32>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        props: Vec<(String, String)>,
    },
    Harvest { pos: Pos },
    /// Break what stands at `pos` (with a carried `tool`) and set `block` there for one `item`, in one go.
    SwapBlock { pos: Pos, item: String, block: String, yaw: Option<f32>, #[serde(default)] props: Vec<(String, String)>, tool: Option<ToolKind> },
    /// Put the turned block at `pos` back the way it stood.
    Turn { pos: Pos },
    /// Break a block with a carried tool of this kind (or bare hands).
    Break { pos: Pos, tool: Option<ToolKind> },
    UseOn { pos: Pos, item: String },
    /// Feed one carried fuel item to the fireplace at `pos` (the fireplace ledger is the camp's).
    Refuel { pos: Pos, item: String },
    /// Use a carried tool of this kind on a block (a hoe tilling).
    UseTool { pos: Pos, tool: ToolKind },
    Eat { item: String },
    Sleep { bed: Pos },
    /// Put a carried item in an equipment slot.
    Equip { slot: Slot, item: String },
    /// Empty an equipment slot into cargo.
    Unequip { slot: Slot },
    /// Pick up a lying item.
    PickUp { handle: u64 },
    /// Hit a creature until it's gone or out of reach.
    Attack { target: u64 },
    /// Use an item (or held tool) on a creature.
    Interact { target: u64, item: String },
    /// Tend the patient's worst wound (RC4): stage `step` of `of`; the first one uses up the carried
    /// medicine `item` ("" for none), the rest of the visit reuses it.
    Treat { patient: u32, item: String, step: u8, of: u8 },
    Revive { corpse: u32, pos: Pos },
    /// Craft a recipe from cargo.
    Craft { recipe: Recipe },
    /// BN1: craft one piece of fabrication order `bill` from cargo.
    Fabricate { bill: u32, recipe: Recipe },
    /// #849: craft for production bill `bill` from cargo, `runs` times.
    BillCraft { bill: u32, recipe: Recipe, runs: u32, fuel: Option<(String, u32)> },
    /// Leave a bill's product on the floor at the bench.
    BillDrop { item: String, count: u32 },
    /// Earn research points at a desk (uses a sheet of paper).
    Study { desk: Pos },
    /// Stay here (a direct move order) until the order is cleared.
    Hold,
    /// Stand here a moment (a patrol post).
    Watch,
    /// Put every carried item into the stockpile (stages are filled in when reached).
    Deposit,
    /// Cast a line into the water at `water` and take what bites (into cargo).
    Fish { water: Pos },
    /// Play here (recreation) until the session ends.
    Recreate { activity: super::recreation::Activity },
    /// Operate on colonist `patient` for bill `bill` (BP2).
    Operate { patient: u32, bill: u32 },
    /// Operate on the body `corpse` for bill `bill` (#329).
    OperateCorpse { corpse: u32, bill: u32 },
    /// Strip the body `corpse`; the pieces drop beside it for the haulers.
    Strip { corpse: u32 },
    /// Put on the garment `garment` (a camp wardrobe id) from cargo (AP1); what it clashes with comes off.
    Dress { garment: u32 },
    /// Take the worn garment `garment` off into cargo (the colonist's policy no longer allows it).
    Undress { garment: u32 },
    /// Put on the carried device; what was worn goes into cargo.
    WearGear { gear: super::utility_gear::Gear },
    ShedGear,
    /// Carry the downed colonist `patient` to the bed at `to`: the first run lifts them, the second
    /// (at the bed) lays them down (C-downed-colonists).
    Carry { patient: u32, to: Pos },
    /// Serve the carried meal `item` to the bedded patient `patient`.
    Feed { patient: u32, item: String },
    /// Carry corpse `corpse` to `to`: the first run lifts it, the second (there) buries it in the grave or sets it down.
    Haul { corpse: u32, to: Pos, grave: bool },
    /// TS4: pick the placed body part at `pos` up into the hand (the block and its ledger row go).
    TakePart { pos: Pos },
    /// TS4: set the part in the hand down as a block at `pos`.
    PlacePart { pos: Pos },
    /// FIRE-F4: beat the fire on the block at `pos`, one blow after another until it is out.
    Beat { pos: Pos },
    /// FIRE-F4: beat the flames off colonist `who`.
    BeatOut { who: u32 },
    /// FIRE-F4: throw the carried bucket of water on the fire at `pos`.
    Splash { pos: Pos },
    /// FIRE-F4: fill the carried bucket from the water at `water`.
    FillBucket { water: Pos },
    // ---- ANIMALS
    TameAnimal { target: u64, item: String },
    TrainAnimal { target: u64, item: String, trainable: Trainable },
    FeedAnimal { target: u64, item: String },
    /// Put carried feed in the trough, or lay it on the feeding spot, at `pos`.
    StockFeed { pos: Pos, item: String, count: u32 },
    GatherProduct { target: u64, item: String, product: u8 },
    Leash { target: u64 },
    Unleash { target: u64, pen: u32 },
    SlaughterAnimal { target: u64 },
    /// Lift the animal where it lies; carry it to `to`.
    CarryAnimal { target: u64, to: Pos },
    /// Set the carried animal down at `to`.
    LayAnimal { target: u64, to: Pos },
    ButcherAnimal { target: u64, table: Pos },
    PackLoad { target: u64, from: Pos, item: String, count: u32 },
    PackUnload { target: u64, to: Pos, item: String, count: u32 },
    PackCaravan { caravan: u32, item: String, count: u32 },
    HiveHarvest { pos: Pos, tool: String },
    BreedBees { pair: [u64; 2], food: String },
    CureMob { target: u64, bed: Pos },
    RepairGolem { target: u64 },
    BuildGolem { order: u32, kind: super::mobs::GolemKind, pos: Pos },
    /// FILTH-FL4: clean one level of the filth at `pos`, one after another until it is gone.
    Clean { pos: Pos },
    Smash { pos: Pos },
}

/// Walk to `at`, then work there for `dwell` ticks (at base speed), then do `action`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Stage {
    pub at: Pos,
    pub action: Action,
    #[serde(default)]
    pub dwell: u32,
    #[serde(default)]
    pub colony_chest: bool,
    /// A failed optional stage is skipped, not the task.
    #[serde(default)]
    pub optional: bool,
}

impl Action {
    /// Work done standing beside a bench.
    pub fn at_bench(&self) -> bool {
        matches!(self, Action::Fabricate { .. } | Action::Craft { .. } | Action::BillCraft { .. } | Action::BillDrop { .. })
    }
}

impl Stage {
    pub fn new(at: Pos, action: Action) -> Stage {
        Stage { at, action, dwell: 0, colony_chest: false, optional: false }
    }

    pub fn timed(at: Pos, action: Action, dwell: u32) -> Stage {
        Stage { at, action, dwell, colony_chest: false, optional: false }
    }
}

/// The most one delivery job asks for.
pub(crate) const HAUL_STACK: u32 = 64;
/// How near a colonist must be to act (squared blocks from its feet to the block centre). Vanilla
/// player reach is 4.5 from the eyes; this leaves room for the eye offset.
pub const REACH2: f64 = 3.5 * 3.5;
/// Melee reach for attacks and interactions with creatures (squared).
pub const MELEE2: f64 = 2.5 * 2.5;
/// Squared reach (from feet) to lie down in a bed: up to standing on its foot half, but not a block beyond.
pub const BED2: f64 = 3.0;

/// Base ticks to dig a block by its id (vanilla hardness, roughly, with the right tool).
pub fn dig_ticks(block: &str) -> u32 {
    if let Some(t) = super::ores::dig_ticks(block) {
        return t;
    }
    let path = super::short(block);
    if path.contains("obsidian") {
        200
    } else if path.contains("deepslate") {
        45
    } else if path.ends_with("_ore") {
        40
    } else if matches!(path, "dirt" | "grass_block" | "sand" | "gravel" | "clay" | "coarse_dirt" | "rooted_dirt" | "mud" | "snow_block" | "soul_sand" | "soul_soil" | "red_sand" | "podzol" | "mycelium") {
        12
    } else {
        25
    }
}

/// The tool a block is dug with.
pub fn dig_tool(block: &str) -> ToolKind {
    let path = super::short(block);
    if matches!(path, "dirt" | "grass_block" | "sand" | "gravel" | "clay" | "coarse_dirt" | "rooted_dirt" | "mud" | "snow_block" | "soul_sand" | "soul_soil" | "red_sand" | "podzol" | "mycelium" | "farmland") {
        ToolKind::Shovel
    } else {
        ToolKind::Pickaxe
    }
}
