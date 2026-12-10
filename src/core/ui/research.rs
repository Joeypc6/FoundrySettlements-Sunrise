//! The research window (MineColonies' `WindowResearchTree`): the branches as tabs, the tree as a scrolling
//! list indented by tier, and the selected topic's details with Start and Cancel. The view model, its
//! wire form and the server's build of it from H2's research tree (`core::research_tree`).
//!
//! The shown branch and the selected topic live in the camp's `research.view` (branch, topic + 1; 0:
//! none), so they survive a redraw and are the same for everyone who looks. A press names a row of
//! what the server sent; the topic ids stay in `Ext::nodes`.

use super::lane_c::Ext;
use super::research_layout::Graph;
use super::view::Txt;
use super::wire::{Reader, Writer};
use crate::core::camp::Camp;
use crate::core::research_tree as rt;
use crate::line;

/// The most topics a branch sends (the tree has 77 in its largest).
pub const MAX_NODES: usize = 200;
const MAX_BRANCHES: usize = 6;
const MAX_EFFECTS: usize = 8;

/// Where a topic stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeState {
    Done,
    /// Being researched, this percent done.
    Running(u8),
    /// Can be started now.
    Available,
    /// A parent, a requirement or a building is missing.
    Locked,
}

impl NodeState {
    fn write(self, w: &mut Writer) {
        match self {
            NodeState::Done => w.u8(0),
            NodeState::Running(p) => {
                w.u8(1);
                w.u8(p.min(100));
            }
            NodeState::Available => w.u8(2),
            NodeState::Locked => w.u8(3),
        }
    }

