//! Side tabs and their sections: each is one definition in its own module and one line in [`TABS`] or [`SECTIONS`].

use super::data_tabs::StripTab;
use super::paper::{Row, Rows};
use super::view::Txt;
use super::{areas, ark, bills, body, build_window, craft, device, event_log, graveyard, hut, loadout, medicine, power_section, power_tab, pvp, queue, quests, recipe_tree, sheet, social, threat, tonics};
use crate::core::camp::{Camp, Colonist, Workplace};
use crate::core::screens::{Click, Live, Screen};
use crate::core::ColonistId;

pub static TABS: &[&TabDef] = &[
    &hut::HOME,
    &hut::WORKERS,
    &hut::BUILD,
    &hut::SETTINGS,
    &hut::REQUESTS,
    &body::OVERVIEW,
    &body::BODY,
    &body::ISSUES,
    &body::OPERATIONS,
    &body::MOOD,
    &body::SKILLS,
    &body::GEAR,
    &body::INVENTORY,
    &social::TAB,
    &body::CONFIRM,
    &sheet::ROSTER,
    &sheet::CITIZENS,
    &sheet::WORK,
    &sheet::ORDERS,
    &sheet::WORK_ORDERS,
    &sheet::STOCK,
    &sheet::TRADE,
    &sheet::BILLS,
    &sheet::TONICS,
    &sheet::REQUESTS,
    &sheet::RESEARCH,
    &sheet::ROOMS,
    &sheet::AREAS,
    &sheet::PERMISSIONS,
    &sheet::ACTIVITY,
    &sheet::SCHEDULE,
    &sheet::ASKS,
    &sheet::PRISON,
    &sheet::FACTIONS,
    &sheet::CARAVANS,
    &power_tab::TAB,
    &sheet::INFESTATION,
    &crate::core::animals::ui_tab::TAB,
    &event_log::TAB,
    &quests::TAB,
    &super::comms::TAB,
    &ark::TAB,
    &super::tutorial::TAB,
    &build_window::STRUCTURE,
    &build_window::PRODUCTION,
    &build_window::FURNITURE,
    &build_window::STORAGE,
    &build_window::DEFENCE,
    &build_window::DECOR,
    &build_window::HUTS,
    &build_window::PLACED,
];

pub static SECTIONS: &[&SectionDef] = &[&graveyard::RESTING, &queue::QUEUE, &threat::THREAT, &bills::ORDERS, &tonics::ORDERS, &bills::HUT, &areas::ORDERS, &areas::COLONIST, &craft::SECTION, &recipe_tree::SECTION, &medicine::DEFAULTS, &loadout::SECTION, &device::SECTION, &power_section::POWER, &pvp::SECTION];

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TabId(pub u16);

impl TabId {
    pub const fn raw(self) -> u16 {
        self.0
    }

    pub const fn from_raw(raw: u16) -> Self {
        Self(raw)
    }

    const DATA: u16 = 0x8000;

    /// The id of the `index`th loaded data tab.
    pub fn data(index: usize) -> Self {
        Self(Self::DATA | index as u16)
    }

    pub fn data_index(self) -> Option<usize> {
        (self.0 & Self::DATA != 0).then_some(usize::from(self.0 & !Self::DATA))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Window {
    Hut,
    Body,
    /// The colony sheets (`sheet.rs`).
    Colony,
    Build,
}

/// Where a tab belongs: a window's side rail shows one entry per group, and the header strip the tabs of the open one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Group {
    /// The tab stands in the rail by itself, with its own icon and name.
    Own,
    // The colony window.
    Home,
    People,
    Build,
    Stores,
    Research,
    World,
    // The colonist window.
    Summary,
    Health,
    Mind,
    Work,
    Gear,
    /// The tabs datapacks add.
    More,
}

impl Group {
    /// The rail's icon: a window texture, or an item id (it has a `:`).
    pub const fn icon(self) -> &'static str {
        match self {
            Group::Own | Group::Home | Group::Summary => "main",
            Group::People => "family",
            Group::Build => "settings",
            Group::Stores => "inventory",
            Group::Research => "stats",
            Group::World => "minecraft:filled_map",
            Group::Health => "minecraft:golden_apple",
            Group::Mind => "happiness",
            Group::Work => "stats",
            Group::Gear => "inventory",
            Group::More => "minecraft:writable_book",
        }
    }

