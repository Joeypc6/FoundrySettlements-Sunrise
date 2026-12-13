//! The rooms window (the RM3 room screen): a table of the camp's rooms and the details of the one
//! selected. The view model, its wire form and the server's build of it.
//!
//! The selection is the screen: `Screen::Room(key)` is the list with that room shown, so it survives
//! a redraw and every viewer opens what they pressed. A room has no stable id, so the server keeps
//! the keys of the rows it sent (`Ext::rooms`) and a press names a row.

use super::lane_c::Ext;
use super::view::Txt;
use super::wire::{Reader, Writer};
use crate::core::camp::Camp;
use crate::core::room_info::{self as ri, RoomKey, key_of};
use crate::core::rooms::{Role, Room};
use crate::core::screens::Screen;
use crate::core::{Line, manhattan, room_mood};
use crate::line;

/// The most rooms the table lists.
pub const MAX_ROWS: usize = 120;
/// The most sleepers a room's details name.
pub const MAX_OWNERS: usize = 6;

/// One room in the table.
#[derive(Clone, Debug, PartialEq)]
pub struct RoomRow {
    /// "Ada's bedroom" / "Dining room".
    pub name: Txt,
    pub imp: i32,
    /// Beauty in tenths.
    pub beauty: i32,
    /// Cleanliness in hundredths.
    pub clean: i32,
    pub space: i32,
    pub wealth: i32,
    /// Pieces of filth on the floor.
    pub filth: u16,
}

/// What the details show of the selected room.
#[derive(Clone, Debug, PartialEq)]
pub struct RoomDetail {
    pub title: Txt,
    /// "In Cottage".
    pub building: Txt,
    pub area: u16,
    pub doors: u16,
    /// The colony sim's impressiveness name and number (tenths).
    pub imp_name: Txt,
    pub imp: i32,
    /// "Bedroom: +2": what it does to mood, and who feels it.
    pub mood: Txt,
    pub feels: Option<Txt>,
    pub beauty_word: Txt,
    pub space_word: Txt,
    pub clean_word: Txt,
    /// The temperature in tenths of a degree and its word, once the room has had a thermal pass.
    pub temp: Option<(i32, Txt)>,
    /// Beds, tables, chairs, recreation, cooking, workstations, storage.
    pub counts: [u16; 7],
    /// Who sleeps here (the buttons open their body sheets).
    pub owners: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Rooms {
    /// The colonist whose page the room was opened from: a Back button returns there.
    pub back: Option<String>,
    pub rows: Vec<RoomRow>,
    pub selected: Option<u16>,
    pub detail: Option<RoomDetail>,
}

impl Rooms {
    pub fn write(&self, w: &mut Writer) {
        match &self.back {
            Some(who) => {
                w.bool(true);
                w.str(who);
            }
            None => w.bool(false),
        }
        w.u16(self.rows.len().min(MAX_ROWS) as u16);
        for r in self.rows.iter().take(MAX_ROWS) {
            r.name.write(w);
            w.i32(r.imp);
            w.i32(r.beauty);
            w.i32(r.clean);
            w.i32(r.space);
            w.i32(r.wealth);
            w.u16(r.filth);
        }
        match self.selected {
            Some(s) => {
                w.bool(true);
                w.u16(s);
            }
            None => w.bool(false),
        }
        match &self.detail {
            Some(d) => {
                w.bool(true);
                d.title.write(w);
                d.building.write(w);
                w.u16(d.area);
                w.u16(d.doors);
                d.imp_name.write(w);
                w.i32(d.imp);
                d.mood.write(w);
                match &d.feels {
                    Some(f) => {
                        w.bool(true);
                        f.write(w);
                    }
                    None => w.bool(false),
                }
                d.beauty_word.write(w);
                d.space_word.write(w);
                d.clean_word.write(w);
                match &d.temp {
                    Some((t, word)) => {
                        w.bool(true);
                        w.i32(*t);
                        word.write(w);
                    }
                    None => w.bool(false),
                }
                d.counts.iter().for_each(|c| w.u16(*c));
                w.u8(d.owners.len().min(MAX_OWNERS) as u8);
                for o in d.owners.iter().take(MAX_OWNERS) {
                    w.str(o);
                }
            }
            None => w.bool(false),
        }
    }

