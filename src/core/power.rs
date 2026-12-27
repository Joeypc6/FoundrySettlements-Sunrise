//! PWR1: GregTech-style electricity core (EU, voltage tiers ULV-HV, amperage, cables,
//! transformers, packet routing with per-block loss, overvoltage/over-amp failure, and
//! chunk-aware network recomputation).
//!
//! Pure Rust simulation with no engine types. Numbers (tier voltages, cable loss per block,
//! base amperage) match GregTech 5 Unofficial (`LoaderMetaPipeEntities` / `GTValues`).
//!
//! Sunrise `origin/main` exposes `sunrise:energy` (`EnergyHandler`: scalar FE-style
//! `amount`/`capacity`/`insert`/`extract`), which has no voltage or amperage semantics.
//! Endpoints here implement [`EuEndpoint`] so a future shared Sunrise EU capability can be
//! adopted directly without rewriting routing.

use super::battery::BatteryBufferState;
use super::net_cable::{self, CABLE_BLOCK};
use super::power_machines::{ConsumerKind, ConsumerState, GeneratorKind, GeneratorState};
use super::rf_converter::{self, RF_CONVERTER_BLOCK, RfConverterState, SCALED_DENOM};
use super::rules::Rules;
use super::Pos;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

pub const BURNT_CABLE_BLOCK: &str = "foundry_settlements:burnt_cable";
pub const MULTIMETER_ITEM: &str = "foundry_settlements:multimeter";

/// GregTech voltage tiers for PWR1 (ULV through HV; EV+ are follow-ups).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum VoltageTier {
    Ulv,
    Lv,
    Mv,
    Hv,
}

impl VoltageTier {
    /// Max voltage (EU per packet) for this tier, matching GT5U `GTValues.V`.
    pub const fn voltage(self) -> u32 {
        match self {
            VoltageTier::Ulv => 8,
            VoltageTier::Lv => 32,
            VoltageTier::Mv => 128,
            VoltageTier::Hv => 512,
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            VoltageTier::Ulv => "ULV",
            VoltageTier::Lv => "LV",
            VoltageTier::Mv => "MV",
            VoltageTier::Hv => "HV",
        }
    }

    pub const fn step_up(self) -> Option<VoltageTier> {
        match self {
            VoltageTier::Ulv => Some(VoltageTier::Lv),
            VoltageTier::Lv => Some(VoltageTier::Mv),
            VoltageTier::Mv => Some(VoltageTier::Hv),
            VoltageTier::Hv => None,
        }
    }

    pub const fn step_down(self) -> Option<VoltageTier> {
        match self {
            VoltageTier::Ulv => None,
            VoltageTier::Lv => Some(VoltageTier::Ulv),
            VoltageTier::Mv => Some(VoltageTier::Lv),
            VoltageTier::Hv => Some(VoltageTier::Mv),
        }
    }

    /// Smallest tier whose max voltage is `>= v`, or `None` if `v` exceeds HV.
    pub const fn for_voltage(v: u32) -> Option<VoltageTier> {
        if v <= 8 {
            Some(VoltageTier::Ulv)
        } else if v <= 32 {
            Some(VoltageTier::Lv)
        } else if v <= 128 {
            Some(VoltageTier::Mv)
        } else if v <= 512 {
            Some(VoltageTier::Hv)
        } else {
            None
        }
    }
}

/// An energy packet: `amps` individual packets of `voltage` EU each in one tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Packet {
    pub voltage: u32,
    pub amps: u32,
}

impl Packet {
    pub const fn new(voltage: u32, amps: u32) -> Self {
        Self { voltage, amps }
    }
}

/// Cable conductor materials in PWR1 (GT5U `LoaderMetaPipeEntities`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CableMaterial {
    Tin,
    Copper,
    Gold,
}

impl CableMaterial {
    /// Maximum voltage tier the conductor withstands without burning.
    pub const fn max_tier(self) -> VoltageTier {
        match self {
            CableMaterial::Tin => VoltageTier::Lv,
            CableMaterial::Copper => VoltageTier::Mv,
            CableMaterial::Gold => VoltageTier::Hv,
        }
    }

    /// Base amperage for a 1x wire/cable (GT5U: Tin 1A, Copper 1A, Gold 3A).
    pub const fn base_amps(self) -> u32 {
        match self {
            CableMaterial::Tin => 1,
            CableMaterial::Copper => 1,
            CableMaterial::Gold => 3,
        }
    }

    /// EU lost per packet per block travelled (GT5U: insulated 1/2/2, bare 2/4/4).
    pub const fn loss_per_block(self, insulated: bool) -> u32 {
        match (self, insulated) {
            (CableMaterial::Tin, true) => 1,
            (CableMaterial::Tin, false) => 2,
            (CableMaterial::Copper, true) => 2,
            (CableMaterial::Copper, false) => 4,
            (CableMaterial::Gold, true) => 2,
            (CableMaterial::Gold, false) => 4,
        }
    }
}

/// Cable bundle thickness (multiplies base amperage).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CableThickness {
    X1,
    X2,
    X4,
}

impl CableThickness {
    pub const fn multiplier(self) -> u32 {
        match self {
            CableThickness::X1 => 1,
            CableThickness::X2 => 2,
            CableThickness::X4 => 4,
        }
    }
}

/// Full specification of a cable or bare wire block.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct CableSpec {
    pub material: CableMaterial,
    pub thickness: CableThickness,
    pub insulated: bool,
}

impl CableSpec {
    pub const fn new(material: CableMaterial, thickness: CableThickness, insulated: bool) -> Self {
        Self { material, thickness, insulated }
    }

    pub const fn max_tier(self) -> VoltageTier {
        self.material.max_tier()
    }

    pub const fn max_voltage(self) -> u32 {
        self.material.max_tier().voltage()
    }

    pub const fn max_amps(self) -> u32 {
        self.material.base_amps() * self.thickness.multiplier()
    }

    pub const fn loss_per_block(self) -> u32 {
        self.material.loss_per_block(self.insulated)
    }

    pub const fn can_shock(self) -> bool {
        !self.insulated
    }

    pub const fn block_id(self) -> &'static str {
        use CableMaterial::*;
        use CableThickness::*;
        match (self.material, self.thickness, self.insulated) {
            (Tin, X1, true) => "foundry_settlements:tin_cable_1x",
            (Tin, X2, true) => "foundry_settlements:tin_cable_2x",
            (Tin, X4, true) => "foundry_settlements:tin_cable_4x",
            (Tin, X1, false) => "foundry_settlements:tin_wire_1x",
            (Tin, X2, false) => "foundry_settlements:tin_wire_2x",
            (Tin, X4, false) => "foundry_settlements:tin_wire_4x",
            (Copper, X1, true) => "foundry_settlements:copper_cable_1x",
            (Copper, X2, true) => "foundry_settlements:copper_cable_2x",
            (Copper, X4, true) => "foundry_settlements:copper_cable_4x",
            (Copper, X1, false) => "foundry_settlements:copper_wire_1x",
            (Copper, X2, false) => "foundry_settlements:copper_wire_2x",
            (Copper, X4, false) => "foundry_settlements:copper_wire_4x",
            (Gold, X1, true) => "foundry_settlements:gold_cable_1x",
            (Gold, X2, true) => "foundry_settlements:gold_cable_2x",
            (Gold, X4, true) => "foundry_settlements:gold_cable_4x",
            (Gold, X1, false) => "foundry_settlements:gold_wire_1x",
            (Gold, X2, false) => "foundry_settlements:gold_wire_2x",
            (Gold, X4, false) => "foundry_settlements:gold_wire_4x",
        }
    }

    pub fn from_block_id(id: &str) -> Option<CableSpec> {
        use CableMaterial::*;
        use CableThickness::*;
        Some(match id {
            "foundry_settlements:tin_cable_1x" => Self::new(Tin, X1, true),
            "foundry_settlements:tin_cable_2x" => Self::new(Tin, X2, true),
            "foundry_settlements:tin_cable_4x" => Self::new(Tin, X4, true),
            "foundry_settlements:tin_wire_1x" => Self::new(Tin, X1, false),
            "foundry_settlements:tin_wire_2x" => Self::new(Tin, X2, false),
            "foundry_settlements:tin_wire_4x" => Self::new(Tin, X4, false),
            "foundry_settlements:copper_cable_1x" => Self::new(Copper, X1, true),
            "foundry_settlements:copper_cable_2x" => Self::new(Copper, X2, true),
            "foundry_settlements:copper_cable_4x" => Self::new(Copper, X4, true),
            "foundry_settlements:copper_wire_1x" => Self::new(Copper, X1, false),
            "foundry_settlements:copper_wire_2x" => Self::new(Copper, X2, false),
            "foundry_settlements:copper_wire_4x" => Self::new(Copper, X4, false),
            "foundry_settlements:gold_cable_1x" => Self::new(Gold, X1, true),
            "foundry_settlements:gold_cable_2x" => Self::new(Gold, X2, true),
            "foundry_settlements:gold_cable_4x" => Self::new(Gold, X4, true),
            "foundry_settlements:gold_wire_1x" => Self::new(Gold, X1, false),
            "foundry_settlements:gold_wire_2x" => Self::new(Gold, X2, false),
            "foundry_settlements:gold_wire_4x" => Self::new(Gold, X4, false),
            _ => return None,
        })
    }
}

pub const ALL_CABLE_IDS: [&str; 18] = [
    "foundry_settlements:tin_cable_1x",
    "foundry_settlements:tin_cable_2x",
    "foundry_settlements:tin_cable_4x",
    "foundry_settlements:tin_wire_1x",
    "foundry_settlements:tin_wire_2x",
    "foundry_settlements:tin_wire_4x",
    "foundry_settlements:copper_cable_1x",
    "foundry_settlements:copper_cable_2x",
    "foundry_settlements:copper_cable_4x",
    "foundry_settlements:copper_wire_1x",
    "foundry_settlements:copper_wire_2x",
    "foundry_settlements:copper_wire_4x",
    "foundry_settlements:gold_cable_1x",
    "foundry_settlements:gold_cable_2x",
    "foundry_settlements:gold_cable_4x",
    "foundry_settlements:gold_wire_1x",
    "foundry_settlements:gold_wire_2x",
    "foundry_settlements:gold_wire_4x",
];

/// Six orthogonal block faces.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Face {
    North,
    South,
    East,
    West,
    Up,
    Down,
}

impl Face {
    pub const ALL: [Face; 6] = [Face::North, Face::South, Face::East, Face::West, Face::Up, Face::Down];

    pub const fn offset(self) -> [i32; 3] {
        match self {
            Face::North => [0, 0, -1],
            Face::South => [0, 0, 1],
            Face::East => [1, 0, 0],
            Face::West => [-1, 0, 0],
            Face::Up => [0, 1, 0],
            Face::Down => [0, -1, 0],
        }
    }

    pub const fn opposite(self) -> Face {
        match self {
            Face::North => Face::South,
            Face::South => Face::North,
            Face::East => Face::West,
            Face::West => Face::East,
            Face::Up => Face::Down,
            Face::Down => Face::Up,
        }
    }

    pub const fn step(self, pos: Pos) -> Pos {
        let o = self.offset();
        [pos[0] + o[0], pos[1] + o[1], pos[2] + o[2]]
    }

    pub fn from_name(s: &str) -> Face {
        match s {
            "south" => Face::South,
            "east" => Face::East,
            "west" => Face::West,
            "up" => Face::Up,
            "down" => Face::Down,
            _ => Face::North,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Face::North => "north",
            Face::South => "south",
            Face::East => "east",
            Face::West => "west",
            Face::Up => "up",
            Face::Down => "down",
        }
    }
}

/// Adjacent voltage tier pairs for transformers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TransformerPair {
    UlvLv,
    LvMv,
    MvHv,
}

impl TransformerPair {
    pub const fn low_tier(self) -> VoltageTier {
        match self {
            TransformerPair::UlvLv => VoltageTier::Ulv,
            TransformerPair::LvMv => VoltageTier::Lv,
            TransformerPair::MvHv => VoltageTier::Mv,
        }
    }

