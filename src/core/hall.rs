//! The Colony screen ("hall") as plain data: what the client draws, built from a [`Camp`] by a pure
//! function, and the priority changes the client sends back. The engine sends a [`HallView`] as JSON
//! to the client, which draws it itself (`engine/hall.rs`), and applies a [`SetPriority`] here.
//!
//! Work columns come from [`Work::ALL`], so new work types show up without changes here.

use super::camp::{BuildOrder, Camp, Colonist, FULL, Workplace};
use super::blueprint::{self, MAX_TIER};
use super::{Arg, ColonistId, Line, Pos, Work, people};
use serde::{Deserialize, Serialize};

/// A translatable line that survives the network: a lang key, its English template (`%s`
/// placeholders) and the arguments. An empty key is plain text.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Txt {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub key: String,
    pub en: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub args: Vec<Txt>,
}

impl Txt {
    pub fn lit(s: impl Into<String>) -> Txt {
        Txt { key: String::new(), en: s.into(), args: Vec::new() }
    }

    /// The text with `translate` giving each key's template (English when it gives `None`).
    pub fn render(&self, translate: &dyn Fn(&str) -> Option<String>) -> String {
        let template = if self.key.is_empty() { None } else { translate(&self.key) };
        let template = template.as_deref().unwrap_or(&self.en);
        let mut out = String::with_capacity(template.len() + 16);
        let mut args = self.args.iter();
        let mut rest = template;
        while let Some(at) = rest.find("%s") {
            out.push_str(&rest[..at]);
            match args.next() {
                Some(a) => out.push_str(&a.render(translate)),
                None => out.push_str("%s"),
            }
            rest = &rest[at + 2..];
        }
        out.push_str(rest);
        out
    }

    /// Nothing to show.
    pub fn is_empty(&self) -> bool {
        self.key.is_empty() && self.en.is_empty()
    }

    /// The English text, for tests and logs.
    pub fn english(&self) -> String {
        self.render(&|_| None)
    }
}

impl From<&Line> for Txt {
    fn from(l: &Line) -> Txt {
        Txt {
            key: l.key.to_owned(),
            en: l.en.clone(),
            args: l
                .args
                .iter()
                .map(|a| match a {
                    Arg::Str(s) => Txt::lit(s.clone()),
                    Arg::Line(l) => Txt::from(l),
                })
                .collect(),
        }
    }
}

impl From<Line> for Txt {
    fn from(l: Line) -> Txt {
        Txt::from(&l)
    }
}

/// One work column: its id (`Work::name`), its title and its short header.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WorkHead {
    pub id: String,
    pub title: Txt,
    pub short: Txt,
}

/// A trait chip: its name and its effect.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Chip {
    pub name: Txt,
    pub desc: Txt,
}

/// One colonist's row and card.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ColonistView {
    pub id: u32,
    pub name: String,
    /// Its job title, or "Colonist".
    pub role: Txt,
    pub level: u32,
    pub mood: i32,
    pub mood_word: Txt,
    /// Food and rest, 0..1.
    pub food: f32,
    pub rest: f32,
    /// What it is doing now.
    pub doing: Txt,
    /// Priority per work column (0 off, 1-4), in [`HallView::works`] order.
    pub priorities: Vec<u8>,
    /// Columns the player can't change: the work it was hired into (always 1).
    pub locked: Vec<bool>,
    /// Skill level per work column.
    pub skills: Vec<u32>,
    pub traits: Vec<Chip>,
    /// The body's lines (pain, consciousness); empty while it is unhurt.
    #[serde(default)]
    pub body: Vec<Txt>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PowerView {
    pub generation_eu: u32,
    pub demand_eu: u32,
    pub stored_eu: u64,
    pub capacity_eu: u64,
    pub brownout: bool,
    pub shed_count: u32,
    pub burnt_cables: u32,
    pub broken_machines: u32,
}

impl PowerView {
    pub fn has_grid(&self) -> bool {
        self.generation_eu > 0 || self.demand_eu > 0 || self.capacity_eu > 0 || self.brownout || self.burnt_cables > 0 || self.broken_machines > 0
    }
}

