//! FACTIONS-EVO 4: `<world>/foundry_settlements/world.json`, the world-wide state that does not grow with
//! the world. A file that can't be read is renamed `.bad`, never overwritten.

use super::burns::PlayerBurns;
use super::diplomacy::Roster;
use super::evolution::EvoState;
use super::lights::LightStore;
use super::power::PowerGrid;
use super::ruin_vaults::Vaults;
use super::tutorial::Progress;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

pub const VERSION: u32 = 1;
pub const FILE: &str = "world.json";

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WorldFile {
    pub version: u32,
    pub evolution: EvoState,
    /// Advances by `debug_faction_speed` per game tick and never goes back.
    pub faction_clock: u64,
    pub roster: Option<Roster>,
    /// Per-player burn injuries, keyed by 32-hex UUID string.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub player_burns: BTreeMap<String, PlayerBurns>,
    /// PWR1: world-wide power grid nodes (cables, transformers, machines); networks recompute on chunk load.
    #[serde(default, skip_serializing_if = "PowerGrid::is_empty")]
    pub power: PowerGrid,
    /// LIGHT2: placed coloured lamps and raid alarm lights.
    #[serde(default, skip_serializing_if = "LightStore::is_empty")]
    pub lights: LightStore,
    /// #462: the one sealed crypt of this world has been buried, whether or not its camp still exists.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub crypt_found: bool,
    /// HAZARDS3: the sealed ruin vaults built so far.
    #[serde(default, skip_serializing_if = "Vaults::is_empty")]
    pub vaults: Vaults,
    /// Per-player tutorial progress, keyed by 32-hex UUID string.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub tutorial: BTreeMap<String, Progress>,
}

/// What reading the file found.
#[derive(Debug, PartialEq)]
pub enum Loaded {
    Found(Box<WorldFile>),
    Missing,
    /// It could not be parsed and now has this name.
    Bad(PathBuf),
}

/// The free `.bad` name beside `path` (an earlier one is kept).
fn bad_name(path: &Path) -> PathBuf {
    let mut bad = path.with_extension("json.bad");
    let mut n = 1;
    while bad.exists() {
        n += 1;
        bad = path.with_extension(format!("json.bad{n}"));
    }
    bad
}

/// Reads the file in `dir`. An error means nothing may be written over it yet.
pub fn read(dir: &Path) -> io::Result<Loaded> {
    let path = dir.join(FILE);
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Loaded::Missing),
        Err(e) => return Err(e),
    };
    match serde_json::from_slice::<WorldFile>(&bytes) {
        Ok(file) if file.version <= VERSION => Ok(Loaded::Found(Box::new(file))),
        _ => {
            let bad = bad_name(&path);
            std::fs::rename(&path, &bad)?;
            Ok(Loaded::Bad(bad))
        }
    }
}

/// Writes `text` through a temporary file, so a crash leaves the old file or the new one.
pub fn write(dir: &Path, text: &str) -> io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let tmp = dir.join("world.json.tmp");
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, dir.join(FILE))
}

/// Moves the faction clock by the game ticks since `seen` (none on the first look, or when time went back).
pub fn advance_clock(clock: &mut u64, seen: &mut Option<u64>, game_time: u64, speed: i32) {
    let ticks = seen.map_or(0, |s| game_time.saturating_sub(s));
    *clock = clock.saturating_add(ticks.saturating_mul(speed.max(1) as u64));
    *seen = Some(game_time);
}

impl WorldFile {
    pub fn encode(&self) -> String {
        serde_json::to_string(self).expect("the world file always serializes")
    }
}

#[cfg(test)]
#[path = "tests/world_file_tests.rs"]
mod world_file_tests;
