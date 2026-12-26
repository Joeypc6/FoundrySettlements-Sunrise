//! The paper windows: the hut window and the colonist's body sheet, in MineColonies' hut/citizen
//! window style (a parchment page with side tabs, a header strip and a scrolling list), as one
//! shared view model. Each tab of each window is a list of [`Row`]s; the server keeps the click every
//! row stands for in `build::Targets::rows` (same order), so a press names a row of the list it built.
//!
//! The row kinds cover what the two windows show: section headers, plain and paired text, meters
//! (health, needs, capacities), body parts with their markers, two-line items (bills, requests,
//! orders), buttons (with an optional value) and skills; and the overview kinds: cards with a figure
//! ([`Row::Tiles`]), a setting with its options side by side ([`Row::Choice`]), status badges
//! ([`Row::Pills`]) and what an empty list says ([`Row::Empty`]).

use super::view::Txt;
use super::wire::{Reader, Writer};
use crate::core::passions::Passion;
use crate::core::permissions::Action;
use crate::core::screens::Click;

/// The most rows a paper window carries.
pub const MAX_PAPER_ROWS: usize = 300;

/// How a row's text is coloured.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Tone {
    Ink = 0,
    Muted = 1,
    Good = 2,
    Bad = 3,
    Off = 4,
    Title = 5,
}

impl Tone {
    pub(super) fn from_u8(v: u8) -> Option<Tone> {
        [Tone::Ink, Tone::Muted, Tone::Good, Tone::Bad, Tone::Off, Tone::Title].into_iter().find(|t| *t as u8 == v)
    }

    /// A health or capacity share as a tone: red below a third, green from two thirds.
    pub fn of_share(pct: u8) -> Tone {
        match pct {
            0..=33 => Tone::Bad,
            34..=66 => Tone::Ink,
            _ => Tone::Good,
        }
    }
}

/// A body part's state as a row shows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum PartState {
    Natural = 0,
    Missing = 1,
    Fitted = 2,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Row {
    /// A section title.
    Header(Txt),
    Text { text: Txt, tone: Tone },
    /// A label left and a value right.
    Pair { left: Txt, right: Txt, tone: Tone },
    /// A labelled bar: `pct` 0..=100 and the number shown at the right.
    Meter { label: Txt, value: Txt, pct: u8, tone: Tone },
    /// A body part: indented by `depth`, a health share, its state; `note` names the fitted item.
    /// Pressing it (`act`) opens what can be done to it.
    Part { label: Txt, depth: u8, pct: u8, state: PartState, note: Option<Txt>, act: bool },
    /// A two-line entry (a bill, a request, a work order). `act`: pressing it does something.
    Item { title: Txt, sub: Txt, tone: Tone, act: bool },
    /// A button. With a `lead` the row reads "lead ... [label]" (the button small, at the right edge);
    /// without, the button is wide at the left. A disabled one explains itself in its tooltip.
    Button { lead: Option<Txt>, label: Txt, tip: Option<Txt>, enabled: bool, marked: bool },
    /// A skill: its level, and the work priority (0 off, 1..=4) the press steps; a flame marks a passion; `why` tells why it is dead.
    Skill { name: Txt, level: u8, prio: u8, xp: u32, act: bool, passion: Passion, why: Option<Txt> },
    /// A line with an item's icon: a name (and an optional second line), a value at the right and up to
    /// two buttons, which stand for the row's one click (the second may press it as a right click).
    Goods { icon: String, title: Txt, sub: Txt, value: Txt, tone: Tone, buttons: Vec<RowButton>, tip: Option<Txt> },
    /// A plain label that explains itself under the pointer (a trait); pressing it does nothing.
    Hint { text: Txt, tip: Txt },
    /// A two-sided trade row: colony count left, price, buy/sell quantity controls, trader count right.
    Trade {
        icon: String,
        title: Txt,
        colony: u32,
        trader: u32,
        price: Txt,
        price_tone: Tone,
        qty: i32,
        accepted: bool,
        enabled: bool,
        tip: Option<Txt>,
    },
    Build {
        icon: String,
        title: Txt,
        cost: Txt,
        lock: Option<Txt>,
        tip: Option<Txt>,
        act: bool,
    },
    PlacedOrder {
        title: Txt,
        sub: Txt,
        priority: i32,
        can_cancel: bool,
        manage: bool,
        /// How much of it stands, in percent.
        pct: u8,
        tip: Option<Txt>,
    },
    /// Cards side by side: each a small figure with its caption, and a click of its own.
    Tiles(Vec<Tile>),
    /// A named setting with its options side by side, the chosen one marked; or an entry with several buttons.
    /// Each option has a click of its own.
    Choice { icon: String, title: Txt, sub: Txt, tone: Tone, options: Vec<RowButton>, tip: Option<Txt> },
    /// Status badges, on as many lines as they need.
    Pills(Vec<Pill>),
    /// What an empty list shows: what is missing, and what to do about it.
    Empty { icon: String, title: Txt, hint: Txt },
}

