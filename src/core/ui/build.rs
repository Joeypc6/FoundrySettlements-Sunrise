//! The server's half of a window: the [`View`] built from the camp for one viewer, and the
//! [`Targets`] the server keeps beside it so a button id can be resolved without trusting the client.

use super::ids::{Act, Id, Link};
use super::paper::{MAX_OPTIONS, Rows};
use super::registry::{self, Subject, TabCtx};
use super::roster::{CitizenRow, Citizens};
use super::view::{BatteryBufferView, Body, GuestRow, Overview, PermRow, Permissions, PrisonerRow, Txt, View};
use crate::core::camp::{Camp, FULL, HUNGER_PER_TICK};
use crate::core::chronicle::What;
use crate::core::mobs::DangerKind;
use crate::core::permissions::{Action, Rank};
use crate::core::prison::Order;
use crate::core::screens::{Click, Live, Screen};
use crate::core::{nutrition, ColonistId, Counts};
use crate::core::Pos;
use crate::line;

/// The most section rows the town hall overview carries, well inside the view's byte budget.
const MAX_OVERVIEW_ROWS: usize = 24;

/// What a window's rows stand for, kept on the server (never sent).
#[derive(Clone, Debug, PartialEq)]
pub struct Targets {
    pub screen: Screen,
    pub citizens: Vec<ColonistId>,
    pub prisoners: Vec<ColonistId>,
    pub guests: Vec<String>,
    pub players: Vec<u128>,
    /// The rank the permissions tab shows.
    pub rank: u8,
    /// The paper windows' list: the click each row stands for, in the view's order (`Click::Nothing`
    /// for a row that isn't a button).
    pub rows: Vec<Click>,
    /// What the rows of the work orders, requests, rooms and research windows stand for (`lane_c.rs`).
    pub ext: super::lane_c::Ext,
}

#[cfg(test)]
impl Targets {
    /// Every click the window's rows stand for, those of their cards and options too.
    pub(crate) fn clicks(&self) -> impl Iterator<Item = &Click> {
        super::paper::placed(&self.rows).map(|(_, _, click)| click)
    }

    /// Whether some row, card or option stands for `click`.
    pub(crate) fn offers(&self, click: &Click) -> bool {
        self.clicks().any(|c| c == click)
    }
}

/// Builds a battery buffer window without requiring a Camp. Insert and extract availability
/// are supplied by the authoritative engine snapshot for this viewer.
pub fn battery_buffer_view(
    snapshot: &crate::core::battery::BatteryBufferState,
    rules: &crate::core::rules::Rules,
    pos: Pos,
    can_insert: bool,
    can_extract: bool,
) -> (View, Targets) {
    let mut rows = Vec::with_capacity(snapshot.slots.len());
    let slots = snapshot.slots.iter().enumerate().map(|(slot, battery)| {
        let extract = battery.is_some();
        if (extract && can_extract) || (!extract && can_insert) {
            rows.push(Click::BatterySlot { pos, slot: slot as u8, extract });
        } else {
            rows.push(Click::Nothing);
        }
        if extract {
            battery.as_ref().map(|battery| (battery.stored_eu, battery.capacity_eu(rules)))
        } else {
            None
        }
    }).collect();
    let title = Txt::key("screen.foundry_settlements.battery_buffer_title");
    let view = View { title: title.clone(), scroll: 0, manage: false, edit_perms: false, hidden_tabs: 0, extra_tabs: Vec::new(),
        body: Body::BatteryBuffer(BatteryBufferView { tier: snapshot.tier, slots, can_insert, can_extract }) };
    let targets = Targets { screen: Screen::BatteryBuffer { pos }, citizens: Vec::new(), prisoners: Vec::new(), guests: Vec::new(), players: Vec::new(), rank: 0, rows, ext: Default::default() };
    (view, targets)
}

/// Whether `screen` is drawn as a window. Every screen is: there are no chest menus (`sheet_tests`
/// walks every variant).
pub fn is_window(screen: Screen) -> bool {
    matches!(screen, Screen::Camp | Screen::Citizens | Screen::Work | Screen::Schedule { .. } | Screen::Permissions(_) | Screen::Prison | Screen::Arrest | Screen::Factions { .. } | Screen::Infestation | Screen::Letter(_) | Screen::Asks | Screen::Caravans | Screen::Reactivate { .. } | Screen::Person(_) | Screen::BatteryBuffer { .. } | Screen::Tab { .. }) || animal_screen(screen) || super::paper_screen(screen) || super::lane_c::is_window(screen) || super::sheet::is_sheet(screen)
}