    fn read(r: &mut Reader) -> Option<NodeState> {
        Some(match r.u8()? {
            0 => NodeState::Done,
            1 => NodeState::Running(r.u8()?.min(100)),
            2 => NodeState::Available,
            3 => NodeState::Locked,
            _ => return None,
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct BranchTab {
    pub name: String,
    pub done: u16,
    pub total: u16,
}

#[derive(Clone, Debug, PartialEq)]
pub struct NodeRow {
    pub name: String,
    /// The tier, from 0 (the indent).
    pub depth: u8,
    pub state: NodeState,
}

/// What the details show of the selected topic.
#[derive(Clone, Debug, PartialEq)]
pub struct NodeDetail {
    pub name: String,
    pub subtitle: String,
    pub state: NodeState,
    /// "Researched" / "Researching: 40 of 80 units left" / why it can't start / "Ready to start".
    pub status: Txt,
    /// "8 golden carrot"; empty for a topic that costs nothing.
    pub cost: String,
    /// Hours per researcher, one decimal; empty for an instant topic.
    pub hours: String,
    /// The effects it gives and whether each already works in Foundry.
    pub effects: Vec<(String, bool)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Research {
    pub graph: Graph,
    pub branches: Vec<BranchTab>,
    pub branch: u8,
    pub nodes: Vec<NodeRow>,
    pub selected: Option<u16>,
    pub detail: Option<NodeDetail>,
    /// The last thing the research tick said (a missing cost, a full queue).
    pub note: Option<Txt>,
}

impl Research {
    pub fn write(&self, w: &mut Writer) {
        let mut body = Writer::default();
        self.write_body(&mut body);
        if self.graph.write(&mut body).is_none() || w.buf.len().saturating_add(body.buf.len()) > super::view::MAX_BYTES {
            w.buf.clear();
            return;
        }
        w.buf.extend_from_slice(&body.buf);
    }

    fn write_body(&self, w: &mut Writer) {
        w.u8(self.branches.len().min(MAX_BRANCHES) as u8);
        for b in self.branches.iter().take(MAX_BRANCHES) {
            w.str(&b.name);
            w.u16(b.done);
            w.u16(b.total);
        }
        w.u8(self.branch);
        w.u16(self.nodes.len().min(MAX_NODES) as u16);
        for n in self.nodes.iter().take(MAX_NODES) {
            w.str(&n.name);
            w.u8(n.depth);
            n.state.write(w);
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
                w.str(&d.name);
                w.str(&d.subtitle);
                d.state.write(w);
                d.status.write(w);
                w.str(&d.cost);
                w.str(&d.hours);
                w.u8(d.effects.len().min(MAX_EFFECTS) as u8);
                for (e, works) in d.effects.iter().take(MAX_EFFECTS) {
                    w.str(e);
                    w.bool(*works);
                }
            }
            None => w.bool(false),
        }
        match &self.note {
            Some(n) => {
                w.bool(true);
                n.write(w);
            }
            None => w.bool(false),
        }
    }

    pub fn read(r: &mut Reader) -> Option<Research> {
        let n = usize::from(r.u8()?);
        if n > MAX_BRANCHES {
            return None;
        }
        let branches = (0..n).map(|_| Some(BranchTab { name: r.str()?, done: r.u16()?, total: r.u16()? })).collect::<Option<Vec<_>>>()?;
        let branch = r.u8()?;
        let n = r.count(4)?;
        let mut nodes = Vec::with_capacity(n);
        for _ in 0..n {
            nodes.push(NodeRow { name: r.str()?, depth: r.u8()?, state: NodeState::read(r)? });
        }
        let selected = if r.bool()? { Some(r.u16()?) } else { None };
        let detail = if r.bool()? {
            let (name, subtitle, state, status) = (r.str()?, r.str()?, NodeState::read(r)?, Txt::read(r, 0)?);
            let (cost, hours) = (r.str()?, r.str()?);
            let n = usize::from(r.u8()?);
            if n > MAX_EFFECTS {
                return None;
            }
            let effects = (0..n).map(|_| Some((r.str()?, r.bool()?))).collect::<Option<Vec<_>>>()?;
            Some(NodeDetail { name, subtitle, state, status, cost, hours, effects })
        } else {
            None
        };
        let note = if r.bool()? { Some(Txt::read(r, 0)?) } else { None };
        if selected.is_some_and(|s| usize::from(s) >= nodes.len()) || (!branches.is_empty() && usize::from(branch) >= branches.len()) {
            return None;
        }
        let graph = Graph::read(r)?;
        Some(Research { graph, branches, branch, nodes, selected, detail, note })
    }
}

pub(crate) fn state_of(camp: &Camp, n: &rt::TreeNode) -> NodeState {
    if camp.research.done.contains(&n.id) {
        NodeState::Done
    } else if let Some(a) = camp.research.active.iter().find(|a| a.id == n.id) {
        NodeState::Running((n.units.saturating_sub(a.units_left).saturating_mul(100) / n.units.max(1)).min(100) as u8)
    } else if rt::blocked(camp, n).is_some() {
        NodeState::Locked
    } else {
        NodeState::Available
    }
}

/// An effect's line. MineColonies' names take its arguments (`GlobalResearchEffect`): `%s` and `%2$s` the
/// level's value, `%3$s` and `%4$s` that value in percent; a name without one gets the value after it.
pub(crate) fn effect_name(name: &str, value: Option<f64>) -> String {
    let Some(v) = value else { return name.replace("%%", "%") };
    if !name.contains('%') {
        return format!("{name} ({v})");
    }
    let (plain, percent) = (v.to_string(), (v * 100.0).round().to_string());
    name.replace("%3$s", &percent).replace("%4$s", &percent).replace("%2$s", &plain).replace("%s", &plain).replace("%%", "%")
}

pub(crate) fn detail(camp: &Camp, n: &rt::TreeNode) -> NodeDetail {
    let t = rt::tree();
    let state = state_of(camp, n);
    let status = match state {
        NodeState::Done => line!("screen.foundry_settlements.researched", "Researched"),
        NodeState::Running(_) => {
            let left = camp.research.active.iter().find(|a| a.id == n.id).map_or(0, |a| a.units_left);
            line!("screen.foundry_settlements.research_running", "Researching: %s of %s units left", left, n.units)
        }
        NodeState::Locked => rt::blocked(camp, n).unwrap_or_else(|| line!("ui.foundry_settlements.research_ready", "Ready to start")),
        NodeState::Available => line!("ui.foundry_settlements.research_ready", "Ready to start"),
    };
    let effects = n
        .effects
        .iter()
        .filter_map(|e| {
            let def = t.effect(&e.id)?;
            let value = def.levels.get((e.level as usize).saturating_sub(1)).copied().filter(|_| def.unlocks.is_none());
            Some((effect_name(&def.name, value), rt::effect_works(def)))
        })
        .collect();
    NodeDetail {
        name: n.name.clone(),
        subtitle: n.subtitle.clone(),
        state,
        status: Txt::from(status),
        cost: rt::cost_text(n),
        hours: if n.units > 0 { format!("{:.1}", rt::hours(n.units)) } else { String::new() },
        effects,
    }
}

/// The research window for the camp's shown branch (`research.view`), with the title.
pub fn research(camp: &Camp, t: &mut Ext) -> (Txt, Research) {
    let tabs = rt::visible_branches(camp);
    let (tab, sel) = camp.research.view;
    let tab = usize::from(tab).min(tabs.len().saturating_sub(1));
    t.branches = tabs.len();
    t.branch = tab as u8;
    let branches = tabs
        .iter()
        .map(|b| BranchTab {
            name: b.name.clone(),
            done: rt::tree().in_branch(&b.id).filter(|n| camp.research.done.contains(&n.id)).count().min(usize::from(u16::MAX)) as u16,
            total: rt::tree().in_branch(&b.id).count().min(usize::from(u16::MAX)) as u16,
        })
        .collect();
    let list: Vec<&rt::TreeNode> = tabs.get(tab).map(|b| rt::tree().in_branch(&b.id).take(MAX_NODES).collect()).unwrap_or_default();
    t.nodes = list.iter().map(|n| n.id.as_str()).collect();
    let nodes = list.iter().map(|n| NodeRow { name: n.name.clone(), depth: n.depth.saturating_sub(1).min(8) as u8, state: state_of(camp, n) }).collect();
    let selected = usize::from(sel).checked_sub(1).filter(|i| *i < list.len());
    t.selected = selected;
    let title = Txt::from(line!("ui.foundry_settlements.research_window_title", "%s - research (%s running, %s researchers)", &camp.name, camp.research.active.len(), rt::researchers(camp)));
    let r = Research { graph: Graph::from_tree(rt::tree(), camp), branches, branch: tab as u8, nodes, selected: selected.map(|i| i as u16), detail: selected.map(|i| detail(camp, list[i])), note: camp.research.note.clone().map(Txt::from) };
    (title, r)
}