/// One card of a [`Row::Tiles`].
#[derive(Clone, Debug, PartialEq)]
pub struct Tile {
    /// An item id, a window texture's name, or empty.
    pub icon: String,
    pub label: Txt,
    pub value: Txt,
    pub tone: Tone,
    /// A bar under the value, 0..=100.
    pub pct: Option<u8>,
    pub tip: Option<Txt>,
    /// Pressing the card does something.
    pub act: bool,
}

impl Tile {
    pub fn new(icon: &str, label: Txt, value: Txt) -> Tile {
        Tile { icon: icon.to_owned(), label, value, tone: Tone::Ink, pct: None, tip: None, act: false }
    }

    pub fn tone(mut self, tone: Tone) -> Tile {
        self.tone = tone;
        self
    }

    /// A bar at `pct`, in the tile's tone.
    pub fn bar(mut self, pct: u8) -> Tile {
        self.pct = Some(pct.min(100));
        self
    }

    pub fn tip(mut self, tip: Txt) -> Tile {
        self.tip = Some(tip);
        self
    }
}

/// One badge of a [`Row::Pills`].
#[derive(Clone, Debug, PartialEq)]
pub struct Pill {
    pub label: Txt,
    pub tone: Tone,
    pub tip: Option<Txt>,
}

impl Pill {
    pub fn new(label: Txt, tone: Tone) -> Pill {
        Pill { label, tone, tip: None }
    }

    pub fn tip(mut self, tip: Txt) -> Pill {
        self.tip = Some(tip);
        self
    }

    pub fn write(&self, w: &mut Writer) {
        self.label.write(w);
        w.u8(self.tone as u8);
        write_opt(w, &self.tip);
    }

    pub fn read(r: &mut Reader) -> Option<Pill> {
        Some(Pill { label: Txt::read(r, 0)?, tone: Tone::from_u8(r.u8()?)?, tip: read_opt(r)? })
    }
}

/// The most cards one row has.
pub const MAX_TILES: usize = 4;
/// The most options one row has: a button id's row keeps three bits for them ([`super::ids::Act::Cell`]).
pub const MAX_OPTIONS: usize = 8;
/// The most badges one row has.
pub const MAX_PILLS: usize = 16;

/// A button of a [`Row::Goods`] or an option of a [`Row::Choice`].
#[derive(Clone, Debug, PartialEq)]
pub struct RowButton {
    pub label: Txt,
    pub tip: Option<Txt>,
    /// Pressing it sends the row's click as a right click.
    pub right: bool,
    pub enabled: bool,
    pub marked: bool,
}

/// The most buttons one row has.
pub const MAX_ROW_BUTTONS: usize = 2;

impl Row {
    pub fn text(text: Txt, tone: Tone) -> Row {
        Row::Text { text, tone }
    }

    pub fn pair(left: Txt, right: Txt) -> Row {
        Row::Pair { left, right, tone: Tone::Ink }
    }

