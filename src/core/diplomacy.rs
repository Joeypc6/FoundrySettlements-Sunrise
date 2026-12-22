//! FACTIONS-EVO F1: who the factions of a world are (name, leader, beliefs) and what they think of
//! each other. All of it follows from the world seed; each camp's goodwill with them is `factions.rs`.
//! Pure: no engine type.

use super::factions::{DAY, Faction, FactionBook, FactionKind, FactionType, Status};
use super::line::Line;
use super::sites::SiteKey;
use crate::line;
use serde::{Deserialize, Serialize};

/// Days after a faction leader's death before a successor is named (FACTIONS-EVO 3.1).
pub const LEADER_SUCCESSION_DAYS: u64 = 3;

/// A belief (FACTIONS-EVO 3.1) **[Foundry choice]**.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Precept {
    /// Trade goodwill x1.25.
    Mercantile,
    /// Losses from damage and killing x1.25.
    Proud,
    /// Upward drift x2.
    Forgiving,
    /// Upward drift x0.5.
    Vindictive,
    /// Organ penalty x2.
    BodyPurist,
    /// Raid pick weight x1.5, defenders +2.
    Warlike,
    /// Gifts x0.75.
    Isolationist,
    /// Colony growth and expansion x1.25.
    Industrious,
}

impl Precept {
    pub const ALL: [Precept; 8] = [
        Precept::Mercantile,
        Precept::Proud,
        Precept::Forgiving,
        Precept::Vindictive,
        Precept::BodyPurist,
        Precept::Warlike,
        Precept::Isolationist,
        Precept::Industrious,
    ];

    /// The belief no faction holds together with this one.
    pub fn opposite(self) -> Option<Precept> {
        match self {
            Precept::Forgiving => Some(Precept::Vindictive),
            Precept::Vindictive => Some(Precept::Forgiving),
            _ => None,
        }
    }

    pub fn title(self) -> Line {
        match self {
            Precept::Mercantile => line!("faction.foundry_settlements.belief_mercantile", "Mercantile"),
            Precept::Proud => line!("faction.foundry_settlements.belief_proud", "Proud"),
            Precept::Forgiving => line!("faction.foundry_settlements.belief_forgiving", "Forgiving"),
            Precept::Vindictive => line!("faction.foundry_settlements.belief_vindictive", "Vindictive"),
            Precept::BodyPurist => line!("faction.foundry_settlements.belief_body_purist", "Body purist"),
            Precept::Warlike => line!("faction.foundry_settlements.belief_warlike", "Warlike"),
            Precept::Isolationist => line!("faction.foundry_settlements.belief_isolationist", "Isolationist"),
            Precept::Industrious => line!("faction.foundry_settlements.belief_industrious", "Industrious"),
        }
    }
}

/// How much more often a faction with these beliefs is picked to raid.
pub fn raid_weight(beliefs: &[Precept]) -> f32 {
    if beliefs.contains(&Precept::Warlike) {
        1.5
    } else {
        1.0
    }
}

/// Extra defenders at its colonies.
pub fn extra_defenders(beliefs: &[Precept]) -> u32 {
    if beliefs.contains(&Precept::Warlike) {
        2
    } else {
        0
    }
}

/// Multiplier on its colonies' growth rate and expansion chance.
pub fn growth_factor(beliefs: &[Precept]) -> f32 {
    if beliefs.contains(&Precept::Industrious) {
        1.25
    } else {
        1.0
    }
}

