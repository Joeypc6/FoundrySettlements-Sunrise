//! The town hall's pages: the overview, the colonists and the permissions.

use super::kit::bar_colour;
use super::paper::{LIST, Page};
use super::{C, ListInfo, Target};
use crate::core::ui::ids::{Act, Link};
use crate::core::ui::layout::{BAD, GOOD, INK, MUTED, OFF};
use crate::core::ui::list::{ListGeom, Rect, inside};
use crate::core::ui::paper::{Pill, Row, RowButton, Tile, Tone};
use crate::core::ui::sheet;
use crate::core::ui::roster::{CitizenRow, Citizens};
use crate::core::ui::view::{Overview, Permissions, Txt};
use crate::core::screens::Screen;

const ROW_H: f32 = 14.0;
const CARD_H: f32 = 26.0;
const CARD_GAP: f32 = 4.0;
const TOGGLE_H: f32 = 13.0;
/// The events the overview lists.
const EVENTS: usize = 5;

/// A button of a page's own row: the action and its row.
type Press = (Act, u16);

/// One line of a page that isn't all rows of the server's.
pub(super) enum Line {
    /// A row the client makes; its cards and options send these.
    Own(Row, Vec<Press>),
    /// The `n`th row the server sent.
    Sent(Row, usize),
    /// Two switches side by side, from this action on.
    Switches(usize),
}

fn key(key: &str) -> Txt {
    Txt::key(&format!("ui.foundry_settlements.{key}"))
}

fn with(name: &str, args: &[String]) -> Txt {
    Txt::Key { key: format!("ui.foundry_settlements.{name}"), args: args.iter().map(Txt::lit).collect() }
}

fn lines_of(texts: Vec<Txt>) -> Txt {
    Txt::Template { en: vec!["%s"; texts.len()].join("\n"), args: texts }
}

fn link(link: Link) -> Press {
    (Act::Link, link.row())
}

fn option(label: Txt, marked: bool, enabled: bool, tip: Option<Txt>) -> RowButton {
    RowButton { label, tip, right: false, enabled, marked }
}

fn mood_tone(mood: i32) -> Tone {
    match mood {
        i32::MIN..=-10 => Tone::Bad,
        -9..=19 => Tone::Ink,
        _ => Tone::Good,
    }
}

/// The badges on top of the overview: what needs a look, or that nothing does.
fn alerts(o: &Overview) -> Row {
    let mut pills = Vec::new();
    match o.abandoned {
        0 => {}
        1 => pills.push(Pill::new(key("overview_abandoned"), Tone::Bad)),
        _ => pills.push(Pill::new(key("overview_fully_abandoned"), Tone::Bad)),
    }
    if o.threats > 0 {
        pills.push(Pill::new(with("alert_threats", &[o.threats.to_string()]), Tone::Bad).tip(key("alert_threats_tip")));
    }
    if food_short(o) {
        pills.push(Pill::new(key("alert_food"), Tone::Bad).tip(key("alert_food_tip")));
    }
    if o.beds < o.colonists {
        pills.push(Pill::new(with("alert_beds", &[(o.colonists - o.beds).to_string()]), Tone::Bad).tip(key("alert_beds_tip")));
    }
    if o.mood < -9 && o.colonists > 0 {
        pills.push(Pill::new(key("alert_mood"), Tone::Bad).tip(key("alert_mood_tip")));
    }
    if o.spoiled > 0 {
        pills.push(Pill::new(Txt::Key { key: "screen.foundry_settlements.spoiled".into(), args: vec![Txt::lit(o.spoiled.to_string())] }, Tone::Title).tip(key("alert_spoiled_tip")));
    }
    if o.away_hours > 0 {
        pills.push(Pill::new(with("overview_away_hours", &[o.away_hours.to_string()]), Tone::Muted));
    }
    if pills.is_empty() {
        pills.push(Pill::new(key("alert_none"), Tone::Good));
    }
    pills.insert(0, Pill::new(o.season.clone(), Tone::Muted).tip(key("overview_season_tip")));
    Row::Pills(pills)
}

fn food_short(o: &Overview) -> bool {
    o.colonists > 0 && (o.food < 30 || o.food_days == Some(0))
}

