use super::{C, Cmd, Env, Frame, ListInfo, Target};
use crate::core::ui::ids::Act;
use crate::core::ui::layout::{BAD, GOOD, INK, MUTED};
use crate::core::ui::list::{ListGeom, Rect, inside};
use crate::core::ui::registry::{self, Window};
use crate::core::ui::view::{BuildMaterial, BuildPalette, BuildTile, BuildTileKind, Txt};

const GAP: f32 = 2.0;
const RIGHT_MARGIN: f32 = 2.0;
const ROW: f32 = 10.0;
// Side padding that clears the paper texture's border, drawn about 6 px inside the card.
const CARD_PAD: f32 = 10.0;
// Four content rows, the scroll row and the padding.
const CARD_MIN: f32 = 4.0 * ROW + 12.0 + ROW;
const DEFAULT_VIEWPORT: [f32; 2] = [427.0, 240.0];

#[derive(Clone, Debug, Default)]
pub struct HoverScroll {
    pub tile: Option<usize>,
    pub tile_rect: Rect,
    pub card_rect: Rect,
    pub offset: usize,
    pub max: usize,
}

impl HoverScroll {
    pub fn contains(&self, at: [f32; 2]) -> bool {
        self.tile.is_some() && self.max > 0 && (inside(self.tile_rect, at) || inside(self.card_rect, at))
    }

    pub fn scroll(&mut self, rows: i64) {
        self.offset = (self.offset as i64 + rows).clamp(0, self.max as i64) as usize;
    }
}

struct CardRow {
    icon: Option<String>,
    indent: f32,
    text: String,
    count: Option<String>,
    color: u32,
}

fn hover_card(c: &mut C<'_>, tile: &BuildTile, viewport: [f32; 2], state: &mut HoverScroll, grid_top: f32, panel: Rect) {
    let width = 200.0_f32.min(viewport[0]);
    let measure = c.env.measure;
    let mut rows: Vec<CardRow> = Vec::new();
    let add = |rows: &mut Vec<CardRow>, icon: Option<String>, text: String, count: Option<String>, color: u32, reserved: f32| {
        let indent = if icon.is_some() { CARD_PAD + 14.0 } else { CARD_PAD };
        for (i, line) in lines(&text, width - indent - CARD_PAD - reserved, measure).into_iter().enumerate() {
            let first = i == 0;
            rows.push(CardRow { icon: icon.clone().filter(|_| first), indent, text: line, count: count.clone().filter(|_| first), color });
        }
    };
    add(&mut rows, (!tile.icon.is_empty()).then(|| tile.icon.clone()), c.txt(&tile.title), None, INK, 0.0);
    if let Some(lock) = &tile.lock {
        add(&mut rows, None, c.txt(lock), None, BAD, 0.0);
        if let Some(tip) = &tile.tip { add(&mut rows, None, c.txt(tip), None, BAD, 0.0); }
    }
    // The title and the blocker stay put while the rest scrolls.
    let pinned = rows.len();
    if tile.materials.is_empty() {
        let cost = c.txt(&tile.cost);
        if !cost.is_empty() { add(&mut rows, None, cost, None, INK, 0.0); }
    } else {
        let count = |material: &BuildMaterial| format!("{}/{}", material.have, material.need);
        let column = tile.materials.iter().map(|material| measure(&count(material))).fold(0.0_f32, f32::max) + 4.0;
        for missing in [true, false] {
            for material in tile.materials.iter().filter(|material| (material.have < material.need) == missing) {
                add(&mut rows, Some(material.item.clone()), c.txt(&material.name), Some(count(material)), if missing { BAD } else { GOOD }, column);
            }
        }
    }
    if let Some(purpose) = &tile.purpose { add(&mut rows, None, c.txt(purpose), None, INK, 0.0); }
    if let Some([x, y, z]) = tile.size { add(&mut rows, None, format!("{}: {x} × {y} × {z}", c.key("ui.foundry_settlements.build_size")), None, INK, 0.0); }
    if tile.work_spot { add(&mut rows, None, c.key("ui.foundry_settlements.build_work_spot"), None, INK, 0.0); }
    let beside = viewport[0] - (panel[0] + panel[2]) >= width;
    let headroom = if beside { grid_top } else { grid_top.min(panel[1]) }.clamp(0.0, viewport[1]);
    let fits = ((headroom - 12.0) / ROW).floor().max(1.0) as usize;
    let overflow = rows.len() > fits;
    let visible = if overflow { ((headroom - 12.0 - ROW) / ROW).floor().max(1.0) as usize } else { rows.len() };
    let pinned = pinned.min(visible.saturating_sub(1));
    state.max = rows.len().saturating_sub(visible);
    state.offset = state.offset.min(state.max);
    let height = (visible as f32 * ROW + 12.0 + if overflow { ROW } else { 0.0 }).min(headroom);
    let y = headroom - height;
    let anchor = state.tile_rect;
    let left = if y + height > panel[1] { panel[0] + panel[2] } else { 0.0 };
    let x = (anchor[0] + anchor[2] - width).max(left).min(viewport[0] - width).max(0.0);
    state.card_rect = [x, y, width, height];
    c.fill(state.card_rect, 0xFF6E4A2D);
    c.sprite("builder_paper_wide2", [x + 2.0, y + 2.0, (width - 4.0).max(0.0), (height - 4.0).max(0.0)]);
    for (i, row) in rows.iter().take(pinned).chain(rows.iter().skip(pinned + state.offset).take(visible - pinned)).enumerate() {
        let top = y + 6.0 + i as f32 * ROW;
        if let Some(item) = &row.icon { c.cmds.push(Cmd::Item { item: item.clone(), at: [x + CARD_PAD, top], size: ROW }); }
        c.text(&row.text, x + row.indent, top, row.color, false);
        if let Some(count) = &row.count { c.text(count, x + width - CARD_PAD - measure(count), top, row.color, false); }
    }
    if overflow {
        let args = vec![Txt::lit((state.offset + 1).to_string()), Txt::lit((state.max + 1).to_string())];
        let footer = c.txt(&Txt::Key { key: "ui.foundry_settlements.build_card_scroll".into(), args });
        c.text(&footer, x + CARD_PAD, y + height - 15.0, INK, false);
    }
}