    /// Whether pressing the row sends a button id.
    pub fn pressable(&self) -> bool {
        match self {
            Row::Header(_) | Row::Text { .. } | Row::Pair { .. } | Row::Meter { .. } | Row::Hint { .. } => false,
            Row::Part { act, .. } | Row::Item { act, .. } | Row::Skill { act, .. } | Row::Build { act, .. } => *act,
            Row::Button { .. } => true,
            Row::Goods { buttons, .. } => buttons.iter().any(|b| b.enabled),
            Row::Trade { accepted, enabled, colony, trader, .. } => *accepted && *enabled && (*colony > 0 || *trader > 0),
            Row::PlacedOrder { manage, .. } => *manage,
            // Their cards and options are pressed one by one ([`super::ids::Act::Cell`]).
            Row::Tiles(_) | Row::Choice { .. } | Row::Pills(_) | Row::Empty { .. } => false,
        }
    }

    /// Whether pressing the row's `cell`th card or option sends a button id.
    pub fn cell_pressable(&self, cell: usize) -> bool {
        match self {
            Row::Tiles(tiles) => tiles.get(cell).is_some_and(|t| t.act),
            Row::Choice { options, .. } => options.get(cell).is_some_and(|o| o.enabled),
            _ => false,
        }
    }

    /// The lang keys the row's texts use.
    pub fn keys(&self, out: &mut Vec<String>) {
        match self {
            Row::Header(t) | Row::Text { text: t, .. } => t.keys(out),
            Row::Pair { left, right, .. } => {
                left.keys(out);
                right.keys(out);
            }
            Row::Meter { label, value, .. } => {
                label.keys(out);
                value.keys(out);
            }
            Row::Part { label, note, .. } => {
                label.keys(out);
                note.iter().for_each(|n| n.keys(out));
            }
            Row::Item { title, sub, .. } => {
                title.keys(out);
                sub.keys(out);
            }
            Row::Button { lead, label, tip, .. } => {
                label.keys(out);
                lead.iter().chain(tip.iter()).for_each(|t| t.keys(out));
            }
            Row::Skill { name, why, .. } => {
                name.keys(out);
                why.iter().for_each(|t| t.keys(out));
            }
            Row::Hint { text, tip } => {
                text.keys(out);
                tip.keys(out);
            }
            Row::Goods { title, sub, value, buttons, tip, .. } => {
                title.keys(out);
                sub.keys(out);
                value.keys(out);
                tip.iter().for_each(|t| t.keys(out));
                for b in buttons {
                    b.label.keys(out);
                    b.tip.iter().for_each(|t| t.keys(out));
                }
            }
            Row::Trade { title, price, tip, .. } => {
                title.keys(out);
                price.keys(out);
                tip.iter().for_each(|t| t.keys(out));
            }
            Row::Build { title, cost, lock, tip, .. } => {
                title.keys(out);
                cost.keys(out);
                lock.iter().chain(tip.iter()).for_each(|t| t.keys(out));
            }
            Row::PlacedOrder { title, sub, tip, .. } => {
                title.keys(out);
                sub.keys(out);
                tip.iter().for_each(|t| t.keys(out));
            }
            Row::Tiles(tiles) => {
                for t in tiles {
                    t.label.keys(out);
                    t.value.keys(out);
                    t.tip.iter().for_each(|t| t.keys(out));
                }
            }
            Row::Choice { title, sub, options, tip, .. } => {
                title.keys(out);
                sub.keys(out);
                tip.iter().for_each(|t| t.keys(out));
                for o in options {
                    o.label.keys(out);
                    o.tip.iter().for_each(|t| t.keys(out));
                }
            }
            Row::Pills(pills) => {
                for p in pills {
                    p.label.keys(out);
                    p.tip.iter().for_each(|t| t.keys(out));
                }
            }
            Row::Empty { title, hint, .. } => {
                title.keys(out);
                hint.keys(out);
            }
        }
    }