    /// The lang key of its name.
    pub const fn title(self) -> &'static str {
        match self {
            Group::Own | Group::Home => "ui.foundry_settlements.group_home",
            Group::People => "ui.foundry_settlements.group_people",
            Group::Build => "ui.foundry_settlements.group_build",
            Group::Stores => "ui.foundry_settlements.group_stores",
            Group::Research => "ui.foundry_settlements.group_research",
            Group::World => "ui.foundry_settlements.group_world",
            Group::Summary => "ui.foundry_settlements.group_summary",
            Group::Health => "ui.foundry_settlements.group_health",
            Group::Mind => "ui.foundry_settlements.group_mind",
            Group::Work => "ui.foundry_settlements.group_work",
            Group::Gear => "ui.foundry_settlements.group_gear",
            Group::More => "ui.foundry_settlements.group_more",
        }
    }

    pub const ALL: [Group; 13] = [
        Group::Own, Group::Home, Group::People, Group::Build, Group::Stores, Group::Research, Group::World,
        Group::Summary, Group::Health, Group::Mind, Group::Work, Group::Gear, Group::More,
    ];
}

/// What a window is about.
#[derive(Clone, Copy)]
pub enum Subject<'a> {
    Colony,
    Hut(&'a Workplace),
    Colonist(&'a Colonist),
}

impl<'a> Subject<'a> {
    /// `None` when the hut or colonist `screen` shows is gone.
    pub fn of(camp: &'a Camp, screen: Screen) -> Option<Self> {
        match screen {
            Screen::Hut(wp) | Screen::HutTab(wp, _) | Screen::Tab { window: Window::Hut, target: wp, .. } => camp.workplaces.iter().find(|w| w.id == wp).map(Subject::Hut),
            Screen::Colonist(id) | Screen::ColonistTab(id, _) => camp.colonists.iter().find(|c| c.id == id).map(Subject::Colonist),
            Screen::Tab { window: Window::Body, target, .. } => camp.colonists.iter().find(|c| c.id == ColonistId(target)).map(Subject::Colonist),
            _ => Some(Subject::Colony),
        }
    }
}

pub struct TabCtx<'a> {
    pub camp: &'a Camp,
    pub viewer: u128,
    pub live: &'a Live,
    pub subject: Subject<'a>,
}

impl<'a> TabCtx<'a> {
    pub fn hut(&self) -> Option<&'a Workplace> {
        match self.subject {
            Subject::Hut(w) => Some(w),
            _ => None,
        }
    }

    pub fn colonist(&self) -> Option<&'a Colonist> {
        match self.subject {
            Subject::Colonist(c) => Some(c),
            _ => None,
        }
    }
}

pub type Visible = fn(&TabCtx) -> bool;
pub type Build = fn(&mut Rows, &TabCtx);

/// One press of a tab's own button, already rank-checked by the server.
pub struct Press {
    pub player: u128,
    pub screen: Screen,
    pub code: u16,
    pub arg: u32,
    pub right: bool,
}

/// Handles a tab's [`Click::Custom`] and returns the screen to show next (`None` closes).
pub type Handle = fn(&mut Camp, &Press) -> Option<Screen>;

pub enum Page {
    /// A list built into the hut window or the body sheet.
    Rows { row_h: u8, build: Build },
    /// A screen with its own builder, which the tab opens.
    Screen(Screen),
}

pub struct TabDef {
    /// Stable name; sections and code refer to a tab by this, never by its place.
    pub id: &'static str,
    pub window: Window,
    /// The strip's icon texture.
    pub icon: &'static str,
    /// The lang key of the tab's name.
    pub title: &'static str,
    /// Sort key in the strip; leave gaps.
    pub order: u16,
    /// The rail entry the tab is under.
    pub group: Group,
    /// Whether the strip shows the tab; a hidden one can still be opened by a button.
    pub visible: Visible,
    pub page: Page,
    /// The handler of the tab's own buttons, those of its sections included.
    pub click: Option<Handle>,
}

impl TabDef {
    pub const fn rows(window: Window, id: &'static str, icon: &'static str, title: &'static str, order: u16, row_h: u8, build: Build) -> TabDef {
        TabDef { id, window, icon, title, order, group: Self::default_group(window), visible: always, page: Page::Rows { row_h, build }, click: None }
    }

