//! The GORE setting's pure side (spec GORE-setting): the setting's key, default and the one helper every gore
//! consumer calls. No engine types: the engine passes in how to read the setting.

use super::bionics::Tier;
use super::body::{Damage, Kind, Side};
use super::body_look::{self, LimbState};
use super::break_visual::Fx;

/// The setting's key within the mod (`Options > Mods` row).
pub const KEY: &str = "gore";
/// The model a placed body-part block draws (TS4 section 5): gore ON the raw part on its steel tray, OFF the sealed
/// case. Only the client's pick differs: the block, its properties and its shape are the same in both modes (the
/// blockstate file's `sunrise:select`). `kind_block` is `placed_part_<kind>` with or without its namespace, `stage`
/// is the block's own `stage` value.
pub fn part_block_look(mode: GoreMode, kind_block: &str, stage: &str, frozen: bool) -> String {
    let block = kind_block.rsplit(':').next().unwrap_or(kind_block);
    let raw = if mode.is_on() { "_raw" } else { "" };
    let frost = if frozen { "_f" } else { "" };
    format!("foundry_settlements:block/{block}{raw}_{stage}{frost}")
}

/// The client property both model switches read: the part icons' item-model property (1.0 = gore ON, 0.0 = OFF) and
/// the blockstate files' block model property ([`block_value`]).
pub const PROPERTY: &str = "foundry_settlements:gore";

/// The block model property's value (the `when` of the blockstate selects): `on` takes the gory case, anything else
/// the select's fallback, which is always the clean model.
pub fn block_value(mode: GoreMode) -> &'static str {
    if mode.is_on() { "on" } else { "off" }
}

/// Whether the placed blocks must be asked again: `shown` is the mode their meshes were last built with (`None`
/// before the game first asked).
pub fn blocks_stale(shown: Option<GoreMode>, now: GoreMode) -> bool {
    shown != Some(now)
}
/// Gore is ON unless the player switches it off.
pub const DEFAULT: bool = true;

/// Whether gore visuals are on, from a read of the setting. A missing or unreadable setting means the default (ON).
pub fn gore_on<E>(read: impl FnOnce() -> Result<bool, E>) -> bool {
    read().unwrap_or(DEFAULT)
}

/// The two looks (the client option): ON shows raw stumps and sockets, OFF clean bandages and an eyepatch.
/// Gameplay, sizes and armour fit are identical in both.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Hash)]
pub enum GoreMode {
    #[default]
    On,
    Off,
}

impl GoreMode {
    pub fn of(on: bool) -> GoreMode {
        if on { GoreMode::On } else { GoreMode::Off }
    }

    /// From a setting read: a missing setting is ON.
    pub fn from_setting(read: Option<bool>) -> GoreMode {
        GoreMode::of(read.unwrap_or(DEFAULT))
    }

    pub fn is_on(self) -> bool {
        self == GoreMode::On
    }
}

/// BN2: the overlay part ids one slot shows in `mode` (ids as in `limb_parts.json`). A missing part is a bandage or
/// patch with gore OFF and its raw twin with gore ON; fitted parts are identical in both modes.
pub fn limb_overlay(mode: GoreMode, kind: Kind, side: Side, state: LimbState) -> Vec<&'static str> {
    let s = body_look::side_suffix(side);
    let missing = |off: &str, on: &str| {
        let id = if mode == GoreMode::On { on } else { off };
        body_look::static_id(&format!("{id}{s}")).into_iter().collect::<Vec<_>>()
    };
    let fitted = |id: String| body_look::static_id(&id).into_iter().collect::<Vec<_>>();
    match (kind, state) {
        (_, LimbState::Natural) => Vec::new(),
        (Kind::Arm, LimbState::Missing) => missing("shoulder_cap", "stump_raw_arm"),
        (Kind::Hand, LimbState::Missing) => missing("wrist_cap", "stump_raw_wrist"),
        (Kind::Leg, LimbState::Missing) => missing("hip_cap", "stump_raw_leg"),
        (Kind::Foot, LimbState::Missing) => missing("ankle_cap", "stump_raw_ankle"),
        (Kind::Eye, LimbState::Missing) => missing("eyepatch", "socket_raw"),
        (Kind::Ear, LimbState::Missing) => missing("ear_patch", "ear_raw"),
        (Kind::Jaw, LimbState::Missing) => missing("jaw_bandage", "jaw_raw"),
        (Kind::Nose, LimbState::Missing) => missing("nose_patch", "nose_raw"),
        (Kind::Hand, LimbState::Fitted(_)) => fitted(format!("wooden_hand{s}")),
        (Kind::Leg, LimbState::Fitted(Tier::Wooden)) => fitted(format!("peg{s}")),
        (Kind::Arm | Kind::Leg, LimbState::Fitted(t)) => body_look::plate_id(kind, t, side).map(fitted).unwrap_or_default(),
        (Kind::Eye, LimbState::Fitted(t)) => {
            let look = match t {
                Tier::Relic => "relic",
                Tier::Advanced => "advanced",
                _ => "bionic",
            };
            fitted(format!("eye_{look}{s}"))
        }
        (Kind::Ear, LimbState::Fitted(t)) => fitted(format!("ear_{}{s}", if t <= Tier::Simple { "simple" } else { "bionic" })),
        (Kind::Heart, LimbState::Fitted(_)) => fitted("chest_port".into()),
        (Kind::Stomach, LimbState::Fitted(_)) => fitted("belly_port".into()),
        (Kind::Spine, LimbState::Fitted(_)) => fitted("spine_strip".into()),
        _ => Vec::new(),
    }
}