pub fn power_view(camp: &Camp) -> PowerView {
    let p = &camp.rt.power;
    PowerView {
        generation_eu: p.generation_eu,
        demand_eu: p.demand_eu,
        stored_eu: p.stored_eu,
        capacity_eu: p.capacity_eu,
        brownout: p.brownout,
        shed_count: p.shed_count,
        burnt_cables: p.burnt_cables,
        broken_machines: p.broken_machines,
    }
}

pub fn power_readout(p: &PowerView) -> Txt {
    if p.brownout {
        crate::line!(
            "screen.foundry_settlements.hall_power_brownout",
            "Power: %s/%s EU/t · Stored %s/%s EU · BROWNOUT (%s shed)",
            p.generation_eu,
            p.demand_eu,
            p.stored_eu,
            p.capacity_eu,
            p.shed_count
        )
        .into()
    } else {
        crate::line!(
            "screen.foundry_settlements.hall_power_ok",
            "Power: %s/%s EU/t · Stored %s/%s EU · OK",
            p.generation_eu,
            p.demand_eu,
            p.stored_eu,
            p.capacity_eu
        )
        .into()
    }
}

/// Everything the Colony screen shows.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HallView {
    /// The camp's leader (a UUID as decimal) and name: which camp a change is for.
    pub owner: String,
    pub camp: String,
    pub cap: u32,
    pub works: Vec<WorkHead>,
    pub colonists: Vec<ColonistView>,
    /// Open the screen (a command or the town hall), rather than refresh one already open.
    #[serde(default)]
    pub open: bool,
    /// Why the last change was refused (empty when it wasn't).
    #[serde(default)]
    pub note: Txt,
    /// The colony's huts (built, being built or ordered).
    #[serde(default)]
    pub huts: Vec<HutView>,
    /// Open on this hut's page (its hut block was used).
    #[serde(default)]
    pub focus: Option<Pos>,
    #[serde(default)]
    pub power: PowerView,
}

/// A hut on the Huts page (MineColonies' hut window: level, state, workers, hiring, upgrade).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HutView {
    /// Its hut block (the building's origin).
    pub at: Pos,
    pub title: Txt,
    /// 0 while its first level is being built.
    pub level: u8,
    pub max: u8,
    pub style: String,
    pub state: Txt,
    /// Its workers (id, name) and how many it has room for (0: no workers, e.g. a residence).
    pub workers: Vec<(u32, String)>,
    pub room: u32,
    /// Colonists without a job, best at its work first: (id, name, skill).
    pub candidates: Vec<(u32, String, u32)>,
    pub can_upgrade: bool,
}

/// The building a blueprint is (a work's name, `residence` or `townhall`) and its level.
pub(crate) fn building_level(name: &str) -> Option<(String, u8)> {
    if let Some((w, t)) = name.rsplit_once("_hut_") {
        return Some((w.to_owned(), t.parse().ok()?));
    }
    let (b, l) = name.rsplit_once('_')?;
    (matches!(b, "residence" | "townhall") || super::building::OTHER.iter().any(|(i, _)| *i == b)).then_some(())?;
    Some((b.to_owned(), l.parse().ok()?))
}

pub(crate) fn hut_title(building: &str) -> Txt {
    let (key, en) = match building {
        "townhall" => ("block.foundry_settlements.town_hall".to_owned(), "Town Hall".to_owned()),
        "residence" => ("block.foundry_settlements.hut_residence".to_owned(), "Residence".to_owned()),
        w => match super::building::canonical(w) {
            Some(id) => (format!("block.foundry_settlements.hut_{id}"), super::building::title(&id)),
            None => (format!("block.foundry_settlements.hut_{w}"), w.to_owned()),
        },
    };
    Txt { key, en, args: Vec::new() }
}

pub(crate) fn built_line() -> Line {
    crate::line!("screen.foundry_settlements.hut_built", "Built")
}