fn mix(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

/// The roll for one faction and one purpose (`salt` 0 is B-2's name roll).
fn roll(seed: u64, id: u8, salt: u64) -> u64 {
    mix(seed ^ (u64::from(id) + 1).wrapping_mul(0xA24B_AED4_963E_E407) ^ salt.wrapping_mul(0xD6E8_FEB8_6659_FD93))
}

/// **[Foundry choice]** leader names.
const FIRST: [&str; 32] = [
    "Edda", "Aldric", "Brenna", "Corwin", "Dagny", "Elowen", "Fenn", "Greta", "Hollis", "Isolde", "Joren", "Kestrel", "Lorcan", "Maren", "Nils", "Orla", "Perrin", "Quilla", "Rowan", "Sabine", "Tamsin", "Ulric", "Vesna", "Wystan", "Yara", "Ansel", "Bryn", "Cato", "Delia", "Emrys", "Freya", "Garrick",
];
const LAST: [&str; 32] = [
    "Thorn", "Ashby", "Blackwood", "Copperfield", "Dunmore", "Elder", "Fairweather", "Greaves", "Hartwell", "Ironside", "Juniper", "Kettering", "Longstride", "Marsh", "Nettle", "Oakes", "Pryor", "Quince", "Ravenscar", "Stout", "Tarrow", "Underwood", "Vane", "Whitlock", "Yardley", "Ambler", "Barrow", "Crane", "Drake", "Everard", "Flint", "Galloway",
];
const DESERT_FIRST: [&str; 16] = [
    "Ahmose", "Bastet", "Djedkare", "Hatmehit", "Imhet", "Khafra", "Menkaura", "Nefru", "Pepi", "Qalhata", "Sobek", "Tausret", "Userkaf", "Wadjet", "Ankhet", "Senusret",
];
const DESERT_LAST: [&str; 8] = [
    "the Golden", "the Undying", "of the Dunes", "the Sun-Born", "the Silent", "of the Red Sand", "the Magnificent", "the Entombed",
];
const NORSE_FIRST: [&str; 16] = [
    "Astrid", "Bjorn", "Eirik", "Gudrun", "Halvard", "Ingrid", "Knut", "Leif", "Ragnhild", "Sigurd", "Solveig", "Torvald", "Ulf", "Yrsa", "Arne", "Hilde",
];
const NORSE_LAST: [&str; 16] = [
    "Ironhand", "Stormeye", "the Red", "Wolfsbane", "Longboat", "the Bold", "Frostbeard", "Ravensdottir", "Skullsplitter", "the Far-Sailed", "Oathkeeper", "Seaborn", "Hammerfall", "the Grim", "Snowshield", "Bloodaxe",
];

/// The `generation`th leader of a faction: successive ones always differ.
fn leader_name(seed: u64, kind: FactionKind, generation: u32) -> String {
    let (first, last): (&[&str], &[&str]) = match kind {
        FactionKind::DesertRaiders => (&DESERT_FIRST, &DESERT_LAST),
        FactionKind::Norsemen => (&NORSE_FIRST, &NORSE_LAST),
        _ => (&FIRST, &LAST),
    };
    let base = roll(seed, kind.slot(), 1);
    let step = u64::from(generation);
    let a = (base % first.len() as u64 + step) % first.len() as u64;
    let b = (roll(seed, kind.slot(), 2) % last.len() as u64 + step * 3) % last.len() as u64;
    format!("{} {}", first[a as usize], last[b as usize])
}

fn beliefs(seed: u64, id: u8) -> Vec<Precept> {
    let first = Precept::ALL[(roll(seed, id, 3) % Precept::ALL.len() as u64) as usize];
    let rest: Vec<Precept> = Precept::ALL.into_iter().filter(|&p| p != first && first.opposite() != Some(p)).collect();
    vec![first, rest[(roll(seed, id, 4) % rest.len() as u64) as usize]]
}

/// What two factions are to each other (FACTIONS-EVO 3.2): fixed for the world and symmetric.
pub fn relation(seed: u64, a: FactionKind, b: FactionKind) -> Status {
    if a == b {
        return Status::Ally;
    }
    let (lo, hi) = (a.slot().min(b.slot()), a.slot().max(b.slot()));
    let r = roll(seed, lo, 100 + u64::from(hi)) % 100;
    let rough = |k: FactionKind| !k.locked() && k.natural().1 <= -80.0;
    let friendly = |k: FactionKind| !k.locked() && !rough(k);
    let enemy = |k: FactionKind| k.faction_type() == FactionType::Enemy;
    let status = |hostile: bool, other: Status| if hostile { Status::Hostile } else { other };
    match (enemy(a), enemy(b)) {
        (true, true) => status(r < 50, Status::Neutral),
        (true, false) | (false, true) => Status::Hostile,
        (false, false) if friendly(a) && friendly(b) => {
            if r < 25 {
                Status::Ally
            } else {
                Status::Neutral
            }
        }
        (false, false) if friendly(a) || friendly(b) => status(r < 60, Status::Neutral),
        (false, false) => Status::Neutral,
    }
}

/// One faction of the world.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Row {
    pub id: u8,
    pub name: String,
    pub leader: String,
    /// Which leader this is: 0 at first, one more after each succession.
    pub generation: u32,
    pub beliefs: Vec<Precept>,
    /// FACTIONS-EVO S3: the faction's seat (first inhabited site discovered by a player).
    #[serde(default)]
    pub seat: Option<SiteKey>,
    /// FACTIONS-EVO S3: game tick when the leader was killed; successor named after 3 days.
    #[serde(default)]
    pub leader_dead_at: Option<u64>,
}

