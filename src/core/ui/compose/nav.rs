//! A window's frame: the page, the side rail with one entry per group of tabs, the header strip with the open
//! group's tabs as labelled chips (or the title when the group has one tab), and the line under it.

use super::paper::{PX, Page};
use super::{C, Cmd, LEFT, Target};
use crate::core::ui::ids::Act;
use crate::core::ui::layout::{INK, MUTED, TITLE, strip_step};
use crate::core::ui::list::ellipsize;
use crate::core::ui::registry::{self, NavGroup, Window};
use crate::core::ui::view::Txt;

const TAB: [f32; 2] = [32.0, 26.0];
const TAB_Y: f32 = 10.0;
const TAB_STEP: f32 = 28.0;
const SIDE_TEXTURES: [&str; 4] = ["tab_left_side1", "tab_left_side2", "tab_left_side3", "tab_left_side4"];
const GOLD: u32 = 0xFFB8860B;

/// The header strip.
pub(super) const CHIP_Y: f32 = 11.0;
const CHIP_H: f32 = 17.0;
const CHIP_GAP: f32 = 2.0;
const CHIP_PAD: f32 = 5.0;
const CHIP_ICON: f32 = 12.0;
/// A chip that only shows its icon.
const CHIP_SMALL: f32 = CHIP_ICON + 6.0;
/// The line under the header.
const LINE_Y: f32 = 32.0;

/// How much of each chip fits.
#[derive(Clone, Copy, PartialEq)]
enum Chips {
    IconAndName,
    Name,
    /// The names of the tabs that aren't open only show under the pointer.
    OpenName,
}