/// A workplace's hut, without the hiring candidates.
pub(crate) fn workplace_view(camp: &Camp, wp: &Workplace) -> HutView {
    let state: Line = match wp.upgrading {
        Some(_) => crate::line!("screen.foundry_settlements.hut_upgrading", "Upgrading to level %s", wp.tier + 1),
        None => built_line(),
    };
    HutView {
        at: wp.origin,
        title: hut_title(wp.building_id()),
        level: wp.tier,
        max: MAX_TIER,
        style: wp.style.clone().unwrap_or_default(),
        state: state.into(),
        workers: camp.colonists.iter().filter(|c| c.workplace == Some(wp.id)).map(|c| (c.id.0, c.name.clone())).collect(),
        room: blueprint::workers(wp.tier) as u32,
        candidates: Vec::new(),
        can_upgrade: wp.upgrading.is_none() && wp.tier < MAX_TIER,
    }
}

/// The hut an order for `building` at `level` makes.
pub(crate) fn order_view(o: &BuildOrder, building: &str, level: u8) -> HutView {
    let state: Line = if o.done {
        built_line()
    } else if o.builders.is_empty() {
        crate::line!("screen.foundry_settlements.hut_waiting", "Waiting for a builder (order #%s)", o.id)
    } else {
        crate::line!("screen.foundry_settlements.hut_building", "Being built (order #%s)", o.id)
    };
    HutView {
        at: o.origin,
        title: hut_title(building),
        level: if o.done { level } else { 0 },
        max: MAX_TIER,
        style: o.blueprint.style.clone().unwrap_or_default(),
        state: state.into(),
        workers: Vec::new(),
        room: 0,
        candidates: Vec::new(),
        can_upgrade: false,
    }
}

/// The colony's huts: workplaces, and orders for huts, residences and town halls.
pub fn huts(camp: &Camp) -> Vec<HutView> {
    let mut out: Vec<HutView> = Vec::new();
    for wp in &camp.workplaces {
        let mut candidates: Vec<(u32, String, u32)> = camp.colonists.iter().filter(|c| c.hired.is_none()).map(|c| (c.id.0, c.name.clone(), c.skill(wp.work))).collect();
        candidates.sort_by(|a, b| b.2.cmp(&a.2).then(a.1.cmp(&b.1)));
        out.push(HutView { candidates, ..workplace_view(camp, wp) });
    }
    for o in &camp.orders {
        let Some((building, level)) = building_level(&o.blueprint.name) else { continue };
        if out.iter().any(|h| h.at == o.origin) {
            continue;
        }
        out.push(order_view(o, &building, level));
    }
    out
}

/// A hut menu action: upgrade it, or hire or fire a colonist there.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HutAct {
    pub at: Pos,
    /// `upgrade`, `hire` or `fire`.
    pub act: String,
    #[serde(default)]
    pub colonist: u32,
}

/// Hires or fires (an upgrade needs the adapter's buildings: it answers `Ok(Some(workplace))`).
pub fn apply_hut(camp: &mut Camp, player: u128, op_level: u8, act: &HutAct) -> Result<Option<u32>, Line> {
    if !may_edit(camp, player, op_level) {
        return Err(Refused::NotYours.line());
    }
    let wp = camp.workplaces.iter().find(|w| w.origin == act.at).map(|w| w.id).ok_or_else(|| crate::line!("error.foundry_settlements.hut_not_built", "the hut isn't built yet"))?;
    match act.act.as_str() {
        "upgrade" => {
            let w = camp.workplaces.iter().find(|w| w.id == wp).ok_or_else(|| crate::line!("error.foundry_settlements.hut_not_built", "the hut isn't built yet"))?;
            super::modules::gate(camp, w.building_id(), w.tier + 1)?;
            Ok(Some(wp))
        }
        "hire" => super::modules::assign(camp, wp, ColonistId(act.colonist)).map(|_| None),
        "fire" => {
            let ok = camp.colonists.iter().any(|c| c.id.0 == act.colonist && c.workplace == Some(wp));
            if ok && camp.fire(ColonistId(act.colonist)) { Ok(None) } else { Err(Refused::NoColonist.line()) }
        }
        _ => Err(Refused::NoWork.line()),
    }
}