/// The range-dispatch property value for a gore flag: 1.0 for ON (the gore model), 0.0 for OFF (the `_clean` fallback).
pub fn property_value(on: bool) -> f32 {
    if on { 1.0 } else { 0.0 }
}

/// Fallback A's one-line file (`gore = true`): anything unreadable is ON.
pub fn parse_fallback(text: &str) -> GoreMode {
    let value = text
        .lines()
        .filter_map(|l| l.split_once('='))
        .find(|(k, _)| k.trim() == KEY)
        .map(|(_, v)| v.trim().to_ascii_lowercase());
    match value.as_deref() {
        Some("false") => GoreMode::Off,
        _ => GoreMode::On,
    }
}

/// Dark red dust: blood.
const BLOOD: [f32; 3] = [0.55, 0.02, 0.02];
/// Greenish dust: the flies and gas over a rotting corpse.
const ROT: [f32; 4] = [0.35, 0.45, 0.15, 0.8];

/// A hit's burst over the victim: dust whose count is `clamp(amount / 2, 3, 14)` and whose size grows with the
/// damage. OFF plays nothing (the vanilla hurt flash only). `kind` is the damage type; every kind bleeds the same
/// burst (Foundry's choice, no wiki source).
pub fn hit_fx(mode: GoreMode, amount: f32, _kind: Damage) -> Vec<Fx> {
    if !mode.is_on() || !amount.is_finite() {
        return Vec::new();
    }
    let count = (amount / 2.0).clamp(3.0, 14.0) as i32;
    let size = (0.8 + amount / 20.0).clamp(0.8, 1.6);
    vec![Fx { id: "minecraft:dust", at: [0.0, 1.2, 0.0], spread: [0.25, 0.3, 0.25], speed: 0.0, count, every: 1, tint: Some([BLOOD[0], BLOOD[1], BLOOD[2], size]) }]
}

/// Most drips one body shows at once.
pub const MAX_DRIPS: usize = 4;

/// The drips of a bleeding Sim: one per bleeding wound (at most [`MAX_DRIPS`]) every 20 ticks. OFF plays nothing.
pub fn bleed_fx(mode: GoreMode, bleeding_wounds: usize) -> Vec<Fx> {
    let n = bleeding_wounds.min(MAX_DRIPS);
    if !mode.is_on() || n == 0 {
        return Vec::new();
    }
    vec![Fx { id: "minecraft:dust", at: [0.0, 0.9, 0.0], spread: [0.3, 0.5, 0.3], speed: 0.0, count: n as i32, every: 20, tint: Some([BLOOD[0], BLOOD[1], BLOOD[2], 0.8]) }]
}

/// Wound decals a body shows at most.
pub const MAX_WOUNDS: usize = 6;