    pub(super) fn write(&self, w: &mut Writer) {
        match self {
            Row::Header(t) => {
                w.u8(0);
                t.write(w);
            }
            Row::Text { text, tone } => {
                w.u8(1);
                text.write(w);
                w.u8(*tone as u8);
            }
            Row::Pair { left, right, tone } => {
                w.u8(2);
                left.write(w);
                right.write(w);
                w.u8(*tone as u8);
            }
            Row::Meter { label, value, pct, tone } => {
                w.u8(3);
                label.write(w);
                value.write(w);
                w.u8(*pct);
                w.u8(*tone as u8);
            }
            Row::Part { label, depth, pct, state, note, act } => {
                w.u8(4);
                label.write(w);
                w.u8(*depth);
                w.u8(*pct);
                w.u8(*state as u8);
                write_opt(w, note);
                w.bool(*act);
            }
            Row::Item { title, sub, tone, act } => {
                w.u8(5);
                title.write(w);
                sub.write(w);
                w.u8(*tone as u8);
                w.bool(*act);
            }
            Row::Button { lead, label, tip, enabled, marked } => {
                w.u8(6);
                label.write(w);
                write_opt(w, lead);
                write_opt(w, tip);
                w.bool(*enabled);
                w.bool(*marked);
            }
            Row::Skill { name, level, prio, xp, act, passion, why } => {
                w.u8(7);
                name.write(w);
                w.u8(*level);
                w.u8(*prio);
                w.u32(*xp);
                w.bool(*act);
                w.u8(*passion as u8);
                write_opt(w, why);
            }
            Row::Goods { icon, title, sub, value, tone, buttons, tip } => {
                w.u8(8);
                w.str(icon);
                title.write(w);
                sub.write(w);
                value.write(w);
                w.u8(*tone as u8);
                write_buttons(w, buttons, MAX_ROW_BUTTONS);
                write_opt(w, tip);
            }
            Row::Hint { text, tip } => {
                w.u8(9);
                text.write(w);
                tip.write(w);
            }
            Row::Trade { icon, title, colony, trader, price, price_tone, qty, accepted, enabled, tip } => {
                w.u8(10);
                w.str(icon);
                title.write(w);
                w.u32(*colony);
                w.u32(*trader);
                price.write(w);
                w.u8(*price_tone as u8);
                w.u32(*qty as u32);
                w.bool(*accepted);
                w.bool(*enabled);
                write_opt(w, tip);
            }
            Row::Build { icon, title, cost, lock, tip, act } => {
                w.u8(11);
                w.str(icon);
                title.write(w);
                cost.write(w);
                write_opt(w, lock);
                write_opt(w, tip);
                w.bool(*act);
            }
            Row::PlacedOrder { title, sub, priority, can_cancel, manage, pct, tip } => {
                w.u8(12);
                title.write(w);
                sub.write(w);
                w.i32(*priority);
                w.bool(*can_cancel);
                w.bool(*manage);
                w.u8((*pct).min(100));
                write_opt(w, tip);
            }
            Row::Tiles(tiles) => {
                w.u8(13);
                w.u8(tiles.len().min(MAX_TILES) as u8);
                for t in tiles.iter().take(MAX_TILES) {
                    w.str(&t.icon);
                    t.label.write(w);
                    t.value.write(w);
                    w.u8(t.tone as u8);
                    w.bool(t.pct.is_some());
                    w.u8(t.pct.unwrap_or(0));
                    write_opt(w, &t.tip);
                    w.bool(t.act);
                }
            }
            Row::Choice { icon, title, sub, tone, options, tip } => {
                w.u8(14);
                w.str(icon);
                title.write(w);
                sub.write(w);
                w.u8(*tone as u8);
                write_buttons(w, options, MAX_OPTIONS);
                write_opt(w, tip);
            }
            Row::Pills(pills) => {
                w.u8(15);
                w.u8(pills.len().min(MAX_PILLS) as u8);
                for p in pills.iter().take(MAX_PILLS) {
                    p.write(w);
                }
            }
            Row::Empty { icon, title, hint } => {
                w.u8(16);
                w.str(icon);
                title.write(w);
                hint.write(w);
            }
        }
    }