/// A work type's short column header: `work_short.foundry_settlements.<name>`, falling back to the
/// title's first four letters.
pub fn short(w: Work) -> Txt {
    let en: String = w.title().chars().take(4).collect();
    Txt { key: format!("work_short.foundry_settlements.{}", w.name()), en, args: Vec::new() }
}

/// What a colonist's cell shows for a work: hired work is always 1.
pub fn shown_priority(c: &Colonist, w: Work) -> u8 {
    if c.hired == Some(w) { 1 } else { c.priorities.0[w.index()] }
}

fn colonist_view(c: &Colonist) -> ColonistView {
    let role = match c.hired {
        Some(w) => w.title_line(),
        None => crate::line!("message.foundry_settlements.colonist_cap", "Colonist"),
    };
    let doing = if c.status.is_empty() { crate::line!("screen.foundry_settlements.nothing", "nothing") } else { c.status.clone() };
    ColonistView {
        id: c.id.0,
        name: c.name.clone(),
        role: role.into(),
        level: c.level(),
        mood: c.mood,
        mood_word: people::mood_line(c.mood).into(),
        food: (c.hunger / FULL).clamp(0.0, 1.0),
        rest: (c.rest / FULL).clamp(0.0, 1.0),
        doing: doing.into(),
        priorities: Work::ALL.iter().map(|w| shown_priority(c, *w)).collect(),
        locked: Work::ALL.iter().map(|w| c.hired == Some(*w)).collect(),
        skills: Work::ALL.iter().map(|w| c.skill(*w)).collect(),
        traits: c.traits.iter().map(|t| Chip { name: t.name_line().into(), desc: t.desc_line().into() }).collect(),
        body: super::body_sheet::pain_lines(c).into_iter().map(Txt::from).collect(),
    }
}

/// The Colony screen's view of a camp.
pub fn view(camp: &Camp, open: bool) -> HallView {
    HallView {
        owner: camp.owner.to_string(),
        camp: camp.name.clone(),
        cap: camp.cap() as u32,
        works: Work::ALL.iter().map(|w| WorkHead { id: w.name().to_owned(), title: w.title_line().into(), short: short(*w) }).collect(),
        colonists: camp.colonists.iter().map(colonist_view).collect(),
        open,
        note: Txt::default(),
        huts: huts(camp),
        focus: None,
        power: power_view(camp),
    }
}

/// A priority change from the Colony screen's Work page.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SetPriority {
    /// The camp's leader (decimal UUID) and name, from the view.
    pub owner: String,
    pub camp: String,
    pub colonist: u32,
    /// The work's id (`Work::name`).
    pub work: String,
    /// 0 (off) or 1-4.
    pub level: u8,
    /// A hut menu action instead of a priority change.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hut: Option<HutAct>,
}

/// Why a change was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    NotYours,
    NoColonist,
    NoWork,
    BadLevel,
    /// The colonist was hired into this work: it stays 1.
    Hired,
}

impl Refused {
    pub fn line(self) -> Line {
        match self {
            Refused::NotYours => crate::line!("message.foundry_settlements.hall_not_yours", "Only the camp's leader can change its priorities."),
            Refused::NoColonist => crate::line!("message.foundry_settlements.hall_no_colonist", "That colonist is gone."),
            Refused::NoWork => crate::line!("message.foundry_settlements.hall_no_work", "Unknown work type."),
            Refused::BadLevel => crate::line!("message.foundry_settlements.hall_bad_level", "Priorities are 1 to 4, or off."),
            Refused::Hired => crate::line!("message.foundry_settlements.hall_hired", "A hired colonist always puts its own work first."),
        }
    }
}

/// Who may change a camp's priorities: its leader and invited players (as with every other
/// command), or an operator (permission level 2 or more).
pub fn may_edit(camp: &Camp, player: u128, op_level: u8) -> bool {
    camp.can(player, super::permissions::Action::ManageHuts) || op_level >= 2
}