    pub const fn opens(window: Window, id: &'static str, icon: &'static str, title: &'static str, order: u16, screen: Screen) -> TabDef {
        TabDef { id, window, icon, title, order, group: Self::default_group(window), visible: always, page: Page::Screen(screen), click: None }
    }

    /// A colony tab that names no group is about the world outside; a hut or build tab stands by itself.
    const fn default_group(window: Window) -> Group {
        match window {
            Window::Colony => Group::World,
            Window::Hut | Window::Body | Window::Build => Group::Own,
        }
    }

    /// Puts the tab under `group` in the rail.
    pub const fn group(mut self, group: Group) -> TabDef {
        self.group = group;
        self
    }

    pub const fn on_click(mut self, click: Handle) -> TabDef {
        self.click = Some(click);
        self
    }

    pub const fn hidden(mut self) -> TabDef {
        self.visible = never;
        self
    }

    pub const fn visible(mut self, visible: Visible) -> TabDef {
        self.visible = visible;
        self
    }
}

/// Rows a feature adds below a tab's own.
pub struct SectionDef {
    /// The id of the tab: a [`Page::Rows`] one, a colony sheet's, or the town hall overview's.
    pub tab: &'static str,
    pub order: u16,
    /// The lang key of a header above the rows.
    pub header: Option<&'static str>,
    pub visible: Visible,
    pub build: Build,
}

fn always(_: &TabCtx) -> bool {
    true
}

fn never(_: &TabCtx) -> bool {
    false
}

/// In strip order; a tab's index here is its slot, which `PaperView::tab`, strip button ids and tab screens carry.
pub fn tabs(window: Window) -> Vec<&'static TabDef> {
    ordered(TABS, window)
}

pub(super) fn ordered<'a>(defs: &[&'a TabDef], window: Window) -> Vec<&'a TabDef> {
    let mut tabs: Vec<_> = defs.iter().copied().filter(|t| t.window == window).collect();
    tabs.sort_by_key(|t| t.order);
    tabs
}

pub fn slot(tab: &TabDef) -> u8 {
    tabs(tab.window).iter().position(|t| t.id == tab.id).expect("a registered tab") as u8
}

/// The slots the strip leaves out, one bit each.
pub fn hidden(window: Window, ctx: &TabCtx) -> u32 {
    hidden_of(&tabs(window), ctx)
}

pub(super) fn hidden_of(tabs: &[&TabDef], ctx: &TabCtx) -> u32 {
    tabs.iter().enumerate().filter(|(_, t)| !(t.visible)(ctx)).fold(0, |mask, (slot, _)| mask | 1 << slot)
}

/// The strip, top to bottom: each shown tab with its slot.
pub fn shown(window: Window, hidden: u32) -> impl Iterator<Item = (u8, &'static TabDef)> {
    tabs(window).into_iter().enumerate().filter(move |(slot, _)| hidden & (1 << slot) == 0).map(|(slot, t)| (slot as u8, t))
}

/// One tab as the rail and the header strip show it.
#[derive(Clone, Debug, PartialEq)]
pub struct NavTab {
    pub slot: u8,
    pub icon: String,
    pub title: Txt,
}

/// One entry of the side rail with the tabs under it, in strip order.
#[derive(Clone, Debug, PartialEq)]
pub struct NavGroup {
    pub group: Group,
    pub icon: String,
    pub title: Txt,
    pub tabs: Vec<NavTab>,
}

impl NavGroup {
    pub fn has(&self, slot: u8) -> bool {
        self.tabs.iter().any(|t| t.slot == slot)
    }
}

