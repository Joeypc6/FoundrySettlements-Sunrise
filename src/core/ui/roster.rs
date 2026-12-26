//! The Colonists page's list on the wire. A settlement may hold 500 colonists ([`crate::core::research_effects`]) and
//! each needs a card, so texts many of them share (jobs, states, titles, what they are doing) are sent once.

use super::paper::{Pill, Tone};
use super::view::Txt;
use super::wire::{MAX_STR, Reader, Writer};
use std::collections::HashMap;

/// The most colonists listed.
pub const MAX_CITIZENS: usize = 500;
/// The most bytes the list may take, under the window's [`super::view::MAX_BYTES`].
pub const BUDGET: usize = 26_000;
/// The most bytes one shared text may take: a longer one is left out, so a reader never copies much per card.
const MAX_SHARED: usize = 1_024;
const NONE: u16 = u16::MAX;
/// A card without its name: the title, the job, the mood, the health, the food and the state with its tooltip.
const CARD: usize = 2 + 2 + 2 + 4 + 5 + 1 + 2 + 1 + 2;

#[derive(Clone, Debug, PartialEq)]
pub struct CitizenRow {
    pub name: String,
    /// The title they carry (`titles.rs`).
    pub title: Option<Txt>,
    pub job: Txt,
    pub mood: i32,
    pub health: Option<(u16, u16)>,
    pub food: u8,
    /// What they are up to (`state::state`); its tooltip is left out when a big roster has no room for it.
    pub state: Pill,
}

impl CitizenRow {
    /// The name with its title, as `Camp::shown_name` says it.
    pub fn shown_name(&self) -> Txt {
        let name = Txt::lit(self.name.clone());
        match &self.title {
            None => name,
            Some(title) => Txt::Key { key: "message.foundry_settlements.titled_name".into(), args: vec![name, title.clone()] },
        }
    }

    fn texts(&self) -> impl Iterator<Item = &Txt> {
        self.title.iter().chain([&self.job, &self.state.label])
    }

    fn bytes(&self) -> usize {
        CARD + self.name.len().min(MAX_STR)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Citizens {
    pub rows: Vec<CitizenRow>,
    /// Colonists left out because the window's byte budget is full.
    pub more: u16,
}

/// The texts sent once, in the order the cards first use them.
#[derive(Default)]
struct Shared {
    texts: Writer,
    index: HashMap<Vec<u8>, u16>,
}

impl Shared {
    fn encoded(text: &Txt) -> Vec<u8> {
        let mut w = Writer::default();
        text.write(&mut w);
        w.buf
    }

    /// The bytes `text` would add.
    fn cost(&self, text: &Txt) -> usize {
        let bytes = Self::encoded(text);
        if self.index.contains_key(&bytes) { 0 } else { bytes.len() }
    }

    fn add(&mut self, text: &Txt) -> u16 {
        let bytes = Self::encoded(text);
        if bytes.len() > MAX_SHARED {
            return NONE;
        }
        if let Some(&at) = self.index.get(&bytes) {
            return at;
        }
        // Never near the limit: a card brings four at most.
        let at = self.index.len() as u16;
        self.texts.buf.extend_from_slice(&bytes);
        self.index.insert(bytes, at);
        at
    }
}

impl Citizens {
    /// The first of `all` that fit the byte budget. What they are doing goes before anybody is left out.
    pub fn fitting(mut rows: Vec<CitizenRow>) -> Citizens {
        let mut shared = Shared::default();
        let (mut bytes, mut keep) = (0, 0);
        for row in rows.iter().take(MAX_CITIZENS) {
            bytes += row.bytes();
            for text in row.texts() {
                shared.add(text);
            }
            if bytes + shared.texts.buf.len() > BUDGET {
                break;
            }
            keep += 1;
        }
        let more = (rows.len() - keep).min(usize::from(u16::MAX)) as u16;
        rows.truncate(keep);
        for row in &mut rows {
            let Some(tip) = &row.state.tip else { continue };
            if bytes + shared.texts.buf.len() + shared.cost(tip) > BUDGET || shared.add(tip) == NONE {
                row.state.tip = None;
            }
        }
        Citizens { rows, more }
    }

    pub(super) fn write(&self, w: &mut Writer) {
        let mut shared = Shared::default();
        let mut cards = Writer::default();
        let rows = &self.rows[..self.rows.len().min(MAX_CITIZENS)];
        for c in rows {
            cards.str(&c.name);
            cards.u16(c.title.as_ref().map_or(NONE, |t| shared.add(t)));
            cards.u16(shared.add(&c.job));
            cards.i32(c.mood);
            let (h, m) = c.health.unwrap_or_default();
            cards.bool(c.health.is_some());
            cards.u16(h);
            cards.u16(m);
            cards.u8(c.food);
            cards.u16(shared.add(&c.state.label));
            cards.u8(c.state.tone as u8);
            cards.u16(c.state.tip.as_ref().map_or(NONE, |t| shared.add(t)));
        }
        w.u16(shared.index.len() as u16);
        w.buf.extend_from_slice(&shared.texts.buf);
        w.u16(self.more);
        w.u16(rows.len() as u16);
        w.buf.extend_from_slice(&cards.buf);
    }

    pub(super) fn read(r: &mut Reader) -> Option<Citizens> {
        let n = r.count(3)?;
        let mut shared = Vec::with_capacity(n);
        for _ in 0..n {
            let from = r.position();
            shared.push(Txt::read(r, 0)?);
            if r.position() - from > MAX_SHARED {
                return None;
            }
        }
        // An index past the texts makes the whole list bad.
        let text = |at: u16| if at == NONE { Some(None) } else { shared.get(usize::from(at)).cloned().map(Some) };
        let more = r.u16()?;
        let n = r.count(CARD)?;
        if n > MAX_CITIZENS {
            return None;
        }
        let mut rows = Vec::with_capacity(n);
        for _ in 0..n {
            let name = r.str()?;
            let title = text(r.u16()?)?;
            let job = text(r.u16()?)?.unwrap_or_else(|| Txt::lit(""));
            let mood = r.i32()?;
            let healthy = r.bool()?;
            let health = (r.u16()?, r.u16()?);
            let food = r.u8()?;
            let label = text(r.u16()?)?.unwrap_or_else(|| Txt::lit(""));
            let tone = Tone::from_u8(r.u8()?)?;
            let tip = text(r.u16()?)?;
            rows.push(CitizenRow { name, title, job, mood, health: healthy.then_some(health), food, state: Pill { label, tone, tip } });
        }
        Some(Citizens { rows, more })
    }
}