/// A small arrow on a tile's top right corner that scrolls the catalogue one row.
fn arrow(c: &mut C<'_>, tile: Rect, drop: f32, up: bool) {
    let rect = [tile[0] + tile[2] - 13.0, tile[1] + 3.0 + drop, 11.0, 9.0];
    for step in 0..5 {
        let row = if up { step } else { 4 - step };
        c.fill([rect[0] + 5.0 - step as f32, rect[1] + 2.0 + row as f32, 2.0 * step as f32 + 1.0, 1.0], INK);
    }
    c.hit(rect, Target::Scroll(if up { 1 } else { -1 }), true, None);
}

fn lines(text: &str, width: f32, measure: &dyn Fn(&str) -> f32) -> Vec<String> {
    let mut result = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        let candidate = if line.is_empty() { word.to_owned() } else { format!("{line} {word}") };
        if measure(&candidate) <= width {
            line = candidate;
            continue;
        }
        if !line.is_empty() { result.push(std::mem::take(&mut line)); }
        for ch in word.chars() {
            let candidate = format!("{line}{ch}");
            if !line.is_empty() && measure(&candidate) > width {
                result.push(std::mem::take(&mut line));
            }
            line.push(ch);
        }
    }
    if !line.is_empty() { result.push(line); }
    result
}

fn is_tier(word: &str) -> bool {
    ["ulv", "lv", "mv", "hv", "ev", "iv"].iter().any(|tier| word.eq_ignore_ascii_case(tier))
}

/// Caption pieces that never break: a bracketed group, a tier or count suffix, a word with its number.
fn units(text: &str, width: f32, measure: &dyn Fn(&str) -> f32) -> Vec<String> {
    let mut units: Vec<(String, bool)> = Vec::new();
    let mut open = false;
    for word in text.split_whitespace() {
        let suffix = is_tier(word) || word.starts_with(|ch: char| ch.is_ascii_digit());
        let number = word.chars().all(|ch| ch.is_ascii_digit());
        match units.last_mut() {
            Some((unit, previous)) if open || (suffix && *previous) || number => {
                unit.push(' ');
                unit.push_str(word);
            }
            _ => units.push((word.to_owned(), suffix)),
        }
        open = (open || word.starts_with('(')) && !word.ends_with(')');
    }
    units.into_iter().flat_map(|(unit, _)| {
        if measure(&unit) * 0.7 <= width { vec![unit] } else { unit.split(' ').map(str::to_owned).collect() }
    }).collect()
}

fn tile_lines(text: &str, width: f32, measure: &dyn Fn(&str) -> f32) -> (f32, Vec<String>) {
    let mut units = units(text, width, measure);
    let widest = units.iter().map(|unit| measure(unit)).fold(0.0_f32, f32::max);
    let scale = if widest > 0.0 { (width / widest).clamp(0.7, 1.0) } else { 1.0 };
    for unit in &mut units {
        if measure(unit) * scale > width {
            while !unit.is_empty() && measure(&format!("{}\u{2026}", unit)) * scale > width { unit.pop(); }
            unit.push('\u{2026}');
        }
    }
    let mut result = Vec::new();
    let mut line = String::new();
    for unit in &units {
        let candidate = if line.is_empty() { unit.clone() } else { format!("{line} {unit}") };
        if line.is_empty() || measure(&candidate) * scale <= width {
            line = candidate;
        } else {
            result.push(std::mem::take(&mut line));
            line = unit.clone();
        }
    }
    if !line.is_empty() { result.push(line); }
    if result.len() == 2 {
        let longest = |pair: &[String; 2]| measure(&pair[0]).max(measure(&pair[1]));
        let balanced = (1..units.len())
            .map(|at| [units[..at].join(" "), units[at..].join(" ")])
            .filter(|pair| longest(pair) * scale <= width)
            .min_by(|a, b| longest(a).total_cmp(&longest(b)));
        if let Some(pair) = balanced { result = pair.into(); }
    }
    (scale, result)
}

struct Layout {
    category_width: f32,
    category_height: f32,
    tile: f32,
    columns: usize,
    rows: usize,
    grid_x: f32,
    bottom: f32,
}