/// The wound decals and the blood stain on the skin layer (`Look.wounds` entries are `kind << 4 | severity`, kind
/// 0 cut, 1 bite, 2 burn, 3 bruise; `blood` 0 full .. 3 critical). OFF shows nothing; an unhurt body shows nothing.
pub fn wound_overlay(mode: GoreMode, wounds: &[u8], blood: u8) -> Vec<String> {
    if !mode.is_on() {
        return Vec::new();
    }
    let mut out: Vec<String> = wounds
        .iter()
        .filter_map(|w| {
            let (kind, severity) = (w >> 4, w & 0x0F);
            let name = match kind {
                0 => "cut",
                1 => "bite",
                2 => "burn",
                3 => "bruise",
                _ => return None,
            };
            (severity > 0).then(|| format!("wound_{name}_{severity}"))
        })
        .take(MAX_WOUNDS)
        .collect();
    if (1..=3).contains(&blood) {
        out.push(format!("stain_{blood}"));
    }
    out
}

/// Neutral grey tint used for blood, insect blood and bile decals when gore is OFF (`#7A7570`).
pub const GORE_OFF_TINT: u32 = 0xFF_7A_75_70;
/// White (untinted) ARGB multiplier for kinds that do not vary by gore mode.
pub const NO_TINT: u32 = 0xFF_FF_FF_FF;

/// ARGB tint for a filth block: only blood, insect blood and bile change between ON and OFF.
pub fn decal_tint(mode: GoreMode, kind: super::filth::Kind) -> u32 {
    use super::filth::Kind as F;
    match (kind, mode) {
        (F::Blood, GoreMode::On) => 0xFF_96_1E_1C,
        (F::InsectBlood, GoreMode::On) => 0xFF_B0_BC_3E,
        (F::Bile, GoreMode::On) => 0xFF_70_6E_38,
        (F::Blood | F::InsectBlood | F::Bile, GoreMode::Off) => GORE_OFF_TINT,
        _ => NO_TINT,
    }
}

/// How far a corpse has rotted (B-corpses' rot clock maps onto these).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CorpseStage {
    Fresh,
    Bloated,
    Rotting,
    Desiccated,
}

impl CorpseStage {
    pub const ALL: [CorpseStage; 4] = [CorpseStage::Fresh, CorpseStage::Bloated, CorpseStage::Rotting, CorpseStage::Desiccated];

    /// A stage by number (the `/foundry corpse stage <n>` debug); 0 fresh .. 3 desiccated.
    pub fn from_index(n: usize) -> Option<CorpseStage> {
        Self::ALL.get(n).copied()
    }
}

/// What a lying corpse looks like in a mode.
#[derive(Clone, Debug, PartialEq)]
pub struct CorpseLook {
    /// A plain cloth sheet over the model (OFF, every stage).
    pub cover: bool,
    /// Tint on the lying model (`[r, g, b]`), ON when it rots.
    pub tint: Option<[f32; 3]>,
    /// Particles over it.
    pub fx: Vec<Fx>,
    /// The model is a skeleton.
    pub skeleton: bool,
    /// A blood pool beneath (ON, fresh and bloated).
    pub blood_pool: bool,
}

/// A corpse's look per stage. OFF is one plain look at every stage: covered, no tint, no particles, no skeleton.
pub fn corpse_look(mode: GoreMode, stage: CorpseStage) -> CorpseLook {
    if !mode.is_on() {
        return CorpseLook { cover: true, tint: None, fx: Vec::new(), skeleton: false, blood_pool: false };
    }
    let flies = Fx { id: "minecraft:dust", at: [0.0, 0.6, 0.0], spread: [0.5, 0.3, 0.5], speed: 0.0, count: 2, every: 10, tint: Some(ROT) };
    let gas = Fx { id: "minecraft:smoke", at: [0.0, 0.5, 0.0], spread: [0.4, 0.1, 0.4], speed: 0.0, count: 1, every: 12, tint: None };
    match stage {
        CorpseStage::Fresh => CorpseLook { cover: false, tint: None, fx: Vec::new(), skeleton: false, blood_pool: true },
        CorpseStage::Bloated => CorpseLook { cover: false, tint: Some([0.75, 0.9, 0.6]), fx: Vec::new(), skeleton: false, blood_pool: true },
        CorpseStage::Rotting => CorpseLook { cover: false, tint: Some([0.55, 0.6, 0.35]), fx: vec![flies, gas], skeleton: false, blood_pool: false },
        CorpseStage::Desiccated => CorpseLook { cover: false, tint: None, fx: Vec::new(), skeleton: true, blood_pool: false },
    }
}

/// How the butcher table looks while it works.
#[derive(Clone, Debug, PartialEq)]
pub struct ButcherLook {
    /// Raw meat chunks and bone on the table model.
    pub chunks: bool,
    pub fx: Vec<Fx>,
}