    pub const fn high_tier(self) -> VoltageTier {
        match self {
            TransformerPair::UlvLv => VoltageTier::Lv,
            TransformerPair::LvMv => VoltageTier::Mv,
            TransformerPair::MvHv => VoltageTier::Hv,
        }
    }

    pub const fn block_id(self) -> &'static str {
        match self {
            TransformerPair::UlvLv => "foundry_settlements:transformer_ulv_lv",
            TransformerPair::LvMv => "foundry_settlements:transformer_lv_mv",
            TransformerPair::MvHv => "foundry_settlements:transformer_mv_hv",
        }
    }

    pub fn from_block_id(id: &str) -> Option<TransformerPair> {
        Some(match id {
            "foundry_settlements:transformer_ulv_lv" => TransformerPair::UlvLv,
            "foundry_settlements:transformer_lv_mv" => TransformerPair::LvMv,
            "foundry_settlements:transformer_mv_hv" => TransformerPair::MvHv,
            _ => return None,
        })
    }
}

pub const ALL_TRANSFORMER_IDS: [&str; 3] = [
    "foundry_settlements:transformer_ulv_lv",
    "foundry_settlements:transformer_lv_mv",
    "foundry_settlements:transformer_mv_hv",
];

/// Transformer conversion direction (GT5U: 1A high <-> 4A low).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum TransformerMode {
    /// 1 A high-voltage in on `hv_face` -> 4 A low-voltage out on the other 5 faces.
    #[default]
    StepDown,
    /// 4 A low-voltage in on the 5 low faces -> 1 A high-voltage out on `hv_face`.
    StepUp,
}

impl TransformerMode {
    pub const fn toggled(self) -> Self {
        match self {
            TransformerMode::StepDown => TransformerMode::StepUp,
            TransformerMode::StepUp => TransformerMode::StepDown,
        }
    }
}

/// Saved state of a transformer block.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TransformerState {
    pub pair: TransformerPair,
    pub mode: TransformerMode,
    /// The single high-voltage face (block's `facing` property); the other 5 faces are low-voltage.
    pub hv_face: Face,
    pub stored_eu: u32,
    #[serde(skip)]
    pub last_voltage: u32,
    #[serde(skip)]
    pub last_amps: u32,
}

impl TransformerState {
    pub const fn new(pair: TransformerPair, hv_face: Face) -> Self {
        Self { pair, mode: TransformerMode::StepDown, hv_face, stored_eu: 0, last_voltage: 0, last_amps: 0 }
    }

    pub const fn capacity_eu(&self) -> u32 {
        self.pair.high_tier().voltage() * 8
    }

    pub fn max_voltage_on_face(&self, face: Face) -> u32 {
        if face == self.hv_face {
            self.pair.high_tier().voltage()
        } else {
            self.pair.low_tier().voltage()
        }
    }

    pub fn accepts_on_face(&self, face: Face) -> bool {
        match self.mode {
            TransformerMode::StepDown => face == self.hv_face,
            TransformerMode::StepUp => face != self.hv_face,
        }
    }

    pub fn emits_on_face(&self, face: Face) -> bool {
        match self.mode {
            TransformerMode::StepDown => face != self.hv_face,
            TransformerMode::StepUp => face == self.hv_face,
        }
    }
}

/// Error returned when a packet exceeds an endpoint's rated voltage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OvervoltageError {
    pub received_v: u32,
    pub max_v: u32,
}

/// Shared EU endpoint seam: implemented by machines today (PWR1/PWR2) and ready to wrap a
/// future Sunrise shared EU/voltage/amperage capability without changing grid routing.
pub trait EuEndpoint {
    fn max_voltage(&self) -> u32;
    fn max_amps(&self) -> u32;
    fn stored_eu(&self) -> u32;
    fn capacity_eu(&self) -> u32;
    /// Accepts a single packet of `voltage` EU. Returns `Ok(accepted_eu)` or `Err(OvervoltageError)`.
    fn accept_packet(&mut self, voltage: u32) -> Result<u32, OvervoltageError>;
}

/// Generic EU machine endpoint (used by PWR2 consumers/generators and PWR1 tests).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MachineNode {
    pub max_tier: VoltageTier,
    pub max_amps: u32,
    pub stored_eu: u32,
    pub capacity_eu: u32,
    #[serde(skip)]
    pub last_voltage: u32,
    #[serde(skip)]
    pub last_amps: u32,
}

impl MachineNode {
    pub const fn new(max_tier: VoltageTier, max_amps: u32, capacity_eu: u32) -> Self {
        Self { max_tier, max_amps, stored_eu: 0, capacity_eu, last_voltage: 0, last_amps: 0 }
    }
}

impl EuEndpoint for MachineNode {
    fn max_voltage(&self) -> u32 {
        self.max_tier.voltage()
    }

    fn max_amps(&self) -> u32 {
        self.max_amps
    }

    fn stored_eu(&self) -> u32 {
        self.stored_eu
    }

    fn capacity_eu(&self) -> u32 {
        self.capacity_eu
    }

    fn accept_packet(&mut self, voltage: u32) -> Result<u32, OvervoltageError> {
        let max_v = self.max_voltage();
        if voltage > max_v {
            return Err(OvervoltageError { received_v: voltage, max_v });
        }
        let space = self.capacity_eu.saturating_sub(self.stored_eu);
        if space == 0 {
            return Ok(0);
        }
        let taken = voltage.min(space);
        self.stored_eu += taken;
        self.last_voltage = self.last_voltage.max(voltage);
        self.last_amps = self.last_amps.saturating_add(1);
        Ok(taken)
    }
}

/// A node tracked by the power grid.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PowerNode {
    Cable {
        spec: CableSpec,
        #[serde(skip)]
        last_voltage: u32,
        #[serde(skip)]
        last_amps: u32,
    },
    BurntCable,
    Transformer(TransformerState),
    Machine(MachineNode),
    RfConverter(RfConverterState),
    BatteryBuffer(super::battery::BatteryBufferState),
    Generator(GeneratorState),
    Consumer(ConsumerState),
    /// AE2 infrastructure cable: carries no power; kept here for its cuts and repairs.
    NetworkCable,
}

impl PowerNode {
    pub const fn cable(spec: CableSpec) -> Self {
        PowerNode::Cable { spec, last_voltage: 0, last_amps: 0 }
    }

    /// Creates a node from a Foundry block id and optional `facing` state property.
    pub fn from_block(id: &str, facing: Option<&str>) -> Option<Self> {
        if id == BURNT_CABLE_BLOCK {
            return Some(PowerNode::BurntCable);
        }
        if id == CABLE_BLOCK {
            return Some(PowerNode::NetworkCable);
        }
        if let Some(spec) = CableSpec::from_block_id(id) {
            return Some(PowerNode::cable(spec));
        }
        if let Some(pair) = TransformerPair::from_block_id(id) {
            let face = facing.map(Face::from_name).unwrap_or(Face::North);
            return Some(PowerNode::Transformer(TransformerState::new(pair, face)));
        }
        if id == RF_CONVERTER_BLOCK {
            let face = facing.map(Face::from_name).unwrap_or(Face::North);
            return Some(PowerNode::RfConverter(RfConverterState::new(face)));
        }
        if let Some(buf) = super::battery::BatteryBufferState::from_block(id, facing) {
            return Some(PowerNode::BatteryBuffer(buf));
        }
        if let Some(g) = GeneratorState::from_block(id, facing) {
            return Some(PowerNode::Generator(g));
        }
        if let Some(con) = ConsumerState::from_block(id) {
            return Some(PowerNode::Consumer(con));
        }
        None
    }

    pub fn block_id_and_props(&self) -> Option<(String, Vec<(String, String)>)> {
        match self {
            PowerNode::Cable { spec, .. } => Some((spec.block_id().to_owned(), Vec::new())),
            PowerNode::Transformer(t) => Some((t.pair.block_id().to_owned(), vec![("facing".into(), t.hv_face.as_str().into())])),
            PowerNode::RfConverter(c) => Some((RF_CONVERTER_BLOCK.to_owned(), vec![("facing".into(), c.out_face.as_str().into())])),
            PowerNode::BatteryBuffer(b) => Some((
                format!("foundry_settlements:battery_buffer_{}_{}", b.tier.name().to_ascii_lowercase(), b.slot_count()),
                vec![("facing".into(), b.out_face.as_str().into())],
            )),
            PowerNode::Generator(g) => {
                let props = if g.kind == GeneratorKind::SolarPanelUlv { Vec::new() } else { vec![("facing".into(), g.out_face.as_str().into())] };
                Some((g.kind.block_id().to_owned(), props))
            }
            PowerNode::Consumer(c) => Some((c.kind.block_id().to_owned(), Vec::new())),
            PowerNode::NetworkCable => Some((CABLE_BLOCK.to_owned(), Vec::new())),
            PowerNode::Machine(_) | PowerNode::BurntCable => None,
        }
    }
}

/// Why a cable burned into a burnt cable block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BurnReason {
    Overvoltage,
    OverAmps,
}

/// Side-effect events emitted by the pure simulation for `engine::power` to apply in the world.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PowerEvent {
    CableBurned { pos: Pos, reason: BurnReason },
    Overvoltage { pos: Pos, received_v: u32, max_v: u32, explodes: bool },
}

/// Multimeter inspection readout for a block in the power grid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MeterReading {
    Cable { spec: CableSpec, last_voltage: u32, last_amps: u32, network_size: usize },
    BurntCable,
    Transformer { pair: TransformerPair, mode: TransformerMode, hv_face: Face, stored_eu: u32, capacity_eu: u32, last_voltage: u32, last_amps: u32 },
    Machine { max_tier: VoltageTier, stored_eu: u32, capacity_eu: u32, last_voltage: u32, last_amps: u32 },
    RfConverter { stored_eu: u32, capacity_eu: u32, last_rf_in: u32, last_eu_out: u32, wear_percent: u32, worn_out: bool },
    BatteryBuffer { tier: VoltageTier, batteries: usize, slots: usize, stored_eu: u64, capacity_eu: u64, comparator: u8, last_voltage: u32, last_amps: u32 },
    Generator { kind: GeneratorKind, stored_eu: u32, capacity_eu: u32, fuel_eu: u64, steam_mb: u32, last_eu_out: u32, last_voltage: u32, last_amps: u32, active: bool },
    Consumer { kind: ConsumerKind, stored_eu: u32, capacity_eu: u32, draw_eu: u32, powered: bool, working: bool, last_voltage: u32, last_amps: u32 },
}

/// Connected component of loaded cables.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PowerNetwork {
    pub cables: BTreeSet<Pos>,
    /// Adjacent non-cable endpoints `(endpoint_pos, face_on_endpoint_touching_cable)`.
    pub endpoints: Vec<(Pos, Face)>,
}

/// Chunk coordinates `[cx, cz]` containing block position `pos`.
pub const fn chunk_of(pos: Pos) -> [i32; 2] {
    [pos[0].div_euclid(16), pos[2].div_euclid(16)]
}

/// Contact shock damage for an uninsulated energized wire, scaled by voltage.
pub fn shock_damage(voltage: u32) -> f32 {
    if voltage == 0 {
        0.0
    } else if voltage <= VoltageTier::Ulv.voltage() {
        1.0
    } else if voltage <= VoltageTier::Lv.voltage() {
        2.0
    } else if voltage <= VoltageTier::Mv.voltage() {
        4.0
    } else if voltage <= VoltageTier::Hv.voltage() {
        8.0
    } else {
        16.0
    }
}

/// Serde adapter: stores `BTreeMap<Pos, PowerNode>` as a JSON object keyed by `"x,y,z"`.
mod pos_map {
    use super::{Pos, PowerNode};
    use serde::{Deserialize, Deserializer, Serialize, Serializer};
    use std::collections::BTreeMap;