impl Layout {
    /// The drawn grid, which is also where the wheel scrolls it.
    fn geom(&self, tiles: usize) -> ListGeom {
        let total = tiles.div_ceil(self.columns);
        let shown = total.clamp(1, self.rows) as f32;
        let pitch = self.tile + GAP;
        ListGeom::fixed([self.grid_x, self.bottom - shown * pitch, self.columns as f32 * pitch - GAP, shown * pitch], pitch, total)
    }
}

fn layout(palette: &BuildPalette, viewport: [f32; 2], env: &Env) -> Layout {
    let labels: Vec<_> = registry::tabs(Window::Build).iter().map(|tab| Txt::key(tab.title).render(env.tr)).collect();
    let longest = labels.iter().flat_map(|s| s.split_whitespace()).map(|w| (env.measure)(w)).fold(0.0_f32, f32::max);
    let category_width = (longest + 10.0).max(64.0).min((viewport[0] * 0.24).max(1.0));
    let category_lines = labels.iter().map(|s| lines(s, category_width - 6.0, env.measure).len()).max().unwrap_or(1);
    let category_height = (category_lines as f32 * 9.0 + 6.0).max(18.0);
    let two_rows = (viewport[1] - 3.0 - CARD_MIN) / 2.0 - GAP;
    let tile_max = 96.0_f32.min((viewport[0] - category_width * 2.0 - 12.0) / 2.0).min(two_rows.floor()).max(1.0);
    let mut tile = 66.0_f32.min(tile_max);
    while tile < tile_max && palette.tiles.iter().any(|entry| {
        let name = entry.title.render(env.tr);
        tile_lines(&name, tile - 6.0, env.measure).1.len() as f32 * 9.0 + 25.0 > tile
    }) {
        tile = (tile + 2.0).min(tile_max);
    }
    let grid_x = 2.0 * (category_width + GAP) + 4.0;
    let bottom = viewport[1] - 3.0;
    let columns = (((viewport[0] - grid_x - RIGHT_MARGIN + GAP) / (tile + GAP)).floor() as usize).max(1);
    let rows = (((bottom - CARD_MIN) / (tile + GAP)).floor() as usize).max(1);
    Layout { category_width, category_height, tile, columns, rows, grid_x, bottom }
}

pub fn geom(palette: &BuildPalette, viewport: [f32; 2], env: &Env) -> ListGeom {
    layout(palette, viewport, env).geom(palette.tiles.len())
}

pub fn geom_default(palette: &BuildPalette) -> ListGeom {
    let measure = |s: &str| s.chars().count() as f32 * 6.0;
    let tr = |key: &str| Some(key.rsplit('_').next().unwrap_or(key).to_owned());
    geom(palette, DEFAULT_VIEWPORT, &Env { measure: &measure, tr: &tr, pointer: [-1.0, -1.0], pressed: None })
}

pub fn compose_default(palette: &BuildPalette, hidden_tabs: u32, scroll: usize, env: &Env) -> Frame {
    compose(palette, hidden_tabs, scroll, DEFAULT_VIEWPORT, env)
}

pub fn compose(palette: &BuildPalette, hidden_tabs: u32, scroll: usize, viewport: [f32; 2], env: &Env) -> Frame {
    compose_with_hover(palette, hidden_tabs, scroll, viewport, env, &mut HoverScroll::default())
}