/// ANIMALS: `animals::ui_tab` and `animals::ui_animal` build these and fill `Targets::rows`.
fn animal_screen(screen: Screen) -> bool {
    matches!(screen, Screen::Animals(_) | Screen::Animal(_) | Screen::HutAnimals(_) | Screen::Golems)
}

/// The window for `screen` as `viewer` sees it, scrolled to `scroll`; `None` when what it shows is gone.
pub fn view(camp: &Camp, screen: Screen, viewer: u128, live: &Live, scroll: u16) -> Option<(View, Targets)> {
    let (mut view, mut t) = window(camp, screen, viewer, live, scroll)?;
    if let Some(strip) = view.body.strip().filter(|_| view.hidden_tabs != u32::MAX) {
        let ctx = TabCtx { camp, viewer, live, subject: Subject::of(camp, screen)? };
        view.hidden_tabs |= registry::hidden(strip, &ctx);
        t.ext.hidden_tabs = view.hidden_tabs;
        (view.extra_tabs, t.ext.data_tabs) = live.data_tabs.strip(strip);
    } else {
        // No strip is drawn, so no tab press is good.
        t.ext.hidden_tabs = u32::MAX;
    }
    Some((view, t))
}

fn window(camp: &Camp, screen: Screen, viewer: u128, live: &Live, scroll: u16) -> Option<(View, Targets)> {
    if let Screen::Tab { window: win, target, tab_id } = screen {
        if tab_id.data_index().is_some() {
            return live.data_tabs.view(camp, screen, viewer, live, scroll);
        }
        let tab = registry::by_id(tab_id).filter(|t| t.window == win)?;
        if let registry::Page::Screen(inner) = tab.page {
            if target != 0 {
                return None;
            }
            return window(camp, inner, viewer, live, scroll);
        }
    }
    match screen {
        Screen::Animals(page) => return crate::core::animals::ui_tab::view(camp, page, viewer, live, scroll),
        Screen::Animal(uuid) => return crate::core::animals::ui_animal::view(camp, uuid, viewer, live, scroll),
        Screen::HutAnimals(wp) => return crate::core::animals::ui_animal::hut_view(camp, wp, viewer, live, scroll),
        Screen::Infestation => return crate::core::infest::ui::view(camp, viewer, live, scroll),
        Screen::Golems => return crate::core::mobs::ui_golems::view(camp, viewer, live, scroll),
        Screen::Letter(record_id) => return super::letter::view(camp, record_id, viewer, scroll),
        Screen::Asks => {
            let shipped;
            let reg = match &live.asks {
                Some(reg) => reg.as_ref(),
                None => {
                    shipped = crate::core::colonist_requests::Registry::shipped();
                    &shipped
                }
            };
            return crate::core::colonist_requests::ui::view(camp, viewer, reg, scroll);
        }
        Screen::Person(uuid) => return super::person::view(camp, uuid, viewer, scroll),
        Screen::Caravans => return super::caravan::view(camp, viewer, live, scroll),
        Screen::Build(_) => return super::build_window::view(camp, screen, viewer, live, scroll),
        Screen::Reactivate { pos } => {
            let (name, story) = crate::core::abandon::reactivate_proposal(pos, &[], camp.fully_abandoned.then_some(camp.name.as_str()));
            return Some(reactivate_view(pos, &name, &story, camp.fully_abandoned, scroll));
        }
        _ => {}
    }
    // The hut window and the body sheet build their own (`hut.rs`, `body.rs`).
    if let Some(built) = super::hut::view(camp, screen, viewer, live, scroll).or_else(|| super::body::view(camp, screen, viewer, live, scroll)) {
        return Some(built);
    }
    if super::sheet::is_sheet(screen) {
        return super::sheet::view(camp, screen, viewer, live, scroll);
    }
    if screen == Screen::Work {
        return Some(super::work::view(camp, viewer, scroll));
    }
    if matches!(screen, Screen::Schedule { .. }) {
        return super::schedule::view(camp, viewer, screen, scroll);
    }
    let manage = camp.can(viewer, Action::ManageHuts);
    let edit_perms = camp.can(viewer, Action::EditPermissions);
    let mut t = Targets { screen, citizens: Vec::new(), prisoners: Vec::new(), guests: Vec::new(), players: Vec::new(), rank: Rank::Friend.id() as u8, rows: Vec::new(), ext: Default::default() };
    let free: Vec<_> = camp.colonists.iter().filter(|c| c.prisoner.is_none()).collect();
    let title = Txt::from(line!("screen.foundry_settlements.camp_title", "%s - %s/%s colonists", &camp.name, camp.colonists.len(), camp.cap()));
    let (title, body) = match screen {
        Screen::Camp => {
            let n = free.len().max(1) as f32;
            let mood = (free.iter().map(|c| c.mood as f32).sum::<f32>() / n).round() as i32;
            let fed = (free.iter().map(|c| c.hunger).sum::<f32>() / n / FULL * 100.0).round().clamp(0.0, 100.0) as u8;
            let larder = larder(camp, &live.stock);
            // The first running research: its name and how far it is.
            let studying = camp.research.active.first().and_then(|a| {
                let node = crate::core::research_tree::tree().node(&a.id)?;
                let pct = node.units.saturating_sub(a.units_left).saturating_mul(100) / node.units.max(1);
                Some((node.id.clone(), pct.min(100) as u8))
            });
            let o = Overview {
                name: camp.name.clone(),
                colonists: free.len() as u16,
                cap: camp.cap() as u16,
                mood: if free.is_empty() { 0 } else { mood },
                fed: if free.is_empty() { 0 } else { fed },
                food: larder.percent,
                meals: larder.meals,
                meal_target: camp.meal_target,
                food_days: larder.days,
                beds: free.iter().filter(|c| c.bed.is_some()).count() as u16,
                researching: camp.research.active.len() as u32,
                spoiled: camp.rt.spoiled,
                studying,
                guards: free.iter().filter(|c| c.hired == Some(crate::core::Work::Guard)).count() as u16,
                threats: camp.rt.threats.len().min(999) as u16,
                events: recent_events(camp),
                abandoned: if camp.fully_abandoned { 2 } else if crate::core::abandon::is_abandoned(camp) { 1 } else { 0 },
                away_hours: camp.away_hours,
                season: Txt::from(camp.calendar(camp.rt.last_tick.unwrap_or(0)).short()),
                rows: {
                    let mut b = Rows::new(camp, viewer);
                    registry::sections(super::sheet::ROSTER.id, &mut b, &TabCtx { camp, viewer, live, subject: Subject::Colony });
                    b.rows.truncate(MAX_OVERVIEW_ROWS);
                    b.clicks.truncate(MAX_OVERVIEW_ROWS);
                    t.rows = b.clicks;
                    b.rows
                },
            };
            (title, Body::Overview(o))
        }
        Screen::Citizens => {
            let rows = free
                .iter()
                // Banished a moment ago: off the roster on the next tick.
                .filter(|c| !camp.rt.banished.contains(&c.id))
                .map(|c| {
                    t.citizens.push(c.id);
                    let title = camp.shown_title(c).as_ref().map(Txt::from);
                    let health = live.health.iter().find(|h| h.0 == c.id).map(|h| (h.1, h.2)).or(c.health);
                    CitizenRow {
                        name: c.name.clone(),
                        title,
                        job: Txt::from(c.hired.map_or_else(|| line!("message.foundry_settlements.colonist_cap", "Colonist"), |w| w.title_line())),
                        mood: c.mood,
                        health: health.map(|(h, m)| (h.round().max(0.0) as u16, m.round().max(1.0) as u16)),
                        food: (c.hunger / FULL * 100.0).round().clamp(0.0, 100.0) as u8,
                        state: super::state::state(camp, c),
                    }
                })
                .collect();
            // The ones that don't fit are the last, so every card keeps its colonist.
            let page = Citizens::fitting(rows);
            t.citizens.truncate(page.rows.len());
            (title, Body::Citizens(page))
        }
        Screen::Permissions(r) => {
            let shown = Rank::from_id(usize::from(r)).unwrap_or(Rank::Friend);
            t.rank = shown.id() as u8;
            let players = camp.permissions.players.iter().take(4).map(|(who, rank)| {
                t.players.push(*who);
                (format!("{who:032x}"), Txt::from(rank.title()))
            }).collect();
            let actions = Action::ALL
                .into_iter()
                .map(|a| PermRow { name: Txt::key(&format!("perm.action.{}", a.key())), on: camp.permissions.rank_can(shown, a), enforced: a.enforced() })
                .collect();
            (title, Body::Permissions(Permissions { rank: Rank::SHOWN.iter().position(|r| *r == shown).unwrap_or(0) as u8, ranks: Rank::SHOWN.into_iter().map(|r| Txt::from(r.title())).collect(), players, actions }))
        }
        Screen::Prison => {
            let now = camp.rt.last_tick.unwrap_or(0);
            let rows = camp
                .colonists
                .iter()
                .filter_map(|c| {
                    let pr = c.prisoner.as_ref()?;
                    t.prisoners.push(c.id);
                    Some(PrisonerRow {
                        name: c.name.clone(),
                        faction: faction(camp, pr),
                        guilty: pr.kind.guilty() || pr.guilty_until > now,
                        resistance: (pr.resistance * 10.0).round().max(0.0) as u16,
                        resistance_max: (pr.kind.resistance_range().1 * 10) as u16,
                        mood: c.mood,
                        fed: (pr.food * 100.0).round().clamp(0.0, 100.0) as u8,
                        order: Order::ALL.iter().position(|o| *o == pr.order).unwrap_or(0) as u8,
                    })
                })
                .collect();
            (Txt::from(line!("screen.foundry_settlements.prison_title", "%s - prison", &camp.name)), Body::Prison(rows))
        }
        Screen::Arrest => {
            let rows = camp
                .trade
                .guests
                .iter()
                .filter(|g| !g.leaving)
                .map(|g| {
                    t.guests.push(g.name.clone());
                    GuestRow { name: g.name.clone(), caravan: g.caravan }
                })
                .collect();
            (Txt::from(line!("screen.foundry_settlements.arrest_title", "%s - arrest", &camp.name)), Body::Arrest(rows))
        }
        // FACTIONS-EVO U1 (begin)
        Screen::Factions { faction, pane } => {
            let (title, fv) = super::factions::view(camp, live, faction, pane, &mut t);
            (title, Body::Factions(fv))
        }
        // FACTIONS-EVO U1 (end)
        _ => super::lane_c::view(camp, screen, live, &mut t, title)?,
    };
    Some((View { title, scroll, manage, edit_perms, hidden_tabs: 0, extra_tabs: Vec::new(), body }, t))
}