    pub fn serialize<S: Serializer>(map: &BTreeMap<Pos, PowerNode>, s: S) -> Result<S::Ok, S::Error> {
        let string_map: BTreeMap<String, &PowerNode> = map.iter().map(|(p, n)| (format!("{},{},{}", p[0], p[1], p[2]), n)).collect();
        string_map.serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<BTreeMap<Pos, PowerNode>, D::Error> {
        let string_map = BTreeMap::<String, PowerNode>::deserialize(d)?;
        let mut out = BTreeMap::new();
        for (k, v) in string_map {
            let mut it = k.split(',');
            let (Some(x), Some(y), Some(z), None) = (it.next(), it.next(), it.next(), it.next()) else { continue };
            if let (Ok(x), Ok(y), Ok(z)) = (x.parse(), y.parse(), z.parse()) {
                out.insert([x, y, z], v);
            }
        }
        Ok(out)
    }
}

/// Who broke a block, for [`PowerGrid::block_broken`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BreakBy {
    /// A colony member sneaking: removed for good.
    SneakingMember,
    /// The colony's own crew doing ordered work: no new repair; a pending one stays.
    Crew,
    /// A raider, an explosion, a stranger, or a member who was not sneaking.
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PowerRepairKind {
    BurntCable,
    CutCable,
    ExplodedMachine,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PowerRepairRecord {
    pub pos: Pos,
    pub block_id: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub props: Vec<(String, String)>,
    pub kind: PowerRepairKind,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PowerSummary {
    pub generation_eu: u32,
    pub demand_eu: u32,
    pub stored_eu: u64,
    pub capacity_eu: u64,
    pub brownout: bool,
    pub shed_count: u32,
    #[serde(default)]
    pub battery_stored_eu: u64,
    #[serde(default)]
    pub battery_capacity_eu: u64,
    #[serde(default)]
    pub loaded_battery_eu: u64,
    #[serde(default)]
    pub external_rf_in: u32,
    #[serde(default)]
    pub external_eu: u32,
    pub lights_shed: bool,
    pub freezer_shed: bool,
    pub burnt_cables: u32,
    pub broken_machines: u32,
    /// Machines and lamps that run now.
    #[serde(default)]
    pub powered: u32,
    /// EU/t made and used, indexed by [`VoltageTier`].
    #[serde(default)]
    pub tiers: [[u32; 2]; 4],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct BatteryShipment {
    swap: super::jobs::BatterySwap,
    battery: super::battery::BatteryItem,
    #[serde(default)]
    returning: bool,
}

/// The consumers the packets of one converter get to, and what that rests on besides the blocks.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct RfReach {
    pub(super) consumers: BTreeSet<Pos>,
    cable_loss: bool,
    /// Each transformer and battery buffer a packet got to, with its [`PowerGrid::relay_state`] then.
    relays: BTreeMap<Pos, bool>,
}

/// World-wide power grid state. Saved in `world.json`; networks are recomputed lazily when chunks
/// load or blocks change, and never tick unloaded chunks.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PowerGrid {
    #[serde(with = "pos_map", default)]
    nodes: BTreeMap<Pos, PowerNode>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    repairs: Vec<PowerRepairRecord>,
    #[serde(skip)]
    loaded_chunks: BTreeSet<[i32; 2]>,
    /// Loaded chunks a power storm has cut off: nothing in them ticks.
    #[serde(skip)]
    dark_chunks: BTreeSet<[i32; 2]>,
    /// Loaded chunks of settlements whose time stands still: nothing in them ticks, and nothing goes dark.
    #[serde(skip)]
    still_chunks: BTreeSet<[i32; 2]>,
    #[serde(skip)]
    night: bool,
    #[serde(skip)]
    networks: Vec<PowerNetwork>,
    #[serde(skip)]
    pos_to_net: BTreeMap<Pos, usize>,
    #[serde(skip)]
    dirty: bool,
    #[serde(skip)]
    tick_amps: BTreeMap<Pos, u32>,
    #[serde(skip)]
    sink_amps: BTreeMap<Pos, u32>,
    /// The packet on its way is one that no running machine wanted: shed machines of this priority may charge from it.
    #[serde(skip)]
    spare_for: Option<u8>,
    /// What [`Self::rf_search`] found for each converter that was asked about, until the grid changes.
    #[serde(skip)]
    rf_cache: BTreeMap<Pos, RfReach>,
    /// Converters that found nowhere to send their packet this tick.
    #[serde(skip)]
    idle_converters: BTreeSet<Pos>,
    #[cfg(test)]
    #[serde(skip)]
    pub(super) rf_searches: u32,
    #[serde(skip)]
    scattered_batteries: Vec<(Pos, Vec<super::battery::BatteryItem>)>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    battery_shipments: BTreeMap<u128, BatteryShipment>,
    /// Network cables gone since the engine last took them out of AE2's grid.
    #[serde(skip)]
    dropped_cables: Vec<Pos>,
}

impl PowerGrid {
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    pub fn node(&self, pos: Pos) -> Option<&PowerNode> {
        self.nodes.get(&pos)
    }

    pub fn node_mut(&mut self, pos: Pos) -> Option<&mut PowerNode> {
        self.nodes.get_mut(&pos)
    }

    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }

    pub fn is_pos_loaded(&self, pos: Pos) -> bool {
        let chunk = chunk_of(pos);
        self.loaded_chunks.contains(&chunk) && !self.dark_chunks.contains(&chunk) && !self.still_chunks.contains(&chunk)
    }

    /// Whether time runs for a machine at `pos`, with power or in a power storm.
    pub fn ticks(&self, pos: Pos) -> bool {
        let chunk = chunk_of(pos);
        self.loaded_chunks.contains(&chunk) && !self.still_chunks.contains(&chunk)
    }

    pub fn nodes(&self) -> impl Iterator<Item = (&Pos, &PowerNode)> {
        self.nodes.iter()
    }

    pub fn is_night(&self) -> bool {
        self.night
    }

    /// Sun lamps only glow at night.
    pub fn set_night(&mut self, night: bool) {
        self.night = night;
        for node in self.nodes.values_mut() {
            if let PowerNode::Consumer(c) = node {
                c.asleep = night && c.kind == ConsumerKind::SunLamp;
            }
        }
    }

    pub fn loaded_chunk_count(&self) -> usize {
        self.loaded_chunks.len()
    }

    pub fn network_count(&self) -> usize {
        self.networks.len()
    }

    pub fn networks(&self) -> &[PowerNetwork] {
        &self.networks
    }

    pub fn set_node(&mut self, pos: Pos, node: PowerNode) {
        if !matches!(node, PowerNode::BurntCable) {
            self.repairs.retain(|r| r.pos != pos);
        }
        let network = matches!(node, PowerNode::NetworkCable);
        if matches!(self.nodes.insert(pos, node), Some(PowerNode::NetworkCable)) && !network {
            self.dropped_cables.push(pos);
        }
        self.dirty = true;
    }

    pub fn remove_node(&mut self, pos: Pos) -> Option<PowerNode> {
        let removed = self.nodes.remove(&pos);
        if removed.is_some() {
            self.dirty = true;
        }
        if matches!(removed, Some(PowerNode::NetworkCable)) {
            self.dropped_cables.push(pos);
        }
        removed
    }

    pub fn is_network_cable(&self, pos: Pos) -> bool {
        matches!(self.nodes.get(&pos), Some(PowerNode::NetworkCable))
    }

    /// The network cables whose turn to be reported to AE2 is this tick.
    pub fn network_cables_due(&self, time: u64) -> Vec<Pos> {
        self.nodes
            .iter()
            .filter(|&(&pos, node)| matches!(node, PowerNode::NetworkCable) && net_cable::report_due(pos, time))
            .map(|(&pos, _)| pos)
            .collect()
    }

    pub fn take_dropped_cables(&mut self) -> Vec<Pos> {
        std::mem::take(&mut self.dropped_cables)
    }

    pub fn repairs(&self) -> &[PowerRepairRecord] {
        &self.repairs
    }

    pub fn repairs_in_range(&self, center: Pos, radius: i32) -> Vec<PowerRepairRecord> {
        self.repairs
            .iter()
            .filter(|r| (r.pos[0] - center[0]).abs() <= radius && (r.pos[2] - center[2]).abs() <= radius)
            .cloned()
            .collect()
    }

    pub fn record_repair(&mut self, rec: PowerRepairRecord) {
        self.repairs.retain(|r| r.pos != rec.pos);
        self.repairs.push(rec);
    }

    pub fn clear_repair(&mut self, pos: Pos) {
        self.repairs.retain(|r| r.pos != pos);
    }

    /// A block at `pos` was broken: a cable on colony land goes on the repair list unless a member removed it on purpose.
    pub fn block_broken(&mut self, pos: Pos, by: BreakBy, on_claim: bool) {
        if by == BreakBy::SneakingMember {
            self.clear_repair(pos);
        }
        if by != BreakBy::Other || !on_claim || !self.cut_cable(pos) {
            self.remove_node(pos);
        }
    }

    /// A cable the world turned into a burnt one (a wet short circuit) goes on the repair list.
    pub fn note_burnt(&mut self, pos: Pos) {
        if let Some(node @ PowerNode::Cable { .. }) = self.nodes.get(&pos) {
            if let Some((block_id, props)) = node.block_id_and_props() {
                self.record_repair(PowerRepairRecord { pos, block_id, props, kind: PowerRepairKind::BurntCable });
            }
        }
    }

    pub fn cut_cable(&mut self, pos: Pos) -> bool {
        let block_id = match self.nodes.get(&pos) {
            Some(PowerNode::Cable { spec, .. }) => spec.block_id(),
            Some(PowerNode::NetworkCable) => CABLE_BLOCK,
            _ => return false,
        };
        self.remove_node(pos);
        self.record_repair(PowerRepairRecord {
            pos,
            block_id: block_id.to_owned(),
            props: Vec::new(),
            kind: PowerRepairKind::CutCable,
        });
        true
    }

    /// Marks a chunk loaded and schedules network recomputation if any tracked nodes exist.
    pub fn on_chunk_load(&mut self, chunk: [i32; 2]) {
        if self.loaded_chunks.insert(chunk) && !self.nodes.is_empty() {
            self.dirty = true;
        }
    }

    /// Marks a chunk unloaded and schedules network recomputation so unloaded cables leave active networks.
    pub fn on_chunk_unload(&mut self, chunk: [i32; 2]) {
        if self.loaded_chunks.remove(&chunk) && !self.nodes.is_empty() {
            self.dirty = true;
        }
    }

    /// Rebuilds cable connected components across loaded chunks only.
    pub fn recompute_if_dirty(&mut self) {
        if !self.dirty {
            return;
        }
        self.dirty = false;
        self.rf_cache.clear();
        self.networks.clear();
        self.pos_to_net.clear();

        let mut visited: BTreeSet<Pos> = BTreeSet::new();
        let cable_positions: Vec<Pos> = self
            .nodes
            .iter()
            .filter_map(|(&pos, node)| matches!(node, PowerNode::Cable { .. }).then_some(pos))
            .filter(|&pos| self.is_pos_loaded(pos))
            .collect();

        for start in cable_positions {
            if visited.contains(&start) {
                continue;
            }
            let net_idx = self.networks.len();
            let mut net = PowerNetwork::default();
            let mut queue = VecDeque::new();
            visited.insert(start);
            queue.push_back(start);

            while let Some(cur) = queue.pop_front() {
                net.cables.insert(cur);
                self.pos_to_net.insert(cur, net_idx);
                for face in Face::ALL {
                    let nb = face.step(cur);
                    if !self.is_pos_loaded(nb) {
                        continue;
                    }
                    match self.nodes.get(&nb) {
                        Some(PowerNode::Cable { .. }) => {
                            if visited.insert(nb) {
                                queue.push_back(nb);
                            }
                        }
                        Some(PowerNode::Transformer(_))
                        | Some(PowerNode::Machine(_))
                        | Some(PowerNode::RfConverter(_))
                        | Some(PowerNode::BatteryBuffer(_))
                        | Some(PowerNode::Generator(_))
                        | Some(PowerNode::Consumer(_)) => {
                            let ep = (nb, face.opposite());
                            if !net.endpoints.contains(&ep) {
                                net.endpoints.push(ep);
                            }
                        }
                        _ => {}
                    }
                }
            }
            self.networks.push(net);
        }
    }

    /// Resets per-tick cable/endpoint telemetry before a tick's packet routing.
    pub fn begin_tick(&mut self) {
        self.recompute_if_dirty();
        self.tick_amps.clear();
        self.sink_amps.clear();
        let (loaded, dark) = (&self.loaded_chunks, &self.dark_chunks);
        for (&pos, node) in &mut self.nodes {
            if !loaded.contains(&chunk_of(pos)) || dark.contains(&chunk_of(pos)) {
                continue;
            }
            match node {
                PowerNode::Cable { last_voltage, last_amps, .. } => {
                    *last_voltage = 0;
                    *last_amps = 0;
                }
                PowerNode::Transformer(t) => {
                    t.last_voltage = 0;
                    t.last_amps = 0;
                }
                PowerNode::Machine(m) => {
                    m.last_voltage = 0;
                    m.last_amps = 0;
                }
                PowerNode::RfConverter(c) => {
                    c.reset_tick_telemetry();
                }
                PowerNode::BatteryBuffer(b) => {
                    b.reset_tick();
                }
                PowerNode::Generator(g) => {
                    g.reset_tick_telemetry();
                }
                PowerNode::Consumer(c) => {
                    c.reset_tick_telemetry();
                }
                PowerNode::BurntCable | PowerNode::NetworkCable => {}
            }
        }
    }

    /// Toggles a transformer between `StepDown` and `StepUp`.
    pub fn toggle_transformer(&mut self, pos: Pos) -> Option<TransformerMode> {
        if let Some(PowerNode::Transformer(t)) = self.nodes.get_mut(&pos) {
            t.mode = t.mode.toggled();
            return Some(t.mode);
        }
        None
    }

    /// Multimeter readout at `pos` (only inspects loaded nodes, or returns persisted info if loaded).
    pub fn read_meter(&mut self, pos: Pos) -> Option<MeterReading> {
        self.read_meter_with_rules(pos, &Rules::default())
    }

    pub fn read_meter_with_rules(&mut self, pos: Pos, rules: &Rules) -> Option<MeterReading> {
        self.recompute_if_dirty();
        let net_size = self.pos_to_net.get(&pos).and_then(|&i| self.networks.get(i)).map_or(0, |n| n.cables.len());
        match self.nodes.get(&pos)? {
            PowerNode::Cable { spec, last_voltage, last_amps } => {
                Some(MeterReading::Cable { spec: *spec, last_voltage: *last_voltage, last_amps: *last_amps, network_size: net_size })
            }
            PowerNode::BurntCable => Some(MeterReading::BurntCable),
            PowerNode::Transformer(t) => Some(MeterReading::Transformer {
                pair: t.pair,
                mode: t.mode,
                hv_face: t.hv_face,
                stored_eu: t.stored_eu,
                capacity_eu: t.capacity_eu(),
                last_voltage: t.last_voltage,
                last_amps: t.last_amps,
            }),
            PowerNode::Machine(m) => Some(MeterReading::Machine {
                max_tier: m.max_tier,
                stored_eu: m.stored_eu,
                capacity_eu: m.capacity_eu,
                last_voltage: m.last_voltage,
                last_amps: m.last_amps,
            }),
            PowerNode::RfConverter(c) => Some(MeterReading::RfConverter {
                stored_eu: c.stored_eu,
                capacity_eu: c.capacity_eu(),
                last_rf_in: c.last_rf_in,
                last_eu_out: c.last_eu_out,
                wear_percent: c.wear_percent(),
                worn_out: c.is_worn_out(),
            }),
            PowerNode::BatteryBuffer(b) => Some(MeterReading::BatteryBuffer {
                tier: b.tier,
                batteries: b.battery_count(),
                slots: b.slot_count(),
                stored_eu: b.total_stored_eu(),
                capacity_eu: b.total_capacity_eu(rules),
                comparator: b.comparator_signal(rules),
                last_voltage: b.last_voltage,
                last_amps: b.last_amps,
            }),
            PowerNode::Generator(g) => Some(MeterReading::Generator {
                kind: g.kind,
                stored_eu: g.stored_eu,
                capacity_eu: g.capacity_eu(),
                fuel_eu: g.fuel_eu,
                steam_mb: g.steam_mb,
                last_eu_out: g.last_eu_out,
                last_voltage: g.last_voltage,
                last_amps: g.last_amps,
                active: g.active,
            }),
            PowerNode::Consumer(c) => Some(MeterReading::Consumer {
                kind: c.kind,
                stored_eu: c.stored_eu,
                capacity_eu: c.capacity_eu(),
                draw_eu: c.draw_eu(),
                powered: c.powered,
                working: c.working,
                last_voltage: c.last_voltage,
                last_amps: c.last_amps,
            }),
            PowerNode::NetworkCable => None,
        }
    }

    /// Returns contact shock damage at `pos` if it is a loaded, bare, energized wire.
    pub fn shock_at(&self, pos: Pos, rules: &Rules) -> f32 {
        if !rules.power_enabled || !rules.power_shock_damage || !self.is_pos_loaded(pos) {
            return 0.0;
        }
        match self.nodes.get(&pos) {
            Some(PowerNode::Cable { spec, last_voltage, .. }) if spec.can_shock() && *last_voltage > 0 => shock_damage(*last_voltage),
            _ => 0.0,
        }
    }

    /// All loaded bare wires currently carrying voltage this tick.
    pub fn energized_bare_wires(&self, rules: &Rules) -> Vec<(Pos, u32)> {
        if !rules.power_enabled || !rules.power_shock_damage {
            return Vec::new();
        }
        self.nodes
            .iter()
            .filter_map(|(&pos, node)| match node {
                PowerNode::Cable { spec, last_voltage, .. } if spec.can_shock() && *last_voltage > 0 && self.is_pos_loaded(pos) => Some((pos, *last_voltage)),
                _ => None,
            })
            .collect()
    }

    /// Injects `packet` from source block `from` out through `via_face`.
    /// Returns the number of amps actually consumed (delivered, dissipated, or faulted).
    pub fn inject_packet(&mut self, from: Pos, via_face: Face, packet: Packet, rules: &Rules, events: &mut Vec<PowerEvent>) -> u32 {
        if !rules.power_enabled || packet.voltage == 0 || packet.amps == 0 || !self.is_pos_loaded(from) {
            return 0;
        }
        self.recompute_if_dirty();
        let start = via_face.step(from);
        if !self.is_pos_loaded(start) {
            return 0;
        }

        // Direct adjacency (no cable between source and sink).
        if matches!(
            self.nodes.get(&start),
            Some(PowerNode::Machine(_))
                | Some(PowerNode::Transformer(_))
                | Some(PowerNode::RfConverter(_))
                | Some(PowerNode::BatteryBuffer(_))
                | Some(PowerNode::Generator(_))
                | Some(PowerNode::Consumer(_))
        ) {
            let mut sent = 0;
            for _ in 0..packet.amps {
                if self.deliver_to_sink(start, via_face.opposite(), packet.voltage, packet.voltage, rules, events) {
                    sent += 1;
                } else {
                    break;
                }
            }
            return sent;
        }

        if !matches!(self.nodes.get(&start), Some(PowerNode::Cable { .. })) {
            return 0;
        }

        let mut sent = 0;
        for _ in 0..packet.amps {
            self.recompute_if_dirty();
            let Some(path_target) = self.find_sink_path(start, from, packet.voltage, rules) else {
                break;
            };
            let (path, sink_pos, sink_face) = path_target;
            // A spare packet is a favour: where the cable already carries all it can, it stays home instead of burning it.
            if self.spare_for.is_some() && !self.has_room_for_an_amp(&path) {
                break;
            }

            // Traverse cable path: check overvoltage, over-amps, and accumulate loss.
            let mut total_loss = 0u32;
            let mut faulted = false;
            for &cpos in &path {
                let Some(&PowerNode::Cable { spec, .. }) = self.nodes.get(&cpos) else {
                    faulted = true;
                    break;
                };
                if packet.voltage > spec.max_voltage() {
                    self.burn_cable(cpos, BurnReason::Overvoltage, events);
                    faulted = true;
                    break;
                }
                let next_amps = self.tick_amps.get(&cpos).copied().unwrap_or(0) + 1;
                if next_amps > spec.max_amps() {
                    // Find the weakest overloaded cable along the path (here `cpos` is the first to exceed its cap).
                    self.burn_cable(cpos, BurnReason::OverAmps, events);
                    faulted = true;
                    break;
                }
                self.tick_amps.insert(cpos, next_amps);
                if let Some(PowerNode::Cable { last_voltage, last_amps, .. }) = self.nodes.get_mut(&cpos) {
                    *last_voltage = (*last_voltage).max(packet.voltage);
                    *last_amps = next_amps;
                }
                if rules.power_cable_loss {
                    total_loss = total_loss.saturating_add(spec.loss_per_block());
                }
            }
            if faulted {
                sent += 1;
                continue;
            }

            let delivered_v = packet.voltage.saturating_sub(total_loss);
            if delivered_v == 0 {
                // Packet completely lost to cable resistance.
                sent += 1;
                continue;
            }

            if self.deliver_to_sink(sink_pos, sink_face, delivered_v, packet.voltage, rules, events) {
                sent += 1;
            } else {
                break;
            }
        }
        sent
    }

    /// Whether every cable of `path` can carry one more amp this tick.
    fn has_room_for_an_amp(&self, path: &[Pos]) -> bool {
        path.iter().all(|pos| match self.nodes.get(pos) {
            Some(PowerNode::Cable { spec, .. }) => self.tick_amps.get(pos).copied().unwrap_or(0) < spec.max_amps(),
            _ => false,
        })
    }

    /// Steps all loaded transformers: emits stepped-down (4A low) or stepped-up (1A high) packets.
    pub fn step_transformers(&mut self, rules: &Rules, events: &mut Vec<PowerEvent>) {
        if !rules.power_enabled {
            return;
        }
        self.recompute_if_dirty();
        let transformers: Vec<Pos> = self
            .nodes
            .iter()
            .filter_map(|(&pos, node)| matches!(node, PowerNode::Transformer(_)).then_some(pos))
            .filter(|&pos| self.is_pos_loaded(pos))
            .collect();
        let any_shed = self.nodes.values().any(|n| matches!(n, PowerNode::Consumer(c) if c.shed));

        for pos in transformers {
            let Some(PowerNode::Transformer(t)) = self.nodes.get(&pos).cloned() else {
                continue;
            };
            // A full one hands a packet on to a shed machine as well, but only while a converter that feeds it has
            // nowhere left to send its own: a machine before the transformer comes first.
            let spare = any_shed && t.stored_eu >= t.capacity_eu() && self.converter_idles(pos);
            match t.mode {
                TransformerMode::StepDown => {
                    let low_v = t.pair.low_tier().voltage();
                    let mut budget_amps = (t.stored_eu / low_v).min(4);
                    if budget_amps == 0 {
                        continue;
                    }
                    let mut emitted = 0u32;
                    for face in Face::ALL {
                        if budget_amps == 0 {
                            break;
                        }
                        if !t.emits_on_face(face) {
                            continue;
                        }
                        let used = self.inject_packet(pos, face, Packet::new(low_v, budget_amps), rules, events);
                        budget_amps = budget_amps.saturating_sub(used);
                        emitted += used;
                    }
                    if spare && budget_amps > 0 {
                        let faces = Face::ALL.into_iter().filter(|&f| t.emits_on_face(f));
                        emitted += self.inject_spare(pos, faces, low_v, rules, events);
                    }
                    if emitted > 0 {
                        if let Some(PowerNode::Transformer(t_mut)) = self.nodes.get_mut(&pos) {
                            t_mut.stored_eu = t_mut.stored_eu.saturating_sub(emitted * low_v);
                            t_mut.last_voltage = t_mut.last_voltage.max(low_v);
                            t_mut.last_amps = t_mut.last_amps.saturating_add(emitted);
                        }
                    }
                }
                TransformerMode::StepUp => {
                    let high_v = t.pair.high_tier().voltage();
                    if t.stored_eu < high_v {
                        continue;
                    }
                    let mut used = self.inject_packet(pos, t.hv_face, Packet::new(high_v, 1), rules, events);
                    if spare && used == 0 {
                        used = self.inject_spare(pos, [t.hv_face], high_v, rules, events);
                    }
                    if used > 0 {
                        if let Some(PowerNode::Transformer(t_mut)) = self.nodes.get_mut(&pos) {
                            t_mut.stored_eu = t_mut.stored_eu.saturating_sub(high_v);
                            t_mut.last_voltage = t_mut.last_voltage.max(high_v);
                            t_mut.last_amps = t_mut.last_amps.saturating_add(1);
                        }
                    }
                }
            }
        }
    }

    /// Whether a converter whose packets get to the relay at `pos` found nowhere to send one this tick.
    fn converter_idles(&self, pos: Pos) -> bool {
        self.rf_cache.iter().any(|(converter, reach)| reach.relays.contains_key(&pos) && self.idle_converters.contains(converter))
    }

    /// One packet for a shed machine, out of the first of `faces` that reaches one. The most important machine
    /// first, or a nearer one would take every spare packet.
    fn inject_spare(&mut self, from: Pos, faces: impl IntoIterator<Item = Face> + Clone, voltage: u32, rules: &Rules, events: &mut Vec<PowerEvent>) -> u32 {
        let mut used = 0;
        'sent: for priority in (1..=ConsumerKind::HIGHEST_PRIORITY).rev() {
            self.spare_for = Some(priority);
            for face in faces.clone() {
                used = self.inject_packet(from, face, Packet::new(voltage, 1), rules, events);
                if used > 0 {
                    break 'sent;
                }
            }
        }
        self.spare_for = None;
        used
    }