fn food_tile(o: &Overview) -> Tile {
    let (value, lasts) = match o.food_days {
        None => (with("food_value_none", &[o.food.to_string()]), key("food_tip_nobody")),
        Some(0) => (with("food_value_short", &[o.food.to_string()]), key("food_tip_short")),
        Some(1) => (with("food_value_day", &[o.food.to_string()]), key("food_tip_day")),
        Some(d) => (with("food_value", &[o.food.to_string(), d.to_string()]), with("food_tip_days", &[d.to_string()])),
    };
    let tip = lines_of(vec![with("food_tip_stock", &[o.meals.to_string(), o.meal_target.to_string()]), lasts, with("food_tip_fed", &[o.fed.to_string()])]);
    Tile::new("minecraft:bread", key("overview_food"), value).tone(if food_short(o) { Tone::Bad } else if o.colonists == 0 { Tone::Ink } else { Tone::Good }).bar(o.food).tip(tip)
}

fn research_tile(o: &Overview) -> Tile {
    let running = with("overview_running", &[o.researching.to_string()]);
    match &o.studying {
        Some((id, pct)) => {
            let topic = crate::core::ui::research::title(id);
            let tip = Txt::Key { key: "ui.foundry_settlements.research_tip".into(), args: vec![topic.clone(), Txt::lit(pct.to_string())] };
            Tile::new("minecraft:enchanted_book", key("overview_research"), topic).bar(*pct).tip(lines_of(vec![tip, running]))
        }
        None => Tile::new("minecraft:enchanted_book", key("overview_research"), key("overview_no_topic")).tone(Tone::Muted).bar(0).tip(key("overview_research_tip")),
    }
}