/// The faction a prisoner belongs to, by name (an arrested colonist belongs to none).
fn faction(camp: &Camp, pr: &crate::core::prison::Prisoner) -> String {
    if pr.was_colonist {
        return camp.name.clone();
    }
    let id = pr.faction.unwrap_or_else(|| pr.kind.default_faction());
    camp.factions.get(id).map_or_else(|| "?".to_owned(), |f| f.name.clone())
}

/// Whether a window of `screen` takes a button of `act` at all.
fn takes(screen: Screen, act: Act) -> bool {
    match screen {
        Screen::Camp => matches!(act, Act::SheetTab | Act::SheetRow | Act::Close | Act::Link),
        Screen::Citizens => matches!(act, Act::SheetTab | Act::Back | Act::Close | Act::Link | Act::OpenCitizen),
        Screen::Permissions(_) => matches!(act, Act::SheetTab | Act::Back | Act::Close | Act::Link | Act::PermRank | Act::PermToggle | Act::PermPlayer),
        Screen::Prison => matches!(act, Act::SheetTab | Act::Back | Act::Close | Act::PrisonerOrder | Act::PrisonerOps | Act::OpenArrest),
        Screen::Arrest => matches!(act, Act::SheetTab | Act::Back | Act::Close | Act::ArrestGuest),
        // FACTIONS-EVO U1 (begin)
        Screen::Factions { .. } => matches!(act, Act::SheetTab | Act::Back | Act::Close | Act::FactionSelect | Act::FactionPane | Act::FactionGift),
        // FACTIONS-EVO U1 (end)
        _ => false,
    }
}