/// The rail of a window, top to bottom: a group stands where its first tab does, shown or not, so the rail keeps
/// its order when a tab hides. The slots of `extra` (the datapack tabs) follow the registry's.
pub fn nav(window: Window, hidden: u32, extra: &[StripTab]) -> Vec<NavGroup> {
    let defs = tabs(window);
    let base = defs.len();
    let place = |t: &TabDef| if t.group == Group::Own { t.order } else { defs.iter().filter(|d| d.group == t.group).map(|d| d.order).min().unwrap_or(t.order) };
    let own = shown(window, hidden).map(|(slot, t)| (place(t), t.group, NavTab { slot, icon: t.icon.to_owned(), title: Txt::key(t.title) }));
    let data = extra.iter().enumerate().map(|(i, t)| (t.order, Group::More, NavTab { slot: (base + i) as u8, icon: t.icon.clone(), title: t.title.clone() }));
    let mut all: Vec<_> = own.chain(data).collect();
    // The datapack tabs come last; a stable sort keeps the registry's order.
    all.sort_by_key(|(order, group, _)| (*group == Group::More, *order));
    let mut groups: Vec<NavGroup> = Vec::new();
    for (_, group, tab) in all {
        match groups.iter_mut().find(|g| g.group == group && group != Group::Own) {
            Some(found) => found.tabs.push(tab),
            None => groups.push(NavGroup { group, icon: group.icon().to_owned(), title: Txt::key(group.title()), tabs: vec![tab] }),
        }
    }
    for g in &mut groups {
        if matches!(g.group, Group::Own | Group::More) && g.tabs.len() == 1 {
            (g.icon, g.title) = (g.tabs[0].icon.clone(), g.tabs[0].title.clone());
        }
    }
    groups
}

/// The tab a strip press names; `None` for a slot the strip doesn't show.
pub fn pressed(window: Window, row: u16, hidden: u32) -> Option<(u8, &'static TabDef)> {
    shown(window, hidden).find(|(slot, _)| u16::from(*slot) == row)
}

pub(super) fn interned<'a>(defs: &[&'a TabDef]) -> Vec<&'a TabDef> {
    let mut all = defs.to_vec();
    all.sort_by_key(|t| t.id);
    all
}

pub(super) fn id_of_in(defs: &[&TabDef], id: &str) -> Option<TabId> {
    interned(defs).iter().position(|t| t.id == id).and_then(|i| u16::try_from(i).ok()).map(TabId)
}

pub(super) fn by_id_in<'a>(defs: &[&'a TabDef], id: TabId) -> Option<&'a TabDef> {
    interned(defs).get(usize::from(id.0)).copied()
}

pub fn tab_id(id: &str) -> Option<TabId> {
    id_of_in(TABS, id)
}

pub fn id_of(tab: &TabDef) -> TabId {
    tab_id(tab.id).expect("a registered tab")
}

pub fn by_id(id: TabId) -> Option<&'static TabDef> {
    by_id_in(TABS, id)
}

pub fn by_str(id: &str) -> Option<&'static TabDef> {
    TABS.iter().copied().find(|t| t.id == id)
}

pub fn slot_of_id(window: Window, id: TabId) -> Option<u8> {
    let tab = by_id(id).filter(|t| t.window == window)?;
    tabs(window).iter().position(|t| t.id == tab.id).and_then(|i| u8::try_from(i).ok())
}

pub fn tab_of_screen(screen: Screen) -> Option<&'static TabDef> {
    match screen {
        Screen::Tab { window, target, tab_id } => {
            let tab = by_id(tab_id).filter(|t| t.window == window)?;
            if matches!(window, Window::Colony | Window::Build) && target != 0 {
                return None;
            }
            Some(tab)
        }
        Screen::Hut(_) => tabs(Window::Hut).into_iter().next(),
        Screen::HutTab(_, slot) => tabs(Window::Hut).into_iter().nth(usize::from(slot)),
        Screen::Colonist(_) => tabs(Window::Body).into_iter().next(),
        Screen::ColonistTab(_, slot) => tabs(Window::Body).into_iter().nth(usize::from(slot)),
        Screen::Build(slot) => tabs(Window::Build).into_iter().nth(usize::from(slot)),
        Screen::Permissions(_) => tabs(Window::Colony).into_iter().find(|t| matches!(t.page, Page::Screen(Screen::Permissions(_)))),
        Screen::Schedule { .. } => tabs(Window::Colony).into_iter().find(|t| matches!(t.page, Page::Screen(Screen::Schedule { .. }))),
        Screen::Animals(_) => tabs(Window::Colony).into_iter().find(|t| matches!(t.page, Page::Screen(Screen::Animals(_)))),
        Screen::WorkOrders(_) => tabs(Window::Colony).into_iter().find(|t| matches!(t.page, Page::Screen(Screen::WorkOrders(_)))),
        Screen::Factions { .. } => tabs(Window::Colony).into_iter().find(|t| matches!(t.page, Page::Screen(Screen::Factions { .. }))),
        other => tabs(Window::Colony).into_iter().find(|t| matches!(t.page, Page::Screen(s) if s == other)),
    }
}

