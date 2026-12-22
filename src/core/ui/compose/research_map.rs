use super::{Cmd, Env, Hit, Target};
use crate::core::ui::ids::{Act, Id};
use crate::core::ui::list::{inside, Rect, ellipsize};
use crate::core::ui::research::{NodeState, Research, title};
use crate::core::ui::research_layout::era_key;

const CARD_W: f32 = 112.0;
const CARD_H: f32 = 36.0;
const COLUMN: f32 = 145.0;
const ROW: f32 = 48.0;
/// One line of a card's name, unscaled.
const NAME_LINE: f32 = 9.0;
/// Further out than this the items a topic unlocks are too small to tell apart, and its name takes their place.
const UNLOCKS_FROM: f32 = 0.75;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Viewport {
    pub pan: [f32; 2],
    pub zoom: f32,
}

impl Default for Viewport {
    fn default() -> Self { Self { pan: [0.0, 0.0], zoom: 1.0 } }
}

impl Viewport {
    pub fn drag(&mut self, delta: [f32; 2]) {
        self.pan[0] += delta[0];
        self.pan[1] += delta[1];
    }

    pub fn zoom_at(&mut self, pointer: [f32; 2], factor: f32) {
        if !factor.is_finite() || factor <= 0.0 { return; }
        let old = self.zoom.clamp(0.5, 1.5);
        let new = (old * factor).clamp(0.5, 1.5);
        for i in 0..2 { self.pan[i] = pointer[i] - (pointer[i] - self.pan[i]) * new / old; }
        self.zoom = new;
    }

    pub fn center_on(&mut self, rect: Rect, column: u16, row: u16) {
        self.pan = [rect[0] + rect[2] / 2.0 - (f32::from(column) * COLUMN + CARD_W / 2.0) * self.zoom,
                    rect[1] + rect[3] / 2.0 - (f32::from(row) * ROW + CARD_H / 2.0) * self.zoom];
    }

    pub fn center_running(&mut self, research: &Research, rect: Rect) -> bool {
        if let Some(node) = research.graph.nodes.iter().find(|n| n.card.branch == research.branch && matches!(n.state, NodeState::Running(_))) {
            self.center_on(rect, node.card.column, node.card.row);
            true
        } else { false }
    }
}

fn card_rect(view: Viewport, column: u16, row: u16) -> Rect {
    [view.pan[0] + f32::from(column) * COLUMN * view.zoom,
     view.pan[1] + f32::from(row) * ROW * view.zoom, CARD_W * view.zoom, CARD_H * view.zoom]
}

fn contained(inner: Rect, outer: Rect) -> bool {
    inner[0] >= outer[0] && inner[1] >= outer[1] && inner[0] + inner[2] <= outer[0] + outer[2] && inner[1] + inner[3] <= outer[1] + outer[3]
}

fn clipped(rect: Rect, bounds: Rect) -> Option<Rect> {
    let x = rect[0].max(bounds[0]);
    let y = rect[1].max(bounds[1]);
    let right = (rect[0] + rect[2]).min(bounds[0] + bounds[2]);
    let bottom = (rect[1] + rect[3]).min(bounds[1] + bounds[3]);
    (right > x && bottom > y).then_some([x, y, right - x, bottom - y])
}

fn fill(cmds: &mut Vec<Cmd>, rect: Rect, colour: u32, bounds: Rect) {
    if let Some(rect) = clipped(rect, bounds) { cmds.push(Cmd::Fill { rect, argb: colour }); }
}

/// An unbroken curve of ink from one point to another, however far apart: short level and upright strokes that touch.
fn ink_line([x0, y0]: [f32; 2], [x1, y1]: [f32; 2]) -> Vec<Rect> {
    let point = |step: u8| {
        let t = f32::from(step) / 64.0;
        [x0 + (x1 - x0) * t, y0 + (y1 - y0) * t * t * (3.0 - 2.0 * t)]
    };
    (0..64)
        .flat_map(|step| {
            let ([ax, ay], [bx, by]) = (point(step), point(step + 1));
            [[ax.min(bx), ay, (bx - ax).abs() + 2.0, 2.0], [bx, ay.min(by), 2.0, (by - ay).abs() + 2.0]]
        })
        .collect()
}