impl C<'_> {
    pub(super) fn paper_page(&mut self, window: Option<Window>, hidden: u32, tab: u8, act: Act, title: &Txt) -> Option<String> {
        self.paper_page_on(Page::FULL, window, hidden, tab, act, title)
    }

    /// The page, its rail and its header. Returns the open tab's name when the header shows the group's tabs
    /// instead of `title`; [`C::paper_sub`] then says the title if it is another.
    pub(super) fn paper_page_on(&mut self, page: Page, window: Option<Window>, hidden: u32, tab: u8, act: Act, title: &Txt) -> Option<String> {
        self.sprite("builder_paper_wide2", [PX, 0.0, page.page_w(), page.size[1]]);
        let nav = window.map(|window| registry::nav(window, hidden, &self.extra_tabs)).unwrap_or_default();
        self.rail(&nav, tab, act, page.size[1]);
        if let Some(open) = nav.iter().find(|g| g.has(tab) && g.tabs.len() > 1) {
            return self.chips(page, open, tab, act);
        }
        let strip_w = page.page_w() - 54.0;
        self.sprite("builder_sketch_left", [PX + 24.0, 12.0, 6.0, 15.0]);
        self.sprite("builder_sketch_center", [PX + 30.0, 12.0, strip_w, 15.0]);
        self.sprite("builder_sketch_right", [PX + 30.0 + strip_w, 12.0, 6.0, 15.0]);
        let title = self.txt(title);
        self.center_cell(&title, PX + 30.0, strip_w, 16.0, TITLE);
        None
    }

    /// The line under the header: the title when the chips replaced it (`open` is the open one's name), then `sub`.
    pub(super) fn paper_sub(&mut self, page: Page, open: Option<String>, title: &Txt, sub: &Txt) {
        let (title, sub) = (self.txt(title), self.txt(sub));
        // "Ironhold - stock" under the open chip "Stock" says nothing new.
        let said = |open: &String| {
            let (title, open) = (title.to_lowercase(), open.to_lowercase());
            title.strip_suffix(&open).is_some_and(|before| before.is_empty() || before.ends_with(" - "))
        };
        let title = if open.as_ref().is_some_and(|open| !said(open)) { title } else { String::new() };
        let room = page.inner_w();
        if title.is_empty() || sub.is_empty() {
            let argb = if sub.is_empty() { TITLE } else { MUTED };
            self.center_cell(&format!("{title}{sub}"), LEFT, room, LINE_Y, argb);
            return;
        }
        let (gap, tw, sw) = (8.0, self.w(&title), self.w(&sub));
        if tw + gap + sw <= room {
            let x = LEFT + ((room - tw - gap - sw) / 2.0).floor();
            self.text(&title, x, LINE_Y, TITLE, false);
            self.text(&sub, x + tw + gap, LINE_Y, MUTED, false);
        } else {
            self.center_cell(&format!("{title} - {sub}"), LEFT, room, LINE_Y, TITLE);
        }
    }

    /// Centred text; a cut one says the whole of it under the pointer.
    pub(super) fn center_cell(&mut self, s: &str, x: f32, w: f32, y: f32, argb: u32) {
        let cut = ellipsize(s, w, self.env.measure);
        self.record_cut(s, &cut, [x, y, w, 8.0], true);
        let tw = self.w(&cut);
        self.text(&cut, x + (w - tw) / 2.0, y, argb, false);
        if cut != s {
            self.info([x, y - 1.0, w, 10.0], s.to_owned());
        }
    }

    /// `icon` in a square: a window texture, or an item when it has a `:`.
    pub(super) fn icon(&mut self, icon: &str, x: f32, y: f32, size: f32) {
        if icon.contains(':') {
            self.cmds.push(Cmd::Item { item: icon.to_owned(), at: [x, y], size });
        } else if !icon.is_empty() {
            self.sprite(icon, [x, y, size, size]);
        }
    }

    fn rail(&mut self, nav: &[NavGroup], current: u8, act: Act, bottom: f32) {
        let step = strip_step(nav.len(), TAB_STEP, TAB_Y, TAB[1], bottom);
        let h = step.min(TAB[1]);
        for (i, group) in nav.iter().enumerate() {
            let Some(first) = group.tabs.first() else { continue };
            let open = group.has(current);
            // The open one is drawn pushed into the page, with a gold edge.
            let rect = [if open { 6.0 } else { 0.0 }, TAB_Y + step * i as f32, TAB[0], h];
            self.sprite(SIDE_TEXTURES[i % SIDE_TEXTURES.len()], rect);
            // An item keeps its own 16 pixels; the drawn icons are 20.
            let size = (h - 6.0).min(if group.icon.contains(':') { 16.0 } else { 20.0 });
            self.icon(&group.icon, rect[0] + 5.0 + (20.0 - size) / 2.0, rect[1] + (h - size) / 2.0, size);
            if open {
                self.fill([rect[0], rect[1] + 3.0, 2.0, h - 6.0], GOLD);
            } else if self.hovered(rect) {
                self.fill(rect, 0x30FFFFFF);
            }
            let mut tip = self.txt(&group.title);
            if group.tabs.len() > 1 {
                tip.push('\n');
                tip.push_str(&group.tabs.iter().map(|t| self.txt(&t.title)).collect::<Vec<_>>().join(", "));
            }
            let target = Target::Send(self.id(act, u16::from(first.slot)));
            self.hit(rect, target, true, Some(tip));
        }
    }

    /// The open group's tabs, side by side across the header; returns the open one's name.
    fn chips(&mut self, page: Page, group: &NavGroup, current: u8, act: Act) -> Option<String> {
        let room = page.inner_w();
        let names: Vec<String> = group.tabs.iter().map(|t| self.txt(&t.title)).collect();
        let n = names.len() as f32;
        let bare = names.iter().map(|s| self.w(s)).sum::<f32>() + n * 2.0 * CHIP_PAD + (n - 1.0) * CHIP_GAP;
        let look = if bare + n * (CHIP_ICON + 3.0) <= room {
            Chips::IconAndName
        } else if bare <= room {
            Chips::Name
        } else {
            Chips::OpenName
        };
        self.fill([LEFT, CHIP_Y + CHIP_H - 1.0, room, 1.0], 0x603B2F1A);
        let (mut x, mut shown) = (LEFT, None);
        for (tab, name) in group.tabs.iter().zip(&names) {
            let open = tab.slot == current;
            let icon = look != Chips::Name;
            let label = look != Chips::OpenName || open;
            let before = if icon && label { CHIP_PAD + CHIP_ICON + 3.0 } else { CHIP_PAD };
            // Beside chips that only show an icon the open one may still be too long.
            let name_w = if look == Chips::OpenName { self.w(name).min(room - (n - 1.0) * (CHIP_SMALL + CHIP_GAP) - before - CHIP_PAD) } else { self.w(name) };
            let w = if label { before + name_w + CHIP_PAD } else { CHIP_SMALL };
            let rect = [x, CHIP_Y, w, CHIP_H];
            if open {
                self.fill(rect, 0xFFE9DDBE);
                self.frame(rect, 0x903B2F1A);
                self.fill([x + 1.0, CHIP_Y + CHIP_H - 2.0, w - 2.0, 2.0], GOLD);
            } else {
                self.fill([x, CHIP_Y + 2.0, w, CHIP_H - 3.0], 0x18000000);
                if self.hovered(rect) {
                    self.fill([x, CHIP_Y + 2.0, w, CHIP_H - 3.0], 0x48FFFFFF);
                }
            }
            if icon {
                self.icon(&tab.icon, x + if label { CHIP_PAD } else { 3.0 }, CHIP_Y + 3.0, CHIP_ICON);
            }
            if label {
                self.table_cell(name, x + before, CHIP_Y + 5.0, name_w + 0.01, if open { TITLE } else { INK });
            }
            let target = Target::Send(self.id(act, u16::from(tab.slot)));
            self.hit(rect, target, true, Some(name.clone()));
            if open {
                shown = Some(name.clone());
            }
            x += w + CHIP_GAP;
        }
        shown
    }
}
