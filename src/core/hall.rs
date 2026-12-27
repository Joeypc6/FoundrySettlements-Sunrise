//! What the colony's huts, power grid and priority cells show, as plain data built from a [`Camp`].

use super::camp::{BuildOrder, Camp, Colonist, Workplace};
use super::blueprint;
use super::{Arg, Line, Pos, Work};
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

    /// An item's name: the `item.` key, else the `block.` key, else the humanised id.
    pub fn item(id: &str) -> Txt {
        let [item, block] = super::modules::item_keys(id);
        let block = Txt { key: block, en: super::modules::item_name(id), args: Vec::new() };
        Txt { key: item, en: "%s".to_owned(), args: vec![block] }
    }

    /// An entity type's name: its `entity.` key, else the humanised id.
    pub fn entity(kind: &str) -> Txt {
        Txt { key: super::modules::entity_key(kind), en: super::modules::item_name(kind), args: Vec::new() }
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
                    Arg::Item(id) => Txt::item(id),
                    Arg::Entity(id) => Txt::entity(id),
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

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PowerView {
    pub generation_eu: u32,
    pub demand_eu: u32,
    pub stored_eu: u64,
    pub capacity_eu: u64,
    pub battery_stored_eu: u64,
    pub battery_capacity_eu: u64,
    pub battery_seconds: Option<u64>,
    pub brownout: bool,
    pub shed_count: u32,
    pub burnt_cables: u32,
    pub broken_machines: u32,
    pub external_rf_in: u32,
    pub external_eu: u32,
    pub tiers: [[u32; 2]; 4],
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
        battery_stored_eu: p.battery_stored_eu,
        battery_capacity_eu: p.battery_capacity_eu,
        battery_seconds: p.loaded_battery_eu.checked_div(u64::from(p.demand_eu) * 20),
        brownout: p.brownout,
        shed_count: p.shed_count,
        burnt_cables: p.burnt_cables,
        broken_machines: p.broken_machines,
        external_rf_in: p.external_rf_in,
        external_eu: p.external_eu,
        tiers: p.tiers,
    }
}

/// Converter supply, listed apart from the colony's own generators.
pub fn external_readout(p: &PowerView) -> Option<Txt> {
    (p.external_rf_in > 0 || p.external_eu > 0).then(|| {
        crate::line!("screen.foundry_settlements.hall_power_external", "External (RF converters): %s RF/t in, %s EU/t", p.external_rf_in, p.external_eu).into()
    })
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

pub fn battery_readout(p: &PowerView) -> Option<Txt> {
    if p.battery_capacity_eu == 0 {
        return None;
    }
    let readout = match p.battery_seconds {
        Some(seconds) => crate::line!(
            "screen.foundry_settlements.hall_battery_runtime",
            "Batteries: %s/%s EU · Est. %s s at current demand",
            p.battery_stored_eu,
            p.battery_capacity_eu,
            seconds
        ),
        None => crate::line!(
            "screen.foundry_settlements.hall_battery_idle",
            "Batteries: %s/%s EU · No demand",
            p.battery_stored_eu,
            p.battery_capacity_eu
        ),
    };
    Some(readout.into())
}

/// A hut, built or on order.
#[derive(Clone, Debug, PartialEq)]
pub struct HutView {
    /// Its hut block (the building's origin).
    pub at: Pos,
    pub title: Txt,
    /// 0 while its first level is being built.
    pub level: u8,
    pub style: String,
    pub state: Txt,
    /// Its workers (id, name) and how many it has room for (0: no workers, e.g. a residence).
    pub workers: Vec<(u32, String)>,
    pub room: u32,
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

pub(crate) fn hut_block(building: &str) -> String {
    format!("foundry_settlements:hut_{}", super::building::canonical(building).as_deref().unwrap_or(building))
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

/// A workplace's hut.
pub(crate) fn workplace_view(camp: &Camp, wp: &Workplace) -> HutView {
    let state: Line = match wp.upgrading {
        Some(_) => crate::line!("screen.foundry_settlements.hut_upgrading", "Upgrading to level %s", wp.tier + 1),
        None => built_line(),
    };
    HutView {
        at: wp.origin,
        title: hut_title(wp.building_id()),
        level: wp.tier,
        style: wp.style.clone().unwrap_or_default(),
        state: state.into(),
        workers: camp.colonists.iter().filter(|c| c.workplace == Some(wp.id)).map(|c| (c.id.0, c.name.clone())).collect(),
        room: blueprint::workers(wp.tier) as u32,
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
        style: o.blueprint.style.clone().unwrap_or_default(),
        state: state.into(),
        workers: Vec::new(),
        room: 0,
    }
}

/// The colony's huts: workplaces, and orders for huts, residences and town halls.
pub fn huts(camp: &Camp) -> Vec<HutView> {
    let mut out: Vec<HutView> = camp.workplaces.iter().map(|wp| workplace_view(camp, wp)).collect();
    for o in &camp.orders {
        let Some((building, level)) = building_level(&o.blueprint.name) else { continue };
        if out.iter().any(|h| h.at == o.origin) {
            continue;
        }
        out.push(order_view(o, &building, level));
    }
    out
}

/// What a colonist's cell shows for a work: hired work is always 1.
pub fn shown_priority(c: &Colonist, w: Work) -> u8 {
    if c.hired == Some(w) { 1 } else { c.priorities.0[w.index()] }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_built_hut_is_listed_once_and_an_ordered_one_waits() {
        let mut camp = Camp::new(7, "Dawn", [0, 64, 0]);
        let order = camp.add_order(crate::core::blueprint::hut(Work::Lumber, 1), [0, 100, 30], 0, None).unwrap();
        assert!(camp.finish_order(order, 0));
        camp.research.grant_huts("blacksmith");
        camp.add_order(crate::core::blueprint::hut(Work::Smith, 1), [40, 64, 0], 0, None).unwrap();
        let all = huts(&camp);
        assert_eq!(all.iter().filter(|h| h.at == [0, 100, 30]).count(), 1, "the done order must not duplicate the workplace");
        let smith = all.iter().find(|h| h.at == [40, 64, 0]).unwrap();
        assert_eq!((smith.level, smith.room), (0, 0));
        assert!(smith.state.english().starts_with("Waiting for a builder"));
    }

    #[test]
    fn hired_work_shows_one() {
        let (mut camp, ..) = crate::core::ui::paper_tests::camp();
        camp.colonists[0].priorities.0[Work::Farm.index()] = 3;
        assert_eq!(shown_priority(&camp.colonists[0], Work::Farm), 1);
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
    }
}