    /// Steps all loaded RF->LV converters: emits at most 1A of LV (32 V) out of `out_face`.
    pub fn step_rf_converters(&mut self, rules: &Rules, events: &mut Vec<PowerEvent>) {
        if !rules.power_enabled || !rules.power_rf_converter {
            return;
        }
        self.recompute_if_dirty();
        let converters: Vec<Pos> = self
            .nodes
            .iter()
            .filter_map(|(&pos, node)| matches!(node, PowerNode::RfConverter(_)).then_some(pos))
            .filter(|&pos| self.is_pos_loaded(pos))
            .collect();

        let lv = VoltageTier::Lv.voltage();
        self.idle_converters.clear();
        for pos in converters {
            let Some(PowerNode::RfConverter(c)) = self.nodes.get(&pos).cloned() else {
                continue;
            };
            if !c.is_active(rules) || c.stored_eu < lv {
                continue;
            }
            let packet = Packet::new(lv, rf_converter::OUTPUT_AMPS);
            let mut used = self.inject_packet(pos, c.out_face, packet, rules, events);
            if used == 0 && c.stored_eu >= rf_converter::BUFFER_CAPACITY_EU {
                used = self.inject_spare(pos, [c.out_face], lv, rules, events);
                if used == 0 {
                    self.idle_converters.insert(pos);
                }
            }
            if used > 0 {
                if let Some(PowerNode::RfConverter(c_mut)) = self.nodes.get_mut(&pos) {
                    let spent = used * lv;
                    c_mut.stored_eu = c_mut.stored_eu.saturating_sub(spent);
                    c_mut.last_eu_out = c_mut.last_eu_out.saturating_add(spent);
                    c_mut.record_wear(rules);
                }
            }
        }
    }