/// ON: chunks and dark red dust (the meat-chip item particle needs a stack the effect list cannot carry: left out).
/// OFF: a clean chop poof and no chunks.
pub fn butcher_look(mode: GoreMode) -> ButcherLook {
    if mode.is_on() {
        ButcherLook {
            chunks: true,
            fx: vec![Fx { id: "minecraft:dust", at: [0.0, 1.0, 0.0], spread: [0.3, 0.1, 0.3], speed: 0.0, count: 4, every: 5, tint: Some([BLOOD[0], BLOOD[1], BLOOD[2], 1.0]) }],
        }
    } else {
        ButcherLook { chunks: false, fx: vec![Fx { id: "minecraft:poof", at: [0.0, 1.0, 0.0], spread: [0.3, 0.1, 0.3], speed: 0.01, count: 2, every: 10, tint: None }] }
    }
}

#[cfg(test)]
#[path = "tests/gore_tests.rs"]
mod gore_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::{bionics, body};
    use serde_json::Value;
    use std::path::PathBuf;

    fn asset(rel: &str) -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/foundry_settlements").join(rel)
    }

    fn json(rel: &str) -> Value {
        serde_json::from_str(&std::fs::read_to_string(asset(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))).unwrap()
    }

    fn part_ids() -> Vec<String> {
        body::natural_part_items()
            .into_iter()
            .chain(bionics::items())
            .map(|i| i.strip_prefix("foundry_settlements:").unwrap_or(i).to_owned())
            .collect()
    }

    #[test]
    fn the_setting_defaults_to_on() {
        assert!(DEFAULT);
        assert_eq!(KEY, "gore");
        assert!(gore_on(|| Err::<bool, ()>(())), "an unreadable setting reads as ON");
    }

    #[test]
    fn gore_on_honours_the_setting() {
        assert!(gore_on(|| Ok::<_, ()>(true)));
        assert!(!gore_on(|| Ok::<_, ()>(false)));
        assert_eq!(property_value(gore_on(|| Ok::<_, ()>(true))), 1.0);
        assert_eq!(property_value(gore_on(|| Ok::<_, ()>(false))), 0.0);
        // The decoded model picks the entry at threshold 0.5: ON (1.0) takes it, OFF (0.0) takes the fallback.
        assert!(property_value(true) >= 0.5 && property_value(false) < 0.5);
    }

    #[test]
    fn every_part_item_dispatches_between_its_gore_and_clean_models() {
        let ids = part_ids();
        assert_eq!(ids.len(), 33);
        let mut split = 0;
        for id in ids {
            let def = json(&format!("items/{id}.json"));
            let root = &def["model"];
            assert_eq!(root["type"], "minecraft:select", "{id}");
            assert_eq!(root["property"], "minecraft:display_context", "{id}");
            let gui = root["cases"]
                .as_array()
                .and_then(|c| c.iter().find(|e| e["when"] == "gui"))
                .map(|e| &e["model"])
                .unwrap_or_else(|| panic!("{id}: missing gui case"));
            if id == "peg_leg" || id == "wooden_hand" {
                assert_eq!(gui["type"], "minecraft:model", "{id}: the rods stay plain");
                assert_eq!(gui["model"], format!("foundry_settlements:item/{id}"));
                continue;
            }
            split += 1;
            assert_eq!(gui["type"], "minecraft:range_dispatch", "{id}");
            assert_eq!(gui["property"], PROPERTY, "{id}");
            assert_eq!(gui["fallback"]["type"], "minecraft:model", "{id}");
            assert_eq!(gui["fallback"]["model"], format!("foundry_settlements:item/{id}_clean"), "{id}");
            let entries = gui["entries"].as_array().unwrap();
            assert_eq!(entries.len(), 1, "{id}");
            assert_eq!(entries[0]["threshold"], 0.5, "{id}");
            assert_eq!(entries[0]["model"]["type"], "minecraft:model", "{id}");
            assert_eq!(entries[0]["model"]["model"], format!("foundry_settlements:item/{id}"), "{id}");
            for m in [id.clone(), format!("{id}_clean")] {
                let model = json(&format!("models/item/{m}.json"));
                assert_eq!(model["textures"]["layer0"], format!("foundry_settlements:item/{m}"), "{m}");
                assert!(asset(&format!("textures/item/{m}.png")).is_file(), "{m}: missing texture");
            }
        }
        assert_eq!(split, 31);
    }
}