    pub(super) fn read(r: &mut Reader) -> Option<Row> {
        let tone = |r: &mut Reader| Tone::from_u8(r.u8()?);
        Some(match r.u8()? {
            0 => Row::Header(Txt::read(r, 0)?),
            1 => Row::Text { text: Txt::read(r, 0)?, tone: tone(r)? },
            2 => Row::Pair { left: Txt::read(r, 0)?, right: Txt::read(r, 0)?, tone: tone(r)? },
            3 => Row::Meter { label: Txt::read(r, 0)?, value: Txt::read(r, 0)?, pct: r.u8()?, tone: tone(r)? },
            4 => Row::Part {
                label: Txt::read(r, 0)?,
                depth: r.u8()?,
                pct: r.u8()?,
                state: match r.u8()? {
                    0 => PartState::Natural,
                    1 => PartState::Missing,
                    2 => PartState::Fitted,
                    _ => return None,
                },
                note: read_opt(r)?,
                act: r.bool()?,
            },
            5 => Row::Item { title: Txt::read(r, 0)?, sub: Txt::read(r, 0)?, tone: tone(r)?, act: r.bool()? },
            6 => Row::Button { label: Txt::read(r, 0)?, lead: read_opt(r)?, tip: read_opt(r)?, enabled: r.bool()?, marked: r.bool()? },
            7 => Row::Skill { name: Txt::read(r, 0)?, level: r.u8()?, prio: r.u8()?, xp: r.u32()?, act: r.bool()?, passion: passion(r)?, why: read_opt(r)? },
            8 => {
                let (icon, title, sub, value, tone) = (r.str()?, Txt::read(r, 0)?, Txt::read(r, 0)?, Txt::read(r, 0)?, tone(r)?);
                let buttons = read_buttons(r, MAX_ROW_BUTTONS)?;
                let tip = read_opt(r)?;
                Row::Goods { icon, title, sub, value, tone, buttons, tip }
            }
            9 => Row::Hint { text: Txt::read(r, 0)?, tip: Txt::read(r, 0)? },
            10 => Row::Trade {
                icon: r.str()?,
                title: Txt::read(r, 0)?,
                colony: r.u32()?,
                trader: r.u32()?,
                price: Txt::read(r, 0)?,
                price_tone: tone(r)?,
                qty: r.u32()? as i32,
                accepted: r.bool()?,
                enabled: r.bool()?,
                tip: read_opt(r)?,
            },
            11 => Row::Build {
                icon: r.str()?,
                title: Txt::read(r, 0)?,
                cost: Txt::read(r, 0)?,
                lock: read_opt(r)?,
                tip: read_opt(r)?,
                act: r.bool()?,
            },
            12 => Row::PlacedOrder {
                title: Txt::read(r, 0)?,
                sub: Txt::read(r, 0)?,
                priority: r.i32()?,
                can_cancel: r.bool()?,
                manage: r.bool()?,
                pct: r.u8().filter(|p| *p <= 100)?,
                tip: read_opt(r)?,
            },
            13 => {
                let n = usize::from(r.u8()?);
                if n > MAX_TILES {
                    return None;
                }
                Row::Tiles(
                    (0..n)
                        .map(|_| {
                            let (icon, label, value, tone) = (r.str()?, Txt::read(r, 0)?, Txt::read(r, 0)?, tone(r)?);
                            let (bar, pct) = (r.bool()?, r.u8()?);
                            Some(Tile { icon, label, value, tone, pct: bar.then_some(pct), tip: read_opt(r)?, act: r.bool()? })
                        })
                        .collect::<Option<Vec<_>>>()?,
                )
            }
            14 => {
                let (icon, title, sub, tone) = (r.str()?, Txt::read(r, 0)?, Txt::read(r, 0)?, tone(r)?);
                let options = read_buttons(r, MAX_OPTIONS)?;
                Row::Choice { icon, title, sub, tone, options, tip: read_opt(r)? }
            }
            15 => {
                let n = usize::from(r.u8()?);
                if n > MAX_PILLS {
                    return None;
                }
                Row::Pills((0..n).map(|_| Pill::read(r)).collect::<Option<Vec<_>>>()?)
            }
            16 => Row::Empty { icon: r.str()?, title: Txt::read(r, 0)?, hint: Txt::read(r, 0)? },
            _ => return None,
        })
    }
}