pub(super) fn border(cmds: &mut Vec<Cmd>, r: Rect, colour: u32, bounds: Rect) {
    for side in [[r[0], r[1], r[2], 1.0], [r[0], r[1] + r[3] - 1.0, r[2], 1.0], [r[0], r[1], 1.0, r[3]], [r[0] + r[2] - 1.0, r[1], 1.0, r[3]]] {
        fill(cmds, side, colour, bounds);
    }
}

/// A topic's name on its card: whole words over as many lines as fit under it, in smaller letters where the name is long.
/// The lines and their text scale; cut only where even the smallest letters do not hold it.
fn name_lines(name: &str, w: f32, h: f32, zoom: f32, measure: &dyn Fn(&str) -> f32) -> (f32, Vec<String>) {
    let mut scale = zoom.min(1.0);
    while scale > 0.29 {
        let mut lines: Vec<String> = Vec::new();
        for word in name.split_whitespace() {
            match lines.last_mut() {
                Some(line) if measure(&format!("{line} {word}")) * scale <= w => {
                    line.push(' ');
                    line.push_str(word);
                }
                _ => lines.push(word.to_owned()),
            }
        }
        if lines.iter().all(|l| measure(l) * scale <= w) && lines.len() as f32 * NAME_LINE * scale <= h {
            return (scale, lines);
        }
        scale -= 0.05;
    }
    let scale = zoom.min(1.0);
    (scale, vec![ellipsize(name, w / scale, measure)])
}

/// What the search marks on the cards: the matching graph nodes (all others fade) and Enter's last stop.
#[derive(Clone, Copy, Debug, Default)]
pub struct Marks<'a> {
    pub strong: Option<&'a [usize]>,
    pub current: Option<&'a str>,
}

pub fn draw(research: &Research, bounds: Rect, view: Viewport, env: &Env, scroll: u16, cmds: &mut Vec<Cmd>, hits: &mut Vec<Hit>) {
    draw_marked(research, bounds, view, env, scroll, Marks::default(), cmds, hits);
}