    pub fn worn_converters(&self, center: Pos, radius: i32, rules: &Rules) -> Vec<Pos> {
        if !(rules.power_enabled && rules.power_rf_converter && rules.power_rf_wear) {
            return Vec::new();
        }
        self.nodes
            .iter()
            .filter(|(pos, _)| (pos[0] - center[0]).abs() <= radius && (pos[2] - center[2]).abs() <= radius && self.is_pos_loaded(**pos))
            .filter_map(|(&pos, node)| matches!(node, PowerNode::RfConverter(c) if c.is_worn_out()).then_some(pos))
            .collect()
    }

    pub(crate) fn service_converter(&mut self, pos: Pos) -> Result<(), super::Reason> {
        let Some(PowerNode::RfConverter(c)) = self.nodes.get_mut(&pos) else {
            return Err(super::Reason::Refused("no converter to repair".into()));
        };
        c.repair();
        Ok(())
    }

    pub fn loaded_rf_converters(&self) -> Vec<(Pos, Face)> {
        self.nodes
            .iter()
            .filter_map(|(&pos, node)| match node {
                PowerNode::RfConverter(c) if self.is_pos_loaded(pos) => Some((pos, c.out_face)),
                _ => None,
            })
            .collect()
    }

    /// `/foundry debug power`: the loaded converters' readouts, as Jade and the multimeter say them.
    pub fn converter_readouts(&self, rules: &Rules) -> Vec<super::Line> {
        self.loaded_rf_converters().into_iter().filter_map(|(pos, _)| super::jade_view::converter_line(self, pos, rules)).collect()
    }

    pub fn loaded_generators(&self) -> Vec<(Pos, GeneratorKind, Face)> {
        self.nodes
            .iter()
            .filter_map(|(&pos, node)| match node {
                PowerNode::Generator(g) if self.is_pos_loaded(pos) => Some((pos, g.kind, g.out_face)),
                _ => None,
            })
            .collect()
    }

    pub fn loaded_furnaces(&self) -> Vec<Pos> {
        self.nodes
            .iter()
            .filter_map(|(&pos, node)| match node {
                PowerNode::Consumer(c) if c.kind == ConsumerKind::ElectricFurnace && self.is_pos_loaded(pos) => Some(pos),
                _ => None,
            })
            .collect()
    }

    pub fn step_generators<F>(&mut self, sky_env: F, rules: &Rules, events: &mut Vec<PowerEvent>)
    where
        F: Fn(Pos) -> (bool, bool),
    {
        if !rules.power_enabled {
            return;
        }
        self.recompute_if_dirty();
        let gens: Vec<Pos> = self
            .nodes
            .iter()
            .filter_map(|(&pos, node)| matches!(node, PowerNode::Generator(_)).then_some(pos))
            .filter(|&pos| self.is_pos_loaded(pos))
            .collect();

        for pos in gens {
            let (sky_lit, raining) = match self.nodes.get(&pos) {
                Some(PowerNode::Generator(g)) if g.kind == GeneratorKind::SolarPanelUlv => sky_env(pos),
                _ => (false, false),
            };
            let Some((kind, out_face, v, can_emit)) = (match self.nodes.get_mut(&pos) {
                Some(PowerNode::Generator(g)) => {
                    g.produce_tick(sky_lit, raining);
                    let v = g.kind.voltage();
                    Some((g.kind, g.out_face, v, g.stored_eu >= v))
                }
                _ => None,
            }) else {
                continue;
            };
            if !can_emit {
                continue;
            }
            let used = if kind == GeneratorKind::SolarPanelUlv {
                let mut sent = 0;
                for face in Face::ALL {
                    if face == Face::Up {
                        continue;
                    }
                    sent = self.inject_packet(pos, face, Packet::new(v, 1), rules, events);
                    if sent > 0 {
                        break;
                    }
                }
                sent
            } else {
                self.inject_packet(pos, out_face, Packet::new(v, kind.max_amps()), rules, events)
            };
            if used > 0 {
                if let Some(PowerNode::Generator(g)) = self.nodes.get_mut(&pos) {
                    let spent = used * v;
                    g.stored_eu = g.stored_eu.saturating_sub(spent);
                    g.last_eu_out = g.last_eu_out.saturating_add(spent);
                    g.last_voltage = g.last_voltage.max(v);
                    g.last_amps = g.last_amps.saturating_add(used);
                }
            }
        }
    }

    pub fn step_consumers(&mut self, rules: &Rules) -> Vec<(Pos, bool)> {
        let mut light_changes = Vec::new();
        let shed_set = if rules.power_enabled && rules.power_brownout { self.compute_brownout_shed(rules) } else { BTreeSet::new() };
        let (loaded, dark, still) = (&self.loaded_chunks, &self.dark_chunks, &self.still_chunks);
        for (&pos, node) in &mut self.nodes {
            let chunk = chunk_of(pos);
            if !loaded.contains(&chunk) || dark.contains(&chunk) || still.contains(&chunk) {
                continue;
            }
            let PowerNode::Consumer(c) = node else { continue };
            c.shed = shed_set.contains(&pos);
            if !rules.power_enabled || c.shed {
                let was = c.powered;
                c.powered = false;
                c.working = false;
                if c.kind.is_lamp() && was {
                    light_changes.push((pos, false));
                }
                if c.shed {
                    c.track_dryness();
                }
                continue;
            }
            match c.kind {
                ConsumerKind::ElectricLight | ConsumerKind::SunLamp => {
                    let was = c.powered;
                    let now = c.tick_consume(true);
                    if now != was {
                        light_changes.push((pos, now));
                    }
                }
                ConsumerKind::ElectricFreezer
                | ConsumerKind::ElectricWorkshop
                | ConsumerKind::RadioTelegraph
                | ConsumerKind::SentryTurret
                | ConsumerKind::HeavyAutocannon
                | ConsumerKind::LongshotTurret
                | ConsumerKind::TradeBeacon => {
                    c.tick_consume(true);
                }
                ConsumerKind::HydroponicBasin => {
                    c.tick_consume(true);
                    c.track_dryness();
                }
                ConsumerKind::ElectricFurnace => {
                    c.powered = c.stored_eu >= c.kind.draw_eu_per_tick();
                }
            }
        }
        light_changes
    }

    /// A power storm over the chunks for which `hit` holds: they leave the grid, every consumer there stops and
    /// its lamp goes dark; stored EU is kept. The other chunks go on, and those [`Self::hold`] halted stay as they are.
    pub fn outage(&mut self, hit: impl Fn([i32; 2]) -> bool) -> Vec<(Pos, bool)> {
        let dark: BTreeSet<[i32; 2]> = self.loaded_chunks.iter().copied().filter(|c| !self.still_chunks.contains(c) && hit(*c)).collect();
        if dark != self.dark_chunks {
            self.dark_chunks = dark;
            self.dirty = true;
        }
        let mut light_changes = Vec::new();
        if self.dark_chunks.is_empty() {
            return light_changes;
        }
        for (&pos, node) in &mut self.nodes {
            if !self.dark_chunks.contains(&chunk_of(pos)) {
                continue;
            }
            let PowerNode::Consumer(c) = node else { continue };
            if c.kind.is_lamp() && c.powered {
                light_changes.push((pos, false));
            }
            c.powered = false;
            c.working = false;
            c.track_dryness();
        }
        light_changes
    }

    /// `power_enabled` is off: every loaded consumer stops, and the lamps to darken are named once.
    pub fn shut_off(&mut self) -> Vec<(Pos, bool)> {
        let mut light_changes = Vec::new();
        for (&pos, node) in &mut self.nodes {
            let PowerNode::Consumer(c) = node else { continue };
            if !c.powered || !self.loaded_chunks.contains(&chunk_of(pos)) {
                continue;
            }
            c.powered = false;
            c.working = false;
            if c.kind.is_lamp() {
                light_changes.push((pos, false));
            }
        }
        light_changes
    }

    /// Halts the machines in the chunks `still` names, as they are: no fuel burns, no battery drains, no lamp goes out.
    pub fn hold(&mut self, still: impl Fn([i32; 2]) -> bool) {
        let chunks: BTreeSet<[i32; 2]> = self.loaded_chunks.iter().copied().filter(|c| still(*c)).collect();
        if chunks != self.still_chunks {
            self.still_chunks = chunks;
            self.dirty = true;
        }
    }