pub fn compose_with_hover(palette: &BuildPalette, hidden_tabs: u32, scroll: usize, viewport: [f32; 2], env: &Env, hover: &mut HoverScroll) -> Frame {
    let l = layout(palette, viewport, env);
    let geom = l.geom(palette.tiles.len());
    let scroll = scroll.min(geom.max_scroll());
    let mut c = C { env, cmds: Vec::new(), hits: Vec::new(), cuts: Vec::new(), scroll: scroll as u16 };
    let tabs: Vec<_> = registry::shown(Window::Build, hidden_tabs).collect();
    let tab_rows = tabs.len().div_ceil(2);
    let panel_height = tab_rows as f32 * (l.category_height + GAP) + 6.0;
    let panel: Rect = [0.0, (viewport[1] - panel_height).max(0.0), l.grid_x - 2.0, panel_height.min(viewport[1])];
    c.fill(panel, 0xFF6E4A2D);
    c.sprite("builder_paper_wide2", [panel[0] + 2.0, panel[1] + 2.0, panel[2] - 4.0, panel[3] - 4.0]);
    for (at, (slot, tab)) in tabs.iter().enumerate() {
        let col = at % 2;
        let alone = col == 0 && at + 1 == tabs.len();
        let width = if alone { 2.0 * l.category_width + GAP } else { l.category_width };
        let y = l.bottom - (tab_rows - at / 2) as f32 * (l.category_height + GAP);
        let rect = [2.0 + col as f32 * (l.category_width + GAP), y, width, l.category_height];
        let label = c.key(tab.title);
        let id = c.id(Act::PaperTab, u16::from(*slot));
        c.button(rect, &label, true, Target::Send(id), None, *slot == palette.category);
    }
    let slots = l.columns * l.rows;
    let mut hovered = None;
    let mut grid_top = viewport[1];
    let shown: Vec<_> = (0..slots).filter_map(|slot| {
        let index = if slot < 2 { slot } else { slot + scroll * l.columns };
        let tile = palette.tiles.get(index)?;
        let name = c.txt(&tile.title);
        let (scale, wrapped) = tile_lines(&name, l.tile - 6.0, env.measure);
        Some((slot, index, tile, name, scale, wrapped))
    }).collect();
    // One icon band per row: what the row's tallest caption leaves free.
    let mut captions = vec![0.0_f32; l.rows];
    for (slot, .., scale, wrapped) in &shown {
        let row = slot / l.columns;
        captions[row] = captions[row].max(wrapped.len() as f32 * 9.0 * scale);
    }
    let mut top_row = None;
    let mut bottom_row = None;
    for (slot, index, tile, name, scale, wrapped) in shown {
        let col = slot % l.columns;
        let row = slot / l.columns;
        let rect = [l.grid_x + col as f32 * (l.tile + GAP), l.bottom - (row + 1) as f32 * (l.tile + GAP), l.tile, l.tile];
        grid_top = grid_top.min(rect[1]);
        // Slots 0 and 1 are the pinned tools, which never scroll and never carry an arrow.
        if slot >= 2 {
            top_row = Some(rect);
            if row == 2 / l.columns { bottom_row = Some(rect); }
        }
        c.fill(rect, 0xFF6E4A2D);
        c.sprite("builder_paper_wide2", [rect[0] + 1.0, rect[1] + 1.0, rect[2] - 2.0, rect[3] - 2.0]);
        let line_height = 9.0 * scale;
        let text_top = rect[1] + l.tile - 3.0 - wrapped.len() as f32 * line_height;
        let band = l.tile - 3.0 - captions[row];
        let icon_size = (band - 5.0).clamp(1.0, 28.0);
        let [x, y] = [rect[0] + (l.tile - icon_size) / 2.0, rect[1] + (band - icon_size) / 2.0];
        if tile.kind == BuildTileKind::RemoveZone {
            let unit = icon_size / 14.0;
            for outline in [[1.0, 1.0, 10.0, 1.0], [1.0, 10.0, 10.0, 1.0], [1.0, 2.0, 1.0, 8.0], [10.0, 2.0, 1.0, 8.0]] {
                c.fill([x + outline[0] * unit, y + outline[1] * unit, outline[2] * unit, outline[3] * unit], INK);
            }
            for i in 0..5 {
                c.fill([x + (8 + i) as f32 * unit, y + (8 + i) as f32 * unit, unit, unit], BAD);
                c.fill([x + (12 - i) as f32 * unit, y + (8 + i) as f32 * unit, unit, unit], BAD);
            }
        } else if !tile.icon.is_empty() {
            c.cmds.push(Cmd::Item { item: tile.icon.clone(), at: [x, y], size: icon_size });
        }
        if tile.lock.is_some() { c.fill([rect[0] + 1.0, rect[1] + 1.0, rect[2] - 2.0, rect[3] - 2.0], 0x70B5A88C); }
        for (line, text) in wrapped.iter().enumerate() {
            let x = rect[0] + 3.0 + (l.tile - 6.0 - (env.measure)(text) * scale) / 2.0;
            c.cmds.push(Cmd::Text { text: text.clone(), at: [x, text_top + line as f32 * line_height], argb: if tile.lock.is_some() { MUTED } else { INK }, shadow: false, scale });
        }
        if tile.lock.is_some() {
            c.sprite("locked_icon_light_gray", [rect[0] + 3.0, rect[1] + 3.0, 10.0, 10.0]);
        } else if !tile.materials.is_empty() {
            c.fill([rect[0] + 2.0, rect[1] + 2.0, 4.0, 4.0], if tile.has_materials { GOOD } else { BAD });
        }
        let mut tip = vec![name];
        for detail in std::iter::once(&tile.cost).chain(tile.tip.iter()).chain(tile.lock.iter()) {
            let detail = c.txt(detail);
            if !detail.is_empty() { tip.push(detail); }
        }
        let id = c.id(Act::PaperRow, index as u16);
        c.hit(rect, Target::Send(id), tile.enabled && tile.lock.is_none(), Some(tip.join("\n")));
        if inside(rect, env.pointer) { hovered = Some((index, tile, rect)); }
    }
    if let (Some(top), Some(bottom)) = (top_row, bottom_row) {
        if scroll < geom.max_scroll() { arrow(&mut c, top, 0.0, true); }
        // One scrolling row carries both, the down arrow under the up arrow.
        if scroll > 0 { arrow(&mut c, bottom, if bottom == top { 10.0 } else { 0.0 }, false); }
    }
    let bridge = [hover.tile_rect[0], hover.card_rect[1] + hover.card_rect[3], hover.tile_rect[2], (hover.tile_rect[1] - hover.card_rect[1] - hover.card_rect[3]).max(0.0)];
    if hovered.is_none() && hover.tile.is_some() && hover.max > 0 && (inside(hover.card_rect, env.pointer) || inside(bridge, env.pointer)) {
        if let Some(index) = hover.tile {
            hovered = palette.tiles.get(index).map(|tile| (index, tile, hover.tile_rect));
        }
    }
    if let Some((index, tile, rect)) = hovered {
        if tile.kind == BuildTileKind::Entry {
            if hover.tile != Some(index) { hover.offset = 0; }
            hover.tile = Some(index);
            hover.tile_rect = rect;
            hover_card(&mut c, tile, viewport, hover, grid_top, panel);
        } else {
            *hover = HoverScroll::default();
            if let Some(tip) = c.hits.iter().rev().find(|h| inside(h.rect, env.pointer)).and_then(|h| h.tip.clone()) {
                c.cmds.push(Cmd::Tooltip(tip.split('\n').map(str::to_owned).collect()));
            }
        }
    } else {
        *hover = HoverScroll::default();
        if let Some(tip) = c.hits.iter().rev().find(|h| inside(h.rect, env.pointer)).and_then(|h| h.tip.clone()) {
            c.cmds.push(Cmd::Tooltip(tip.split('\n').map(str::to_owned).collect()));
        }
    }
    let list = (geom.max_scroll() > 0).then(|| ListInfo { track: geom.rect, geom });
    Frame { size: viewport, cmds: c.cmds, hits: c.hits, list, scroll, pan: None, cuts: c.cuts }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::ui::view::{BuildTile, BuildTileKind};

    fn palette() -> BuildPalette {
        let tile = BuildTile { kind: BuildTileKind::Entry, icon: "minecraft:stone".into(), title: Txt::lit("Stone wall"), cost: Txt::lit("Stone"), lock: None, tip: None, purpose: None, materials: vec![BuildMaterial { item: "minecraft:stone".into(), name: Txt::lit("Stone"), have: 3, need: 2 }], size: Some([1, 1, 1]), work_spot: false, has_materials: true, enabled: true };
        BuildPalette { category: 0, tiles: vec![tile; 60] }
    }

    #[test]
    fn category_panel_stays_bottom_docked_for_one_and_five_grid_rows() {
        let env = Env { measure: &|s| s.chars().count() as f32 * 6.0, tr: &|_| Some("Category".into()), pointer: [-1.0, -1.0], pressed: None };
        for scale in [2.0, 3.0, 4.0] {
            let viewport = [3840.0 / scale, 2160.0 / scale];
            let mut p = palette();
            let columns = layout(&p, viewport, &env).columns;
            let mut panels = Vec::new();
            for rows in [1, 5] {
                p.tiles = vec![p.tiles[0].clone(); columns * rows];
                let frame = compose(&p, 0, 0, viewport, &env);
                let Cmd::Fill { rect, .. } = frame.cmds[0] else { panic!("expected panel") };
                assert_eq!(rect[1] + rect[3], viewport[1]);
                panels.push(rect);
            }
            assert_eq!(panels[0], panels[1], "scale {scale}");
        }
    }

    #[test]
    fn export_build_palette_dock_snapshots() {
        if std::env::var_os("FOUNDRY_UI_DUMP").is_none() { return; }
        let env = Env { measure: &|s| s.chars().count() as f32 * 6.0, tr: &|key| Some(key.rsplit('_').next().unwrap_or(key).to_owned()), pointer: [-1.0, -1.0], pressed: None };
        let mut windows = Vec::new();
        for scale in [2, 3, 4] {
            let viewport = [3840.0 / scale as f32, 2160.0 / scale as f32];
            let mut p = palette();
            let columns = layout(&p, viewport, &env).columns;
            let entry = p.tiles[0].clone();
            for rows in [1, 5] {
                p.tiles = vec![entry.clone(); columns * rows];
                p.tiles[0].kind = BuildTileKind::Cancel;
                p.tiles[0].title = Txt::lit("Cancel");
                p.tiles[1].kind = BuildTileKind::Deconstruct;
                p.tiles[1].title = Txt::lit("Deconstruct");
                p.tiles[1].icon = "minecraft:iron_pickaxe".into();
                let frame = compose(&p, 0, 0, viewport, &env);
                windows.push(serde_json::json!({"name": format!("build_dock_scale_{scale}_rows_{rows}"), "size": viewport, "cmds": frame.cmds.iter().map(crate::core::ui::paper_tests::cmd_json).collect::<Vec<_>>() }));
            }
        }
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tools/ui_preview_cmds_build_dock.json");
        std::fs::write(path, serde_json::to_vec_pretty(&serde_json::json!({"windows": windows})).unwrap()).unwrap();
    }

    #[test]
    fn remove_zone_draws_its_own_glyph_and_keeps_the_tile_target() {
        let mut p = palette();
        p.tiles.truncate(3);
        p.tiles[0].kind = BuildTileKind::Cancel;
        p.tiles[0].icon = "minecraft:barrier".into();
        p.tiles[2].kind = BuildTileKind::RemoveZone;
        p.tiles[2].icon.clear();
        let env = Env { measure: &|s| s.chars().count() as f32 * 6.0, tr: &|_| Some("Category".into()), pointer: [-1.0, -1.0], pressed: None };
        let frame = compose(&p, 0, 0, [427.0, 240.0], &env);
        let hit = frame.hits.iter().find(|h| matches!(h.target, Target::Send(id) if id.act == Act::PaperRow && id.row == 2)).unwrap();
        assert!(hit.enabled);
        assert!(frame.cmds.iter().any(|cmd| matches!(cmd, Cmd::Item { item, .. } if item == "minecraft:barrier")));
        assert!(frame.cmds.iter().any(|cmd| matches!(cmd, Cmd::Fill { rect, argb } if *argb == BAD && inside(hit.rect, [rect[0], rect[1]]))));
        assert!(!frame.cmds.iter().any(|cmd| matches!(cmd, Cmd::Item { at, .. } if inside(hit.rect, *at))));
    }

    #[test]
    fn viewport_dock_preserves_world_and_pins_targets_when_scrolled() {
        let p = palette();
        let env = Env { measure: &|s| s.chars().count() as f32 * 6.0, tr: &|_| Some("Category".into()), pointer: [-1.0, -1.0], pressed: None };
        let frame = compose(&p, 0, usize::MAX, [427.0, 240.0], &env);
        assert!(frame.scroll > 0);
        assert!(frame.hits.iter().any(|h| matches!(h.target, Target::Send(id) if id.act == Act::PaperRow && id.row == 0)));
        assert!(frame.hits.iter().any(|h| matches!(h.target, Target::Send(id) if id.act == Act::PaperRow && id.row == 1)));
        assert!(frame.hits.iter().all(|h| h.rect[1] >= 30.0));
        assert!(frame.cmds.iter().all(|cmd| !matches!(cmd, Cmd::Fill { rect, .. } if rect[1] < 30.0)));
        assert!(frame.hits.iter().all(|h| h.rect[0] >= 0.0 && h.rect[0] + h.rect[2] <= 427.0 && h.rect[1] + h.rect[3] <= 240.0));
    }

    #[test]
    fn locked_and_missing_material_tiles_keep_their_server_indices() {
        let mut p = palette();
        p.tiles[2].lock = Some(Txt::lit("Research required"));
        p.tiles[2].enabled = false;
        p.tiles[3].has_materials = false;
        let env = Env { measure: &|s| s.chars().count() as f32 * 6.0, tr: &|_| Some("Category".into()), pointer: [-1.0, -1.0], pressed: None };
        let frame = compose(&p, 0, 0, [427.0, 240.0], &env);
        let tile = |row| frame.hits.iter().find(|h| matches!(h.target, Target::Send(id) if id.act == Act::PaperRow && id.row == row)).unwrap();
        assert!(!tile(2).enabled);
        assert!(tile(3).enabled);
        assert!(frame.cmds.iter().any(|cmd| matches!(cmd, Cmd::Sprite { tex, .. } if tex == "locked_icon_light_gray")));
        assert!(frame.cmds.iter().any(|cmd| matches!(cmd, Cmd::Fill { argb, .. } if *argb == BAD)));
        assert!(frame.cmds.iter().any(|cmd| matches!(cmd, Cmd::Fill { argb, .. } if *argb == GOOD)));
        assert!(frame.cuts.is_empty());
    }

    #[test]
    fn overflowing_card_scrolls_all_materials_within_viewport() {
        let mut tile = palette().tiles.remove(0);
        tile.title = Txt::lit("A very long localized heading ".repeat(20));
        tile.materials = (0..45).map(|i| BuildMaterial { item: format!("test:item_{i}"), name: Txt::lit(format!("Material{i}")), have: 0, need: 1 }).collect();
        let measure = |s: &str| s.chars().count() as f32 * 6.0;
        let tr = |key: &str| Some(key.to_owned());
        let env = Env { measure: &measure, tr: &tr, pointer: [220.0, 100.0], pressed: None };
        let mut state = HoverScroll { tile: Some(2), tile_rect: [210.0, 90.0, 60.0, 60.0], ..HoverScroll::default() };
        let mut seen = std::collections::HashSet::new();
        loop {
            let mut c = C { env: &env, cmds: Vec::new(), hits: Vec::new(), cuts: Vec::new(), scroll: 0 };
            hover_card(&mut c, &tile, DEFAULT_VIEWPORT, &mut state, 90.0, [0.0; 4]);
            for cmd in &c.cmds {
                match cmd {
                    Cmd::Fill { rect, .. } | Cmd::Sprite { dst: rect, .. } => assert!(rect[0] >= 0.0 && rect[1] >= 0.0 && rect[0] + rect[2] <= 427.0 && rect[1] + rect[3] <= 240.0),
                    Cmd::Text { text, at, .. } => assert!(at[0] >= 0.0 && at[1] >= 0.0 && at[0] + measure(text) <= 427.0 && at[1] + 9.0 <= 240.0),
                    Cmd::Item { item, at, size } => { assert!(at[0] >= 0.0 && at[1] >= 0.0 && at[0] + size <= 427.0 && at[1] + size <= 240.0); seen.insert(item.clone()); },
                    _ => {}
                }
            }
            assert!(state.contains([state.card_rect[0] + 1.0, state.card_rect[1] + 1.0]));
            if state.offset == state.max { break; }
            state.scroll(1);
        }
        for i in 0..45 { assert!(seen.contains(&format!("test:item_{i}"))); }
        assert!(!state.contains([426.0, 0.0]));
    }

    #[test]
    fn tile_words_are_ellipsized_without_splitting() {
        let measure = |s: &str| s.chars().count() as f32 * 6.0;
        for title in ["Deconstruct", "Cobblestone", "Cartography table", "Researcher hut", "Lumberjack hut", "Verteidigung", "Zone entfernen", "ÜbermäßiglangesEinzelwort"] {
            let (scale, wrapped) = tile_lines(title, 48.0, &measure);
            assert!(wrapped.iter().all(|line| measure(line) * scale <= 48.0));
            let original: Vec<_> = title.split_whitespace().collect();
            let shown: Vec<_> = wrapped.iter().flat_map(|line| line.split_whitespace()).collect();
            assert_eq!(original.len(), shown.len());
            for (word, part) in original.iter().zip(shown) {
                assert!(word.starts_with(part.strip_suffix('\u{2026}').unwrap_or(part)));
            }
        }
    }

    #[test]
    fn common_names_remain_whole_at_pc_gui_scales() {
        let measure = |s: &str| s.chars().count() as f32 * 6.0;
        let tr = |_: &str| Some("Category".into());
        for viewport in [[1120.0, 630.0], [746.0, 420.0], [560.0, 315.0]] {
            let mut p = palette();
            p.tiles.truncate(3);
            for (tile, name) in p.tiles.iter_mut().zip(["Deconstruct", "Cobblestone", "Cartography table"]) { tile.title = Txt::lit(name); }
            let env = Env { measure: &measure, tr: &tr, pointer: [-1.0, -1.0], pressed: None };
            let frame = compose(&p, 0, 0, viewport, &env);
            for (index, name) in ["Deconstruct", "Cobblestone", "Cartography table"].iter().enumerate() {
                let hit = frame.hits.iter().find(|hit| matches!(hit.target, Target::Send(id) if id.act == Act::PaperRow && id.row == index as u16)).unwrap();
                let words: Vec<_> = frame.cmds.iter().filter_map(|cmd| match cmd {
                    Cmd::Text { text, at, scale, .. } if at[0] >= hit.rect[0] && at[0] + measure(text) * scale <= hit.rect[0] + hit.rect[2] && at[1] >= hit.rect[1] && at[1] < hit.rect[1] + hit.rect[3] => Some(text.as_str()),
                    _ => None,
                }).collect();
                assert_eq!(words.join(" "), *name, "viewport {viewport:?}");
            }
        }
    }

    #[test]
    fn longest_shipped_german_build_labels_fit() {
        let lang: serde_json::Value = serde_json::from_str(include_str!("../../../../assets/foundry_settlements/lang/de_de.json")).unwrap();
        let keys = ["build_deconstruct_btn", "build_zone_remove", "build_zone_stockpile", "build_zone_farm", "build_zone_restricted", "build_zone_forest", "build_zone_mine", "build_zone_pasture"];
        let mut labels: Vec<&str> = keys.iter().map(|key| lang[format!("ui.foundry_settlements.{key}")].as_str().unwrap()).collect();
        labels.sort_by_key(|label| std::cmp::Reverse(label.chars().count()));
        let measure = |s: &str| s.chars().count() as f32 * 6.0;
        for label in labels.into_iter().take(3) {
            let (scale, wrapped) = tile_lines(label, 48.0, &measure);
            assert!(wrapped.iter().all(|line| measure(line) * scale <= 48.0));
            assert_eq!(wrapped.iter().flat_map(|line| line.split_whitespace()).count(), label.split_whitespace().count());
        }
    }

    #[test]
    fn card_stays_above_scrolled_grid_and_within_padded_edges() {
        let mut p = palette();
        p.tiles.iter_mut().for_each(|tile| tile.materials = (0..30).map(|i| BuildMaterial { item: format!("test:{i}"), name: Txt::lit(format!("Material{i}")), have: 2, need: 3 }).collect());
        let measure = |s: &str| s.chars().count() as f32 * 6.0;
        let tr = |_: &str| Some("Category".into());
        let env = Env { measure: &measure, tr: &tr, pointer: [-1.0, -1.0], pressed: None };
        for scroll in [0, 2] {
            let base = compose(&p, 0, scroll, DEFAULT_VIEWPORT, &env);
            let tiles: Vec<_> = base.hits.iter().filter(|h| matches!(h.target, Target::Send(id) if id.act == Act::PaperRow)).collect();
            let top = tiles.iter().map(|h| h.rect[1]).fold(f32::INFINITY, f32::min);
            for hit in [tiles.first().unwrap(), tiles.last().unwrap()] {
                let pointer = [hit.rect[0] + 1.0, hit.rect[1] + 1.0];
                let mut state = HoverScroll::default();
                let frame = compose_with_hover(&p, 0, scroll, DEFAULT_VIEWPORT, &Env { pointer, ..env }, &mut state);
                let card = state.card_rect;
                assert_eq!(frame.hits, base.hits);
                assert!(card[0] >= 0.0 && card[0] + card[2] <= 427.0 && card[1] >= 0.0 && card[1] + card[3] <= top);
                assert!(state.max > 0);
                if hit.rect[0] > 200.0 { assert!(card[0] + card[2] <= hit.rect[0] + hit.rect[2]); }
                assert!(state.contains([card[0] + 1.0, card[1] + 1.0]));
                let start = frame.cmds.iter().rposition(|cmd| matches!(cmd, Cmd::Fill { rect, .. } if *rect == card)).unwrap();
                for cmd in &frame.cmds[start + 1..] {
                    match cmd {
                        Cmd::Text { text, at, .. } => assert!(at[0] >= card[0] + 6.0 && at[0] + measure(text) <= card[0] + card[2] - 6.0 && at[1] >= card[1] + 6.0 && at[1] + 9.0 <= card[1] + card[3] - 6.0),
                        Cmd::Item { at, size, .. } => assert!(at[0] >= card[0] + 6.0 && at[0] + size <= card[0] + card[2] - 6.0 && at[1] >= card[1] + 6.0 && at[1] + size <= card[1] + card[3] - 6.0),
                        _ => {}
                    }
                }
            }
        }
    }

    #[test]
    fn tile_above_takes_hover_from_overflow_bridge() {
        let mut p = palette();
        p.tiles.iter_mut().for_each(|tile| tile.materials = (0..30).map(|i| BuildMaterial { item: format!("test:{i}"), name: Txt::lit(format!("Material{i}")), have: 2, need: 3 }).collect());
        let measure = |s: &str| s.chars().count() as f32 * 6.0;
        let tr = |_: &str| Some("Category".into());
        let env = Env { measure: &measure, tr: &tr, pointer: [-1.0, -1.0], pressed: None };
        let base = compose(&p, 0, 0, DEFAULT_VIEWPORT, &env);
        let tiles: Vec<_> = base.hits.iter().filter(|h| matches!(h.target, Target::Send(id) if id.act == Act::PaperRow)).collect();
        let lower = tiles[0];
        let upper = tiles.iter().find(|h| h.rect[0] == lower.rect[0] && h.rect[1] < lower.rect[1]).unwrap();
        let mut hover = HoverScroll::default();
        let lower_at = [lower.rect[0] + 1.0, lower.rect[1] + 1.0];
        compose_with_hover(&p, 0, 0, DEFAULT_VIEWPORT, &Env { pointer: lower_at, ..env }, &mut hover);
        assert!(hover.max > 0);
        let upper_at = [upper.rect[0] + 1.0, upper.rect[1] + 1.0];
        let frame = compose_with_hover(&p, 0, 0, DEFAULT_VIEWPORT, &Env { pointer: upper_at, ..env }, &mut hover);
        assert_eq!(hover.tile_rect, upper.rect);
        assert_eq!(frame.hit_at(upper_at).unwrap().target, upper.target);
    }

    #[test]
    fn hover_card_uses_tile_hit_without_changing_clicks() {
        let mut p = palette();
        p.tiles.truncate(3);
        p.tiles[2].lock = Some(Txt::lit("Needs research"));
        p.tiles[2].tip = Some(Txt::lit("Needs tier"));
        p.tiles[2].purpose = Some(Txt::lit("Builder"));
        p.tiles[2].work_spot = true;
        p.tiles[2].materials.push(BuildMaterial { item: "minecraft:oak_planks".into(), name: Txt::lit("Oak planks"), have: 1, need: 4 });
        let measure = |s: &str| s.chars().count() as f32 * 6.0;
        let tr = |key: &str| Some(match key { "ui.foundry_settlements.build_size" => "Size", "ui.foundry_settlements.build_work_spot" => "Work spot", _ => "Category" }.into());
        let env = Env { measure: &measure, tr: &tr, pointer: [-1.0, -1.0], pressed: None };
        let base = compose(&p, 0, 0, DEFAULT_VIEWPORT, &env);
        let hit = base.hits.iter().find(|h| matches!(h.target, Target::Send(id) if id.act == Act::PaperRow && id.row == 2)).unwrap();
        let pointer = [hit.rect[0] + 1.0, hit.rect[1] + 1.0];
        let hover = compose(&p, 0, 0, DEFAULT_VIEWPORT, &Env { pointer, ..env });
        assert_eq!(hover.hits, base.hits);
        assert!(matches!(hover.hit_at(pointer).unwrap().target, Target::Send(id) if id.row == 2));
        for expected in ["Needs research", "Needs tier", "Builder", "Size: 1 × 1 × 1", "Work spot", "Stone", "3/2", "Oak planks", "1/4"] {
            assert!(hover.cmds.iter().any(|cmd| matches!(cmd, Cmd::Text { text, .. } if text == expected)), "missing {expected}");
        }
        assert!(hover.cmds.iter().any(|cmd| matches!(cmd, Cmd::Item { item, size, .. } if item == "minecraft:oak_planks" && *size == 10.0)));
        assert!(!hover.cmds.iter().any(|cmd| matches!(cmd, Cmd::Tooltip(_))));
        let card = hover.cmds.iter().rev().find_map(|cmd| if let Cmd::Fill { rect, .. } = cmd { Some(*rect) } else { None }).unwrap();
        assert!(card[0] >= 0.0 && card[1] >= 0.0 && card[0] + card[2] <= 427.0 && card[1] + card[3] <= 240.0);
    }
}

#[cfg(test)]
#[path = "build_palette_tests.rs"]
mod regressions;