// Coordinates and pointer are relative to the window's top left; pan is the graph origin in that space.
pub fn draw_marked(research: &Research, bounds: Rect, view: Viewport, env: &Env, scroll: u16, marks: Marks<'_>, cmds: &mut Vec<Cmd>, hits: &mut Vec<Hit>) {
    if !view.zoom.is_finite() || !(0.5..=1.5).contains(&view.zoom) || view.pan.iter().any(|v| !v.is_finite()) { return; }
    fill(cmds, bounds, 0xFFE3D1A2, bounds);
    let nodes = &research.graph.nodes;
    let hovered = nodes.iter().enumerate().find(|(_, n)| n.card.branch == research.branch && contained(card_rect(view, n.card.column, n.card.row), bounds) && inside(card_rect(view, n.card.column, n.card.row), env.pointer)).map(|(i, _)| i);
    let mut path = vec![false; nodes.len()];
    if let Some(i) = hovered { path[i] = true; }
    for _ in 0..nodes.len() {
        let mut changed = false;
        for link in &research.graph.links {
            let (from, to) = (usize::from(link.from), usize::from(link.to));
            if from < nodes.len() && to < nodes.len() && path[to] && !path[from] { path[from] = true; changed = true; }
        }
        if !changed { break; }
    }
    let max_col = nodes.iter().filter(|n| n.card.branch == research.branch).map(|n| n.card.column).max().unwrap_or(0);
    for col in 0..=max_col {
        let x = view.pan[0] + f32::from(col) * COLUMN * view.zoom;
        let band = [x - 6.0 * view.zoom, bounds[1], COLUMN * view.zoom, bounds[3]];
        fill(cmds, band, if col % 2 == 0 { 0x182F1A08 } else { 0x10FFFFFF }, bounds);
        let title = (env.tr)(era_key(col)).unwrap_or_else(|| era_key(col).to_owned());
        let label = [x, bounds[1] + 15.0, COLUMN * view.zoom - 8.0, 9.0];
        if contained(label, bounds) { cmds.push(Cmd::Text { text: ellipsize(&title, label[2], env.measure), at: [label[0], label[1]], argb: 0xFF60452A, shadow: false, scale: 1.0 }); }
    }
    // The hovered card's path goes on last, so no plain link covers it where they share a line.
    let on_path = |i: usize| research.graph.links.get(i).is_some_and(|l| [l.from, l.to].iter().all(|&n| path.get(usize::from(n)) == Some(&true)));
    let (lit, plain): (Vec<usize>, Vec<usize>) = (0..research.graph.links.len()).partition(|&i| on_path(i));
    for i in plain.into_iter().chain(lit) {
        let Some(link) = research.graph.links.get(i) else { continue };
        let (from, to) = (usize::from(link.from), usize::from(link.to));
        let (Some(a), Some(b)) = (nodes.get(from), nodes.get(to)) else { continue };
        if a.card.branch != research.branch || b.card.branch != research.branch { continue; }
        let a = card_rect(view, a.card.column, a.card.row);
        let b = card_rect(view, b.card.column, b.card.row);
        let (x0, y0, x1, y1) = (a[0] + a[2], a[1] + a[3] / 2.0, b[0], b[1] + b[3] / 2.0);
        let colour = if on_path(i) { 0xFF9B5424 } else { 0xFF765B3D };
        for piece in ink_line([x0, y0], [x1, y1]) { fill(cmds, piece, colour, bounds); }
    }
    let mut row = 0u16;
    for (index, node) in nodes.iter().enumerate() {
        if node.card.branch != research.branch { continue; }
        let current = row;
        row = row.saturating_add(1);
        let rect = card_rect(view, node.card.column, node.card.row);
        if !contained(rect, bounds) { continue; }
        cmds.push(Cmd::Sprite { tex: "builder_paper_wide2".into(), dst: rect });
        let ink = if node.state == NodeState::Locked { 0xFF9A8B72 } else { 0xFF422D1D };
        border(cmds, rect, if research.selected == Some(current) { 0xFF9C4D22 } else { ink }, bounds);
        let icon = (14.0 * view.zoom).min(rect[3] - 4.0);
        cmds.push(Cmd::Item { item: node.card.icon.clone(), at: [rect[0] + 2.0, rect[1] + 2.0], size: icon });
        let name_x = rect[0] + icon + 4.0;
        // The state mark shrinks with the card, never grows.
        let m = view.zoom.min(1.0);
        let name_width = (rect[2] - icon - 4.0 - 12.0 * m).max(0.0);
        let name = title(&node.id).render(env.tr);
        let unlock_size = (9.0 * view.zoom).min(9.0);
        let unlocks: &[String] = if view.zoom >= UNLOCKS_FROM { &node.card.unlocks } else { &[] };
        let name_height = rect[3] - 6.0 - if unlocks.is_empty() { 0.0 } else { unlock_size + 1.0 };
        let (scale, lines) = name_lines(&name, name_width, name_height, view.zoom, env.measure);
        for (i, line) in lines.into_iter().enumerate() {
            cmds.push(Cmd::Text { text: line, at: [name_x, rect[1] + 3.0 + NAME_LINE * scale * i as f32], argb: ink, shadow: false, scale });
        }
        let mx = rect[0] + rect[2] - 2.0 - 8.0 * m;
        let my = rect[1] + 2.0;
        let mark = [mx, my, 8.0 * m, 8.0 * m];
        match node.state {
            NodeState::Done => {
                fill(cmds, mark, 0xFF9F3529, bounds);
                cmds.push(Cmd::Sprite { tex: "icon_check".into(), dst: mark });
            }
            NodeState::Locked => cmds.push(Cmd::Sprite { tex: "locked_icon_light_gray".into(), dst: mark }),
            NodeState::Running(_) => {
                for [x, y, w, h] in [[0.0, 0.0, 8.0, 1.0], [1.0, 1.0, 6.0, 1.0], [3.0, 2.0, 2.0, 4.0], [1.0, 6.0, 6.0, 1.0], [0.0, 7.0, 8.0, 1.0]] {
                    fill(cmds, [mx + x * m, my + y * m, w * m, h * m], ink, bounds);
                }
            }
            NodeState::Available => {}
        }
        if let NodeState::Running(p) = node.state { fill(cmds, [rect[0] + 2.0, rect[1] + rect[3] - 3.0, (rect[2] - 4.0) * f32::from(p) / 100.0, 2.0], 0xFF86512B, bounds); }
        for (i, item) in unlocks.iter().enumerate() {
            let x = rect[0] + 2.0 + i as f32 * (unlock_size + 1.0);
            if x + unlock_size <= rect[0] + rect[2] { cmds.push(Cmd::Item { item: item.clone(), at: [x, rect[1] + rect[3] - unlock_size - 4.0], size: unlock_size }); }
        }
        if marks.strong.is_some_and(|strong| !strong.contains(&index)) { fill(cmds, rect, 0xB0E3D1A2, bounds); }
        if marks.current == Some(node.id.as_str()) { border(cmds, [rect[0] - 1.0, rect[1] - 1.0, rect[2] + 2.0, rect[3] + 2.0], 0xFFB8860B, bounds); }
        hits.push(Hit { rect, target: Target::Send(Id::new(Act::ResearchSelect, current).with_scroll(scroll)), enabled: true, tip: Some(name) });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_are_unbroken_however_long() {
        for to in [[60.0, 5.0], [40.0, 2400.0], [900.0, -1500.0], [-300.0, 700.0]] {
            let line = ink_line([10.0, 20.0], to);
            for pair in line.windows(2) {
                let [a, b] = [pair[0], pair[1]];
                assert!(a[0] <= b[0] + b[2] && b[0] <= a[0] + a[2] && a[1] <= b[1] + b[3] && b[1] <= a[1] + a[3], "{to:?}: {a:?} {b:?}");
            }
            let last = line.last().unwrap();
            assert!((last[0] - to[0]).abs() < 0.1 && to[1] >= last[1] - 0.1 && to[1] <= last[1] + last[3]);
        }
    }

    #[test]
    fn zoom_keeps_pointer_fixed_and_clamps() {
        let mut v = Viewport { pan: [20.0, 30.0], zoom: 1.0 };
        v.zoom_at([100.0, 90.0], 2.0);
        assert_eq!(v.zoom, 1.5);
        assert_eq!(v.pan, [-20.0, 0.0]);
        v.zoom_at([100.0, 90.0], 0.01);
        assert_eq!(v.zoom, 0.5);
        assert!((v.pan[0] - 60.0).abs() < 0.001);
        assert!((v.pan[1] - 60.0).abs() < 0.001);
    }

    #[test]
    fn center_and_clip_stay_in_window_coordinates() {
        let mut v = Viewport::default();
        let bounds = [40.0, 50.0, 200.0, 150.0];
        v.center_on(bounds, 2, 3);
        let card = card_rect(v, 2, 3);
        assert_eq!([card[0] + card[2] / 2.0, card[1] + card[3] / 2.0], [140.0, 125.0]);
        assert_eq!(clipped([35.0, 45.0, 10.0, 10.0], bounds), Some([40.0, 50.0, 5.0, 5.0]));
        assert!(clipped([0.0, 0.0, 10.0, 10.0], bounds).is_none());
    }

    #[test]
    fn no_topic_name_is_cut_at_any_zoom() {
        let measure = |s: &str| s.chars().map(|c| if "il.,:'! |".contains(c) { 3.5 } else { 6.0 }).sum::<f32>();
        for lang in [include_str!("../../../../assets/foundry_settlements/lang/en_us.json"), include_str!("../../../../assets/foundry_settlements/lang/de_de.json")] {
            let lang: std::collections::HashMap<String, String> = serde_json::from_str(lang).unwrap();
            let tr = |key: &str| lang.get(key).cloned();
            for node in &crate::core::research_tree::tree().nodes {
                let name = title(&node.id).render(&tr);
                for zoom in [0.5, 0.7, 0.75, 1.0, 1.5] {
                    let r = card_rect(Viewport { pan: [0.0, 0.0], zoom }, 0, 0);
                    let icon = (14.0 * zoom).min(r[3] - 4.0);
                    let unlocks = if zoom >= UNLOCKS_FROM { (9.0 * zoom).min(9.0) + 1.0 } else { 0.0 };
                    let (_, lines) = name_lines(&name, r[2] - icon - 4.0 - 12.0 * zoom.min(1.0), r[3] - 6.0 - unlocks, zoom, &measure);
                    assert_eq!(lines.join(" "), name.split_whitespace().collect::<Vec<_>>().join(" "), "cut at zoom {zoom}");
                }
            }
        }
    }

    #[test]
    fn cards_use_branch_local_selection_and_stay_inside_bounds() {
        use crate::core::ui::research_layout::{Card, Graph, GraphNode, Link};
        let node = |branch, column, id: &str| GraphNode {
            card: Card { branch, column, row: 0, icon: "minecraft:stone".into(), unlocks: vec![] },
            id: id.into(), state: NodeState::Available,
        };
        let research = Research {
            graph: Graph { branches: vec!["a".into(), "b".into()], nodes: vec![node(1, 0, "other"), node(0, 0, "first"), node(0, 1, "second")], links: vec![Link { from: 1, to: 2 }] },
            branches: vec![], branch: 0, nodes: vec![], selected: Some(1), detail: None, note: None, queue: vec![], waiting: None,
        };
        let measure = |s: &str| s.len() as f32 * 6.0;
        let tr = |_: &str| Some("Era".to_owned());
        let env = Env { measure: &measure, tr: &tr, pointer: [200.0, 80.0], pressed: None };
        let bounds = [20.0, 20.0, 300.0, 150.0];
        let mut cmds = vec![];
        let mut hits = vec![];
        draw(&research, bounds, Viewport { pan: [30.0, 50.0], zoom: 1.0 }, &env, 0, &mut cmds, &mut hits);
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].target, Target::Send(Id::new(Act::ResearchSelect, 0)));
        assert_eq!(hits[1].target, Target::Send(Id::new(Act::ResearchSelect, 1)));
        assert!(hits.iter().all(|h| contained(h.rect, bounds)));
        assert!(cmds.iter().any(|c| matches!(c, Cmd::Fill { argb: 0xFF9B5424, .. })));
    }

    #[test]
    fn the_hovered_path_is_drawn_over_the_other_links() {
        use crate::core::ui::research_layout::{Card, Graph, GraphNode, Link};
        let node = |column, row, id: &str| GraphNode {
            card: Card { branch: 0, column, row, icon: "minecraft:stone".into(), unlocks: vec![] },
            id: id.into(), state: NodeState::Available,
        };
        // The plain link comes after the hovered one in the graph, and both leave the first card on one line.
        let research = Research {
            graph: Graph { branches: vec!["a".into()], nodes: vec![node(0, 0, "first"), node(1, 0, "second"), node(1, 1, "third")], links: vec![Link { from: 0, to: 1 }, Link { from: 0, to: 2 }] },
            branches: vec![], branch: 0, nodes: vec![], selected: None, detail: None, note: None, queue: vec![], waiting: None,
        };
        let measure = |s: &str| s.len() as f32 * 6.0;
        let tr = |_: &str| None;
        let view = Viewport { pan: [30.0, 50.0], zoom: 1.0 };
        let card = card_rect(view, 1, 0);
        let env = Env { measure: &measure, tr: &tr, pointer: [card[0] + 5.0, card[1] + 5.0], pressed: None };
        let mut cmds = vec![];
        draw(&research, [20.0, 20.0, 400.0, 250.0], view, &env, 0, &mut cmds, &mut vec![]);
        let at = |colour: u32| cmds.iter().enumerate().filter(|(_, c)| matches!(c, Cmd::Fill { argb, .. } if *argb == colour)).map(|(i, _)| i).collect::<Vec<_>>();
        let (plain, lit) = (at(0xFF765B3D), at(0xFF9B5424));
        assert!(!plain.is_empty() && !lit.is_empty());
        assert!(plain.iter().max() < lit.iter().min());
    }
}