/// Applies a change from `player` (with `op_level`) to `camp`.
pub fn apply(camp: &mut Camp, player: u128, op_level: u8, change: &SetPriority) -> Result<(), Refused> {
    if !may_edit(camp, player, op_level) {
        return Err(Refused::NotYours);
    }
    if change.level > 4 {
        return Err(Refused::BadLevel);
    }
    let work = Work::ALL.into_iter().find(|w| w.name() == change.work).ok_or(Refused::NoWork)?;
    let i = camp.index(ColonistId(change.colonist)).ok_or(Refused::NoColonist)?;
    let c = &mut camp.colonists[i];
    if c.hired == Some(work) {
        return Err(Refused::Hired);
    }
    c.priorities.set(work, change.level);
    let (id, now) = (c.id, camp.rt.last_tick.unwrap_or(0));
    camp.note_order(id, now);
    Ok(())
}

/// The camp a change names, by leader and name.
pub fn find<'a>(camps: &'a mut [Camp], change: &SetPriority) -> Option<&'a mut Camp> {
    camps.iter_mut().find(|c| c.owner.to_string() == change.owner && c.name == change.camp)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::camp::Workplace;

    const OWNER: u128 = 7;

    fn camp() -> Camp {
        let mut camp = Camp::new(OWNER, "Dawn", [0, 64, 0]);
        camp.recruit(11, "Ada", 0).unwrap();
        camp.recruit(12, "Bo", 0).unwrap();
        camp.workplaces.push(Workplace { id: 5, work: Work::Farm, tier: 1, origin: [10, 64, 0], rot: 0, station: [10, 64, 0], upgrading: None, style: None, building: String::new() });
        camp
    }

    fn change(camp: &Camp, colonist: usize, work: Work, level: u8) -> SetPriority {
        SetPriority { owner: OWNER.to_string(), camp: "Dawn".into(), colonist: camp.colonists[colonist].id.0, work: work.name().into(), level, hut: None }
    }

    #[test]
    fn a_hurt_colonists_card_carries_pain_and_consciousness() {
        let mut camp = camp();
        assert!(view(&camp, true).colonists[0].body.is_empty(), "an unhurt body shows nothing");
        let hit = crate::core::Hit { raw: 6.0, fin: 6.0, source: "minecraft:generic".into(), weapon: None, attacker: None, part: None };
        let c = &mut camp.colonists[0];
        c.body_rng = crate::core::body::Rng::new(5);
        crate::core::body_armour::apply_hit(&mut c.body, &mut c.body_rng, &hit, None);
        let body = &view(&camp, true).colonists[0].body;
        assert!(body.iter().any(|l| l.english().starts_with("Pain")), "{body:?}");
        let back: HallView = serde_json::from_str(&serde_json::to_string(&view(&camp, true)).unwrap()).unwrap();
        assert_eq!(back.colonists[0].body, *body);
    }

    #[test]
    fn hut_menu_hires_fires_and_offers_upgrades() {
        let mut camp = camp();
        let v = view(&camp, true);
        let farm = v.huts.iter().find(|h| h.at == [10, 64, 0]).unwrap();
        assert_eq!((farm.level, farm.room, farm.workers.len(), farm.candidates.len(), farm.can_upgrade), (1, 2, 0, 2, true));
        assert_eq!(farm.title.key, "block.foundry_settlements.hut_farm");
        let ada = camp.colonists[0].id.0;
        let hire = HutAct { at: [10, 64, 0], act: "hire".into(), colonist: ada };
        assert_eq!(apply_hut(&mut camp, OWNER, 0, &hire), Ok(None));
        assert_eq!(camp.colonists[0].hired, Some(Work::Farm));
        let v = view(&camp, false);
        let farm = v.huts.iter().find(|h| h.at == [10, 64, 0]).unwrap();
        assert_eq!((farm.workers.len(), farm.candidates.len()), (1, 1));
        assert!(apply_hut(&mut camp, 99, 0, &hire).is_err(), "a stranger can't");
        assert_eq!(apply_hut(&mut camp, OWNER, 0, &HutAct { act: "upgrade".into(), ..hire.clone() }), Ok(Some(5)));
        assert_eq!(apply_hut(&mut camp, OWNER, 0, &HutAct { act: "fire".into(), ..hire.clone() }), Ok(None));
        assert_eq!(camp.colonists[0].hired, None);
        // An ordered hut shows while it's built; it can't hire yet.
        camp.research.grant_huts("blacksmith");
        camp.add_order(crate::core::blueprint::hut(Work::Smith, 1), [40, 64, 0], 0, None).unwrap();
        let v = view(&camp, false);
        let smith = v.huts.iter().find(|h| h.at == [40, 64, 0]).unwrap();
        assert_eq!((smith.level, smith.can_upgrade), (0, false));
        assert!(apply_hut(&mut camp, OWNER, 0, &HutAct { at: [40, 64, 0], act: "hire".into(), colonist: ada }).is_err());
    }

    /// PC huts-101: a finished lumber order is one row (the workplace, no order duplicate); a hired
    /// worker keeps its Upgrade offer, and the `upgrade` action starts the next level's order.
    #[test]
    fn built_hut_with_worker_offers_upgrade_and_starts_the_order() {
        let mut camp = camp();
        let order = camp.add_order(crate::core::blueprint::hut(Work::Lumber, 1), [0, 100, 30], 0, None).unwrap();
        assert!(camp.finish_order(order, 0));
        let at = [0, 100, 30];
        let rows = view(&camp, false).huts.iter().filter(|h| h.at == at).count();
        assert_eq!(rows, 1, "the done order must not shadow or duplicate the workplace");
        let ada = camp.colonists[0].id.0;
        let hire = HutAct { at, act: "hire".into(), colonist: ada };
        assert_eq!(apply_hut(&mut camp, OWNER, 0, &hire), Ok(None));
        let v = view(&camp, false);
        let hut = v.huts.iter().find(|h| h.at == at).unwrap();
        assert_eq!((hut.level, hut.workers.len(), hut.can_upgrade), (1, 1, true));
        let wp = apply_hut(&mut camp, OWNER, 0, &HutAct { act: "upgrade".into(), ..hire }).unwrap().expect("an upgrade request");
        let up = camp.upgrade(wp, None, |_, _, _| None).unwrap();
        assert!(camp.orders.iter().any(|o| o.id == up && !o.done));
        let v = view(&camp, false);
        let hut = v.huts.iter().find(|h| h.at == at).unwrap();
        assert!(!hut.can_upgrade, "no second upgrade while one is ordered");
        assert_eq!(hut.workers.len(), 1);
    }

    #[test]
    fn view_has_every_work_and_colonist() {
        let mut camp = camp();
        camp.colonists[0].hunger = FULL / 2.0;
        let v = view(&camp, true);
        assert!(v.open);
        assert_eq!(v.camp, "Dawn");
        assert_eq!(v.owner, OWNER.to_string());
        assert_eq!(v.works.len(), Work::ALL.len());
        assert_eq!(v.works[0].id, Work::ALL[0].name());
        assert_eq!(v.colonists.len(), 2);
        let a = &v.colonists[0];
        assert_eq!(a.name, "Ada");
        assert_eq!(a.role.english(), "Colonist");
        assert!((a.food - 0.5).abs() < 1e-6);
        assert_eq!(a.priorities.len(), Work::ALL.len());
        assert_eq!(a.skills.len(), Work::ALL.len());
        assert_eq!(a.locked, vec![false; Work::ALL.len()]);
        assert_eq!(a.priorities[Work::Guard.index()], 0, "guarding starts off");
        assert_eq!(a.traits.len(), camp.colonists[0].traits.len());
        assert!(!a.traits.is_empty() && !a.traits[0].desc.english().is_empty());
        // It round-trips as JSON.
        let back: HallView = serde_json::from_str(&serde_json::to_string(&v).unwrap()).unwrap();
        assert_eq!(back, v);
    }

    #[test]
    fn hired_work_shows_one_and_is_locked() {
        let mut camp = camp();
        let id = camp.colonists[0].id;
        camp.hire(id, Work::Farm).unwrap();
        // Even if the stored number drifted, the cell shows 1: the job picker counts it as 1.
        camp.colonists[0].priorities.0[Work::Farm.index()] = 3;
        let v = view(&camp, false);
        let a = &v.colonists[0];
        assert_eq!(a.role.english(), "Farmer");
        assert_eq!(a.priorities[Work::Farm.index()], 1);
        assert!(a.locked[Work::Farm.index()]);
        assert_eq!(a.locked.iter().filter(|l| **l).count(), 1);
        let c = change(&camp, 0, Work::Farm, 2);
        assert_eq!(apply(&mut camp, OWNER, 0, &c), Err(Refused::Hired));
    }

    #[test]
    fn set_priority_applies_through_the_priorities_api() {
        let mut camp = camp();
        let c = change(&camp, 1, Work::Mine, 1);
        assert_eq!(apply(&mut camp, OWNER, 0, &c), Ok(()));
        assert_eq!(camp.colonists[1].priorities.get(Work::Mine), Some(1));
        let off = change(&camp, 1, Work::Mine, 0);
        assert_eq!(apply(&mut camp, OWNER, 0, &off), Ok(()));
        assert_eq!(camp.colonists[1].priorities.get(Work::Mine), None);
        assert_eq!(view(&camp, false).colonists[1].priorities[Work::Mine.index()], 0);
    }

    #[test]
    fn set_priority_refuses_bad_changes() {
        let mut camp = camp();
        let before = camp.colonists.clone();
        let mut c = change(&camp, 0, Work::Mine, 5);
        assert_eq!(apply(&mut camp, OWNER, 0, &c), Err(Refused::BadLevel));
        c.level = 2;
        c.work = "juggle".into();
        assert_eq!(apply(&mut camp, OWNER, 0, &c), Err(Refused::NoWork));
        c.work = Work::Mine.name().into();
        c.colonist = 999;
        assert_eq!(apply(&mut camp, OWNER, 0, &c), Err(Refused::NoColonist));
        assert_eq!(camp.colonists, before);
    }

    #[test]
    fn only_the_leader_members_or_ops_may_change() {
        let mut camp = camp();
        let c = change(&camp, 0, Work::Cook, 1);
        assert_eq!(apply(&mut camp, 99, 0, &c), Err(Refused::NotYours));
        assert_eq!(apply(&mut camp, 99, 1, &c), Err(Refused::NotYours));
        assert_eq!(camp.colonists[0].priorities.get(Work::Cook), Some(3));
        assert_eq!(apply(&mut camp, 99, 2, &c), Ok(()), "an operator may");
        camp.permissions.set_rank(41, crate::core::permissions::Rank::Friend);
        let friend_change = change(&camp, 0, Work::Cook, 4);
        assert_eq!(apply(&mut camp, 41, 0, &friend_change), Err(Refused::NotYours), "a friend may look, not manage");
        camp.permissions.set_rank(42, crate::core::permissions::Rank::Officer);
        let c = change(&camp, 0, Work::Cook, 4);
        assert_eq!(apply(&mut camp, 42, 0, &c), Ok(()), "an invited player may");
        assert_eq!(camp.colonists[0].priorities.get(Work::Cook), Some(4));
    }

    #[test]
    fn find_names_the_camp_by_leader_and_name() {
        let mut camps = vec![camp(), Camp::new(8, "Dawn", [0, 64, 0])];
        let c = change(&camps[0], 0, Work::Cook, 1);
        assert_eq!(find(&mut camps, &c).map(|c| c.owner), Some(OWNER));
        let other = SetPriority { owner: "8".into(), ..c.clone() };
        assert_eq!(find(&mut camps, &other).map(|c| c.owner), Some(8));
        let none = SetPriority { camp: "Dusk".into(), ..c };
        assert!(find(&mut camps, &none).is_none());
    }

    #[test]
    fn txt_renders_translations_and_nested_args() {
        let t: Txt = crate::line!("a.b", "Hello %s and %s", "x", crate::line!("c.d", "inner %s", 3u32)).into();
        assert_eq!(t.english(), "Hello x and inner 3");
        let de = t.render(&|k| match k {
            "a.b" => Some("Hallo %s und %s".into()),
            "c.d" => Some("innen %s".into()),
            _ => None,
        });
        assert_eq!(de, "Hallo x und innen 3");
        assert_eq!(short(Work::Operate).english(), "Mach");
    }
}
