//! RM3-room-screen: the room keys, the words a room's numbers get, the colonist page's room icons and
//! the Jade room lines. The rooms window is `ui::rooms`; pure data over the camp's [`RoomBook`], the
//! commands are in the engine. A room has no stable id, so a screen holds a [`RoomKey`] (its building and lowest corner)
//! and looks the room up again each time it draws.

use super::beauty;
use super::camp::Camp;
use super::rooms::{Role, Room, RoomBook, impressiveness_name};
use super::{Line, Pos, manhattan};
use crate::line;

/// Names a room across rescans: the building it lies in and its lowest corner.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RoomKey {
    pub building: u32,
    pub min: Pos,
}

pub fn key_of(r: &Room) -> RoomKey {
    RoomKey { building: r.building, min: r.min }
}

impl RoomBook {
    /// The room `key` names; when the walls moved and no room has that corner any more, the room of
    /// the same building nearest to it (**speccer choice**), else none.
    pub fn find(&self, key: RoomKey) -> Option<&Room> {
        self.rooms
            .iter()
            .find(|r| key_of(r) == key)
            .or_else(|| self.rooms.iter().filter(|r| r.building == key.building).min_by_key(|r| (manhattan(r.min, key.min), r.min)))
    }
}

/// "cramped" / "ok" / "roomy" (space under 25 / under 100 / more; **speccer choice**).
pub fn space_label(space: f32) -> &'static str {
    if space < 25.0 {
        "cramped"
    } else if space < 100.0 {
        "ok"
    } else {
        "roomy"
    }
}

pub(crate) fn space_line(space: f32) -> Line {
    match space_label(space) {
        "cramped" => line!("room.foundry_settlements.cramped", "cramped"),
        "ok" => line!("room.foundry_settlements.ok", "ok"),
        _ => line!("room.foundry_settlements.roomy", "roomy"),
    }
}

/// "hot" / "comfortable" / "cold" for a room temperature (comfortable from 16 to 26 C).
pub fn temp_label(t: f32) -> Line {
    if t >= 26.0 {
        line!("room.foundry_settlements.temp_hot", "Hot")
    } else if t < 16.0 {
        line!("room.foundry_settlements.temp_cold", "Cold")
    } else {
        line!("room.foundry_settlements.temp_ok", "Comfortable")
    }
}

/// The room's role as a translatable line.
pub fn role_line(role: Role) -> Line {
    match role {
        Role::Bedroom => line!("role.foundry_settlements.bedroom", "bedroom"),
        Role::PrisonCell => line!("role.foundry_settlements.prison_cell", "prison cell"),
        Role::Dining => line!("role.foundry_settlements.dining", "dining room"),
        Role::Rec => line!("role.foundry_settlements.rec", "rec room"),
        Role::Hospital => line!("role.foundry_settlements.hospital", "hospital"),
        Role::Barracks => line!("role.foundry_settlements.barracks", "barracks"),
        Role::PrisonBarracks => line!("role.foundry_settlements.prison_barracks", "prison barracks"),
        Role::Workshop => line!("role.foundry_settlements.workshop", "workshop"),
        Role::Kitchen => line!("role.foundry_settlements.kitchen", "kitchen"),
        Role::Storeroom => line!("role.foundry_settlements.storeroom", "storeroom"),
        Role::Room => line!("role.foundry_settlements.room", "room"),
    }
}

/// The colony sim's impressiveness name as a translatable line.
pub fn impressiveness_line(i: f32) -> Line {
    match impressiveness_name(i) {
        "awful" => line!("room.foundry_settlements.imp_awful", "awful"),
        "dull" => line!("room.foundry_settlements.imp_dull", "dull"),
        "mediocre" => line!("room.foundry_settlements.imp_mediocre", "mediocre"),
        "decent" => line!("room.foundry_settlements.imp_decent", "decent"),
        "slightly impressive" => line!("room.foundry_settlements.imp_slightly", "slightly impressive"),
        "somewhat impressive" => line!("room.foundry_settlements.imp_somewhat", "somewhat impressive"),
        "very impressive" => line!("room.foundry_settlements.imp_very", "very impressive"),
        "extremely impressive" => line!("room.foundry_settlements.imp_extremely", "extremely impressive"),
        "unbelievably impressive" => line!("room.foundry_settlements.imp_unbelievably", "unbelievably impressive"),
        _ => line!("room.foundry_settlements.imp_wondrously", "wondrously impressive"),
    }
}

/// The cleanliness label as a translatable line.
pub fn cleanliness_line(c: f32) -> Line {
    match beauty::cleanliness_label(c) {
        "Sterile" => line!("room.foundry_settlements.clean_sterile", "Sterile"),
        "Clean" => line!("room.foundry_settlements.clean_clean", "Clean"),
        "Slightly dirty" => line!("room.foundry_settlements.clean_slightly", "Slightly dirty"),
        "Dirty" => line!("room.foundry_settlements.clean_dirty", "Dirty"),
        _ => line!("room.foundry_settlements.clean_very_dirty", "Very dirty"),
    }
}