/// W1-abandoned: drawn Reactivate window shown when using an ownerless or fully-abandoned town hall.
pub fn reactivate_view(pos: crate::core::Pos, name: &str, story_key: &str, takeover: bool, scroll: u16) -> (View, Targets) {
    use super::paper::{PaperView, Row, Tone, targets};
    let title = Txt::Key {
        key: "screen.foundry_settlements.reactivate_title".into(),
        args: vec![Txt::lit(name)],
    };
    let sub = Txt::from(crate::core::line::coords(pos));
    let mut rows = Vec::new();
    let mut clicks = Vec::new();
    rows.push(Row::Header(Txt::lit(name)));
    clicks.push(Click::Nothing);
    rows.push(Row::text(Txt::key(story_key), Tone::Ink));
    clicks.push(Click::Nothing);
    if takeover {
        rows.push(Row::text(Txt::key("screen.foundry_settlements.reactivate_takeover_warn"), Tone::Bad));
        clicks.push(Click::Nothing);
    }
    rows.push(Row::Button {
        lead: None,
        label: Txt::key("screen.foundry_settlements.reactivate_create"),
        tip: None,
        enabled: true,
        marked: true,
    });
    clicks.push(Click::ReactivateCreate { pos });
    rows.push(Row::Button {
        lead: None,
        label: Txt::key("screen.foundry_settlements.reactivate_cancel"),
        tip: None,
        enabled: true,
        marked: false,
    });
    clicks.push(Click::Close);
    let paper = PaperView { offer_base: 0,
        tab: super::sheet::NO_TAB,
        title: title.clone(),
        sub,
        row_h: 18,
        rows,
        back: false,
    };
    let view = View {
        title,
        scroll,
        manage: true,
        edit_perms: false,
        // There is no living colony whose pages the rail could open.
        hidden_tabs: u32::MAX,
        extra_tabs: Vec::new(),
        body: Body::Trade(paper),
    };
    let mut t = targets(Screen::Reactivate { pos }, clicks);
    t.ext.hidden_tabs = u32::MAX;
    (view, t)
}

