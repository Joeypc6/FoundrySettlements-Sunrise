use std::collections::{HashMap, HashSet};

use crate::core::{building, research_tree as rt};
use crate::core::camp::Camp;
use super::research::{state_of, NodeState};
use super::wire::{Reader, Writer, MAX_STR};

pub const MAX_UNLOCK_ICONS: usize = 5;
pub const MAX_GRAPH_NODES: usize = 1024;
pub const MAX_GRAPH_LINKS: usize = 4096;
pub const MAX_GRAPH_BRANCHES: usize = 32;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GraphNode {
    pub card: Card,
    pub id: String,
    pub state: NodeState,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Graph {
    pub branches: Vec<String>,
    pub nodes: Vec<GraphNode>,
    pub links: Vec<Link>,
}

impl Graph {
    pub fn from_tree(tree: &rt::Tree, camp: &Camp) -> Self {
        let layout = layout(tree);
        let visible = rt::visible_branches(camp);
        let branches = visible.iter().map(|b| b.name.clone()).collect();
        let mut indices = vec![None; tree.nodes.len()];
        let mut nodes = Vec::new();
        for (i, (mut card, node)) in layout.cards.into_iter().zip(&tree.nodes).enumerate() {
            if let Some(branch) = visible.iter().position(|b| b.id == node.branch && !rt::hidden(camp, node)) {
                card.branch = branch as u8;
                indices[i] = Some(nodes.len() as u16);
                nodes.push(GraphNode { card, id: node.id.clone(), state: state_of(camp, node) });
            }
        }
        let links = layout.links.into_iter().filter_map(|link| Some(Link {
            from: indices[usize::from(link.from)]?, to: indices[usize::from(link.to)]?,
        })).collect();
        Graph { branches, nodes, links }
    }

    fn valid(&self) -> bool {
        self.branches.len() <= MAX_GRAPH_BRANCHES && self.nodes.len() <= MAX_GRAPH_NODES
            && self.links.len() <= MAX_GRAPH_LINKS
            && self.branches.iter().all(|s| s.len() <= MAX_STR)
            && self.nodes.iter().all(|n| {
                usize::from(n.card.branch) < self.branches.len() && n.id.len() <= MAX_STR
                    && n.card.icon.len() <= MAX_STR && n.card.unlocks.len() <= MAX_UNLOCK_ICONS
                    && n.card.unlocks.iter().all(|s| s.len() <= MAX_STR)
                    && !matches!(n.state, NodeState::Running(p) if p > 100)
            })
            && self.links.iter().all(|l| {
                match (self.nodes.get(usize::from(l.from)), self.nodes.get(usize::from(l.to))) {
                    (Some(from), Some(to)) => from.card.column < to.card.column,
                    _ => false,
                }
            })
    }

    pub fn write(&self, w: &mut Writer) -> Option<()> {
        if !self.valid() { return None; }
        w.u8(self.branches.len() as u8);
        for branch in &self.branches { w.str(branch); }
        w.u16(self.nodes.len() as u16);
        for node in &self.nodes {
            w.u8(node.card.branch);
            w.u16(node.card.column);
            w.u16(node.card.row);
            w.str(&node.id);
            w.str(&node.card.icon);
            w.u8(node.card.unlocks.len() as u8);
            for icon in &node.card.unlocks { w.str(icon); }
            match node.state {
                NodeState::Done => w.u8(0),
                NodeState::Running(p) => { w.u8(1); w.u8(p); }
                NodeState::Available => w.u8(2),
                NodeState::Locked => w.u8(3),
            }
        }
        w.u16(self.links.len() as u16);
        for link in &self.links { w.u16(link.from); w.u16(link.to); }
        Some(())
    }

    pub fn read(r: &mut Reader) -> Option<Self> {
        let count = usize::from(r.u8()?);
        if count > MAX_GRAPH_BRANCHES { return None; }
        let mut branches = Vec::with_capacity(count);
        for _ in 0..count { branches.push(r.str()?); }
        let count = r.count(11)?;
        if count > MAX_GRAPH_NODES { return None; }
        let mut nodes = Vec::with_capacity(count);
        for _ in 0..count {
            let (branch, column, row) = (r.u8()?, r.u16()?, r.u16()?);
            if usize::from(branch) >= branches.len() { return None; }
            let (id, icon) = (r.str()?, r.str()?);
            let count = usize::from(r.u8()?);
            if count > MAX_UNLOCK_ICONS { return None; }
            let mut unlocks = Vec::with_capacity(count);
            for _ in 0..count { unlocks.push(r.str()?); }
            let state = match r.u8()? {
                0 => NodeState::Done,
                1 => { let p = r.u8()?; if p > 100 { return None; } NodeState::Running(p) }
                2 => NodeState::Available,
                3 => NodeState::Locked,
                _ => return None,
            };
            nodes.push(GraphNode { card: Card { branch, column, row, icon, unlocks }, id, state });
        }
        let count = r.count(4)?;
        if count > MAX_GRAPH_LINKS { return None; }
        let mut links = Vec::with_capacity(count);
        for _ in 0..count { links.push(Link { from: r.u16()?, to: r.u16()? }); }
        let graph = Graph { branches, nodes, links };
        graph.valid().then_some(graph)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Card {
    pub branch: u8,
    pub column: u16,
    pub row: u16,
    pub icon: String,
    pub unlocks: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    pub from: u16,
    pub to: u16,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layout {
    pub cards: Vec<Card>,
    pub links: Vec<Link>,
}

pub fn era_key(column: u16) -> &'static str {
    match column {
        0 => "ui.foundry_settlements.research_era_settlement",
        1 => "ui.foundry_settlements.research_era_village",
        2 => "ui.foundry_settlements.research_era_town",
        _ => "ui.foundry_settlements.research_era_guilds",
    }
}

pub fn layout(tree: &rt::Tree) -> Layout {
    assert!(tree.nodes.len() < usize::from(u16::MAX));
    assert!(tree.branches.len() <= usize::from(u8::MAX));
    let indices: HashMap<&str, usize> = tree.nodes.iter().enumerate().map(|(i, n)| (n.id.as_str(), i)).collect();
    let mut cards: Vec<Card> = tree.nodes.iter().map(|node| {
        let mut unlocks: Vec<String> = node.effects.iter().filter_map(|effect| {
            let id = tree.effect(&effect.id)?.unlocks.as_deref()?;
            Some(format!("foundry_settlements:hut_{}", building::canonical(id)?))
        }).collect();
        if node.id == "foundry/sterile_tiles" { unlocks.push("foundry_settlements:sterile_tile".into()); }
        if node.id == "foundry/advanced_medicine" { unlocks.push("foundry_settlements:advanced_medicine".into()); }
        if node.id == crate::core::research_effects::RF_CONVERTER_RESEARCH { unlocks.push(crate::core::rf_converter::RF_CONVERTER_BLOCK.into()); }
        unlocks.extend(crate::core::endgame::Part::ALL.into_iter().filter(|p| p.research() == node.id).map(|p| p.block().into()));
        let mut seen = HashSet::new();
        unlocks.retain(|icon| seen.insert(icon.clone()));
        unlocks.truncate(MAX_UNLOCK_ICONS);
        let branch = tree.branches.iter().position(|b| b.id == node.branch).expect("research branch exists") as u8;
        Card { branch, column: u16::try_from(node.depth.saturating_sub(1)).expect("research tier fits"), row: 0, icon: node.icon.clone(), unlocks }
    }).collect();
    let mut order: Vec<usize> = (0..tree.nodes.len()).collect();
    order.sort_by_key(|&i| (cards[i].column, i));
    let mut occupied = HashSet::new();
    for i in order {
        let desired = tree.nodes[i].parent.as_deref().and_then(|id| indices.get(id)).map_or(0, |&p| cards[p].row);
        let row = (0..=tree.nodes.len() as u16).filter(|&row| !occupied.contains(&(cards[i].column, row)))
            .min_by_key(|&row| (row.abs_diff(desired), row)).expect("research rows fit");
        cards[i].row = row;
        occupied.insert((cards[i].column, row));
    }
    let mut links = Vec::new();
    let mut seen = HashSet::new();
    for (to, node) in tree.nodes.iter().enumerate() {
        for id in node.parent.iter().chain(&node.research_reqs) {
            let from = *indices.get(id.as_str()).expect("research dependency exists");
            assert!(cards[from].column < cards[to].column, "research dependency must point right");
            if seen.insert((from, to)) { links.push(Link { from: from as u16, to: to as u16 }); }
        }
    }
    Layout { cards, links }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn whole_tree_graph_round_trips() {
        let (camp, _) = crate::core::ui::lane_c_tests::camp();
        let graph = Graph::from_tree(rt::tree(), &camp);
        let mut writer = Writer::default();
        assert_eq!(graph.write(&mut writer), Some(()));
        let mut reader = Reader::new(&writer.buf);
        assert_eq!(Graph::read(&mut reader), Some(graph));
        assert!(reader.done());
    }

    #[test]
    fn research_body_round_trip_preserves_visibility_and_selection() {
        let (mut camp, _) = crate::core::ui::lane_c_tests::camp();
        camp.research.view = (0, 1);
        let tree = rt::tree();
        let hidden = tree.branches.iter().find(|b| b.hidden).expect("hidden branch exists");
        assert!(!rt::visible_branches(&camp).iter().any(|b| b.id == hidden.id));
        let mut ext = crate::core::ui::lane_c::Ext::default();
        let (_, body) = super::super::research::research(&camp, &Default::default(), &mut ext);
        assert_eq!(ext.selected, Some(0));
        assert_eq!(ext.nodes[0], tree.in_branch(&rt::visible_branches(&camp)[0].id).next().unwrap().id);
        let visible = rt::visible_branches(&camp);
        let included: Vec<_> = tree.nodes.iter().enumerate().filter(|(_, n)| visible.iter().any(|b| b.id == n.branch) && !rt::hidden(&camp, n)).collect();
        assert_eq!(body.graph.nodes.len(), included.len());
        assert!(!body.graph.branches.contains(&hidden.name));
        let layout = layout(tree);
        let expected: Vec<_> = layout.links.iter().filter_map(|l| Some(Link {
            from: included.iter().position(|(i, _)| *i == usize::from(l.from))? as u16,
            to: included.iter().position(|(i, _)| *i == usize::from(l.to))? as u16,
        })).collect();
        assert_eq!(body.graph.links, expected);
        let mut writer = Writer::default();
        body.write(&mut writer);
        assert!(!writer.buf.is_empty());
        let mut reader = Reader::new(&writer.buf);
        assert_eq!(super::super::research::Research::read(&mut reader), Some(body.clone()));
        assert!(reader.done());
        let mut invalid = body;
        invalid.graph.nodes[0].card.branch = u8::MAX;
        let mut writer = Writer::default();
        writer.u8(42);
        invalid.write(&mut writer);
        assert!(writer.buf.is_empty());
        let mut writer = Writer::default();
        writer.buf.resize(super::super::view::MAX_BYTES, 0);
        invalid.graph = Graph::default();
        invalid.write(&mut writer);
        assert!(writer.buf.is_empty());
    }

    #[test]
    fn graph_rejects_invalid_data() {
        let node = |column| GraphNode { card: Card { branch: 0, column, row: 0, icon: String::new(), unlocks: vec![] }, id: String::new(), state: NodeState::Available };
        let graph = Graph { branches: vec!["branch".into()], nodes: vec![node(0), node(1)], links: vec![Link { from: 0, to: 1 }] };
        let mut writer = Writer::default();
        graph.write(&mut writer).unwrap();
        for end in 0..writer.buf.len() { assert!(Graph::read(&mut Reader::new(&writer.buf[..end])).is_none()); }
        let mut invalid = graph.clone();
        invalid.links[0].to = 2;
        assert!(invalid.write(&mut Writer::default()).is_none());
        invalid.links[0] = Link { from: 1, to: 0 };
        assert!(invalid.write(&mut Writer::default()).is_none());
        invalid = graph.clone();
        invalid.nodes[0].card.branch = 1;
        assert!(invalid.write(&mut Writer::default()).is_none());
        invalid = graph.clone();
        invalid.nodes[0].state = NodeState::Running(101);
        assert!(invalid.write(&mut Writer::default()).is_none());
        invalid = graph.clone();
        invalid.nodes[0].id = "x".repeat(MAX_STR + 1);
        assert!(invalid.write(&mut Writer::default()).is_none());
        let mut bad = Writer::default();
        bad.u8((MAX_GRAPH_BRANCHES + 1) as u8);
        assert!(Graph::read(&mut Reader::new(&bad.buf)).is_none());
        let mut bad = writer.buf.clone();
        let link_offset = bad.len() - 4;
        bad[link_offset] = 1;
        bad[link_offset + 2] = 0;
        assert!(Graph::read(&mut Reader::new(&bad)).is_none());
        let mut bad = writer.buf.clone();
        bad[11] = 1;
        assert!(Graph::read(&mut Reader::new(&bad)).is_none());
        let mut bad = writer.buf.clone();
        bad[21] = 9;
        assert!(Graph::read(&mut Reader::new(&bad)).is_none());
        let mut bad = Writer::default();
        bad.u8(1); bad.u16((MAX_STR + 1) as u16);
        assert!(Graph::read(&mut Reader::new(&bad.buf)).is_none());
        let mut bad = Writer::default();
        bad.u8(0); bad.u16((MAX_GRAPH_NODES + 1) as u16);
        bad.buf.resize(3 + (MAX_GRAPH_NODES + 1) * 11, 0);
        assert!(Graph::read(&mut Reader::new(&bad.buf)).is_none());
    }

    #[test]
    fn whole_tree_positions_and_links_are_deterministic_and_reachable() {
        let tree = rt::tree();
        let result = layout(tree);
        assert_eq!(result, layout(tree));
        assert_eq!(result.cards.len(), tree.nodes.len());
        let mut occupied = HashSet::new();
        for (card, node) in result.cards.iter().zip(&tree.nodes) {
            assert_eq!(tree.branches[usize::from(card.branch)].id, node.branch);
            assert_eq!(u32::from(card.column) + 1, node.depth);
            assert!(occupied.insert((card.column, card.row)), "overlap at {}", node.id);
            assert!(card.unlocks.len() <= MAX_UNLOCK_ICONS);
        }
        let mut links = HashSet::new();
        for link in &result.links {
            let (from, to) = (usize::from(link.from), usize::from(link.to));
            assert!(result.cards[from].column < result.cards[to].column);
            assert!(links.insert((from, to)));
        }
        for (i, node) in tree.nodes.iter().enumerate() {
            for id in node.parent.iter().chain(&node.research_reqs) {
                let from = tree.nodes.iter().position(|n| &n.id == id).expect("dependency exists");
                assert!(links.contains(&(from, i)), "missing {id} -> {}", node.id);
            }
        }
        let mut reachable: HashSet<usize> = (0..tree.nodes.len()).filter(|&i| tree.nodes[i].parent.is_none()).collect();
        for _ in 0..tree.nodes.len() {
            for link in &result.links {
                if reachable.contains(&usize::from(link.from)) { reachable.insert(usize::from(link.to)); }
            }
        }
        assert_eq!(reachable.len(), tree.nodes.len());
    }

    #[test]
    fn eras_and_unlock_icons_are_named_and_bounded() {
        let tree = rt::tree();
        let result = layout(tree);
        assert_eq!(era_key(0), "ui.foundry_settlements.research_era_settlement");
        assert_eq!(era_key(1), "ui.foundry_settlements.research_era_village");
        assert_eq!(era_key(2), "ui.foundry_settlements.research_era_town");
        assert_eq!(era_key(3), "ui.foundry_settlements.research_era_guilds");
        let sterile = tree.nodes.iter().position(|n| n.id == "foundry/sterile_tiles").unwrap();
        assert!(result.cards[sterile].unlocks.iter().any(|i| i == "foundry_settlements:sterile_tile"));
        assert!(result.cards.iter().any(|c| c.unlocks.iter().any(|i| i.starts_with("foundry_settlements:hut_"))));
        for (card, node) in result.cards.iter().zip(&tree.nodes) { assert_eq!(card.icon, node.icon); }
    }

    #[test]
    fn search_queue_and_note_stay_in_the_window_without_overlap_at_gui_scales_two_to_four() {
        use crate::core::ui::compose::{Cmd, Env, Target, compose_research_searched, research_map::Viewport, research_map_bounds};
        use crate::core::ui::ids::Act;
        use crate::core::ui::no_cut_tests::mc_measure;
        use crate::core::ui::research::{NodeState, title};
        use crate::core::ui::research_search::Search;
        use crate::core::ui::view::{Body, Txt};

        let queue: Vec<String> = rt::tree().nodes.iter().take(12).map(|n| n.id.clone()).collect();
        for lang in [include_str!("../../../assets/foundry_settlements/lang/en_us.json"), include_str!("../../../assets/foundry_settlements/lang/de_de.json")] {
            let lang: HashMap<String, String> = serde_json::from_str(lang).unwrap();
            let tr = |key: &str| lang.get(key).cloned();
            // A 1708 x 960 window at GUI scales 2, 3 and 4.
            for size in [[854.0_f32, 480.0_f32], [569.0, 320.0], [427.0, 240.0]] {
                for selected in [None, Some(1)] {
                    let mut view = crate::core::ui::lane_c_tests::sample_research(true, selected, NodeState::Available);
                    let Body::Research(r) = &mut view.body else { panic!("research") };
                    r.queue = queue.clone();
                    r.waiting = Some(Txt::lit("iron ingot 3 of 8 and a finished research bench"));
                    let env = Env { measure: &mc_measure, tr: &tr, pointer: [-1.0, -1.0], pressed: None };
                    let map = research_map_bounds(size);
                    let viewport = Viewport { pan: [map[0] + 4.0, map[1] + 16.0], zoom: 1.0 };
                    let search = Search { query: "a long search for every workshop upgrade", focused: true, current: None };
                    let f = compose_research_searched(&view, 0, viewport, size, search, &env);
                    let at = format!("{size:?} {selected:?}");
                    let within = |r: [f32; 4]| r[0] >= 0.0 && r[1] >= 0.0 && r[0] + r[2] <= size[0] + 0.01 && r[1] + r[3] <= size[1] + 0.01;
                    for c in &f.cmds {
                        match c {
                            Cmd::Fill { rect, .. } | Cmd::Sprite { dst: rect, .. } => assert!(within(*rect), "{at}: {c:?}"),
                            Cmd::Text { text, at: p, scale, .. } => assert!(within([p[0], p[1], mc_measure(text) * scale, 8.0 * scale]), "{at}: {c:?}"),
                            Cmd::Item { at: p, size: s, .. } => assert!(within([p[0], p[1], *s, *s]), "{at}: {c:?}"),
                            _ => {}
                        }
                    }
                    let presses: Vec<_> = f.hits.iter().filter(|h| h.target != Target::Info).collect();
                    for (i, a) in presses.iter().enumerate() {
                        assert!(within(a.rect), "{at}: {a:?}");
                        for b in &presses[i + 1..] {
                            let (p, q) = (a.rect, b.rect);
                            assert!(p[0] + p[2] <= q[0] || q[0] + q[2] <= p[0] || p[1] + p[3] <= q[1] || q[1] + q[3] <= p[1], "{at}: {a:?} overlaps {b:?}");
                        }
                    }
                    assert!(presses.iter().any(|h| h.target == Target::ResearchSearch), "{at}");
                    let notes: Vec<_> = presses.iter().filter(|h| matches!(h.target, Target::Send(id) if id.act == Act::ResearchUnqueue)).collect();
                    assert!(!notes.is_empty(), "{at}");
                    for (i, note) in notes.iter().enumerate() {
                        let name = title(&queue[i]).render(&tr);
                        assert!(note.tip.as_deref().is_some_and(|t| t.starts_with(&name)), "{at}: a shortened note keeps {name} whole in its tip");
                    }
                }
            }
        }
    }
}