/// The beauty band's label as a translatable line.
pub fn beauty_line(beauty_value: f32) -> Line {
    match beauty::mood_for_beauty(beauty_value) {
        m if m >= 15 => line!("room.foundry_settlements.beauty_sublime", "Sublime"),
        m if m >= 10 => line!("room.foundry_settlements.beauty_beautiful", "Beautiful"),
        m if m >= 5 => line!("room.foundry_settlements.beauty_pretty", "Pretty"),
        0 => line!("room.foundry_settlements.beauty_neutral", "Neutral"),
        m if m > -10 => line!("room.foundry_settlements.beauty_unsightly", "Unsightly"),
        m if m > -15 => line!("room.foundry_settlements.beauty_ugly", "Ugly"),
        _ => line!("room.foundry_settlements.beauty_hideous", "Hideous"),
    }
}

fn num(v: f32, digits: usize) -> String {
    format!("{v:.digits$}")
}

/// The colonists whose bed is in `r`.
pub(crate) fn owners<'a>(camp: &'a Camp, r: &Room) -> Vec<&'a super::camp::Colonist> {
    camp.colonists.iter().filter(|c| c.bed.is_some_and(|b| r.has_bed(b))).collect()
}

/// "Ada's bedroom" / "Ada and Bram's barracks" / "Dining room".
pub(crate) fn title_of(camp: &Camp, r: &Room) -> Line {
    let who: Vec<String> = owners(camp, r).iter().map(|c| c.name.clone()).collect();
    match who.len() {
        0 => role_line(r.role),
        1 => line!("room.foundry_settlements.owned", "%s's %s", &who[0], role_line(r.role)),
        _ => line!("room.foundry_settlements.owned_many", "%s's %s", who.join(", "), role_line(r.role)),
    }
}


/// A beauty value inside the band a need level stands for (to name the band).
fn beauty_of_need(need: f32) -> f32 {
    match beauty::mood_for_need(need) {
        m if m >= 15 => 6.0,
        m if m >= 10 => 4.5,
        m if m >= 5 => 2.5,
        0 => 0.0,
        m if m > -10 => -3.5,
        m if m > -15 => -3.9,
        _ => -4.0,
    }
}

/// Jade's lines for the block at `pos`: the room it is in or bounds (floor, wall, table, door).
pub fn room_lines(camp: &Camp, pos: Pos) -> Vec<Line> {
    let book = &camp.rt.rooms;
    let probes = [pos, [pos[0], pos[1] + 1, pos[2]], [pos[0] + 1, pos[1], pos[2]], [pos[0] - 1, pos[1], pos[2]], [pos[0], pos[1], pos[2] + 1], [pos[0], pos[1], pos[2] - 1]];
    let Some(r) = probes.iter().find_map(|p| book.rooms.iter().filter(|r| inside_box(r, *p)).find(|r| r.contains(*p))) else { return vec![] };
    let s = &r.stats;
    let mut lines = vec![
        line!("message.foundry_settlements.jade_room", "%s: %s (%s)", role_line_cap(r.role), impressiveness_line(s.impressiveness), crate::core::line::signed(&num(s.impressiveness, 0))),
        line!("message.foundry_settlements.jade_room_stats", "Beauty %s - Space %s - Clean: %s", crate::core::line::signed(&num(s.beauty, 1)), num(s.space, 0), cleanliness_line(s.cleanliness)),
    ];
    if let Some(t) = r.t_c {
        lines.push(line!("message.foundry_settlements.jade_room_temp", "%s C", crate::core::line::signed(&num(t, 1))));
    }
    lines
}

fn inside_box(r: &Room, p: Pos) -> bool {
    (0..3).all(|k| r.min[k] <= p[k] && p[k] <= r.max[k])
}

fn role_line_cap(role: Role) -> Line {
    match role {
        Role::Bedroom => line!("role.foundry_settlements.cap_bedroom", "Bedroom"),
        Role::PrisonCell => line!("role.foundry_settlements.cap_prison_cell", "Prison cell"),
        Role::Dining => line!("role.foundry_settlements.cap_dining", "Dining room"),
        Role::Rec => line!("role.foundry_settlements.cap_rec", "Rec room"),
        Role::Hospital => line!("role.foundry_settlements.cap_hospital", "Hospital"),
        Role::Barracks => line!("role.foundry_settlements.cap_barracks", "Barracks"),
        Role::PrisonBarracks => line!("role.foundry_settlements.cap_prison_barracks", "Prison barracks"),
        Role::Workshop => line!("role.foundry_settlements.cap_workshop", "Workshop"),
        Role::Kitchen => line!("role.foundry_settlements.cap_kitchen", "Kitchen"),
        Role::Storeroom => line!("role.foundry_settlements.cap_storeroom", "Storeroom"),
        Role::Room => line!("role.foundry_settlements.cap_room", "Room"),
    }
}

#[cfg(test)]
#[path = "tests/room_info_tests.rs"]
pub(crate) mod tests;
