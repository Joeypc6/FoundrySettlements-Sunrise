use super::{C, Cmd, Env, Frame, ListInfo, Target};
use crate::core::ui::ids::Act;
use crate::core::ui::layout::{BAD, GOOD, INK, OFF};
use crate::core::ui::list::{ListGeom, Rect, inside};
use crate::core::ui::registry::{self, Window};
use crate::core::ui::view::{BuildPalette, BuildTile, BuildTileKind, Txt};

const GAP: f32 = 2.0;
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

fn hover_card(c: &mut C<'_>, tile: &BuildTile, viewport: [f32; 2], state: &mut HoverScroll, grid_top: f32) {
    let width = 200.0_f32.min(viewport[0]);
    let mut rows: Vec<(Option<String>, String, u32)> = Vec::new();
    let mut add = |icon: Option<String>, text: String, color: u32| {
        let available = width - if icon.is_some() { 26.0 } else { 12.0 };
        for (i, line) in lines(&text, available, c.env.measure).into_iter().enumerate() {
            rows.push((if i == 0 { icon.clone() } else { None }, line, color));
        }
    };
    add((!tile.icon.is_empty()).then(|| tile.icon.clone()), c.txt(&tile.title), INK);
    if let Some(lock) = &tile.lock {
        add(None, c.txt(lock), BAD);
        if let Some(tip) = &tile.tip { add(None, c.txt(tip), BAD); }
    }
    if let Some(purpose) = &tile.purpose { add(None, c.txt(purpose), INK); }
    if let Some([x, y, z]) = tile.size { add(None, format!("{}: {x} × {y} × {z}", c.key("ui.foundry_settlements.build_size")), INK); }
    if tile.work_spot { add(None, c.key("ui.foundry_settlements.build_work_spot"), INK); }
    if tile.materials.is_empty() {
        let cost = c.txt(&tile.cost);
        if !cost.is_empty() { add(None, cost, INK); }
    } else {
        for material in &tile.materials {
            add(Some(material.item.clone()), format!("{} {}/{}", c.txt(&material.name), material.have, material.need), if material.have >= material.need { GOOD } else { BAD });
        }
    }
    let headroom = grid_top.clamp(0.0, viewport[1]);
    let capacity = ((headroom - 22.0) / 10.0).floor().max(1.0) as usize;
    let overflow = rows.len() > capacity;
    let visible = if overflow { capacity } else { rows.len() };
    state.max = rows.len().saturating_sub(visible);
    state.offset = state.offset.min(state.max);
    let height = (visible as f32 * 10.0 + 12.0 + if overflow { 10.0 } else { 0.0 }).min(headroom);
    let anchor = state.tile_rect;
    let x = (anchor[0] + anchor[2] - width).clamp(0.0, (viewport[0] - width).max(0.0));
    let y = headroom - height;
    state.card_rect = [x, y, width, height];
    c.fill(state.card_rect, 0xFF6E4A2D);
    c.sprite("builder_paper_wide2", [x + 2.0, y + 2.0, (width - 4.0).max(0.0), (height - 4.0).max(0.0)]);
    for (i, (icon, text, color)) in rows.iter().skip(state.offset).take(visible).enumerate() {
        let top = y + 6.0 + i as f32 * 10.0;
        if let Some(item) = icon { c.cmds.push(Cmd::Item { item: item.clone(), at: [x + 6.0, top], size: 10.0 }); }
        c.text(text, x + if icon.is_some() { 20.0 } else { 6.0 }, top, *color, false);
    }
    if overflow {
        c.text(&format!("Scroll {}/{}", state.offset + 1, state.max + 1), x + 6.0, y + height - 15.0, INK, false);
    }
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

fn tile_lines(text: &str, width: f32, measure: &dyn Fn(&str) -> f32) -> (f32, Vec<String>) {
    let widest = text.split_whitespace().map(measure).fold(0.0_f32, f32::max);
    let scale = if widest > 0.0 { (width / widest).clamp(0.7, 1.0) } else { 1.0 };
    let mut result = Vec::new();
    let mut line = String::new();
    for original in text.split_whitespace() {
        let mut word = original.to_owned();
        if measure(&word) * scale > width {
            while !word.is_empty() && measure(&format!("{}\u{2026}", word)) * scale > width { word.pop(); }
            word.push('\u{2026}');
        }
        let candidate = if line.is_empty() { word.clone() } else { format!("{line} {word}") };
        if line.is_empty() || measure(&candidate) <= width {
            line = candidate;
        } else {
            result.push(std::mem::take(&mut line));
            line = word;
        }
    }
    if !line.is_empty() { result.push(line); }
    (scale, result)
}

struct Layout {
    category_width: f32,
    category_height: f32,
    tile: f32,
    columns: usize,
    rows: usize,
    dock_top: f32,
}

fn layout(palette: &BuildPalette, viewport: [f32; 2], env: &Env) -> Layout {
    let labels: Vec<_> = registry::tabs(Window::Build).iter().map(|tab| Txt::key(tab.title).render(env.tr)).collect();
    let longest = labels.iter().flat_map(|s| s.split_whitespace()).map(|w| (env.measure)(w)).fold(0.0_f32, f32::max);
    let category_width = (longest + 10.0).max(64.0).min((viewport[0] * 0.24).max(1.0));
    let category_lines = labels.iter().map(|s| lines(s, category_width - 6.0, env.measure).len()).max().unwrap_or(1);
    let category_height = (category_lines as f32 * 9.0 + 6.0).max(18.0);
    let tile_max = 96.0_f32.min(((viewport[0] - category_width * 2.0 - 12.0) / 2.0).max(1.0));
    let mut tile = 66.0_f32.min(tile_max);
    while tile < tile_max && palette.tiles.iter().any(|entry| {
        let name = entry.title.render(env.tr);
        tile_lines(&name, tile - 6.0, env.measure).1.len() as f32 * 9.0 + 25.0 > tile
    }) {
        tile = (tile + 2.0).min(tile_max);
    }
    let columns = (((viewport[0] - category_width * 2.0 - 10.0) / (tile + GAP)).floor() as usize).max(1);
    let rows = (((viewport[1] - 36.0).max(tile) / (tile + GAP)).floor() as usize).max(1);
    let visible_rows = ((palette.tiles.len() + columns - 1) / columns).max(1).min(rows);
    let height = (visible_rows as f32 * (tile + GAP)).max(4.0 * (category_height + GAP)) + 6.0;
    Layout { category_width, category_height, tile, columns, rows, dock_top: (viewport[1] - height).max(0.0) }
}

pub fn geom(palette: &BuildPalette, viewport: [f32; 2], env: &Env) -> ListGeom {
    let l = layout(palette, viewport, env);
    let rows = (palette.tiles.len() + l.columns - 1) / l.columns;
    ListGeom::fixed([2.0 * (l.category_width + GAP) + 4.0, l.dock_top, (l.columns as f32) * (l.tile + GAP), l.rows as f32 * (l.tile + GAP)], l.tile + GAP, rows)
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
    let geom = geom(palette, viewport, env);
    let scroll = scroll.min(geom.max_scroll());
    let mut c = C { env, cmds: Vec::new(), hits: Vec::new(), cuts: Vec::new(), scroll: scroll as u16 };
    let category_x = 2.0;
    let grid_x = 2.0 * (l.category_width + GAP) + 4.0;
    let bottom = viewport[1] - 3.0;
    let panel_height = 4.0 * (l.category_height + GAP) + 6.0;
    let panel: Rect = [0.0, (viewport[1] - panel_height).max(0.0), grid_x - 2.0, panel_height.min(viewport[1])];
    c.fill(panel, 0xFF6E4A2D);
    c.sprite("builder_paper_wide2", [panel[0] + 2.0, panel[1] + 2.0, panel[2] - 4.0, panel[3] - 4.0]);
    for (slot, tab) in registry::shown(Window::Build, hidden_tabs) {
        let col = usize::from(slot) % 2;
        let row = usize::from(slot) / 2;
        let rect = [category_x + col as f32 * (l.category_width + GAP), bottom - (4 - row) as f32 * (l.category_height + GAP), l.category_width, l.category_height];
        let label = c.key(tab.title);
        let id = c.id(Act::PaperTab, u16::from(slot));
        c.button(rect, &label, true, Target::Send(id), None, slot == palette.category);
    }
    let slots = l.columns * l.rows;
    let mut hovered = None;
    let mut grid_top = viewport[1];
    for slot in 0..slots {
        let index = if slot < 2 { slot } else { slot + scroll * l.columns };
        let Some(tile) = palette.tiles.get(index) else { continue };
        let col = slot % l.columns;
        let row = slot / l.columns;
        let rect = [grid_x + col as f32 * (l.tile + GAP), bottom - (row + 1) as f32 * (l.tile + GAP), l.tile, l.tile];
        grid_top = grid_top.min(rect[1]);
        c.fill(rect, 0xFF6E4A2D);
        c.sprite("builder_paper_wide2", [rect[0] + 1.0, rect[1] + 1.0, rect[2] - 2.0, rect[3] - 2.0]);
        let name = c.txt(&tile.title);
        let (scale, wrapped) = tile_lines(&name, l.tile - 6.0, env.measure);
        let line_height = 9.0 * scale;
        let text_top = rect[1] + l.tile - 3.0 - wrapped.len() as f32 * line_height;
        let icon_size = (text_top - rect[1] - 5.0).clamp(1.0, 28.0);
        if tile.kind == BuildTileKind::Deconstruct {
            c.sprite("build_deconstruct", [rect[0] + (l.tile - icon_size) / 2.0, rect[1] + 3.0, icon_size, icon_size]);
        } else if tile.kind == BuildTileKind::RemoveZone {
            let x = rect[0] + (l.tile - icon_size) / 2.0;
            let y = rect[1] + 3.0;
            let unit = icon_size / 14.0;
            for outline in [[1.0, 1.0, 10.0, 1.0], [1.0, 10.0, 10.0, 1.0], [1.0, 2.0, 1.0, 8.0], [10.0, 2.0, 1.0, 8.0]] {
                c.fill([x + outline[0] * unit, y + outline[1] * unit, outline[2] * unit, outline[3] * unit], INK);
            }
            for i in 0..5 {
                c.fill([x + (8 + i) as f32 * unit, y + (8 + i) as f32 * unit, unit, unit], BAD);
                c.fill([x + (12 - i) as f32 * unit, y + (8 + i) as f32 * unit, unit, unit], BAD);
            }
        } else if !tile.icon.is_empty() {
            c.cmds.push(Cmd::Item { item: tile.icon.clone(), at: [rect[0] + (l.tile - icon_size) / 2.0, rect[1] + 3.0], size: icon_size });
        }
        if tile.lock.is_some() { c.fill([rect[0] + 1.0, rect[1] + 1.0, rect[2] - 2.0, rect[3] - 2.0], 0x70B5A88C); }
        for (line, text) in wrapped.iter().enumerate() {
            let x = rect[0] + 3.0 + (l.tile - 6.0 - (env.measure)(text) * scale) / 2.0;
            c.cmds.push(Cmd::Text { text: text.clone(), at: [x, text_top + line as f32 * line_height], argb: if tile.lock.is_some() { OFF } else { INK }, shadow: false, scale });
        }
        if tile.lock.is_some() {
            c.sprite("locked_icon_light_gray", [rect[0] + 3.0, rect[1] + 3.0, 10.0, 10.0]);
        } else if index >= 2 {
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
            hover_card(&mut c, tile, viewport, hover, grid_top);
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
    use crate::core::ui::view::{BuildMaterial, BuildTile, BuildTileKind};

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
        p.tiles[1].kind = BuildTileKind::Deconstruct;
        p.tiles[1].icon.clear();
        p.tiles[2].kind = BuildTileKind::RemoveZone;
        p.tiles[2].icon.clear();
        let env = Env { measure: &|s| s.chars().count() as f32 * 6.0, tr: &|_| Some("Category".into()), pointer: [-1.0, -1.0], pressed: None };
        let frame = compose(&p, 0, 0, [427.0, 240.0], &env);
        let hit = frame.hits.iter().find(|h| matches!(h.target, Target::Send(id) if id.act == Act::PaperRow && id.row == 2)).unwrap();
        assert!(hit.enabled);
        assert!(frame.cmds.iter().any(|cmd| matches!(cmd, Cmd::Item { item, .. } if item == "minecraft:barrier")));
        assert!(frame.cmds.iter().any(|cmd| matches!(cmd, Cmd::Sprite { tex, .. } if tex == "build_deconstruct")));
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
            hover_card(&mut c, &tile, DEFAULT_VIEWPORT, &mut state, 90.0);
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
        for expected in ["Needs research", "Needs tier", "Builder", "Size: 1 × 1 × 1", "Work spot", "Stone 3/2", "Oak planks 1/4"] {
            assert!(hover.cmds.iter().any(|cmd| matches!(cmd, Cmd::Text { text, .. } if text == expected)), "missing {expected}");
        }
        assert!(hover.cmds.iter().any(|cmd| matches!(cmd, Cmd::Item { item, size, .. } if item == "minecraft:oak_planks" && *size == 10.0)));
        assert!(!hover.cmds.iter().any(|cmd| matches!(cmd, Cmd::Tooltip(_))));
        let card = hover.cmds.iter().rev().find_map(|cmd| if let Cmd::Fill { rect, .. } = cmd { Some(*rect) } else { None }).unwrap();
        assert!(card[0] >= 0.0 && card[1] >= 0.0 && card[0] + card[2] <= 427.0 && card[1] + card[3] <= 240.0);
    }
}
