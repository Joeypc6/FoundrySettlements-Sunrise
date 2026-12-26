//! The view model: what the server tells the client's window to show, as a compact versioned binary
//! (the menu's one-time `extra` bytes). It is built on the server from the camp (`build.rs`) and holds
//! only what is drawn: no ids of entities (the server keeps those, see `Targets`).
//!
//! Text travels as a [`Txt`]: a translation key with arguments (the client translates it and the
//! test suite checks every key exists in `en_us` and `de_de`), or literal text (names).

use super::paper::{MAX_PAPER_ROWS, PaperView, Row};
use super::data_tabs::{StripTab, read_strip, write_strip};
use super::registry::Window;
use super::wire::{Reader, Writer};
use crate::core::{Arg, Line};

#[cfg(test)]
#[path = "view_fill_tests.rs"]
mod fill_tests;

pub const MAX_BUILD_PALETTE_TILES: usize = 300;
pub const MAX_BUILD_PALETTE_BYTES: usize = 24_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BuildTileKind {
    Cancel,
    Deconstruct,
    Entry,
    RemoveZone,
}

#[derive(Clone, Debug, PartialEq)]
pub struct BuildTile {
    pub kind: BuildTileKind,
    pub icon: String,
    pub title: Txt,
    pub cost: Txt,
    pub lock: Option<Txt>,
    pub tip: Option<Txt>,
    pub purpose: Option<Txt>,
    pub materials: Vec<BuildMaterial>,
    pub size: Option<[u16; 3]>,
    pub work_spot: bool,
    pub has_materials: bool,
    pub enabled: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct BuildMaterial {
    pub item: String,
    pub name: Txt,
    pub have: u32,
    pub need: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct BuildPalette {
    pub category: u8,
    pub tiles: Vec<BuildTile>,
}

impl BuildTile {
    fn write(&self, w: &mut Writer, materials: &[(String, Txt)]) {
        w.u8(match self.kind { BuildTileKind::Cancel => 0, BuildTileKind::Deconstruct => 1, BuildTileKind::Entry => 2, BuildTileKind::RemoveZone => 3 });
        w.str(&self.icon);
        self.title.write(w);
        self.cost.write(w);
        w.bool(self.lock.is_some());
        if let Some(lock) = &self.lock { lock.write(w); }
        w.bool(self.tip.is_some());
        if let Some(tip) = &self.tip { tip.write(w); }
        w.bool(self.purpose.is_some());
        if let Some(purpose) = &self.purpose { purpose.write(w); }
        assert!(self.materials.len() <= u8::MAX as usize);
        w.u8(self.materials.len() as u8);
        for material in &self.materials {
            let index = materials.iter().position(|(item, name)| item == &material.item && name == &material.name).expect("material in palette dictionary");
            w.u16(index as u16);
            w.u32(material.have);
            w.u32(material.need);
        }
        w.bool(self.size.is_some());
        if let Some(size) = self.size { for dimension in size { w.u16(dimension); } }
        w.bool(self.work_spot);
        w.bool(self.has_materials);
        w.bool(self.enabled);
    }

    fn read(r: &mut Reader, materials: &[(String, Txt)]) -> Option<Self> {
        let kind = match r.u8()? { 0 => BuildTileKind::Cancel, 1 => BuildTileKind::Deconstruct, 2 => BuildTileKind::Entry, 3 => BuildTileKind::RemoveZone, _ => return None };
        Some(Self {
            kind,
            icon: r.str()?,
            title: Txt::read(r, 0)?,
            cost: Txt::read(r, 0)?,
            lock: if r.bool()? { Some(Txt::read(r, 0)?) } else { None },
            tip: if r.bool()? { Some(Txt::read(r, 0)?) } else { None },
            purpose: if r.bool()? { Some(Txt::read(r, 0)?) } else { None },
            materials: {
                let count = usize::from(r.u8()?);
                (0..count).map(|_| {
                    let (item, name) = materials.get(usize::from(r.u16()?))?;
                    Some(BuildMaterial { item: item.clone(), name: name.clone(), have: r.u32()?, need: r.u32()? })
                }).collect::<Option<Vec<_>>>()?
            },
            size: if r.bool()? { Some([r.u16()?, r.u16()?, r.u16()?]) } else { None },
            work_spot: r.bool()?,
            has_materials: r.bool()?,
            enabled: r.bool()?,
        })
    }
}

impl BuildPalette {
    pub(super) fn write(&self, w: &mut Writer) {
        assert!(self.tiles.len() <= MAX_BUILD_PALETTE_TILES);
        let start = w.buf.len();
        w.u8(self.category);
        w.u16(self.tiles.len() as u16);
        let mut materials: Vec<(String, Txt)> = Vec::new();
        for material in self.tiles.iter().flat_map(|tile| &tile.materials) {
            if !materials.iter().any(|(item, name)| item == &material.item && name == &material.name) {
                materials.push((material.item.clone(), material.name.clone()));
            }
        }
        assert!(materials.len() <= u16::MAX as usize);
        w.u16(materials.len() as u16);
        for (item, name) in &materials { w.str(item); name.write(w); }
        for tile in &self.tiles { tile.write(w, &materials); }
        assert!(w.buf.len() - start <= MAX_BUILD_PALETTE_BYTES);
    }

    pub(super) fn read(r: &mut Reader) -> Option<Self> {
        let start = r.position();
        let category = r.u8()?;
        crate::core::build_menu::Category::from_u8(category)?;
        let count = r.count(1)?;
        if count > MAX_BUILD_PALETTE_TILES { return None; }
        let material_count = r.count(5)?;
        let materials = (0..material_count).map(|_| Some((r.str()?, Txt::read(r, 0)?))).collect::<Option<Vec<_>>>()?;
        let mut tiles = Vec::with_capacity(count);
        for _ in 0..count {
            tiles.push(BuildTile::read(r, &materials)?);
            if r.position() - start > MAX_BUILD_PALETTE_BYTES { return None; }
        }
        Some(Self { category, tiles })
    }
}

/// The format's version: a client that gets another one draws nothing and closes.
// 9 = per-viewer item names (#799), 10 = research ids (#800), 11 = battery buffers (#149), 12 = shown names (#506) and order shortages (#712), 13 = overview rows (#468) and data tabs (#469), 14 = work passion (#186), 15 = research queue (#568), 16 = skill passion (#510), 17 = work ruled out by a past (#869), 18 = why a skill is dead (#871).
pub const VERSION: u8 = 18;
/// The most the client will take (the SDK's budget is 32 KiB; stay under).
pub const MAX_BYTES: usize = 30_000;
const MAX_DEPTH: usize = 6;
const MAX_ROWS: usize = 400;
/// The most bytes one filled template renders to.
const MAX_RENDERED: usize = MAX_BYTES;

#[derive(Clone, Debug, PartialEq)]
pub enum Txt {
    /// Shown as is (a colonist's name, a faction's).
    Lit(String),
    /// A lang key; in its text `%s` takes the arguments in order and `%N$s` takes the Nth.
    Key { key: String, args: Vec<Txt> },
    /// Literal text with `%s` holes (a joined list).
    Template { en: String, args: Vec<Txt> },
    /// An item or block id, shown by its name in the viewer's language, else by the humanised id.
    Item(String),
    /// An entity type id, shown the same way.
    Entity(String),
}

fn item_translation(id: &str, tr: &dyn Fn(&str) -> Option<String>) -> Option<String> {
    crate::core::modules::item_keys(id).iter().find_map(|key| tr(key))
}

impl Txt {
    pub fn lit(s: impl Into<String>) -> Txt {
        Txt::Lit(s.into())
    }

    pub fn signed(number: &str) -> Txt {
        crate::core::line::signed(number).into()
    }

    pub fn ratio(a: impl ToString, b: impl ToString) -> Txt {
        crate::core::line::ratio(a, b).into()
    }

    pub fn key(key: &str) -> Txt {
        Txt::Key { key: key.to_owned(), args: Vec::new() }
    }

    pub fn item(id: &str) -> Txt {
        Txt::Item(id.to_owned())
    }

    pub fn entity(kind: &str) -> Txt {
        Txt::Entity(kind.to_owned())
    }

    /// Whether this renders in the viewer's language, not as server-built or fallback English.
    pub fn translated(&self, tr: &dyn Fn(&str) -> Option<String>) -> bool {
        match self {
            Txt::Lit(_) => false,
            Txt::Item(id) => item_translation(id, tr).is_some(),
            Txt::Entity(kind) => tr(&crate::core::modules::entity_key(kind)).is_some(),
            Txt::Key { .. } | Txt::Template { .. } => true,
        }
    }

    /// The text with `tr` as the translation (`None` for a missing key shows the key itself).
    pub fn render(&self, tr: &dyn Fn(&str) -> Option<String>) -> String {
        match self {
            Txt::Lit(s) => s.clone(),
            Txt::Key { key, args } => fill(&tr(key).unwrap_or_else(|| key.clone()), args, tr),
            Txt::Template { en, args } => fill(en, args, tr),
            Txt::Item(id) => item_translation(id, tr).unwrap_or_else(|| crate::core::modules::item_name(id)),
            Txt::Entity(kind) => tr(&crate::core::modules::entity_key(kind)).unwrap_or_else(|| crate::core::modules::item_name(kind)),
        }
    }

    pub(super) fn write(&self, w: &mut Writer) {
        match self {
            Txt::Lit(s) => {
                w.u8(0);
                w.str(s);
            }
            Txt::Key { key, args } => {
                w.u8(1);
                w.str(key);
                write_args(w, args);
            }
            Txt::Template { en, args } => {
                w.u8(2);
                w.str(en);
                write_args(w, args);
            }
            Txt::Item(id) => {
                w.u8(3);
                w.str(id);
            }
            Txt::Entity(kind) => {
                w.u8(4);
                w.str(kind);
            }
        }
    }

    pub(super) fn read(r: &mut Reader, depth: usize) -> Option<Txt> {
        if depth > MAX_DEPTH {
            return None;
        }
        Some(match r.u8()? {
            0 => Txt::Lit(r.str()?),
            1 => Txt::Key { key: r.str()?, args: read_args(r, depth)? },
            2 => Txt::Template { en: r.str()?, args: read_args(r, depth)? },
            3 => Txt::Item(r.str()?),
            4 => Txt::Entity(r.str()?),
            _ => return None,
        })
    }

    /// The lang keys this text and its arguments use.
    pub fn keys(&self, out: &mut Vec<String>) {
        match self {
            Txt::Lit(_) | Txt::Item(_) | Txt::Entity(_) => {}
            Txt::Key { key, args } => {
                out.push(key.clone());
                args.iter().for_each(|a| a.keys(out));
            }
            Txt::Template { args, .. } => args.iter().for_each(|a| a.keys(out)),
        }
    }
}

fn fill(template: &str, args: &[Txt], tr: &dyn Fn(&str) -> Option<String>) -> String {
    let mut out = String::with_capacity(template.len() + 16);
    // Each argument renders once, so repeated `%N$s` in nested texts can't multiply the work.
    let mut rendered: Vec<Option<String>> = vec![None; args.len()];
    // As in Java, `%s` counts on its own: `%N$s` doesn't move it.
    let mut next = 0;
    let mut rest = template;
    while let Some(at) = rest.find('%') {
        if !push_capped(&mut out, &rest[..at]) {
            return out;
        }
        rest = &rest[at + 1..];
        let token = match rest.strip_prefix('s') {
            Some(after) => {
                next += 1;
                Some((next - 1, after))
            }
            None => positional(rest),
        };
        match token.and_then(|(i, after)| Some((i, args.get(i)?, after))) {
            Some((i, arg, after)) => {
                if !push_capped(&mut out, rendered[i].get_or_insert_with(|| arg.render(tr))) {
                    return out;
                }
                rest = after;
            }
            None => {
                // "%%" is a literal percent sign, as in the game's own translations; anything else stays.
                if !push_capped(&mut out, "%") {
                    return out;
                }
                rest = rest.strip_prefix('%').unwrap_or(rest);
            }
        }
    }
    push_capped(&mut out, rest);
    out
}

/// The zero-based index and remainder of an `N$s` token (`N` from 1).
fn positional(rest: &str) -> Option<(usize, &str)> {
    let digits = rest.len() - rest.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let after = rest[digits..].strip_prefix("$s")?;
    let index: usize = rest[..digits].parse().ok()?;
    Some((index.checked_sub(1)?, after))
}

/// Appends as much of `s` as fits under the cap; false once anything was cut, so the
/// caller stops and the result stays a strict prefix of the full text.
fn push_capped(out: &mut String, s: &str) -> bool {
    let mut end = s.len().min(MAX_RENDERED - out.len());
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    out.push_str(&s[..end]);
    end == s.len()
}

fn write_args(w: &mut Writer, args: &[Txt]) {
    w.u8(args.len().min(8) as u8);
    for a in args.iter().take(8) {
        a.write(w);
    }
}

fn read_args(r: &mut Reader, depth: usize) -> Option<Vec<Txt>> {
    let n = usize::from(r.u8()?);
    if n > 8 {
        return None;
    }
    (0..n).map(|_| Txt::read(r, depth + 1)).collect()
}

impl From<&Line> for Txt {
    fn from(l: &Line) -> Txt {
        let args: Vec<Txt> = l.args.iter().map(|a| match a {
            Arg::Str(s) => Txt::Lit(s.clone()),
            Arg::Line(l) => Txt::from(l),
            Arg::Item(id) => Txt::item(id),
            Arg::Entity(id) => Txt::entity(id),
        }).collect();
        match (l.key.is_empty(), args.is_empty()) {
            (false, _) => Txt::Key { key: l.key.to_owned(), args },
            (true, true) => Txt::Lit(l.en.clone()),
            (true, false) => Txt::Template { en: l.en.clone(), args },
        }
    }
}

impl From<Line> for Txt {
    fn from(l: Line) -> Txt {
        Txt::from(&l)
    }
}

impl From<&crate::core::hall::Txt> for Txt {
    fn from(t: &crate::core::hall::Txt) -> Txt {
        let args: Vec<Txt> = t.args.iter().map(Txt::from).collect();
        match (t.key.is_empty(), args.is_empty()) {
            (false, _) => Txt::Key { key: t.key.clone(), args },
            (true, true) => Txt::Lit(t.en.clone()),
            (true, false) => Txt::Template { en: t.en.clone(), args },
        }
    }
}

/// The town hall's overview numbers.
#[derive(Clone, Debug, PartialEq)]
pub struct Overview {
    pub name: String,
    pub colonists: u16,
    pub cap: u16,
    /// The colonists' average mood, -100..=100.
    pub mood: i32,
    /// The colonists' average fullness, 0..=100.
    pub fed: u8,
    /// The food in the stockpiles as a percent of the camp's meal target, 0..=100.
    pub food: u8,
    /// The food items in the stockpiles, and the meal target.
    pub meals: u32,
    pub meal_target: u32,
    /// Whole days the stocked food lasts the colonists; `None` with nobody to feed.
    pub food_days: Option<u16>,
    pub beds: u16,
    pub researching: u32,
    /// Items the stockpiles lost to rot and weather this session.
    pub spoiled: u32,
    /// The topic being studied and its percent done, if any.
    pub studying: Option<(String, u8)>,
    /// Guards on the roster and hostile creatures near the camp.
    pub guards: u16,
    pub threats: u16,
    /// The last few things that happened, newest first (at most 5 are shown).
    pub events: Vec<Txt>,
    /// W1-abandoned: 0 = active, 1 = abandoned (officers remain), 2 = fully abandoned.
    pub abandoned: u8,
    /// W1-abandoned: whole hours with no manager in range (0 when active).
    pub away_hours: u32,
    /// The season and its day.
    pub season: Txt,
    /// Rows features add to the page (`registry::SECTIONS`).
    pub rows: Vec<Row>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CitizenRow {
    pub name: Txt,
    pub job: Txt,
    pub mood: i32,
    pub health: Option<(u16, u16)>,
    pub food: u8,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PermRow {
    pub name: Txt,
    pub on: bool,
    pub enforced: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Permissions {
    /// The rank whose actions are shown (0..4).
    pub rank: u8,
    pub ranks: Vec<Txt>,
    /// A named player and their rank.
    pub players: Vec<(String, Txt)>,
    pub actions: Vec<PermRow>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PrisonerRow {
    pub name: String,
    pub faction: String,
    pub guilty: bool,
    /// Resistance and its starting maximum, in tenths.
    pub resistance: u16,
    pub resistance_max: u16,
    pub mood: i32,
    pub fed: u8,
    /// The standing order's index in `prison::Order::ALL`.
    pub order: u8,
}

#[derive(Clone, Debug, PartialEq)]
pub struct GuestRow {
    pub name: String,
    pub caravan: bool,
}

/// One installed battery's displayed charge, or an empty buffer slot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BatteryBufferView {
    pub tier: crate::core::power::VoltageTier,
    pub slots: Vec<Option<(u64, u64)>>,
    pub can_insert: bool,
    pub can_extract: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Body {
    Overview(Overview),
    Citizens(Vec<CitizenRow>),
    Permissions(Permissions),
    Prison(Vec<PrisonerRow>),
    Arrest(Vec<GuestRow>),
    /// The hut window's current tab.
    Hut(PaperView),
    /// The body sheet's current tab.
    Colonist(PaperView),
    /// Lane C: the work orders page, its requests tab, the rooms and the research (`orders.rs`, `rooms.rs`, `research.rs`).
    Orders(super::orders::Orders),
    Requests(super::orders::Requests),
    Rooms(super::rooms::Rooms),
    Research(super::research::Research),
    /// The colony sheets (`stock.rs`, `zones.rs`, `trade.rs`, `operations.rs`).
    Stock(PaperView),
    Zones(PaperView),
    Trade(PaperView),
    Operations(PaperView),
    /// BN1: the fabrication bench (`bench.rs`).
    Bench(PaperView),
    // FACTIONS-EVO U1 (begin)
    Factions(super::factions::FactionsView),
    // FACTIONS-EVO U1 (end)
    // KIDNAP K7b (begin)
    Letter(PaperView),
    // KIDNAP K7b (end)
    /// The work priority grid (`work.rs`).
    Work(super::work::WorkView),
    Schedule(super::schedule::ScheduleView),
    Activity(PaperView),
    Build(PaperView),
    BuildPalette(BuildPalette),
    BatteryBuffer(BatteryBufferView),
    Person(PaperView),
}

/// Which window a view is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Hut,
    Body,
    /// A colony sheet or standalone paper window.
    Sheet,
}

#[derive(Clone, Debug, PartialEq)]
pub struct View {
    /// The window's title (also the menu's title).
    pub title: Txt,
    /// The list's scroll (rows) the window starts at.
    pub scroll: u16,
    /// The viewer may manage huts (prison orders, arrests): the buttons draw enabled.
    pub manage: bool,
    /// The viewer may edit permissions.
    pub edit_perms: bool,
    /// The side strip's slots to leave out, one bit each (`registry::hidden`).
    pub hidden_tabs: u32,
    /// Data tabs, whose slots follow the registry's.
    pub extra_tabs: Vec<StripTab>,
    pub body: Body,
}

impl Body {
    /// The side strip the window draws, if it has one.
    pub fn strip(&self) -> Option<Window> {
        match self {
            Body::Hut(_) => Some(Window::Hut),
            Body::Colonist(_) => Some(Window::Body),
            Body::Build(_) | Body::BuildPalette(_) => Some(Window::Build),
            Body::Stock(_) | Body::Zones(_) | Body::Trade(_) | Body::Operations(_) | Body::Bench(_) | Body::Work(_) | Body::Schedule(_) | Body::Activity(_) | Body::Rooms(_) | Body::Overview(_) | Body::Citizens(_) | Body::Permissions(_) | Body::Orders(_) | Body::Requests(_) | Body::Research(_) => Some(Window::Colony),
            Body::Prison(_) | Body::Arrest(_) | Body::Factions(_) | Body::Letter(_) | Body::Person(_) | Body::BatteryBuffer(_) => None,
        }
    }
}

impl View {
    pub fn kind(&self) -> Kind {
        match self.body {
            Body::Hut(_) => Kind::Hut,
            Body::Colonist(_) => Kind::Body,
            _ => Kind::Sheet,
        }
    }

    /// The town hall tab this view is (0 overview, 1 citizens, 2 permissions).
    pub fn tab(&self) -> u8 {
        match self.body {
            Body::Citizens(_) => 1,
            Body::Permissions(_) => 2,
            Body::Orders(_) | Body::Requests(_) => 3,
            _ => 0,
        }
    }

    /// The rows of the window's list, if it has one.
    pub fn rows(&self) -> usize {
        match &self.body {
            Body::Overview(o) => o.rows.len(),
            Body::Citizens(r) => r.len(),
            Body::Permissions(p) => p.actions.len(),
            Body::Prison(r) => r.len(),
            Body::Arrest(r) => r.len(),
            Body::BatteryBuffer(_) => 0,
            Body::Hut(p) | Body::Colonist(p) | Body::Stock(p) | Body::Zones(p) | Body::Trade(p) | Body::Operations(p) | Body::Bench(p) | Body::Letter(p) | Body::Activity(p) | Body::Build(p) | Body::Person(p) => p.rows.len(),
            Body::Orders(o) => o.rows.len(),
            Body::Requests(q) => q.rows.len(),
            Body::Rooms(r) => r.rows.len(),
            Body::Research(r) => r.nodes.len(),
            // FACTIONS-EVO U1 (begin)
            Body::Factions(f) => f.pane_rows(),
            // FACTIONS-EVO U1 (end)
            Body::Work(w) => w.rows.len(),
            Body::Schedule(s) => s.rows.len(),
            Body::BuildPalette(p) => p.tiles.len(),
        }
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut w = Writer::default();
        w.u8(VERSION);
        self.title.write(&mut w);
        w.u16(self.scroll);
        w.bool(self.manage);
        w.bool(self.edit_perms);
        w.u32(self.hidden_tabs);
        write_strip(&self.extra_tabs, &mut w);
        match &self.body {
            Body::Overview(o) => {
                w.u8(0);
                w.str(&o.name);
                w.u16(o.colonists);
                w.u16(o.cap);
                w.i32(o.mood);
                w.u8(o.fed);
                w.u8(o.food);
                w.u32(o.meals);
                w.u32(o.meal_target);
                w.bool(o.food_days.is_some());
                w.u16(o.food_days.unwrap_or(0));
                w.u16(o.beds);
                w.u32(o.researching);
                w.u32(o.spoiled);
                match &o.studying {
                    Some((t, pct)) => {
                        w.bool(true);
                        w.str(t);
                        w.u8(*pct);
                    }
                    None => w.bool(false),
                }
                w.u16(o.guards);
                w.u16(o.threats);
                write_args(&mut w, &o.events);
                w.u8(o.abandoned);
                w.u32(o.away_hours);
                o.season.write(&mut w);
                w.u16(o.rows.len().min(MAX_PAPER_ROWS) as u16);
                for row in o.rows.iter().take(MAX_PAPER_ROWS) {
                    row.write(&mut w);
                }
            }
            Body::Citizens(rows) => {
                w.u8(1);
                w.u16(rows.len().min(MAX_ROWS) as u16);
                for c in rows.iter().take(MAX_ROWS) {
                    c.name.write(&mut w);
                    c.job.write(&mut w);
                    w.i32(c.mood);
                    match c.health {
                        Some((h, m)) => {
                            w.bool(true);
                            w.u16(h);
                            w.u16(m);
                        }
                        None => w.bool(false),
                    }
                    w.u8(c.food);
                }
            }
            Body::Permissions(p) => {
                w.u8(2);
                w.u8(p.rank);
                w.u8(p.ranks.len().min(8) as u8);
                for r in p.ranks.iter().take(8) {
                    r.write(&mut w);
                }
                w.u8(p.players.len().min(16) as u8);
                for (who, rank) in p.players.iter().take(16) {
                    w.str(who);
                    rank.write(&mut w);
                }
                w.u16(p.actions.len().min(MAX_ROWS) as u16);
                for a in p.actions.iter().take(MAX_ROWS) {
                    a.name.write(&mut w);
                    w.bool(a.on);
                    w.bool(a.enforced);
                }
            }
            Body::Prison(rows) => {
                w.u8(3);
                w.u16(rows.len().min(MAX_ROWS) as u16);
                for p in rows.iter().take(MAX_ROWS) {
                    w.str(&p.name);
                    w.str(&p.faction);
                    w.bool(p.guilty);
                    w.u16(p.resistance);
                    w.u16(p.resistance_max);
                    w.i32(p.mood);
                    w.u8(p.fed);
                    w.u8(p.order);
                }
            }
            Body::Arrest(rows) => {
                w.u8(4);
                w.u16(rows.len().min(MAX_ROWS) as u16);
                for g in rows.iter().take(MAX_ROWS) {
                    w.str(&g.name);
                    w.bool(g.caravan);
                }
            }
            Body::Orders(o) => {
                w.u8(5);
                o.write(&mut w);
            }
            Body::Requests(q) => {
                w.u8(6);
                q.write(&mut w);
            }
            Body::Rooms(r) => {
                w.u8(7);
                r.write(&mut w);
            }
            Body::Research(r) => {
                w.u8(8);
                r.write(&mut w);
            }
            Body::Hut(p) => {
                w.u8(9);
                p.write(&mut w);
            }
            Body::Colonist(p) => {
                w.u8(10);
                p.write(&mut w);
            }
            Body::Stock(p) => {
                w.u8(11);
                p.write(&mut w);
            }
            Body::Zones(p) => {
                w.u8(12);
                p.write(&mut w);
            }
            Body::Trade(p) => {
                w.u8(13);
                p.write(&mut w);
            }
            Body::Operations(p) => {
                w.u8(14);
                p.write(&mut w);
            }
            Body::Bench(p) => {
                w.u8(15);
                p.write(&mut w);
            }
            // FACTIONS-EVO U1 (begin)
            Body::Factions(f) => {
                w.u8(16);
                f.write(&mut w);
            }
            // FACTIONS-EVO U1 (end)
            // KIDNAP K7b (begin)
            Body::Letter(p) => {
                w.u8(17);
                p.write(&mut w);
            }
            // KIDNAP K7b (end)
            Body::Activity(p) => {
                w.u8(18);
                p.write(&mut w);
            }
            Body::Work(p) => {
                w.u8(19);
                p.write(&mut w);
            }
            Body::Build(p) => {
                w.u8(20);
                p.write(&mut w);
            }
            Body::Person(p) => { w.u8(21); p.write(&mut w); }
            Body::BuildPalette(p) => { w.u8(22); p.write(&mut w); }
            Body::Schedule(p) => {
                w.u8(24);
                p.write(&mut w);
            }
            Body::BatteryBuffer(p) => {
                w.u8(23);
                w.u8(p.tier as u8);
                w.u8(p.slots.len() as u8);
                w.bool(p.can_insert);
                w.bool(p.can_extract);
                for slot in &p.slots {
                    w.bool(slot.is_some());
                    if let Some((stored, capacity)) = slot {
                        w.u64(*stored);
                        w.u64(*capacity);
                    }
                }
            }
        }
        w.buf
    }

    /// `None` for any malformed, truncated, oversized or other-version bytes.
    pub fn decode(bytes: &[u8]) -> Option<View> {
        if bytes.len() > MAX_BYTES {
            return None;
        }
        let mut r = Reader::new(bytes);
        if r.u8()? != VERSION {
            return None;
        }
        let title = Txt::read(&mut r, 0)?;
        let scroll = r.u16()?;
        let manage = r.bool()?;
        let edit_perms = r.bool()?;
        let hidden_tabs = r.u32()?;
        let extra_tabs = read_strip(&mut r)?;
        let body = match r.u8()? {
            0 => Body::Overview(Overview {
                name: r.str()?,
                colonists: r.u16()?,
                cap: r.u16()?,
                mood: r.i32()?,
                fed: r.u8()?,
                food: r.u8()?,
                meals: r.u32()?,
                meal_target: r.u32()?,
                food_days: {
                    let some = r.bool()?;
                    let days = r.u16()?;
                    some.then_some(days)
                },
                beds: r.u16()?,
                researching: r.u32()?,
                spoiled: r.u32()?,
                studying: if r.bool()? { Some((r.str()?, r.u8()?)) } else { None },
                guards: r.u16()?,
                threats: r.u16()?,
                events: read_args(&mut r, 0)?,
                abandoned: r.u8()?,
                away_hours: r.u32()?,
                season: Txt::read(&mut r, 0)?,
                rows: {
                    let n = r.count(1)?;
                    if n > MAX_PAPER_ROWS {
                        return None;
                    }
                    let mut rows = Vec::with_capacity(n);
                    for _ in 0..n {
                        rows.push(Row::read(&mut r)?);
                    }
                    rows
                },
            }),
            1 => {
                let n = r.count(8)?;
                let mut rows = Vec::with_capacity(n);
                for _ in 0..n {
                    rows.push(CitizenRow {
                        name: Txt::read(&mut r, 0)?,
                        job: Txt::read(&mut r, 0)?,
                        mood: r.i32()?,
                        health: if r.bool()? { Some((r.u16()?, r.u16()?)) } else { None },
                        food: r.u8()?,
                    });
                }
                Body::Citizens(rows)
            }
            2 => {
                let rank = r.u8()?;
                let n = usize::from(r.u8()?);
                let ranks = (0..n).map(|_| Txt::read(&mut r, 0)).collect::<Option<Vec<_>>>()?;
                let n = usize::from(r.u8()?);
                let players = (0..n).map(|_| Some((r.str()?, Txt::read(&mut r, 0)?))).collect::<Option<Vec<_>>>()?;
                let n = r.count(4)?;
                let mut actions = Vec::with_capacity(n);
                for _ in 0..n {
                    actions.push(PermRow { name: Txt::read(&mut r, 0)?, on: r.bool()?, enforced: r.bool()? });
                }
                Body::Permissions(Permissions { rank, ranks, players, actions })
            }
            3 => {
                let n = r.count(12)?;
                let mut rows = Vec::with_capacity(n);
                for _ in 0..n {
                    rows.push(PrisonerRow {
                        name: r.str()?,
                        faction: r.str()?,
                        guilty: r.bool()?,
                        resistance: r.u16()?,
                        resistance_max: r.u16()?,
                        mood: r.i32()?,
                        fed: r.u8()?,
                        order: r.u8()?,
                    });
                }
                Body::Prison(rows)
            }
            4 => {
                let n = r.count(3)?;
                let mut rows = Vec::with_capacity(n);
                for _ in 0..n {
                    rows.push(GuestRow { name: r.str()?, caravan: r.bool()? });
                }
                Body::Arrest(rows)
            }
            5 => Body::Orders(super::orders::Orders::read(&mut r)?),
            6 => Body::Requests(super::orders::Requests::read(&mut r)?),
            7 => Body::Rooms(super::rooms::Rooms::read(&mut r)?),
            8 => Body::Research(super::research::Research::read(&mut r)?),
            9 => Body::Hut(PaperView::read(&mut r)?),
            10 => Body::Colonist(PaperView::read(&mut r)?),
            11 => Body::Stock(PaperView::read(&mut r)?),
            12 => Body::Zones(PaperView::read(&mut r)?),
            13 => Body::Trade(PaperView::read(&mut r)?),
            14 => Body::Operations(PaperView::read(&mut r)?),
            15 => Body::Bench(PaperView::read(&mut r)?),
            // FACTIONS-EVO U1 (begin)
            16 => Body::Factions(super::factions::FactionsView::read(&mut r)?),
            // FACTIONS-EVO U1 (end)
            // KIDNAP K7b (begin)
            17 => Body::Letter(PaperView::read(&mut r)?),
            // KIDNAP K7b (end)
            18 => Body::Activity(PaperView::read(&mut r)?),
            19 => Body::Work(super::work::WorkView::read(&mut r)?),
            20 => Body::Build(PaperView::read(&mut r)?),
            21 => Body::Person(PaperView::read(&mut r)?),
            22 => Body::BuildPalette(BuildPalette::read(&mut r)?),
            24 => Body::Schedule(super::schedule::ScheduleView::read(&mut r)?),
            23 => {
                let tier = match r.u8()? {
                    0 => crate::core::power::VoltageTier::Ulv,
                    1 => crate::core::power::VoltageTier::Lv,
                    2 => crate::core::power::VoltageTier::Mv,
                    3 => crate::core::power::VoltageTier::Hv,
                    _ => return None,
                };
                let count = usize::from(r.u8()?);
                if !matches!(count, 1 | 4 | 9 | 16) { return None; }
                let can_insert = r.bool()?;
                let can_extract = r.bool()?;
                let mut slots = Vec::with_capacity(count);
                for _ in 0..count {
                    slots.push(if r.bool()? {
                        let stored = r.u64()?;
                        let capacity = r.u64()?;
                        if capacity == 0 { return None; }
                        Some((stored, capacity))
                    } else { None });
                }
                Body::BatteryBuffer(BatteryBufferView { tier, slots, can_insert, can_extract })
            }
            _ => return None,
        };
        r.done().then_some(View { title, scroll, manage, edit_perms, hidden_tabs, extra_tabs, body })
    }
}