/// The world's factions.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Roster {
    pub seed: u64,
    pub rows: Vec<Row>,
    /// EV32: relations that politics moved away from the seed's.
    pub shifts: Vec<Shift>,
    /// EV32: game tick of the last political change.
    pub politics_at: Option<u64>,
}

/// One pair's relation after politics; `a` is the lower faction id.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Shift {
    pub a: u8,
    pub b: u8,
    pub status: Status,
}

impl Roster {
    pub fn new(seed: u64) -> Roster {
        let rows = FactionKind::ALL
            .into_iter()
            .map(|kind| {
                let id = kind.slot();
                Row { id, name: kind.names()[(roll(seed, id, 0) % 24) as usize].to_owned(), leader: leader_name(seed, kind, 0), generation: 0, beliefs: beliefs(seed, id), seat: None, leader_dead_at: None }
            })
            .collect();
        Roster { seed, rows, ..Roster::default() }
    }

    /// Adds the rows a saved roster lacks (factions appended since it was saved); kept rows are untouched.
    pub fn completed(mut self) -> Roster {
        let fresh = Roster::new(self.seed).rows.into_iter().filter(|r| self.get(r.id).is_none()).collect::<Vec<_>>();
        self.rows.extend(fresh);
        self.rows.sort_by_key(|r| r.id);
        self
    }