fn write_buttons(w: &mut Writer, buttons: &[RowButton], most: usize) {
    w.u8(buttons.len().min(most) as u8);
    for b in buttons.iter().take(most) {
        b.label.write(w);
        write_opt(w, &b.tip);
        w.bool(b.right);
        w.bool(b.enabled);
        w.bool(b.marked);
    }
}

fn read_buttons(r: &mut Reader, most: usize) -> Option<Vec<RowButton>> {
    let n = usize::from(r.u8()?);
    if n > most {
        return None;
    }
    (0..n).map(|_| Some(RowButton { label: Txt::read(r, 0)?, tip: read_opt(r)?, right: r.bool()?, enabled: r.bool()?, marked: r.bool()? })).collect()
}

fn write_opt(w: &mut Writer, t: &Option<Txt>) {
    match t {
        Some(t) => {
            w.bool(true);
            t.write(w);
        }
        None => w.bool(false),
    }
}

fn passion(r: &mut Reader) -> Option<Passion> {
    Some(match r.u8()? {
        0 => Passion::None,
        1 => Passion::Interested,
        2 => Passion::Burning,
        _ => return None,
    })
}

fn read_opt(r: &mut Reader) -> Option<Option<Txt>> {
    if r.bool()? { Some(Some(Txt::read(r, 0)?)) } else { Some(None) }
}

/// One tab of a paper window.
#[derive(Clone, Debug, PartialEq)]
pub struct PaperView {
    pub offer_base: u32,
    /// The slot of the tab shown (`registry::tabs`).
    pub tab: u8,
    /// The header strip's text.
    pub title: Txt,
    /// The line under it (a state, a mood).
    pub sub: Txt,
    /// Every row of the list is this high (GUI pixels).
    pub row_h: u8,
    pub rows: Vec<Row>,
    /// Where the Back button goes is the server's business; the window only draws it.
    pub back: bool,
}

impl PaperView {
    pub(super) fn write(&self, w: &mut Writer) {
        w.u32(self.offer_base);
        w.u8(self.tab);
        self.title.write(w);
        self.sub.write(w);
        w.u8(self.row_h);
        w.bool(self.back);
        w.u16(self.rows.len().min(MAX_PAPER_ROWS) as u16);
        for r in self.rows.iter().take(MAX_PAPER_ROWS) {
            r.write(w);
        }
    }

    pub(super) fn read(r: &mut Reader) -> Option<PaperView> {
        let offer_base = r.u32()?;
        let tab = r.u8()?;
        let title = Txt::read(r, 0)?;
        let sub = Txt::read(r, 0)?;
        let row_h = r.u8()?;
        let back = r.bool()?;
        let n = r.count(2)?;
        let mut rows = Vec::with_capacity(n);
        for _ in 0..n {
            rows.push(Row::read(r)?);
        }
        (row_h >= 8).then_some(PaperView { offer_base, tab, title, sub, row_h, rows, back })
    }
}

/// The server's builder of a tab's list: the rows and, beside them, the click each stands for.
pub struct Rows<'a> {
    pub camp: &'a crate::core::camp::Camp,
    pub viewer: u128,
    pub rows: Vec<Row>,
    pub clicks: Vec<Click>,
}

impl<'a> Rows<'a> {
    pub fn new(camp: &'a crate::core::camp::Camp, viewer: u128) -> Self {
        Rows { camp, viewer, rows: Vec::new(), clicks: Vec::new() }
    }

