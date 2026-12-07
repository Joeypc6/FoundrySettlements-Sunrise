//! What Jade shows for an animal (spec 10). J1.

use super::Line;
use super::animals::{AnimalData, Flags};

/// The tooltip lines of one tameable animal. Filled by J1.
pub fn lines(_flags: Flags, _data: &AnimalData, _owner_name: Option<&str>, _now: u64) -> Vec<Line> {
    Vec::new()
}