    /// The sinks a `voltage` packet out of `face` of `from` gets to, each with the face it comes in by: the one
    /// touching it, or those on the cables there before their voltage limit or loss ends the packet.
    fn sinks_of(&self, from: Pos, face: Face, voltage: u32, rules: &Rules) -> Vec<(Pos, Face)> {
        let start = face.step(from);
        if !self.is_pos_loaded(start) {
            return Vec::new();
        }
        // The loss a cable adds, if the packet may enter it at all.
        let cable = |p: Pos| match self.nodes.get(&p) {
            Some(PowerNode::Cable { spec, .. }) => Some((voltage <= spec.max_voltage()).then(|| if rules.power_cable_loss { spec.loss_per_block() } else { 0 })),
            _ => None,
        };
        let first = match cable(start) {
            None => return vec![(start, face.opposite())],
            Some(None) => return Vec::new(),
            Some(Some(loss)) => loss,
        };
        let mut sinks = Vec::new();
        let mut seen = BTreeSet::from([start]);
        let mut queue = VecDeque::from([(start, first)]);
        while let Some((cur, lost)) = queue.pop_front() {
            if lost >= voltage {
                continue;
            }
            for face in Face::ALL {
                let nb = face.step(cur);
                if nb == from || !self.is_pos_loaded(nb) {
                    continue;
                }
                match cable(nb) {
                    Some(Some(more)) => {
                        if seen.insert(nb) {
                            queue.push_back((nb, lost.saturating_add(more)));
                        }
                    }
                    Some(None) => {}
                    None => sinks.push((nb, face.opposite())),
                }
            }
        }
        sinks
    }

    /// What of a relay's own state says whether and how it passes power on.
    fn relay_state(&self, pos: Pos) -> bool {
        match self.nodes.get(&pos) {
            Some(PowerNode::Transformer(t)) => t.mode == TransformerMode::StepUp,
            Some(PowerNode::BatteryBuffer(b)) => b.slots.iter().flatten().any(|bat| bat.tier == b.tier && bat.is_rechargeable()),
            _ => false,
        }
    }

    /// Follows the LV packets of the converter at `pos` to the consumers, on through every transformer and
    /// battery buffer that takes them in and sends its own on.
    pub(super) fn rf_search(&self, pos: Pos, rules: &Rules) -> RfReach {
        let mut found = RfReach { cable_loss: rules.power_cable_loss, ..RfReach::default() };
        let Some(PowerNode::RfConverter(c)) = self.nodes.get(&pos) else { return found };
        let mut sent = vec![(pos, c.out_face, VoltageTier::Lv.voltage())];
        let mut passed = BTreeSet::new();
        while let Some((from, face, voltage)) = sent.pop() {
            for (sink, side) in self.sinks_of(from, face, voltage, rules) {
                match self.nodes.get(&sink) {
                    Some(PowerNode::Consumer(_)) => {
                        found.consumers.insert(sink);
                    }
                    Some(PowerNode::Transformer(t)) => {
                        found.relays.insert(sink, self.relay_state(sink));
                        if t.accepts_on_face(side) && voltage <= t.max_voltage_on_face(side) && passed.insert(sink) {
                            let out = match t.mode {
                                TransformerMode::StepDown => t.pair.low_tier(),
                                TransformerMode::StepUp => t.pair.high_tier(),
                            };
                            sent.extend(Face::ALL.into_iter().filter(|&f| t.emits_on_face(f)).map(|f| (sink, f, out.voltage())));
                        }
                    }
                    Some(PowerNode::BatteryBuffer(b)) => {
                        let charges = self.relay_state(sink);
                        found.relays.insert(sink, charges);
                        if charges && b.accepts_on_face(side) && voltage == b.max_voltage() && passed.insert(sink) {
                            sent.push((sink, b.out_face, b.max_voltage()));
                        }
                    }
                    _ => {}
                }
            }
        }
        found
    }

    /// The consumers a packet of the converter at `pos` gets to, searched again only when the grid has changed.
    fn rf_reach(&mut self, pos: Pos, rules: &Rules) -> &BTreeSet<Pos> {
        let fresh = self
            .rf_cache
            .get(&pos)
            .is_some_and(|r| r.cable_loss == rules.power_cable_loss && r.relays.iter().all(|(&p, &state)| self.relay_state(p) == state));
        if !fresh {
            #[cfg(test)]
            {
                self.rf_searches += 1;
            }
            let found = self.rf_search(pos, rules);
            self.rf_cache.insert(pos, found);
        }
        &self.rf_cache[&pos].consumers
    }

    fn compute_brownout_shed(&mut self, rules: &Rules) -> BTreeSet<Pos> {
        self.recompute_if_dirty();
        let mut shed = BTreeSet::new();
        let mut visited = BTreeSet::new();
        let loaded_nodes: Vec<Pos> = self
            .nodes
            .iter()
            .filter_map(|(&pos, node)| (!matches!(node, PowerNode::BurntCable | PowerNode::NetworkCable) && self.is_pos_loaded(pos)).then_some(pos))
            .collect();

        for start in loaded_nodes {
            if !visited.insert(start) {
                continue;
            }
            let mut queue = VecDeque::new();
            queue.push_back(start);
            let mut has_source = false;
            let mut supply_eu: u32 = 0;
            let mut converted: u64 = 0;
            let mut ready_eu: u32 = 0;
            let mut fed_by_rf = false;
            let mut converters: Vec<Pos> = Vec::new();
            let mut consumers: Vec<(Pos, ConsumerKind, u32)> = Vec::new();

            while let Some(cur) = queue.pop_front() {
                match self.nodes.get(&cur) {
                    Some(PowerNode::Generator(g)) => {
                        has_source = true;
                        supply_eu = supply_eu.saturating_add(g.last_supply_eu);
                    }
                    Some(PowerNode::RfConverter(c)) => {
                        has_source = true;
                        if c.is_active(rules) {
                            fed_by_rf = true;
                            converters.push(cur);
                            converted += c.supply_scaled(rules);
                            let lv = VoltageTier::Lv.voltage();
                            ready_eu = ready_eu.saturating_add(c.last_eu_out.max(if c.stored_eu >= lv { lv } else { 0 }));
                        }
                    }
                    Some(PowerNode::BatteryBuffer(b)) => {
                        has_source = true;
                        supply_eu = supply_eu.saturating_add((b.max_amps_out() + b.output_amps_this_tick()).saturating_mul(b.max_voltage()));
                    }
                    Some(PowerNode::Consumer(c)) => consumers.push((cur, c.kind, c.draw_eu())),
                    _ => {}
                }
                for face in Face::ALL {
                    let nb = face.step(cur);
                    if self.is_pos_loaded(nb)
                        && self.nodes.get(&nb).is_some_and(|n| !matches!(n, PowerNode::BurntCable | PowerNode::NetworkCable))
                        && visited.insert(nb)
                    {
                        queue.push_back(nb);
                    }
                }
            }

            let only_rf = supply_eu == 0;
            supply_eu = supply_eu.saturating_add(if only_rf { (converted / u64::from(SCALED_DENOM)) as u32 } else { ready_eu });
            let mut demand_eu: u32 = consumers.iter().map(|(_, _, d)| *d).sum();
            // A machine that no packet of a converter gets to cannot be fed: it neither waits for power nor keeps
            // others off. Only a shortage makes that matter.
            if fed_by_rf && only_rf && demand_eu > supply_eu {
                let mut reach = BTreeSet::new();
                for &converter in &converters {
                    reach.extend(self.rf_reach(converter, rules).iter().copied());
                }
                consumers.retain(|(pos, ..)| reach.contains(pos));
                demand_eu = consumers.iter().map(|(_, _, d)| *d).sum();
            }
            let mut one_is_low = false;
            let mut still_shed: Vec<Pos> = Vec::new();
            let mut held_priority = 0;
            for &(pos, ..) in &consumers {
                let Some(PowerNode::Consumer(c)) = self.nodes.get(&pos) else { continue };
                if c.shed && c.stored_eu < c.capacity_eu() / 4 * 3 {
                    still_shed.push(pos);
                    held_priority = held_priority.max(c.kind.keep_priority());
                } else {
                    one_is_low |= c.stored_eu < c.draw_eu() * rf_converter::LOW_CHARGE_TICKS;
                }
            }
            if !has_source || demand_eu <= supply_eu {
                continue;
            }
            // What a converter's source gives is only an estimate, so the machines' own charge decides: a machine is
            // shed when one runs low, and comes back once spare packets have charged it again. Nothing less important
            // runs meanwhile, or it could take every packet. A generator or battery has no spare packets: with one of
            // them on the grid, what a converter has ready counts and priority alone decides, as without a converter.
            if fed_by_rf && only_rf {
                shed.extend(consumers.iter().filter(|(_, kind, _)| kind.keep_priority() < held_priority).map(|&(pos, ..)| pos));
                shed.extend(still_shed);
                if !one_is_low {
                    continue;
                }
            }
            consumers.sort_by_key(|&(pos, kind, _)| (kind.keep_priority(), pos));
            let mut remaining = demand_eu;
            for (pos, _kind, draw) in consumers {
                if remaining <= supply_eu {
                    break;
                }
                shed.insert(pos);
                remaining = remaining.saturating_sub(draw);
            }
        }
        shed
    }

    pub fn colony_summary(&self, center: Pos, radius: i32, rules: &Rules) -> PowerSummary {
        let mut s = PowerSummary::default();
        let mut converted: u64 = 0;
        let in_range = |pos: Pos| (pos[0] - center[0]).abs() <= radius && (pos[2] - center[2]).abs() <= radius;
        for (&pos, node) in &self.nodes {
            if !in_range(pos) {
                continue;
            }
            match node {
                PowerNode::Generator(g) => {
                    if self.is_pos_loaded(pos) {
                        s.generation_eu = s.generation_eu.saturating_add(g.last_supply_eu);
                        let made = &mut s.tiers[g.kind.tier() as usize][0];
                        *made = made.saturating_add(g.last_supply_eu);
                    }
                    s.stored_eu = s.stored_eu.saturating_add(u64::from(g.stored_eu));
                    s.capacity_eu = s.capacity_eu.saturating_add(u64::from(g.capacity_eu()));
                }
                PowerNode::RfConverter(c) => {
                    if self.is_pos_loaded(pos) && rules.power_rf_converter && c.is_active(rules) {
                        converted += c.sustained_scaled(rules);
                        s.external_rf_in = s.external_rf_in.saturating_add(c.last_rf_in);
                    }
                    s.stored_eu = s.stored_eu.saturating_add(u64::from(c.stored_eu));
                    s.capacity_eu = s.capacity_eu.saturating_add(u64::from(c.capacity_eu()));
                }
                PowerNode::BatteryBuffer(b) => {
                    let stored = b.total_stored_eu();
                    let capacity = b.total_capacity_eu(rules);
                    s.stored_eu = s.stored_eu.saturating_add(stored);
                    s.capacity_eu = s.capacity_eu.saturating_add(capacity);
                    s.battery_stored_eu = s.battery_stored_eu.saturating_add(stored);
                    s.battery_capacity_eu = s.battery_capacity_eu.saturating_add(capacity);
                    if self.is_pos_loaded(pos) {
                        s.loaded_battery_eu = s.loaded_battery_eu.saturating_add(b.dispatchable_eu());
                    }
                }
                PowerNode::Transformer(t) => {
                    s.stored_eu = s.stored_eu.saturating_add(u64::from(t.stored_eu));
                    s.capacity_eu = s.capacity_eu.saturating_add(u64::from(t.capacity_eu()));
                }
                PowerNode::Consumer(c) => {
                    if self.is_pos_loaded(pos) {
                        s.demand_eu = s.demand_eu.saturating_add(c.draw_eu());
                        s.powered += u32::from(c.powered);
                        let used = &mut s.tiers[c.kind.max_tier() as usize][1];
                        *used = used.saturating_add(c.draw_eu());
                        if c.shed {
                            s.brownout = true;
                            s.shed_count = s.shed_count.saturating_add(1);
                            if c.kind.is_lamp() {
                                s.lights_shed = true;
                            } else if c.kind == ConsumerKind::ElectricFreezer {
                                s.freezer_shed = true;
                            }
                        }
                    }
                    s.stored_eu = s.stored_eu.saturating_add(u64::from(c.stored_eu));
                    s.capacity_eu = s.capacity_eu.saturating_add(u64::from(c.capacity_eu()));
                }
                PowerNode::BurntCable => {
                    s.burnt_cables = s.burnt_cables.saturating_add(1);
                }
                PowerNode::Cable { .. } | PowerNode::Machine(_) | PowerNode::NetworkCable => {}
            }
        }
        let external = (converted / u64::from(SCALED_DENOM)) as u32;
        s.external_eu = external;
        s.generation_eu = s.generation_eu.saturating_add(external);
        let made = &mut s.tiers[VoltageTier::Lv as usize][0];
        *made = made.saturating_add(external);
        for rec in &self.repairs {
            if !in_range(rec.pos) || rec.block_id == CABLE_BLOCK {
                continue;
            }
            match rec.kind {
                PowerRepairKind::ExplodedMachine => s.broken_machines = s.broken_machines.saturating_add(1),
                PowerRepairKind::CutCable => s.burnt_cables = s.burnt_cables.saturating_add(1),
                PowerRepairKind::BurntCable => {}
            }
        }
        if s.demand_eu > s.generation_eu && s.demand_eu > 0 {
            s.brownout = true;
        }
        s
    }