    /// A row that isn't a button.
    pub fn push(&mut self, row: Row) {
        self.rows.push(row);
        self.clicks.push(crate::core::screens::Click::Nothing);
    }

    /// A row that stands for `click`.
    pub fn act(&mut self, row: Row, click: crate::core::screens::Click) {
        self.rows.push(row);
        self.clicks.push(click);
    }

    /// Whether the viewer may do `click` (the server checks again when it is pressed).
    pub fn allowed(&self, click: &crate::core::screens::Click) -> bool {
        self.refusal(click).is_none()
    }

    /// Why the viewer may not do `click`, naming the permission their rank needs; `None` when they may.
    pub fn refusal(&self, click: &crate::core::screens::Click) -> Option<Txt> {
        match click {
            // Command over the drafted goes by a rank of its own (rule `draft_permission_rank`), and not everybody can be drafted.
            Click::Draft { id, on } => return self.camp.draft_refusal(self.viewer, *id, *on, false).map(|why| Txt::from(why.line())),
            Click::UseDevice { .. } if !self.camp.may_draft(self.viewer, false) => return Some(Txt::from(crate::core::utility_gear::GearRefusal::NotAllowed.line())),
            _ if crate::core::screens::may_click(self.camp, self.viewer, click) => return None,
            _ => {}
        }
        Some(lacks(crate::core::screens::click_needs(click)?))
    }

    /// Why the viewer's rank may not do what takes the right `need`; `None` when it may.
    pub fn needs(&self, need: Action) -> Option<Txt> {
        (!self.camp.can(self.viewer, need)).then(|| lacks(need))
    }

    /// A button for `click`: drawn disabled when the rank lacks the right or `ok` is false (`tip` says why).
    pub fn button(&mut self, lead: Option<Txt>, label: Txt, tip: Option<Txt>, click: crate::core::screens::Click, ok: bool, marked: bool) {
        let refused = self.refusal(&click);
        let enabled = ok && refused.is_none();
        self.act(Row::Button { lead, label, tip: refused.or(tip), enabled, marked }, click);
    }

    /// Cards, at most `per` to a row (and never more than [`MAX_TILES`]). A card whose click is `Nothing` only shows.
    pub fn tiles(&mut self, per: usize, tiles: Vec<(Tile, Click)>) {
        let per = per.clamp(1, MAX_TILES);
        let mut tiles = tiles.into_iter().peekable();
        while tiles.peek().is_some() {
            let (mut row, mut clicks) = (Vec::new(), Vec::new());
            for (mut tile, click) in tiles.by_ref().take(per) {
                tile.act = click != Click::Nothing && self.allowed(&click);
                if click != Click::Nothing && !tile.act {
                    tile.tip = self.refusal(&click).or(tile.tip);
                }
                row.push(tile);
                clicks.push(click);
            }
            let act = clicks.iter().any(|c| *c != Click::Nothing);
            self.act(Row::Tiles(row), if act { Click::Many(clicks) } else { Click::Nothing });
        }
    }

    /// One setting on one row: its options side by side.
    pub fn choice(&mut self, title: Txt, tip: Option<Txt>, options: Vec<Opt>) {
        self.entry("", title, Txt::lit(""), Tone::Muted, tip, options);
    }

    /// An entry of a list with its buttons side by side (past [`MAX_OPTIONS`] they take another row).
    pub fn entry(&mut self, icon: &str, title: Txt, sub: Txt, tone: Tone, tip: Option<Txt>, options: Vec<Opt>) {
        let mut head = Some((icon.to_owned(), title, sub, tip));
        let mut options = options.into_iter().peekable();
        while head.is_some() || options.peek().is_some() {
            let (mut shown, mut clicks) = (Vec::new(), Vec::new());
            for o in options.by_ref().take(MAX_OPTIONS) {
                let refused = if o.anyone { None } else { self.refusal(&o.click) };
                shown.push(RowButton { label: o.label, enabled: o.ok && refused.is_none(), tip: refused.or(o.tip), right: o.right, marked: o.marked });
                clicks.push(o.click);
            }
            let (icon, title, sub, tip) = head.take().unwrap_or_else(|| (String::new(), Txt::lit(""), Txt::lit(""), None));
            let click = if clicks.is_empty() { Click::Nothing } else { Click::Many(clicks) };
            self.act(Row::Choice { icon, title, sub, tone, options: shown, tip }, click);
        }
    }