/// The click a button id stands for in this window, or `None` for an id the window doesn't have
/// (an unknown action, another window's action, a row out of range). The server still checks the
/// player's rank for the click (`screens::click_needs`) before it changes anything.
pub fn resolve(t: &Targets, id: Id) -> Option<Click> {
    if id.act == Act::Cell {
        let (row, cell) = (usize::from(id.row) / MAX_OPTIONS, usize::from(id.row) % MAX_OPTIONS);
        let Some(Click::Many(cells)) = t.rows.get(row) else { return None };
        return cells.get(cell).filter(|c| !matches!(c, Click::Nothing | Click::Many(_))).cloned();
    }
    // A row of cards has no click of its own.
    resolve_row(t, id).filter(|c| !matches!(c, Click::Many(_)))
}

fn resolve_row(t: &Targets, id: Id) -> Option<Click> {
    if let Some(click) = data_tab_press(t, id) {
        return Some(click);
    }
    if let Screen::BatteryBuffer { .. } = t.screen {
        return match id.act {
            Act::Close => Some(Click::Close),
            Act::BatterySlot => t.rows.get(usize::from(id.row)).filter(|click| **click != Click::Nothing).cloned(),
            _ => None,
        };
    }
    if animal_screen(t.screen) {
        return match id.act {
            Act::Close => Some(Click::Close),
            Act::Back => Some(Click::Open(match t.screen {
                Screen::Animal(_) | Screen::Golems => Screen::Animals(0),
                Screen::HutAnimals(wp) => Screen::Hut(wp),
                _ => Screen::Camp,
            })),
            Act::SheetTab => registry::colony_tab_click(id.row, t.ext.hidden_tabs, None),
            Act::PaperRow | Act::SheetRow => t.rows.get(usize::from(id.row)).cloned().filter(|c| *c != Click::Nothing),
            _ if !matches!(t.screen, Screen::Animals(_)) => t.rows.get(usize::from(id.row)).cloned().filter(|c| *c != Click::Nothing),
            _ => None,
        };
    }
    if matches!(t.screen, Screen::Letter(_) | Screen::Asks | Screen::Caravans) {
        return match id.act {
            Act::Close => Some(Click::Close),
            Act::Back if t.screen != Screen::Asks && !matches!(t.screen, Screen::Caravans) => None,
            Act::Back => Some(Click::Open(Screen::Camp)),
            Act::SheetTab => registry::colony_tab_click(id.row, t.ext.hidden_tabs, None),
            Act::PaperRow | Act::SheetRow => t.rows.get(usize::from(id.row)).filter(|c| **c != Click::Nothing).cloned(),
            _ => None,
        };
    }
    if super::paper_screen(t.screen) {
        return super::paper_resolve(t, id);
    }
    if super::sheet::is_sheet(t.screen) || matches!(t.screen, Screen::Reactivate { .. }) {
        return super::sheet::resolve(t, id);
    }
    if t.screen == Screen::Work {
        return super::work::resolve(t, id);
    }
    if matches!(t.screen, Screen::Schedule { .. }) {
        return super::schedule::resolve(t, id);
    }
    if let Some(click) = super::lane_c::resolve(t, id) {
        return click;
    }
    if !takes(t.screen, id.act) {
        return None;
    }
    let row = usize::from(id.row);
    Some(match id.act {
        Act::SheetTab => super::registry::colony_tab_click(id.row, t.ext.hidden_tabs, Some(t.rank))?,
        Act::Close => Click::Close,
        Act::SheetRow => t.rows.get(row).filter(|c| **c != Click::Nothing)?.clone(),
        Act::Back => Click::Open(if t.screen == Screen::Arrest { Screen::Prison } else { Screen::Camp }),
        Act::OpenCitizen => Click::Open(Screen::Colonist(*t.citizens.get(row)?)),
        Act::PermRank => Click::Open(Screen::Permissions(Rank::SHOWN.get(row)?.id() as u8)),
        Act::PermToggle => Click::PermToggle { rank: t.rank, action: Action::from_id(row)?.id() as u8 },
        Act::PermPlayer => Click::PermPlayer { player: *t.players.get(row)? },
        Act::Link => Click::Open(Link::from_row(id.row)?.screen()),
        Act::PrisonerOrder => Click::Order { id: *t.prisoners.get(row / Order::ALL.len())?, order: *Order::ALL.get(row % Order::ALL.len())? },
        Act::PrisonerOps => Click::Open(Screen::Operations(*t.prisoners.get(row)?)),
        Act::OpenArrest => Click::Open(Screen::Arrest),
        Act::ArrestGuest => Click::Arrest { name: t.guests.get(row)?.clone() },
        // FACTIONS-EVO U1 (begin)
        Act::FactionSelect => t.rows.get(row)?.clone(),
        Act::FactionPane => match t.screen {
            Screen::Factions { faction, .. } if row <= 2 => Click::Open(Screen::Factions { faction, pane: row as u8 }),
            _ => return None,
        },
        Act::FactionGift => match t.screen {
            Screen::Factions { faction, .. } if row == 0 && !t.rows.is_empty() => Click::FactionGift { faction },
            _ => return None,
        },
        // FACTIONS-EVO U1 (end)
        // The paper windows' and lane C's actions are resolved above; no other window takes them.
        _ => return None,
    })
}