pub fn tab_id_of_screen(screen: Screen) -> Option<TabId> {
    tab_of_screen(screen).map(id_of)
}

pub fn canonical_screen(screen: Screen) -> Screen {
    match screen {
        Screen::Tab { window, target: 0, tab_id } => match by_id(tab_id) {
            Some(tab) if tab.window == window => match tab.page {
                Page::Screen(inner) => inner,
                Page::Rows { .. } => screen,
            },
            _ => screen,
        },
        other => other,
    }
}

pub fn colony_tab_click(row: u16, hidden: u32, rank: Option<u8>) -> Option<Click> {
    colony_tab_click_in(TABS, row, hidden, rank)
}

pub(super) fn colony_tab_click_in(defs: &[&TabDef], row: u16, hidden: u32, rank: Option<u8>) -> Option<Click> {
    let tab = ordered(defs, Window::Colony)
        .into_iter()
        .enumerate()
        .filter(|(slot, _)| hidden & (1 << slot) == 0)
        .find(|(slot, _)| *slot == usize::from(row))
        .map(|(_, t)| t)?;
    Some(Click::Open(match tab.page {
        Page::Screen(Screen::Permissions(default)) => Screen::Permissions(rank.unwrap_or(default)),
        Page::Screen(screen) => screen,
        Page::Rows { .. } => Screen::Tab { window: Window::Colony, target: 0, tab_id: id_of_in(defs, tab.id)? },
    }))
}

/// Runs `owner`'s handler; a press from a screen that isn't that tab changes nothing.
pub fn press(camp: &mut Camp, owner: TabId, press: &Press) -> Option<Screen> {
    press_in(TABS, camp, owner, press)
}

pub(super) fn press_in(defs: &[&TabDef], camp: &mut Camp, owner: TabId, press: &Press) -> Option<Screen> {
    match by_id_in(defs, owner) {
        Some(&TabDef { id, click: Some(handle), .. }) if on_page(defs, id, press.screen) => handle(camp, press),
        _ => Some(press.screen),
    }
}

pub(super) fn on_page(defs: &[&TabDef], id: &str, screen: Screen) -> bool {
    let shown = match screen {
        Screen::Tab { tab_id, .. } => by_id_in(defs, tab_id),
        other => tab_of_screen(other),
    };
    shown.is_some_and(|t| t.id == id)
}

pub(super) fn page_of<'a, 't>(defs: &[&'t TabDef], section_defs: &[&SectionDef], window: Window, tab_id: TabId, ctx: &TabCtx<'a>) -> Option<(u8, &'t TabDef, u8, Rows<'a>)> {
    let tab = by_id_in(defs, tab_id).filter(|t| t.window == window)?;
    let slot = ordered(defs, window).iter().position(|t| t.id == tab.id).and_then(|i| u8::try_from(i).ok())?;
    let Page::Rows { row_h, build } = tab.page else { return None };
    let mut b = Rows::new(ctx.camp, ctx.viewer);
    build(&mut b, ctx);
    add_sections(section_defs, tab.id, &mut b, ctx);
    Some((slot, tab, row_h, b))
}

/// The hut or body list at `slot` (past the end: the last tab) with its sections, as (slot, row height, rows).
pub fn page<'a>(window: Window, slot: u8, ctx: &TabCtx<'a>) -> Option<(u8, u8, Rows<'a>)> {
    let tabs = tabs(window);
    let slot = usize::from(slot).min(tabs.len().checked_sub(1)?);
    let Page::Rows { row_h, build } = tabs[slot].page else { return None };
    let mut b = Rows::new(ctx.camp, ctx.viewer);
    build(&mut b, ctx);
    sections(tabs[slot].id, &mut b, ctx);
    Some((slot as u8, row_h, b))
}

pub fn sections(tab: &str, b: &mut Rows, ctx: &TabCtx) {
    add_sections(SECTIONS, tab, b, ctx);
}

pub(super) fn add_sections(defs: &[&SectionDef], tab: &str, b: &mut Rows, ctx: &TabCtx) {
    let mut found: Vec<_> = defs.iter().filter(|s| s.tab == tab && (s.visible)(ctx)).collect();
    found.sort_by_key(|s| s.order);
    for section in found {
        if let Some(header) = section.header {
            b.push(Row::Header(Txt::key(header)));
        }
        (section.build)(b, ctx);
    }
}
