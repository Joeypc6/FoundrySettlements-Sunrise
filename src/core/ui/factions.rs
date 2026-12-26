//! FACTIONS-EVO U1: the factions window view model, wire format, server builder and tests.

use super::build::Targets;
use super::view::{Body, Txt, View};
use super::wire::{Reader, Writer};
use crate::core::Pos;
use crate::core::camp::Camp;
use crate::core::diplomacy::{self, Precept, Roster};
use crate::core::evolution::{self, Evolution};
use crate::core::factions::{FactionKind, Status};
use crate::core::permissions::Rank;
use crate::core::screens::{Click, Live, Screen};
use crate::line;

pub const MAX_FACTIONS: usize = 16;
pub const MAX_RECENT: usize = 16;
pub const MAX_RELATIONS: usize = 16;
pub const MAX_COLONIES: usize = 64;
const MAX_BELIEFS: usize = 4;

#[derive(Clone, Debug, PartialEq)]
pub struct FactionSummary {
    pub name: String,
    pub goodwill: i16,
    pub status: u8,
    pub locked: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RecentRow {
    pub day: u32,
    pub delta: i16,
    pub why: Txt,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RelationRow {
    pub name: String,
    pub status: u8,
    pub status_name: Txt,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ColonyRow {
    pub name: String,
    pub distance: u32,
    pub dir: u8,
    pub state: Txt,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FactionDetail {
    pub name: String,
    pub banner: String,
    pub leader_title: Txt,
    pub leader: String,
    pub faction_type: Txt,
    pub tech_tier: Txt,
    pub goodwill: i16,
    pub status: u8,
    pub status_name: Txt,
    pub locked: bool,
    pub beliefs: Vec<Txt>,
    pub recent: Vec<RecentRow>,
    pub relations: Vec<RelationRow>,
    pub colonies: Vec<ColonyRow>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FactionsView {
    pub has_camp: bool,
    pub evo_permille: u16,
    pub evo_tier: u8,
    pub evo_tier_name: Txt,
    pub evo_breakdown: [u16; 4],
    pub evo_tip: Txt,
    pub selected: u8,
    pub pane: u8,
    pub factions: Vec<FactionSummary>,
    pub detail: Option<FactionDetail>,
}

impl FactionsView {
    pub fn pane_rows(&self) -> usize {
        let Some(d) = &self.detail else { return 0 };
        match self.pane {
            0 => d.recent.len(),
            1 => d.relations.len(),
            _ => d.colonies.len(),
        }
    }

    pub fn write(&self, w: &mut Writer) {
        w.bool(self.has_camp);
        w.u16(self.evo_permille.min(1000));
        w.u8(self.evo_tier.min(5));
        self.evo_tier_name.write(w);
        for v in self.evo_breakdown {
            w.u16(v.min(1000));
        }
        self.evo_tip.write(w);
        w.u8(self.selected);
        w.u8(self.pane.min(2));
        w.u8(self.factions.len().min(MAX_FACTIONS) as u8);
        for f in self.factions.iter().take(MAX_FACTIONS) {
            w.str(&f.name);
            w.i32(i32::from(f.goodwill));
            w.u8(f.status.min(2));
            w.bool(f.locked);
        }
        match &self.detail {
            Some(d) => {
                w.bool(true);
                w.str(&d.name);
                w.str(&d.banner);
                d.leader_title.write(w);
                w.str(&d.leader);
                d.faction_type.write(w);
                d.tech_tier.write(w);
                w.i32(i32::from(d.goodwill));
                w.u8(d.status.min(2));
                d.status_name.write(w);
                w.bool(d.locked);
                w.u8(d.beliefs.len().min(MAX_BELIEFS) as u8);
                for b in d.beliefs.iter().take(MAX_BELIEFS) {
                    b.write(w);
                }
                w.u8(d.recent.len().min(MAX_RECENT) as u8);
                for r in d.recent.iter().take(MAX_RECENT) {
                    w.u32(r.day);
                    w.i32(i32::from(r.delta));
                    r.why.write(w);
                }
                w.u8(d.relations.len().min(MAX_RELATIONS) as u8);
                for r in d.relations.iter().take(MAX_RELATIONS) {
                    w.str(&r.name);
                    w.u8(r.status.min(2));
                    r.status_name.write(w);
                }
                w.u8(d.colonies.len().min(MAX_COLONIES) as u8);
                for c in d.colonies.iter().take(MAX_COLONIES) {
                    w.str(&c.name);
                    w.u32(c.distance);
                    w.u8(c.dir.min(7));
                    c.state.write(w);
                }
            }
            None => w.bool(false),
        }
    }

    pub fn read(r: &mut Reader) -> Option<FactionsView> {
        let has_camp = r.bool()?;
        let evo_permille = r.u16()?;
        let evo_tier = r.u8()?;
        if evo_permille > 1000 || evo_tier > 5 {
            return None;
        }
        let evo_tier_name = Txt::read(r, 0)?;
        let evo_breakdown = [r.u16()?, r.u16()?, r.u16()?, r.u16()?];
        if evo_breakdown.iter().any(|&v| v > 1000) {
            return None;
        }
        let evo_tip = Txt::read(r, 0)?;
        let selected = r.u8()?;
        let pane = r.u8()?;
        if pane > 2 {
            return None;
        }
        let n = usize::from(r.u8()?);
        if n > MAX_FACTIONS {
            return None;
        }
        let mut factions = Vec::with_capacity(n);
        for _ in 0..n {
            let name = r.str()?;
            let goodwill = i16::try_from(r.i32()?).ok()?;
            let status = r.u8()?;
            let locked = r.bool()?;
            if status > 2 {
                return None;
            }
            factions.push(FactionSummary { name, goodwill, status, locked });
        }
        if !factions.is_empty() && usize::from(selected) >= factions.len() {
            return None;
        }
        let detail = if r.bool()? {
            let name = r.str()?;
            let banner = r.str()?;
            let leader_title = Txt::read(r, 0)?;
            let leader = r.str()?;
            let faction_type = Txt::read(r, 0)?;
            let tech_tier = Txt::read(r, 0)?;
            let goodwill = i16::try_from(r.i32()?).ok()?;
            let status = r.u8()?;
            let status_name = Txt::read(r, 0)?;
            let locked = r.bool()?;
            if status > 2 {
                return None;
            }
            let nb = usize::from(r.u8()?);
            if nb > MAX_BELIEFS {
                return None;
            }
            let beliefs = (0..nb).map(|_| Txt::read(r, 0)).collect::<Option<Vec<_>>>()?;
            let nr = usize::from(r.u8()?);
            if nr > MAX_RECENT {
                return None;
            }
            let mut recent = Vec::with_capacity(nr);
            for _ in 0..nr {
                let day = r.u32()?;
                let delta = i16::try_from(r.i32()?).ok()?;
                let why = Txt::read(r, 0)?;
                recent.push(RecentRow { day, delta, why });
            }
            let nrel = usize::from(r.u8()?);
            if nrel > MAX_RELATIONS {
                return None;
            }
            let mut relations = Vec::with_capacity(nrel);
            for _ in 0..nrel {
                let rname = r.str()?;
                let rstatus = r.u8()?;
                let rstatus_name = Txt::read(r, 0)?;
                if rstatus > 2 {
                    return None;
                }
                relations.push(RelationRow { name: rname, status: rstatus, status_name: rstatus_name });
            }
            let nc = usize::from(r.u8()?);
            if nc > MAX_COLONIES {
                return None;
            }
            let mut colonies = Vec::with_capacity(nc);
            for _ in 0..nc {
                let cname = r.str()?;
                let distance = r.u32()?;
                let dir = r.u8()?;
                let state = Txt::read(r, 0)?;
                if dir > 7 {
                    return None;
                }
                colonies.push(ColonyRow { name: cname, distance, dir, state });
            }
            Some(FactionDetail {
                name,
                banner,
                leader_title,
                leader,
                faction_type,
                tech_tier,
                goodwill,
                status,
                status_name,
                locked,
                beliefs,
                recent,
                relations,
                colonies,
            })
        } else {
            None
        };
        Some(FactionsView {
            has_camp,
            evo_permille,
            evo_tier,
            evo_tier_name,
            evo_breakdown,
            evo_tip,
            selected,
            pane,
            factions,
            detail,
        })
    }
}

pub fn status_code(s: Status) -> u8 {
    match s {
        Status::Hostile => 0,
        Status::Neutral => 1,
        Status::Ally => 2,
    }
}

pub fn dir_key(dir: u8) -> &'static str {
    match dir & 7 {
        0 => "ui.foundry_settlements.dir_n",
        1 => "ui.foundry_settlements.dir_ne",
        2 => "ui.foundry_settlements.dir_e",
        3 => "ui.foundry_settlements.dir_se",
        4 => "ui.foundry_settlements.dir_s",
        5 => "ui.foundry_settlements.dir_sw",
        6 => "ui.foundry_settlements.dir_w",
        _ => "ui.foundry_settlements.dir_nw",
    }
}

/// 8-point compass direction from `from` to `to` (0 = N, 1 = NE, ..., 7 = NW).
pub fn direction_8(from: Pos, to: Pos) -> u8 {
    let dx = f64::from(to[0] - from[0]);
    let dz = f64::from(to[2] - from[2]);
    let angle = dx.atan2(-dz).rem_euclid(std::f64::consts::TAU);
    ((angle / std::f64::consts::FRAC_PI_4).round() as i32).rem_euclid(8) as u8
}

pub fn distance(from: Pos, to: Pos) -> u32 {
    let dx = f64::from(to[0] - from[0]);
    let dz = f64::from(to[2] - from[2]);
    dx.hypot(dz).round().max(0.0) as u32
}

pub fn colony_row(origin: Pos, name: String, at: Pos, state: Txt) -> ColonyRow {
    ColonyRow { name, distance: distance(origin, at), dir: direction_8(origin, at), state }
}

fn evo_unlock_key(tier: u8) -> &'static str {
    match tier {
        0 => "ui.foundry_settlements.evo_unlock_0",
        1 => "ui.foundry_settlements.evo_unlock_1",
        2 => "ui.foundry_settlements.evo_unlock_2",
        3 => "ui.foundry_settlements.evo_unlock_3",
        4 => "ui.foundry_settlements.evo_unlock_4",
        _ => "ui.foundry_settlements.evo_unlock_5",
    }
}

pub fn evo_tip(tier: u8) -> Txt {
    let unlock = Txt::key(evo_unlock_key(tier));
    if tier < 5 {
        let next_tier = tier + 1;
        let next_name = Txt::from(evolution::tier_name(next_tier));
        let next_at = format!("{:.2}", evolution::THRESHOLDS[usize::from(next_tier)]);
        Txt::Key {
            key: "ui.foundry_settlements.evo_tip_next".into(),
            args: vec![unlock, next_name, Txt::lit(next_at)],
        }
    } else {
        Txt::Key { key: "ui.foundry_settlements.evo_tip_max".into(), args: vec![unlock] }
    }
}

fn evo_fields(evo: &Evolution) -> (u16, u8, Txt, [u16; 4], Txt) {
    let factor = evo.factor().clamp(0.0, 1.0);
    let permille = (factor * 1000.0).round().clamp(0.0, 1000.0) as u16;
    let tier = evolution::tier(factor);
    let tier_name = Txt::from(evolution::tier_name(tier));
    let breakdown = evo.breakdown().map(|v| (v.clamp(0.0, 1.0) * 1000.0).round() as u16);
    (permille, tier, tier_name, breakdown, evo_tip(tier))
}

fn relations_for(seed: u64, roster: Option<&Roster>, kind: FactionKind, names: &[(u8, FactionKind, &str)]) -> Vec<RelationRow> {
    names
        .iter()
        .filter(|(_, k, _)| *k != kind)
        .map(|(_, k, name)| {
            let s = roster.and_then(|r| r.shifted(kind.slot(), k.slot())).unwrap_or_else(|| diplomacy::relation(seed, kind, *k));
            RelationRow { name: (*name).to_owned(), status: status_code(s), status_name: Txt::from(s.title()) }
        })
        .collect()
}

fn beliefs_txt(beliefs: &[Precept]) -> Vec<Txt> {
    beliefs.iter().take(MAX_BELIEFS).map(|b| Txt::from(b.title())).collect()
}

/// Builds the factions window for a camp.
pub fn view(camp: &Camp, live: &Live, faction: u8, pane: u8, t: &mut Targets) -> (Txt, FactionsView) {
    let seed = live.roster.as_ref().map_or_else(|| camp.seed(), |r| r.seed);
    let fallback;
    let book = if camp.factions.list.is_empty() {
        fallback = crate::core::factions::FactionBook::new(seed);
        &fallback
    } else {
        &camp.factions
    };
    let (evo_permille, evo_tier, evo_tier_name, evo_breakdown, evo_tip) = evo_fields(&live.evolution);
    let mut summaries = Vec::with_capacity(book.list.len());
    let mut name_table: Vec<(u8, FactionKind, &str)> = Vec::with_capacity(book.list.len());
    let pane = pane.min(2);
    for f in &book.list {
        t.rows.push(Click::Open(Screen::Factions { faction: f.id, pane }));
        summaries.push(FactionSummary {
            name: f.name.clone(),
            goodwill: f.goodwill.round().clamp(-100.0, 100.0) as i16,
            status: status_code(f.status),
            locked: f.locked(),
        });
        name_table.push((f.id, f.kind, f.name.as_str()));
    }
    let sel_idx = book.list.iter().position(|f| f.id == faction).unwrap_or(0);
    let detail = book.list.get(sel_idx).map(|f| {
        let recent = f
            .recent
            .iter()
            .rev()
            .take(MAX_RECENT)
            .map(|c| RecentRow { day: c.day + 1, delta: c.delta.round().clamp(-1000.0, 1000.0) as i16, why: Txt::from(c.why.title()) })
            .collect();
        FactionDetail {
            name: f.name.clone(),
            banner: f.kind.banner().to_owned(),
            leader_title: Txt::from(f.kind.leader_title()),
            leader: f.leader.clone(),
            faction_type: Txt::from(f.kind.faction_type().title()),
            tech_tier: Txt::from(evolution::tier_name(f.kind.tech_tier(evo_tier))),
            goodwill: f.goodwill.round().clamp(-100.0, 100.0) as i16,
            status: status_code(f.status),
            status_name: Txt::from(f.status.title()),
            locked: f.locked(),
            beliefs: beliefs_txt(&f.beliefs),
            recent,
            relations: relations_for(seed, live.roster.as_ref(), f.kind, &name_table),
            colonies: Vec::new(),
        }
    });
    let title = Txt::from(line!("ui.foundry_settlements.factions_title", "Factions"));
    let fv = FactionsView {
        has_camp: true,
        evo_permille,
        evo_tier,
        evo_tier_name,
        evo_breakdown,
        evo_tip,
        selected: sel_idx as u8,
        pane,
        factions: summaries,
        detail,
    };
    (title, fv)
}

/// Builds the factions window for a player without a colony (roster and evolution, no goodwill).
pub fn view_campless(roster: &Roster, evo: &Evolution, faction: u8, pane: u8, scroll: u16) -> (View, Targets) {
    let (evo_permille, evo_tier, evo_tier_name, evo_breakdown, evo_tip) = evo_fields(evo);
    let pane = pane.min(2);
    let mut t = Targets {
        screen: Screen::Factions { faction, pane },
        citizens: Vec::new(),
        prisoners: Vec::new(),
        guests: Vec::new(),
        players: Vec::new(),
        rank: Rank::Neutral.id() as u8,
        rows: Vec::new(),
        ext: super::lane_c::Ext { hidden_tabs: u32::MAX, ..Default::default() },
    };
    let mut summaries = Vec::with_capacity(roster.rows.len());
    let mut name_table: Vec<(u8, FactionKind, &str)> = Vec::with_capacity(roster.rows.len());
    for row in &roster.rows {
        let Some(kind) = FactionKind::from_id(row.id) else { continue };
        t.rows.push(Click::Open(Screen::Factions { faction: row.id, pane }));
        summaries.push(FactionSummary {
            name: row.name.clone(),
            goodwill: 0,
            status: status_code(Status::Neutral),
            locked: kind.locked(),
        });
        name_table.push((row.id, kind, row.name.as_str()));
    }
    let sel_idx = roster.rows.iter().position(|r| r.id == faction).unwrap_or(0);
    let detail = roster.rows.get(sel_idx).and_then(|row| {
        let kind = FactionKind::from_id(row.id)?;
        Some(FactionDetail {
            name: row.name.clone(),
            banner: kind.banner().to_owned(),
            leader_title: Txt::from(kind.leader_title()),
            leader: row.leader.clone(),
            faction_type: Txt::from(kind.faction_type().title()),
            tech_tier: Txt::from(evolution::tier_name(kind.tech_tier(evo_tier))),
            goodwill: 0,
            status: status_code(Status::Neutral),
            status_name: Txt::from(Status::Neutral.title()),
            locked: kind.locked(),
            beliefs: beliefs_txt(&row.beliefs),
            recent: Vec::new(),
            relations: relations_for(roster.seed, Some(roster), kind, &name_table),
            colonies: Vec::new(),
        })
    });
    let title = Txt::from(line!("ui.foundry_settlements.factions_title", "Factions"));
    let fv = FactionsView {
        has_camp: false,
        evo_permille,
        evo_tier,
        evo_tier_name,
        evo_breakdown,
        evo_tip,
        selected: sel_idx as u8,
        pane: pane.min(2),
        factions: summaries,
        detail,
    };
    (View { title, scroll, manage: false, edit_perms: false, hidden_tabs: 0, extra_tabs: Vec::new(), body: Body::Factions(fv) }, t)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::factions::Why;
    use crate::core::screens::Click;
    use crate::core::ui::build;
    use crate::core::ui::compose::{Cmd, Env, compose, size};
    use crate::core::ui::ids::{Act, Id};
    use crate::core::ui::view::Kind;
    use std::cell::RefCell;

    fn measure(s: &str) -> f32 {
        s.chars().count() as f32 * 6.0
    }

    fn lang(name: &str) -> serde_json::Value {
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        serde_json::from_str(&std::fs::read_to_string(root.join(format!("assets/foundry_settlements/lang/{name}.json"))).unwrap()).unwrap()
    }

    fn english() -> impl Fn(&str) -> Option<String> {
        let map = lang("en_us");
        move |k| map.get(k).and_then(|v| v.as_str()).map(str::to_owned)
    }

    fn sample_camp() -> (Camp, Live) {
        let mut camp = Camp::new(1, "Ironhold", [0, 64, 0]);
        camp.factions.ensure(42, 50);
        camp.factions.change_goodwill(0, 14.0, Why::Release, 12 * 24_000);
        camp.factions.change_goodwill(0, 8.0, Why::Gift, 14 * 24_000);
        let mut live = Live::default();
        live.evolution = Evolution { time: 0.25, colony: 0.15, industry: 0.15, fighting: 0.04 };
        live.roster = Some(Roster::new(42));
        (camp, live)
    }

    #[test]
    fn factions_view_round_trips_on_the_wire() {
        let (camp, live) = sample_camp();
        for pane in 0..=2 {
            let (mut v, _) = build::view(&camp, Screen::Factions { faction: 0, pane }, camp.owner, &live, 0).unwrap();
            if let Body::Factions(ref mut f) = v.body {
                if let Some(ref mut d) = f.detail {
                    d.colonies.push(colony_row([0, 64, 0], "Millbrook".into(), [876, 64, -876], Txt::key("ui.foundry_settlements.colony_inhabited")));
                }
            }
            let bytes = v.encode();
            assert_eq!(View::decode(&bytes), Some(v));
        }
        let (campless, _) = view_campless(&Roster::new(42), &live.evolution, 3, 1, 0);
        assert_eq!(View::decode(&campless.encode()), Some(campless));
    }

    #[test]
    fn bad_factions_wire_bytes_are_refused() {
        let (camp, live) = sample_camp();
        let (v, _) = build::view(&camp, Screen::Factions { faction: 0, pane: 0 }, camp.owner, &live, 0).unwrap();
        let bytes = v.encode();
        for cut in 0..bytes.len() {
            assert!(View::decode(&bytes[..cut]).is_none(), "truncated at {cut}");
        }
    }

    #[test]
    fn compose_layout_stays_inside_the_paper_for_all_panes_and_campless() {
        let (camp, live) = sample_camp();
        let tr = english();
        let paper_size = size(Kind::Sheet);
        let mut views = Vec::new();
        for (faction, pane) in [(0, 0), (0, 1), (0, 2), (3, 0)] {
            let (mut v, _) = build::view(&camp, Screen::Factions { faction, pane }, camp.owner, &live, 0).unwrap();
            if let Body::Factions(ref mut f) = v.body {
                if let Some(ref mut d) = f.detail {
                    for i in 0..12 {
                        d.colonies.push(colony_row([0, 64, 0], format!("Colony {i}"), [100 * (i as i32 + 1), 64, -50 * (i as i32)], Txt::key("ui.foundry_settlements.colony_inhabited")));
                    }
                }
            }
            views.push(v);
        }
        views.push(view_campless(&Roster::new(42), &live.evolution, 0, 1, 0).0);
        for v in &views {
            for scroll in [0, 3, 99] {
                let frame = compose(v, scroll, &Env { measure: &measure, tr: &tr, pointer: [60.0, 44.0], pressed: None });
                assert_eq!(frame.size, paper_size);
                assert!(frame.cmds.iter().any(|c| matches!(c, Cmd::Sprite { tex, .. } if tex == "builder_paper_wide2")));
                for c in &frame.cmds {
                    let r = match c {
                        Cmd::Sprite { dst, .. } => *dst,
                        Cmd::Fill { rect, .. } => *rect,
                        Cmd::Text { at, text, .. } => [at[0], at[1], measure(text), 8.0],
                        Cmd::Item { at, size, .. } => [at[0], at[1], *size, *size],
                        Cmd::Tooltip(_) | Cmd::Slanted { .. } => continue,
                    };
                    assert!(
                        r[0] >= -0.01 && r[1] >= -0.01 && r[0] + r[2] <= paper_size[0] + 0.01 && r[1] + r[3] <= paper_size[1] + 0.01,
                        "{c:?} outside {paper_size:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn locked_faction_and_evolution_bar_have_tooltips() {
        let (camp, live) = sample_camp();
        let tr = english();
        // Faction 3 is Pirates (locked permanent enemy).
        let (v, _) = build::view(&camp, Screen::Factions { faction: 3, pane: 0 }, camp.owner, &live, 0).unwrap();
        let evo_frame = compose(&v, 0, &Env { measure: &measure, tr: &tr, pointer: [60.0, 44.0], pressed: None });
        assert!(evo_frame.cmds.iter().any(|c| matches!(c, Cmd::Tooltip(lines) if !lines.is_empty())));
        let gift_frame = compose(&v, 0, &Env { measure: &measure, tr: &tr, pointer: [240.0, 224.0], pressed: None });
        let hit = gift_frame.hit_at([240.0, 224.0]).unwrap();
        assert!(!hit.enabled);
        assert!(hit.tip.as_deref().is_some_and(|t| t.contains("Never changes")), "tip was {:?}", hit.tip);
    }

    #[test]
    fn forged_factions_ids_are_refused() {
        let (camp, live) = sample_camp();
        let (_, t) = build::view(&camp, Screen::Factions { faction: 2, pane: 1 }, camp.owner, &live, 0).unwrap();
        assert_eq!(build::resolve(&t, Id::new(Act::FactionSelect, 0)), Some(Click::Open(Screen::Factions { faction: 0, pane: 1 })));
        assert_eq!(build::resolve(&t, Id::new(Act::FactionSelect, 12)), None);
        assert_eq!(build::resolve(&t, Id::new(Act::FactionPane, 2)), Some(Click::Open(Screen::Factions { faction: 2, pane: 2 })));
        assert_eq!(build::resolve(&t, Id::new(Act::FactionPane, 3)), None);
        assert_eq!(build::resolve(&t, Id::new(Act::FactionGift, 0)), Some(Click::FactionGift { faction: 2 }));
        assert_eq!(build::resolve(&t, Id::new(Act::FactionGift, 1)), None);
        assert_eq!(build::resolve(&t, Id::new(Act::Back, 0)), Some(Click::Open(Screen::Camp)));
        assert_eq!(build::resolve(&t, Id::new(Act::Close, 0)), Some(Click::Close));
        assert_eq!(build::resolve(&t, Id::new(Act::PrisonerOps, 0)), None);
        assert_eq!(build::resolve(&t, Id::new(Act::Link, 0)), None);
    }

    #[test]
    fn compass_directions_and_distance_match_minecraft_axes() {
        let o = [0, 64, 0];
        assert_eq!(direction_8(o, [0, 64, -100]), 0);
        assert_eq!(direction_8(o, [100, 64, -100]), 1);
        assert_eq!(direction_8(o, [100, 64, 0]), 2);
        assert_eq!(direction_8(o, [100, 64, 100]), 3);
        assert_eq!(direction_8(o, [0, 64, 100]), 4);
        assert_eq!(direction_8(o, [-100, 64, 100]), 5);
        assert_eq!(direction_8(o, [-100, 64, 0]), 6);
        assert_eq!(direction_8(o, [-100, 64, -100]), 7);
        assert_eq!(distance(o, [300, 64, 400]), 500);
    }

    #[test]
    fn every_factions_window_key_exists_in_en_and_de() {
        let (camp, live) = sample_camp();
        let asked = RefCell::new(Vec::<String>::new());
        let tr = |k: &str| {
            asked.borrow_mut().push(k.to_owned());
            None
        };
        for tier in 0..=5 {
            let mut ks = Vec::new();
            evo_tip(tier).keys(&mut ks);
            asked.borrow_mut().extend(ks);
        }
        for d in 0..8 {
            asked.borrow_mut().push(dir_key(d).to_owned());
        }
        for key in ["ui.foundry_settlements.colony_inhabited", "ui.foundry_settlements.colony_ruined", "ui.foundry_settlements.link_factions", "message.foundry_settlements.gift_no_emeralds"] {
            asked.borrow_mut().push(key.to_owned());
        }
        let mut views = Vec::new();
        for (faction, pane) in [(0, 0), (0, 1), (0, 2), (3, 0)] {
            views.push(build::view(&camp, Screen::Factions { faction, pane }, camp.owner, &live, 0).unwrap().0);
        }
        views.push(view_campless(&Roster::new(42), &live.evolution, 0, 0, 0).0);
        for v in &views {
            let _ = compose(v, 0, &Env { measure: &measure, tr: &tr, pointer: [50.0, 63.0], pressed: None });
            let _ = compose(v, 0, &Env { measure: &measure, tr: &tr, pointer: [320.0, 220.0], pressed: None });
        }
        let (en, de) = (lang("en_us"), lang("de_de"));
        let mut keys = asked.into_inner();
        keys.sort();
        keys.dedup();
        assert!(keys.len() >= 25, "only {} keys checked", keys.len());
        for k in &keys {
            let e = en.get(k).and_then(|v| v.as_str()).unwrap_or_else(|| panic!("{k} missing from en_us"));
            let d = de.get(k).and_then(|v| v.as_str()).unwrap_or_else(|| panic!("{k} missing from de_de"));
            assert!(!e.is_empty() && !d.is_empty(), "{k}");
            assert_eq!(e.matches("%s").count(), d.matches("%s").count(), "{k} arg count mismatch");
        }
    }
}