/// The stockpiles' food: items, their percent of the meal target, and the whole days they last.
struct Larder {
    meals: u32,
    percent: u8,
    days: Option<u16>,
}

/// A colonist eats a food item for `nutrition * 5` hunger (times the saturation research) and loses
/// `HUNGER_PER_TICK` all day (a Gourmand faster): the same numbers the camp's eating runs on.
/// The overview's "short of food": under a day of it, or under 30% of the meals wanted.
pub(crate) fn food_short(camp: &Camp, w: &dyn crate::core::World) -> bool {
    let stock: Counts = camp.rt.stockpiles.iter().flat_map(|&p| w.container(p).unwrap_or_default()).fold(Counts::new(), |mut all, (item, n)| {
        *all.entry(item).or_default() += n;
        all
    });
    let l = larder(camp, &stock);
    l.days == Some(0) || l.percent < 30
}

fn larder(camp: &Camp, stock: &Counts) -> Larder {
    let rebalance = camp.rt.rules.food_rebalance;
    let (mut meals, mut points) = (0u32, 0.0f32);
    for (item, &count) in stock {
        if let Some(n) = crate::core::food::colonist_nutrition(item, rebalance) {
            meals = meals.saturating_add(count);
            points += n * 5.0 * count as f32;
        }
    }
    points *= crate::core::research_effects::saturation_mult(camp);
    let per_tick = crate::core::food::hunger_per_tick(&camp.rt.rules);
    let daily: f32 = camp.colonists.iter().filter(|c| c.prisoner.is_none()).map(|c| per_tick * 24_000.0 * c.hunger_mult()).sum();
    let percent = if camp.meal_target == 0 { 100 } else { (u64::from(meals) * 100 / u64::from(camp.meal_target)).min(100) as u8 };
    // The small addition keeps a whole number of days from rounding down to one less.
    let days = (daily > 0.0).then(|| (points / daily + 0.001).floor().min(999.0) as u16);
    Larder { meals, percent, days }
}