    pub fn read(r: &mut Reader) -> Option<Rooms> {
        let back = if r.bool()? { Some(r.str()?) } else { None };
        let n = r.count(23)?;
        let mut rows = Vec::with_capacity(n);
        for _ in 0..n {
            rows.push(RoomRow { name: Txt::read(r, 0)?, imp: r.i32()?, beauty: r.i32()?, clean: r.i32()?, space: r.i32()?, wealth: r.i32()?, filth: r.u16()? });
        }
        let selected = if r.bool()? { Some(r.u16()?) } else { None };
        let detail = if r.bool()? {
            let title = Txt::read(r, 0)?;
            let building = Txt::read(r, 0)?;
            let (area, doors) = (r.u16()?, r.u16()?);
            let imp_name = Txt::read(r, 0)?;
            let imp = r.i32()?;
            let mood = Txt::read(r, 0)?;
            let feels = if r.bool()? { Some(Txt::read(r, 0)?) } else { None };
            let (beauty_word, space_word, clean_word) = (Txt::read(r, 0)?, Txt::read(r, 0)?, Txt::read(r, 0)?);
            let temp = if r.bool()? { Some((r.i32()?, Txt::read(r, 0)?)) } else { None };
            let mut counts = [0u16; 7];
            for c in &mut counts {
                *c = r.u16()?;
            }
            let n = usize::from(r.u8()?);
            if n > MAX_OWNERS {
                return None;
            }
            let owners = (0..n).map(|_| r.str()).collect::<Option<Vec<_>>>()?;
            Some(RoomDetail { title, building, area, doors, imp_name, imp, mood, feels, beauty_word, space_word, clean_word, temp, counts, owners })
        } else {
            None
        };
        if selected.is_some_and(|s| usize::from(s) >= rows.len()) {
            return None;
        }
        Some(Rooms { back, rows, selected, detail })
    }
}

fn tenths(v: f32) -> i32 {
    (v * 10.0).round() as i32
}

fn detail(camp: &Camp, r: &Room, t: &mut Ext) -> RoomDetail {
    let s = &r.stats;
    let who = ri::owners(camp, r);
    let bedroom = matches!(r.role, Role::Bedroom | Role::Barracks | Role::PrisonCell | Role::PrisonBarracks | Role::Hospital);
    let building: Line = camp
        .orders
        .iter()
        .find(|o| o.id == r.building)
        .map(|o| Line::lit(o.blueprint.name.replace('_', " ")))
        .unwrap_or_else(|| line!("room.foundry_settlements.no_building", "a building"));
    let mood = room_mood::impressiveness_mood(s.impressiveness, matches!(r.role, Role::Bedroom));
    t.owners = who.iter().take(MAX_OWNERS).map(|c| c.id).collect();
    RoomDetail {
        title: Txt::from(ri::title_of(camp, r)),
        building: Txt::from(line!("room.foundry_settlements.head_building", "In %s", building)),
        area: r.floor.min(u32::from(u16::MAX)) as u16,
        doors: r.doors.len().div_ceil(2).min(usize::from(u16::MAX)) as u16,
        imp_name: Txt::from(ri::impressiveness_line(s.impressiveness)),
        imp: tenths(s.impressiveness),
        mood: Txt::from(line!("room.foundry_settlements.imp_mood", "%s: %s", ri::role_line(r.role), crate::core::line::signed(&format!("{mood:+}")))),
        feels: (bedroom && !who.is_empty()).then(|| Txt::from(line!("room.foundry_settlements.imp_feels", "Felt by %s", Line::lit(who.iter().map(|c| c.name.as_str()).collect::<Vec<_>>().join(", "))))),
        beauty_word: Txt::from(ri::beauty_line(s.beauty)),
        space_word: Txt::from(ri::space_line(s.space)),
        clean_word: Txt::from(ri::cleanliness_line(s.cleanliness)),
        temp: r.t_c.map(|c| (tenths(c), Txt::from(ri::temp_label(c)))),
        counts: [r.bed_count(), r.tables.len(), r.chairs.len(), r.rec.len(), r.cooking.len(), r.work.len(), r.shelves.len()].map(|n| n.min(usize::from(u16::MAX)) as u16),
        owners: who.iter().take(MAX_OWNERS).map(|c| c.name.clone()).collect(),
    }
}

/// The rooms table (the nearest to the camp's centre first) with `screen`'s room selected, if it names one.
pub fn rooms(camp: &Camp, screen: Screen, t: &mut Ext) -> Rooms {
    let mut list: Vec<&Room> = camp.rt.rooms.rooms.iter().collect();
    list.sort_by_key(|r| (manhattan(r.centre(), camp.center), r.building, r.min));
    list.truncate(MAX_ROWS);
    t.rooms = list.iter().map(|r| key_of(r)).collect();
    let rows = list
        .iter()
        .map(|r| RoomRow {
            name: Txt::from(ri::title_of(camp, r)),
            imp: r.stats.impressiveness.round() as i32,
            beauty: tenths(r.stats.beauty),
            clean: (r.stats.cleanliness * 100.0).round() as i32,
            space: r.stats.space.round() as i32,
            wealth: r.stats.wealth.round() as i32,
            filth: r.filth.min(u32::from(u16::MAX)) as u16,
        })
        .collect();
    // The room the key names (or, when the walls moved, the nearest of its building), if the table has it.
    let wanted = match screen {
        Screen::Room(key) => camp.rt.rooms.find(key).map(key_of),
        _ => None,
    };
    let selected = wanted.and_then(|k| t.rooms.iter().position(|x| *x == k));
    let detail = selected.and_then(|i| camp.rt.rooms.find(t.rooms[i])).map(|r| detail(camp, r, t));
    // A room opened from a colonist's page (`camp.rt.rooms.back`) offers the way back.
    let back = match (screen, camp.rt.rooms.back) {
        (Screen::Room(_), Some(Screen::Colonist(id))) => camp.colonists.iter().find(|c| c.id == id).map(|c| (id, c.name.clone())),
        _ => None,
    };
    t.back = back.as_ref().map(|b| b.0);
    Rooms { back: back.map(|b| b.1), rows, selected: selected.map(|i| i as u16), detail }
}

/// The key of row `row` as the server sent it.
pub fn key_at(t: &Ext, row: usize) -> Option<RoomKey> {
    t.rooms.get(row).copied()
}