    /// Whether the machine at `pos` runs on the grid now.
    pub fn is_powered(&self, pos: Pos) -> bool {
        matches!(self.node(pos), Some(PowerNode::Consumer(c)) if c.powered) && self.is_pos_loaded(pos)
    }

    pub fn powered_consumers(&self, kind: ConsumerKind) -> Vec<Pos> {
        self.nodes
            .iter()
            .filter_map(|(&pos, node)| match node {
                PowerNode::Consumer(c) if c.kind == kind && c.powered && self.is_pos_loaded(pos) => Some(pos),
                _ => None,
            })
            .collect()
    }

    /// A standalone light or freezer uses an adjacent battery buffer as its battery dock.
    fn remote_battery_dock(&self, at: Pos, buffer: &BatteryBufferState) -> bool {
        let consumer = buffer.out_face.step(at);
        self.is_pos_loaded(consumer)
            && matches!(self.node(consumer), Some(PowerNode::Consumer(c))
                if matches!(c.kind, ConsumerKind::ElectricLight | ConsumerKind::ElectricFreezer)
                    && c.max_voltage() == buffer.max_voltage())
            && Face::ALL.into_iter().all(|face| {
                [at, consumer].into_iter().all(|pos| {
                    let neighbor = face.step(pos);
                    neighbor == at || neighbor == consumer
                        || matches!(self.node(neighbor), None | Some(PowerNode::BurntCable | PowerNode::NetworkCable))
                })
            })
    }

    pub(crate) fn battery_swap_candidates(&self, center: Pos, radius: i32) -> Vec<super::jobs::BatterySwap> {
        let mut sources = Vec::new();
        let mut targets = Vec::new();
        for (&pos, node) in &self.nodes {
            let PowerNode::BatteryBuffer(buffer) = node else { continue };
            if !self.is_pos_loaded(pos)
                || (i64::from(pos[0]) - i64::from(center[0])).abs() > i64::from(radius)
                || (i64::from(pos[2]) - i64::from(center[2])).abs() > i64::from(radius)
            {
                continue;
            }
            let remote = self.remote_battery_dock(pos, buffer);
            for (slot, battery) in buffer.slots.iter().enumerate() {
                if self.battery_slot_reserved(pos, slot) {
                    continue;
                }
                let Some(battery) = battery else { continue };
                if battery.tier != buffer.tier {
                    continue;
                }
                let voltage = u64::from(buffer.max_voltage());
                if remote && battery.stored_eu < voltage {
                    targets.push((pos, slot, buffer.tier));
                } else if !remote && battery.stored_eu >= voltage {
                    sources.push((pos, slot, buffer.tier));
                }
            }
        }
        targets
            .into_iter()
            .flat_map(|(target, target_slot, tier)| {
                sources.iter().copied().filter(move |&(_, _, source_tier)| source_tier == tier)
                    .map(move |(source, source_slot, _)| super::jobs::BatterySwap { source, source_slot, target, target_slot, tier })
            })
            .collect()
    }

    pub(crate) fn battery_slot_reserved(&self, pos: Pos, slot: usize) -> bool {
        self.battery_shipments.values().any(|shipment| {
            let swap = shipment.swap;
            (swap.source == pos && swap.source_slot == slot) || (!shipment.returning && swap.target == pos && swap.target_slot == slot)
        })
    }

    fn battery_swap_slots(&self, swap: &super::jobs::BatterySwap) -> Result<(&BatteryBufferState, &BatteryBufferState), super::Reason> {
        if !self.is_pos_loaded(swap.source) || !self.is_pos_loaded(swap.target) {
            return Err(super::Reason::Unloaded);
        }
        let valid = |pos, slot, remote| match self.node(pos) {
            Some(PowerNode::BatteryBuffer(buffer))
                if buffer.tier == swap.tier && slot < buffer.slot_count() && self.remote_battery_dock(pos, buffer) == remote => Some(buffer),
            _ => None,
        };
        let refused = || super::Reason::Refused("battery swap unavailable".into());
        Ok((valid(swap.source, swap.source_slot, false).ok_or_else(refused)?, valid(swap.target, swap.target_slot, true).ok_or_else(refused)?))
    }

    pub(crate) fn battery_swap_pickup(&mut self, courier: u128, swap: &super::jobs::BatterySwap) -> Result<(), super::Reason> {
        let refused = || super::Reason::Refused("battery swap unavailable".into());
        if self.battery_shipments.contains_key(&courier)
            || self.battery_slot_reserved(swap.source, swap.source_slot)
            || self.battery_slot_reserved(swap.target, swap.target_slot)
        {
            return Err(refused());
        }
        let (source, target) = self.battery_swap_slots(swap)?;
        let voltage = u64::from(swap.tier.voltage());
        let battery = source.slots[swap.source_slot].filter(|b| b.tier == swap.tier && b.stored_eu >= voltage).ok_or_else(refused)?;
        if !target.slots[swap.target_slot].is_some_and(|b| b.tier == swap.tier && b.stored_eu < voltage) {
            return Err(refused());
        }
        if let Some(PowerNode::BatteryBuffer(source)) = self.nodes.get_mut(&swap.source) {
            source.slots[swap.source_slot] = None;
        }
        self.battery_shipments.insert(courier, BatteryShipment { swap: *swap, battery, returning: false });
        Ok(())
    }

    pub(crate) fn battery_swap(&mut self, courier: u128, swap: &super::jobs::BatterySwap) -> Result<(), super::Reason> {
        let refused = || super::Reason::Refused("battery swap unavailable".into());
        let shipment = self.battery_shipments.get(&courier).copied().filter(|shipment| shipment.swap == *swap && !shipment.returning).ok_or_else(refused)?;
        let (source, target) = self.battery_swap_slots(swap)?;
        if source.slots[swap.source_slot].is_some() {
            return Err(refused());
        }
        let voltage = u64::from(swap.tier.voltage());
        let depleted = target.slots[swap.target_slot].filter(|b| b.tier == swap.tier && b.stored_eu < voltage).ok_or_else(refused)?;
        if let Some(PowerNode::BatteryBuffer(target)) = self.nodes.get_mut(&swap.target) {
            target.slots[swap.target_slot] = Some(shipment.battery);
        }
        self.battery_shipments.insert(courier, BatteryShipment { battery: depleted, returning: true, ..shipment });
        Ok(())
    }

    pub(crate) fn battery_swap_return(&mut self, courier: u128, swap: &super::jobs::BatterySwap) -> Result<(), super::Reason> {
        let refused = || super::Reason::Refused("battery swap unavailable".into());
        if !self.is_pos_loaded(swap.source) {
            return Err(super::Reason::Unloaded);
        }
        let shipment = self.battery_shipments.get(&courier).copied()
            .filter(|shipment| shipment.swap == *swap && shipment.returning).ok_or_else(refused)?;
        let Some(PowerNode::BatteryBuffer(source)) = self.nodes.get_mut(&swap.source) else { return Err(refused()) };
        if source.tier != swap.tier {
            return Err(refused());
        }
        let Some(vacant @ None) = source.slots.get_mut(swap.source_slot) else { return Err(refused()) };
        *vacant = Some(shipment.battery);
        self.battery_shipments.remove(&courier);
        Ok(())
    }

    pub(crate) fn has_battery_shipments(&self) -> bool {
        !self.battery_shipments.is_empty()
    }

    /// Put orphaned shipments back into their source, or propose a drop if that slot was lost.
    /// A drop remains in escrow until the caller confirms it spawned.
    pub(crate) fn recover_battery_swaps(&mut self, active: &[(u128, super::jobs::BatterySwap)], dirty: &mut bool) -> Vec<(u128, Pos, super::battery::BatteryItem)> {
        let mut drops = Vec::new();
        for (&courier, shipment) in &self.battery_shipments {
            let swap = shipment.swap;
            if active.contains(&(courier, swap)) || !self.loaded_chunks.contains(&chunk_of(swap.source)) {
                continue;
            }
            let slot = match self.nodes.get_mut(&swap.source) {
                Some(PowerNode::BatteryBuffer(source)) if source.tier == swap.tier => source.slots.get_mut(swap.source_slot),
                _ => None,
            };
            if let Some(vacant @ None) = slot {
                *vacant = Some(shipment.battery);
                *dirty = true;
            } else {
                drops.push((courier, swap.source, shipment.battery));
            }
        }
        self.battery_shipments.retain(|courier, shipment| {
            let swap = shipment.swap;
            active.contains(&(*courier, swap))
                || !self.loaded_chunks.contains(&chunk_of(swap.source))
                || drops.iter().any(|(try_drop, _, _)| try_drop == courier)
        });
        drops
    }

    pub(crate) fn confirm_battery_recovery_drop(&mut self, courier: u128) {
        self.battery_shipments.remove(&courier);
    }

    /// Every battery buffer as `(pos, comparator signal, chunk loaded)`.
    pub fn buffer_signals(&self, rules: &Rules) -> Vec<(Pos, u8, bool)> {
        self.nodes
            .iter()
            .filter_map(|(&pos, node)| match node {
                PowerNode::BatteryBuffer(b) => Some((pos, b.comparator_signal(rules), self.is_pos_loaded(pos))),
                _ => None,
            })
            .collect()
    }

    /// Steps all loaded battery buffers: emits up to 1 A per charged battery out of `out_face`.
    pub fn step_battery_buffers(&mut self, rules: &Rules, events: &mut Vec<PowerEvent>) {
        if !rules.power_enabled {
            return;
        }
        self.recompute_if_dirty();
        let buffers: Vec<Pos> = self
            .nodes
            .iter()
            .filter_map(|(&pos, node)| matches!(node, PowerNode::BatteryBuffer(_)).then_some(pos))
            .filter(|&pos| self.is_pos_loaded(pos))
            .collect();

        for pos in buffers {
            let Some((v, amps, out_face)) = (match self.nodes.get(&pos) {
                Some(PowerNode::BatteryBuffer(b)) => Some((b.max_voltage(), b.max_amps_out(), b.out_face)),
                _ => None,
            }) else {
                continue;
            };
            if amps == 0 {
                continue;
            }
            let used = self.inject_packet(pos, out_face, Packet::new(v, amps), rules, events);
            if used > 0 {
                if let Some(PowerNode::BatteryBuffer(b)) = self.nodes.get_mut(&pos) {
                    for _ in 0..used {
                        b.drain_one_packet();
                    }
                }
            }
        }
    }

    /// Drains batteries scattered by overvoltage explosions for `engine::battery` to spawn.
    pub fn take_scattered_batteries(&mut self) -> Vec<(Pos, Vec<super::battery::BatteryItem>)> {
        std::mem::take(&mut self.scattered_batteries)
    }

    /// Total stored EU and total capacity EU across all battery buffers, for the Power tab.
    pub fn buffer_summary(&self, rules: &Rules) -> (u64, u64) {
        self.nodes.values().fold((0u64, 0u64), |(stored, cap), node| match node {
            PowerNode::BatteryBuffer(b) => (stored.saturating_add(b.total_stored_eu()), cap.saturating_add(b.total_capacity_eu(rules))),
            _ => (stored, cap),
        })
    }