/// A mob event's "count kind id" as the count and the kind's name; older saves hold the finished words.
pub(crate) fn counted_kind(summary: &str) -> Txt {
    match summary.split_once(' ') {
        Some((count, kind)) if kind.contains(':') => Txt::Template { en: "%s %s".into(), args: vec![Txt::lit(count), Txt::entity(kind)] },
        _ => Txt::lit(summary),
    }
}

/// The last five things worth a line on the overview, each with its day, newest first: hostiles at the
/// gate and a caravan trading (today), then arrivals, deaths, finished buildings and research, raids.
pub(super) fn recent_events(camp: &Camp) -> Vec<Txt> {
    let key = |key: &str, arg: String| Txt::Key { key: format!("ui.foundry_settlements.{key}"), args: vec![Txt::lit(arg)] };
    let today = camp.rt.last_tick.unwrap_or(0);
    let mut dated: Vec<(u64, Txt)> = Vec::new();
    for c in camp.colonists.iter().filter(|c| c.prisoner.is_none()) {
        dated.push((c.joined, key("event_joined", c.name.clone())));
    }
    for m in &camp.memorials {
        dated.push((m.died, key("event_died", m.name.clone())));
    }
    for e in &camp.chronicle {
        let name = match e.what {
            What::Built => "event_built",
            What::Researched => "event_researched",
            What::Raid => "event_raid",
            What::Fire => "event_fire",
            What::Infestation => "event_infestation",
            What::Boss => "event_boss",
            What::Rumour => "event_rumour",
            What::Caravan => "event_expedition",
            What::OldDanger(DangerKind::Monument) => "event_danger_monument",
            What::OldDanger(DangerKind::TrialChambers) => "event_danger_trial_chambers",
            What::OldDanger(DangerKind::AncientCity) => "event_danger_ancient_city",
            What::MobEvent(crate::core::mobs::MobEventKind::Rampage) => "event_mob_rampage",
            What::MobEvent(crate::core::mobs::MobEventKind::Insanity) => "event_mob_insanity",
            What::MobEvent(crate::core::mobs::MobEventKind::Migration) => "event_mob_migration",
            What::MobEvent(crate::core::mobs::MobEventKind::Sniffer) => "event_mob_sniffer",
            What::MobEvent(crate::core::mobs::MobEventKind::Undead) => "event_mob_undead",
        };
        let line = match e.what {
            What::MobEvent(_) => Txt::Key { key: format!("ui.foundry_settlements.{name}"), args: vec![counted_kind(&e.name)] },
            _ => key(name, e.name.clone()),
        };
        dated.push((e.at, line));
    }
    // Newest first; a stable sort keeps the order above for events of one tick.
    dated.sort_by_key(|e| std::cmp::Reverse(e.0));
    let mut now = Vec::new();
    if !camp.rt.threats.is_empty() {
        now.push((today, key("event_threats", camp.rt.threats.len().to_string())));
    }
    if let Some(c) = &camp.trade.caravan {
        now.push((today, key("event_caravan", c.name.clone())));
    }
    now.into_iter()
        .chain(dated)
        .take(5)
        .map(|(at, what)| Txt::Key { key: "ui.foundry_settlements.event_line".into(), args: vec![Txt::lit((at / 24_000 + 1).to_string()), what] })
        .collect()
}

/// A press on a data tab, whose slot follows the registry's tabs.
fn data_tab_press(t: &Targets, id: Id) -> Option<Click> {
    use registry::Window;
    let (window, target) = match (id.act, t.screen) {
        (Act::SheetTab, _) => (Window::Colony, 0),
        (Act::PaperTab, Screen::Hut(w) | Screen::HutTab(w, _) | Screen::Tab { window: Window::Hut, target: w, .. }) => (Window::Hut, w),
        (Act::PaperTab, Screen::Colonist(c) | Screen::ColonistTab(c, _)) => (Window::Body, c.0),
        (Act::PaperTab, Screen::Tab { window: Window::Body, target, .. }) => (Window::Body, target),
        _ => return None,
    };
    let slot = usize::from(id.row).checked_sub(registry::tabs(window).len())?;
    t.ext.data_tabs.get(slot).map(|&tab_id| Click::Open(Screen::Tab { window, target, tab_id }))
}