impl C<'_> {
    fn overview_lines(&self, o: &Overview, page: Page) -> Vec<Line> {
        let mood = Txt::from(crate::core::people::mood_line(o.mood));
        let crowded = if o.colonists >= o.cap { Tone::Title } else { Tone::Ink };
        let share = |part: u16, whole: u16| (u32::from(part) * 100 / u32::from(whole.max(1))).min(100) as u8;
        let people = (Act::SheetTab, u16::from(sheet::tab_of(Screen::Citizens)));
        let open = |mut tile: Tile| {
            tile.act = true;
            tile
        };
        let guards = Tile::new("minecraft:shield", key("overview_guards"), Txt::lit(o.guards.to_string()))
            .tone(if o.threats > 0 { Tone::Bad } else { Tone::Ink })
            .tip(with("defence_value", &[o.guards.to_string(), o.threats.to_string()]));
        let beds = Tile::new("minecraft:red_bed", key("overview_beds"), Txt::ratio(o.beds, o.colonists)).tone(if o.beds < o.colonists { Tone::Bad } else if o.colonists == 0 { Tone::Ink } else { Tone::Good }).tip(key("overview_beds_tip"));
        let cards = [
            (Tile::new("family", key("overview_colonists"), Txt::ratio(o.colonists, o.cap)).tone(crowded).bar(share(o.colonists, o.cap)).tip(key("overview_colonists_tip")), people),
            (Tile::new(crate::core::ui::state::face(o.mood), key("overview_happiness"), mood).tone(mood_tone(o.mood)).bar(((o.mood + 100) / 2).clamp(0, 100) as u8).tip(key("overview_happiness_tip")), people),
            (food_tile(o), link(Link::Stock)),
            (beds, link(Link::Rooms)),
            (guards, link(Link::Factions)),
            (research_tile(o), link(Link::Research)),
        ];
        let mut lines = vec![Line::Own(alerts(o), Vec::new())];
        // Three cards to a line, two on a small screen.
        lines.extend(cards.chunks(if page.list()[2] < LIST[2] { 2 } else { 3 }).map(|line| {
            let (tiles, presses) = line.iter().cloned().map(|(tile, press)| (open(tile), press)).unzip();
            Line::Own(Row::Tiles(tiles), presses)
        }));
        let links = [("link_orders", Link::Orders), ("link_research", Link::Research), ("link_requests", Link::Requests), ("link_prison", Link::Prison), ("link_factions", Link::Factions)];
        let options = links.iter().map(|(name, _)| option(key(name), false, true, None)).collect();
        lines.push(Line::Own(
            Row::Choice { icon: String::new(), title: key("actions_title"), sub: Txt::lit(""), tone: Tone::Muted, options, tip: None },
            links.iter().map(|(_, to)| link(*to)).collect(),
        ));
        lines.extend(o.rows.iter().cloned().enumerate().map(|(i, row)| Line::Sent(row, i)));
        lines.push(Line::Own(Row::Header(key("events_title")), Vec::new()));
        if o.events.is_empty() {
            lines.push(Line::Own(Row::text(key("events_none"), Tone::Off), Vec::new()));
        }
        lines.extend(o.events.iter().take(EVENTS).map(|e| Line::Own(Row::text(e.clone(), Tone::Ink), Vec::new())));
        lines
    }

    pub(super) fn overview(&mut self, o: &Overview, scroll: usize, page: Page) -> (Option<ListInfo>, usize) {
        let lines = self.overview_lines(o, page);
        self.lines(&lines, scroll, page, None)
    }

    /// Draws a page of [`Line`]s in the window's list; returns the list and the scroll it drew.
    fn lines(&mut self, lines: &[Line], scroll: usize, page: Page, switches: Option<(&Permissions, bool)>) -> (Option<ListInfo>, usize) {
        let rect = page.list();
        let heights = lines
            .iter()
            .map(|line| match line {
                Line::Own(row, _) | Line::Sent(row, _) => self.paper_row_height(row, rect[2], ROW_H),
                Line::Switches(_) => TOGGLE_H,
            })
            .collect();
        let geom = ListGeom::variable(rect, ROW_H, heights);
        let scroll = geom.clamp(scroll as i64);
        self.scroll = scroll as u16;
        let shown = self.section_panels(|i| matches!(lines.get(i), Some(Line::Own(Row::Header(_), _) | Line::Sent(Row::Header(_), _))), &geom, scroll);
        for i in shown {
            let Some(r) = geom.row_rect(i, scroll) else { continue };
            match &lines[i] {
                Line::Own(row, presses) => {
                    self.presses = presses.clone();
                    self.list_row(row, (Act::SheetRow, i), r, geom.row_height(i));
                    self.presses.clear();
                }
                Line::Sent(row, n) => self.list_row(row, (Act::SheetRow, *n), r, geom.row_height(i)),
                Line::Switches(first) => {
                    let Some((p, can)) = switches else { continue };
                    let w = ((r[2] - CARD_GAP) / 2.0).floor();
                    for (k, n) in (*first..p.actions.len()).take(2).enumerate() {
                        self.switch(p, n, can, [r[0] + k as f32 * (w + CARD_GAP), r[1], w, TOGGLE_H]);
                    }
                }
            }
        }
        (self.scrollbar(geom, scroll), scroll)
    }

    // ------------------------------------------------------------------ the colonists

    pub(super) fn citizens(&mut self, roster: &Citizens, scroll: usize, page: Page) -> (Option<ListInfo>, usize) {
        let rows = &roster.rows;
        let geom = citizens_geom(roster, page);
        let scroll = geom.clamp(scroll as i64);
        self.scroll = scroll as u16;
        if rows.is_empty() {
            let [x, y, w, h] = geom.rect;
            self.empty_row("minecraft:red_bed", &key("citizens_empty"), &key("citizens_empty_hint"), [x, y + 30.0, w, h]);
            return (None, scroll);
        }
        let columns = citizen_columns(page);
        let cw = ((geom.rect[2] - CARD_GAP * (columns - 1) as f32) / columns as f32).floor();
        for line in geom.window(scroll) {
            let Some(r) = geom.row_rect(line, scroll) else { continue };
            if line * columns >= rows.len() {
                let more = self.txt(&with("sheet_more", &[roster.more.to_string()]));
                self.center(&more, r[0], r[2], r[1] + 9.0, MUTED, false);
            }
            for (k, c) in rows.iter().skip(line * columns).take(columns).enumerate() {
                self.citizen(c, line * columns + k, [r[0] + k as f32 * (cw + CARD_GAP), r[1], cw, CARD_H]);
            }
        }
        (self.scrollbar(geom, scroll), scroll)
    }

    /// A colonist's card: the mood, the name and the state over the job, the health and the food.
    fn citizen(&mut self, c: &CitizenRow, n: usize, rect: Rect) {
        let [x, y, w, _] = rect;
        let target = Target::Send(self.id(Act::OpenCitizen, n as u16));
        self.card(rect, target);
        self.face(c.mood, x + 4.0, y + 4.0, 11.0);
        let (name, job, state) = (self.txt(&c.shown_name()), self.txt(&c.job), self.txt(&c.state.label));
        let pw = (self.w(&state) + 8.0).ceil().min((w * 0.45).floor());
        self.badge(&c.state, [x + w - pw - 3.0, y + 3.0, pw, 11.0]);
        self.table_cell(&name, x + 18.0, y + 4.0, w - 18.0 - pw - 7.0, INK);
        let bar_w = 42.0;
        self.table_cell(&job, x + 18.0, y + 15.0, w - 18.0 - bar_w - 7.0, MUTED);
        let bar_x = x + w - bar_w - 3.0;
        let mut tip = vec![name, job, self.mood_word(c.mood)];
        if let Some((h, m)) = c.health {
            self.bar([bar_x, y + 15.0, bar_w, 5.0], f32::from(h) / f32::from(m.max(1)), if h * 3 < m { BAD } else { GOOD });
            tip.push(self.txt(&with("detail_health", &[h.to_string(), m.to_string()])));
        }
        self.bar([bar_x, y + 19.0, bar_w, 5.0], f32::from(c.food) / 100.0, if c.food < 30 { BAD } else { 0xFFB8860B });
        tip.push(self.txt(&with("detail_food", &[c.food.to_string()])));
        tip.push(match c.state.tip.as_ref().map(|t| self.txt(t)) {
            Some(doing) if doing != state => format!("{state}: {doing}"),
            _ => state,
        });
        self.hit(rect, target, true, Some(tip.join("\n")));
    }

    // ------------------------------------------------------------------ the permissions

    pub(super) fn permissions(&mut self, p: &Permissions, can: bool, scroll: usize, page: Page) -> (Option<ListInfo>, usize) {
        let ranks = p.ranks.iter().enumerate().map(|(i, rank)| option(rank.clone(), usize::from(p.rank) == i, true, None)).collect();
        let mut lines = vec![Line::Own(
            Row::Choice { icon: String::new(), title: Txt::lit(""), sub: Txt::lit(""), tone: Tone::Muted, options: ranks, tip: None },
            (0..p.ranks.len() as u16).map(|i| (Act::PermRank, i)).collect(),
        )];
        let shown = p.ranks.get(usize::from(p.rank)).cloned().unwrap_or_else(|| Txt::lit(""));
        lines.push(Line::Own(Row::Header(Txt::Key { key: "ui.foundry_settlements.perms_may".into(), args: vec![shown] }), Vec::new()));
        lines.extend((0..p.actions.len()).step_by(2).map(Line::Switches));
        if !p.players.is_empty() {
            lines.push(Line::Own(Row::Header(key("perms_players")), Vec::new()));
        }
        for (i, (who, rank)) in p.players.iter().enumerate() {
            let tip = if can { key("perms_player_tip") } else { key("no_rights") };
            let options = vec![option(rank.clone(), false, can, Some(tip))];
            // An unnamed player is a long id: its end tells players apart.
            let short = if who.len() > 16 { format!("...{}", who.chars().skip(who.chars().count() - 8).collect::<String>()) } else { who.clone() };
            let row = Row::Choice { icon: "minecraft:name_tag".into(), title: Txt::lit(short), sub: Txt::lit(""), tone: Tone::Muted, options, tip: Some(Txt::lit(who)) };
            lines.push(Line::Own(row, vec![(Act::PermPlayer, i as u16)]));
        }
        self.lines(&lines, scroll, page, Some((p, can)))
    }

    /// One permission as a switch with its name.
    fn switch(&mut self, p: &Permissions, n: usize, can: bool, rect: Rect) {
        let [x, y, w, h] = rect;
        let a = &p.actions[n];
        let area = [x, y, w, h - 1.0];
        if can && self.hovered(area) {
            self.fill(area, 0x30FFFFFF);
        }
        let on = if a.on { if a.enforced { GOOD } else { 0xFF8FA98A } } else { 0xFFA79C82 };
        self.fill([x + 2.0, y + 2.0, 14.0, 8.0], on);
        self.fill([x + if a.on { 10.0 } else { 3.0 }, y + 3.0, 5.0, 6.0], 0xFFF4E8CE);
        let name = self.txt(&a.name);
        self.table_cell(&name, x + 20.0, y + 2.0, w - 22.0, if a.enforced { INK } else { OFF });
        let note = if !can { Some(self.key("ui.foundry_settlements.no_rights")) } else { (!a.enforced).then(|| self.key("screen.foundry_settlements.perm_not_enforced")) };
        let tip = note.map_or_else(|| name.clone(), |note| format!("{name}\n{note}"));
        let target = Target::Send(self.id(Act::PermToggle, n as u16));
        self.hit(area, target, can, Some(tip));
    }

    /// A card that can be pressed: its panel, and the gold edge under the pointer.
    pub(super) fn card(&mut self, rect: Rect, target: Target) {
        self.panel(rect);
        if matches!(target, Target::Send(id) if self.env.pressed == Some(id.encode())) {
            self.fill(rect, 0x30000000);
        } else if inside(rect, self.env.pointer) {
            self.fill(rect, 0x50FFFFFF);
            self.frame(rect, bar_colour(Tone::Title));
        }
    }
}

fn citizen_columns(page: Page) -> usize {
    if page.list()[2] < LIST[2] { 1 } else { 2 }
}

pub(super) fn citizens_geom(roster: &Citizens, page: Page) -> ListGeom {
    let more = usize::from(roster.more > 0);
    ListGeom::fixed(page.list(), CARD_H + CARD_GAP, roster.rows.len().div_ceil(citizen_columns(page)) + more)
}