    pub fn pills(&mut self, pills: Vec<Pill>) {
        for chunk in pills.chunks(MAX_PILLS) {
            self.push(Row::Pills(chunk.to_vec()));
        }
    }

    /// What a list without entries shows.
    pub fn empty(&mut self, icon: &str, title: &str, hint: &str) {
        self.push(Row::Empty { icon: icon.to_owned(), title: Txt::key(title), hint: Txt::key(hint) });
    }
}

fn lacks(need: Action) -> Txt {
    Txt::Key { key: "ui.foundry_settlements.needs_permission".into(), args: vec![Txt::key(&format!("perm.action.{}", need.key()))] }
}

/// An option of [`Rows::choice`] or a button of [`Rows::entry`], with the click it stands for.
#[derive(Clone, Debug, PartialEq)]
pub struct Opt {
    pub label: Txt,
    pub tip: Option<Txt>,
    pub click: Click,
    pub ok: bool,
    pub right: bool,
    pub marked: bool,
    pub anyone: bool,
}

impl Opt {
    pub fn new(label: Txt, click: Click) -> Opt {
        Opt { label, tip: None, click, ok: true, right: false, marked: false, anyone: false }
    }

    /// A switch: "On" (the marked look) or "Off".
    pub fn switch(on: bool, click: Click) -> Opt {
        Opt::new(Txt::key(if on { "ui.foundry_settlements.switch_on" } else { "ui.foundry_settlements.switch_off" }), click).marked(on)
    }

    /// Not a change to the colony: every rank may press it.
    pub fn anyone(mut self) -> Opt {
        self.anyone = true;
        self
    }

    pub fn tip(mut self, tip: Txt) -> Opt {
        self.tip = Some(tip);
        self
    }

    /// Greyed out unless `ok`; `why` then replaces the tip.
    pub fn ok_or(mut self, ok: bool, why: Txt) -> Opt {
        if !ok {
            (self.ok, self.tip) = (false, Some(why));
        }
        self
    }

    /// Greyed out when there is a reason against it, which then replaces the tip.
    pub fn unless(self, why: Option<Txt>) -> Opt {
        match why {
            Some(why) => self.ok_or(false, why),
            None => self,
        }
    }

    /// Greyed out for a viewer who may not at all; `why` says it instead of the missing right's name.
    pub fn denied(self, why: Option<&Txt>) -> Opt {
        match why {
            Some(why) => Opt { anyone: true, ..self.ok_or(false, why.clone()) },
            None => self,
        }
    }

    /// Whether it is the chosen one.
    pub fn marked(mut self, marked: bool) -> Opt {
        self.marked = marked;
        self
    }

    /// Pressing it counts as a right click.
    pub fn right(mut self) -> Opt {
        self.right = true;
        self
    }
}

/// Every click of a list with where it stands: the row, and its card or option if the row has several.
pub fn placed(clicks: &[Click]) -> impl Iterator<Item = (usize, Option<usize>, &Click)> {
    clicks.iter().enumerate().flat_map(|(row, click)| match click {
        Click::Many(cells) => cells.iter().enumerate().map(|(k, c)| (row, Some(k), c)).collect::<Vec<_>>(),
        one => vec![(row, None, one)],
    })
}

/// The targets of a paper window: the clicks of its rows (nothing else is kept).
pub fn targets(screen: crate::core::screens::Screen, rows: Vec<crate::core::screens::Click>) -> super::build::Targets {
    super::build::Targets { screen, citizens: Vec::new(), prisoners: Vec::new(), guests: Vec::new(), players: Vec::new(), rank: 0, rows, ext: Default::default() }
}