    fn burn_cable(&mut self, pos: Pos, reason: BurnReason, events: &mut Vec<PowerEvent>) {
        if let Some((block_id, props)) = self.nodes.get(&pos).and_then(PowerNode::block_id_and_props) {
            self.record_repair(PowerRepairRecord { pos, block_id, props, kind: PowerRepairKind::BurntCable });
        }
        self.nodes.insert(pos, PowerNode::BurntCable);
        self.dirty = true;
        events.push(PowerEvent::CableBurned { pos, reason });
    }

    fn record_exploded(&mut self, pos: Pos) {
        if let Some((block_id, props)) = self.nodes.get(&pos).and_then(PowerNode::block_id_and_props) {
            self.record_repair(PowerRepairRecord { pos, block_id, props, kind: PowerRepairKind::ExplodedMachine });
        }
    }

    /// BFS from `start_cable` through loaded cables to the nearest sink that can accept a packet
    /// right now (not `source_pos`). Returns `(cable_path, sink_pos, sink_face)`.
    fn find_sink_path(&self, start_cable: Pos, source_pos: Pos, voltage: u32, rules: &Rules) -> Option<(Vec<Pos>, Pos, Face)> {
        if !matches!(self.nodes.get(&start_cable), Some(PowerNode::Cable { .. })) || !self.is_pos_loaded(start_cable) {
            return None;
        }
        let mut parent: BTreeMap<Pos, Option<Pos>> = BTreeMap::new();
        let mut queue = VecDeque::new();
        parent.insert(start_cable, None);
        queue.push_back(start_cable);

        while let Some(cur) = queue.pop_front() {
            for face in Face::ALL {
                let nb = face.step(cur);
                if nb == source_pos || !self.is_pos_loaded(nb) {
                    continue;
                }
                match self.nodes.get(&nb) {
                    Some(PowerNode::Cable { .. }) => {
                        if !parent.contains_key(&nb) {
                            parent.insert(nb, Some(cur));
                            queue.push_back(nb);
                        }
                    }
                    Some(PowerNode::Machine(_))
                    | Some(PowerNode::Transformer(_))
                    | Some(PowerNode::RfConverter(_))
                    | Some(PowerNode::BatteryBuffer(_))
                    | Some(PowerNode::Generator(_))
                    | Some(PowerNode::Consumer(_)) => {
                        let sink_face = face.opposite();
                        if self.sink_can_accept(nb, sink_face, voltage, rules) {
                            let mut path = Vec::new();
                            let mut step = Some(cur);
                            while let Some(p) = step {
                                path.push(p);
                                step = parent.get(&p).copied().flatten();
                            }
                            path.reverse();
                            return Some((path, nb, sink_face));
                        }
                    }
                    _ => {}
                }
            }
        }
        None
    }

    fn sink_can_accept(&self, pos: Pos, face: Face, voltage: u32, rules: &Rules) -> bool {
        let used = self.sink_amps.get(&pos).copied().unwrap_or(0);
        match self.nodes.get(&pos) {
            Some(PowerNode::Machine(m)) => used < m.max_amps && m.stored_eu < m.capacity_eu,
            Some(PowerNode::Transformer(t)) => {
                if !t.accepts_on_face(face) || t.stored_eu >= t.capacity_eu() {
                    return false;
                }
                let max_in = match t.mode {
                    TransformerMode::StepDown => 1,
                    TransformerMode::StepUp => 4,
                };
                used < max_in
            }
            Some(PowerNode::RfConverter(c)) => face == c.out_face && voltage > VoltageTier::Lv.voltage(),
            Some(PowerNode::BatteryBuffer(b)) => b.accepts_on_face(face) && (voltage > b.max_voltage() || (voltage == b.max_voltage() && b.max_amps_in(rules) > 0)),
            Some(PowerNode::Generator(g)) => g.emits_on_face(face) && voltage > g.max_voltage(),
            Some(PowerNode::Consumer(c)) => {
                used < c.max_amps() && (voltage > c.max_voltage() || ((!c.shed || self.spare_for == Some(c.kind.keep_priority())) && c.capacity_eu().saturating_sub(c.stored_eu) >= voltage))
            }
            _ => false,
        }
    }

    fn deliver_to_sink(&mut self, pos: Pos, face: Face, voltage: u32, nominal_voltage: u32, rules: &Rules, events: &mut Vec<PowerEvent>) -> bool {
        if !self.sink_can_accept(pos, face, nominal_voltage, rules) {
            return false;
        }
        match self.nodes.get_mut(&pos) {
            Some(PowerNode::Machine(m)) => match m.accept_packet(voltage) {
                Ok(accepted) if accepted > 0 => {
                    *self.sink_amps.entry(pos).or_default() += 1;
                    true
                }
                Ok(_) => false,
                Err(OvervoltageError { received_v, max_v }) => {
                    self.nodes.remove(&pos);
                    self.dirty = true;
                    events.push(PowerEvent::Overvoltage { pos, received_v, max_v, explodes: rules.power_overvolt_explodes });
                    true
                }
            },
            Some(PowerNode::Transformer(t)) => {
                let max_v = t.max_voltage_on_face(face);
                if voltage > max_v {
                    self.record_exploded(pos);
                    self.nodes.remove(&pos);
                    self.dirty = true;
                    events.push(PowerEvent::Overvoltage { pos, received_v: voltage, max_v, explodes: rules.power_overvolt_explodes });
                    return true;
                }
                let space = t.capacity_eu().saturating_sub(t.stored_eu);
                if space == 0 {
                    return false;
                }
                t.stored_eu += voltage.min(space);
                t.last_voltage = t.last_voltage.max(voltage);
                t.last_amps = t.last_amps.saturating_add(1);
                *self.sink_amps.entry(pos).or_default() += 1;
                true
            }
            Some(PowerNode::RfConverter(_)) => {
                let max_v = VoltageTier::Lv.voltage();
                if voltage > max_v {
                    self.record_exploded(pos);
                    self.nodes.remove(&pos);
                    self.dirty = true;
                    events.push(PowerEvent::Overvoltage { pos, received_v: voltage, max_v, explodes: rules.power_overvolt_explodes });
                    return true;
                }
                false
            }
            Some(PowerNode::BatteryBuffer(b)) => match b.accept_packet(voltage, rules) {
                Ok(accepted) if accepted > 0 => {
                    *self.sink_amps.entry(pos).or_default() += 1;
                    true
                }
                Ok(_) => false,
                Err(OvervoltageError { received_v, max_v }) => {
                    let scattered = b.scatter_on_overvolt();
                    if !scattered.is_empty() {
                        self.scattered_batteries.push((pos, scattered));
                    }
                    self.record_exploded(pos);
                    self.nodes.remove(&pos);
                    self.dirty = true;
                    events.push(PowerEvent::Overvoltage { pos, received_v, max_v, explodes: rules.power_overvolt_explodes });
                    true
                }
            },
            Some(PowerNode::Generator(g)) => {
                let max_v = g.max_voltage();
                if voltage > max_v {
                    self.record_exploded(pos);
                    self.nodes.remove(&pos);
                    self.dirty = true;
                    events.push(PowerEvent::Overvoltage { pos, received_v: voltage, max_v, explodes: rules.power_overvolt_explodes });
                    return true;
                }
                false
            }
            Some(PowerNode::Consumer(c)) => match c.accept_packet(voltage) {
                Ok(accepted) if accepted > 0 => {
                    *self.sink_amps.entry(pos).or_default() += 1;
                    true
                }
                Ok(_) => false,
                Err(OvervoltageError { received_v, max_v }) => {
                    self.record_exploded(pos);
                    self.nodes.remove(&pos);
                    self.dirty = true;
                    events.push(PowerEvent::Overvoltage { pos, received_v, max_v, explodes: rules.power_overvolt_explodes });
                    true
                }
            },
            _ => false,
        }
    }
}

/// Pure helper: formats a concise multimeter chat line key + arguments for localization.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MeterLine {
    Cable {
        tier: &'static str,
        voltage: u32,
        max_voltage: u32,
        amps: u32,
        max_amps: u32,
        loss: u32,
        insulated: bool,
        net_size: usize,
    },
    BurntCable,
    Transformer {
        low_tier: &'static str,
        high_tier: &'static str,
        step_up: bool,
        stored_eu: u32,
        capacity_eu: u32,
        voltage: u32,
        amps: u32,
    },
    Machine {
        tier: &'static str,
        stored_eu: u32,
        capacity_eu: u32,
        voltage: u32,
        amps: u32,
    },
    RfConverter {
        stored_eu: u32,
        capacity_eu: u32,
        last_rf_in: u32,
        last_eu_out: u32,
        wear_percent: u32,
        worn_out: bool,
    },
    BatteryBuffer {
        tier: &'static str,
        batteries: usize,
        slots: usize,
        stored_eu: u64,
        capacity_eu: u64,
        comparator: u8,
        voltage: u32,
        amps: u32,
    },
    Generator {
        kind: GeneratorKind,
        tier: &'static str,
        stored_eu: u32,
        capacity_eu: u32,
        fuel_eu: u64,
        steam_mb: u32,
        last_eu_out: u32,
        voltage: u32,
        amps: u32,
        active: bool,
    },
    Consumer {
        kind: ConsumerKind,
        tier: &'static str,
        stored_eu: u32,
        capacity_eu: u32,
        draw_eu: u32,
        powered: bool,
        working: bool,
        voltage: u32,
        amps: u32,
    },
}

impl MeterReading {
    pub fn into_line(self) -> MeterLine {
        match self {
            MeterReading::Cable { spec, last_voltage, last_amps, network_size } => MeterLine::Cable {
                tier: spec.max_tier().name(),
                voltage: last_voltage,
                max_voltage: spec.max_voltage(),
                amps: last_amps,
                max_amps: spec.max_amps(),
                loss: spec.loss_per_block(),
                insulated: spec.insulated,
                net_size: network_size,
            },
            MeterReading::BurntCable => MeterLine::BurntCable,
            MeterReading::Transformer { pair, mode, stored_eu, capacity_eu, last_voltage, last_amps, .. } => MeterLine::Transformer {
                low_tier: pair.low_tier().name(),
                high_tier: pair.high_tier().name(),
                step_up: mode == TransformerMode::StepUp,
                stored_eu,
                capacity_eu,
                voltage: last_voltage,
                amps: last_amps,
            },
            MeterReading::Machine { max_tier, stored_eu, capacity_eu, last_voltage, last_amps } => MeterLine::Machine {
                tier: max_tier.name(),
                stored_eu,
                capacity_eu,
                voltage: last_voltage,
                amps: last_amps,
            },
            MeterReading::RfConverter { stored_eu, capacity_eu, last_rf_in, last_eu_out, wear_percent, worn_out } => MeterLine::RfConverter {
                stored_eu,
                capacity_eu,
                last_rf_in,
                last_eu_out,
                wear_percent,
                worn_out,
            },
            MeterReading::BatteryBuffer { tier, batteries, slots, stored_eu, capacity_eu, comparator, last_voltage, last_amps } => {
                MeterLine::BatteryBuffer {
                    tier: tier.name(),
                    batteries,
                    slots,
                    stored_eu,
                    capacity_eu,
                    comparator,
                    voltage: last_voltage,
                    amps: last_amps,
                }
            }
            MeterReading::Generator { kind, stored_eu, capacity_eu, fuel_eu, steam_mb, last_eu_out, last_voltage, last_amps, active } => {
                MeterLine::Generator {
                    kind,
                    tier: kind.tier().name(),
                    stored_eu,
                    capacity_eu,
                    fuel_eu,
                    steam_mb,
                    last_eu_out,
                    voltage: last_voltage,
                    amps: last_amps,
                    active,
                }
            }
            MeterReading::Consumer { kind, stored_eu, capacity_eu, draw_eu, powered, working, last_voltage, last_amps } => {
                MeterLine::Consumer {
                    kind,
                    tier: kind.max_tier().name(),
                    stored_eu,
                    capacity_eu,
                    draw_eu,
                    powered,
                    working,
                    voltage: last_voltage,
                    amps: last_amps,
                }
            }
        }
    }
}