    /// The roster of a world with saved camps: B-2's four neighbours keep the names the first camp
    /// that has them knows.
    pub fn for_world<'a>(seed: u64, books: impl IntoIterator<Item = &'a FactionBook>) -> Roster {
        let mut roster = Roster::new(seed);
        if let Some(book) = books.into_iter().find(|b| !b.list.is_empty()) {
            roster.adopt_names(book);
        }
        roster
    }

    fn adopt_names(&mut self, book: &FactionBook) {
        for row in self.rows.iter_mut().filter(|r| r.id <= FactionKind::Pirates.slot()) {
            if let Some(f) = book.get(row.id).filter(|f| !f.name.is_empty()) {
                row.name.clone_from(&f.name);
            }
        }
    }

    pub fn get(&self, id: u8) -> Option<&Row> {
        self.rows.iter().find(|r| r.id == id)
    }

    /// Adds the factions a book lacks (at their start goodwill) and fills blank identities; an empty
    /// book also takes the legacy neighbourhood goodwill.
    pub fn fill(&self, book: &mut FactionBook, legacy_goodwill: i32) {
        let fresh = book.list.is_empty();
        for row in &self.rows {
            let Some(kind) = FactionKind::from_id(row.id) else { continue };
            match book.list.iter_mut().find(|f| f.id == row.id) {
                None => book.list.push(Faction::new(kind, row.name.clone(), row.leader.clone(), row.beliefs.clone())),
                Some(f) => {
                    if f.leader.is_empty() {
                        f.leader.clone_from(&row.leader);
                    }
                    if f.beliefs.is_empty() {
                        f.beliefs.clone_from(&row.beliefs);
                    }
                }
            }
        }
        book.list.sort_by_key(|f| f.id);
        if fresh {
            book.apply_legacy(legacy_goodwill);
        }
    }

    /// Makes a camp's book agree with the world: every faction present, under the roster's name,
    /// leader and beliefs. Goodwill, history and cooldowns stay the camp's own.
    pub fn apply(&self, book: &mut FactionBook, legacy_goodwill: i32) {
        self.fill(book, legacy_goodwill);
        for f in &mut book.list {
            let Some(row) = self.get(f.id) else { continue };
            if f.name != row.name {
                f.name.clone_from(&row.name);
            }
            if f.leader != row.leader {
                f.leader.clone_from(&row.leader);
            }
            if f.beliefs != row.beliefs {
                f.beliefs.clone_from(&row.beliefs);
            }
        }
    }

    /// A new leader takes over (the old one was killed).
    pub fn succeed(&mut self, id: u8) -> Option<&str> {
        let seed = self.seed;
        let kind = FactionKind::from_id(id)?;
        let row = self.rows.iter_mut().find(|r| r.id == id)?;
        row.generation = row.generation.wrapping_add(1);
        row.leader = leader_name(seed, kind, row.generation);
        row.leader_dead_at = None;
        Some(&row.leader)
    }

    /// FACTIONS-EVO S3: assigns the faction's seat if it does not have one yet.
    pub fn assign_seat(&mut self, id: u8, key: SiteKey) -> bool {
        let Some(row) = self.rows.iter_mut().find(|r| r.id == id) else { return false };
        if row.seat.is_some() {
            return false;
        }
        row.seat = Some(key);
        true
    }

    /// FACTIONS-EVO S3: clears the faction's seat if it matched `key` (e.g. when ruined or claimed).
    pub fn clear_seat(&mut self, id: u8, key: SiteKey) -> bool {
        let Some(row) = self.rows.iter_mut().find(|r| r.id == id) else { return false };
        if row.seat != Some(key) {
            return false;
        }
        row.seat = None;
        true
    }

    /// FACTIONS-EVO S3: records that the faction's leader was killed at `now`.
    pub fn leader_killed(&mut self, id: u8, now: u64) -> bool {
        let Some(row) = self.rows.iter_mut().find(|r| r.id == id) else { return false };
        if row.leader_dead_at.is_some() {
            return false;
        }
        row.leader_dead_at = Some(now);
        true
    }

    /// FACTIONS-EVO S3: names a successor for any faction whose leader died at least 3 days ago.
    pub fn tick_succession(&mut self, now: u64) -> Vec<(u8, String)> {
        let delay = LEADER_SUCCESSION_DAYS * DAY;
        let due: Vec<u8> = self
            .rows
            .iter()
            .filter(|r| r.leader_dead_at.is_some_and(|t| now >= t.saturating_add(delay)))
            .map(|r| r.id)
            .collect();
        let mut out = Vec::new();
        for id in due {
            if let Some(new_name) = self.succeed(id) {
                out.push((id, new_name.to_owned()));
            }
        }
        out
    }

    /// What faction `a` and faction `b` are to each other.
    pub fn relation(&self, a: u8, b: u8) -> Status {
        match (FactionKind::from_id(a), FactionKind::from_id(b)) {
            (Some(x), Some(y)) => self.shifted(a, b).unwrap_or_else(|| relation(self.seed, x, y)),
            _ => Status::Neutral,
        }
    }

    pub fn shifted(&self, a: u8, b: u8) -> Option<Status> {
        self.shifts.iter().find(|s| (s.a, s.b) == (a.min(b), a.max(b))).map(|s| s.status)
    }

    pub fn set_relation(&mut self, a: u8, b: u8, status: Status) {
        let (a, b) = (a.min(b), a.max(b));
        self.shifts.retain(|s| (s.a, s.b) != (a, b));
        self.shifts.push(Shift { a, b, status });
    }

    /// The factions at war with `id`.
    pub fn enemies_of(&self, id: u8) -> Vec<u8> {
        FactionKind::ALL.into_iter().map(FactionKind::slot).filter(|&o| self.relation(id, o) == Status::Hostile).collect()
    }
}

#[cfg(test)]
#[path = "tests/diplomacy_tests.rs"]
mod diplomacy_tests;
