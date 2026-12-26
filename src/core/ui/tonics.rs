//! DRUGS3 (#901): the tonic policies of the settlement, and a colonist's doses and policy on the Health tab.

use super::paper::{Opt, Pill, Row, Rows, Tile, Tone};
use super::registry::SectionDef;
use super::sheet::{Sheet, tab_of};
use super::view::{Body, Txt};
use crate::core::camp::Colonist;
use crate::core::screens::{Click, Screen};
use crate::core::timing::MC_HOUR;
use crate::core::tonic_policy::{Field, MAX_POLICIES, Policy, Rule, TonicClick};
use crate::core::tonics::{Class, HEARTH_MASH, Tonic};
use crate::line;

fn sheet<'a>(rows: Rows<'a>, title: Txt, back: Screen) -> Sheet<'a> {
    let sub = Txt::lit(rows.camp.name.clone());
    Sheet { rows, title, sub, tab: tab_of(Screen::Tonics), row_h: 20, back, body: Body::Bench }
}

fn title() -> Txt {
    Txt::from(line!("tonic.foundry_settlements.policies", "Tonic policies"))
}

fn hours(until: u64, now: u64) -> u64 {
    until.saturating_sub(now).div_ceil(MC_HOUR)
}

fn details(to: Screen) -> Opt {
    Opt::new(Txt::from(line!("bill.foundry_settlements.details", "Details")), Click::Open(to))
}

/// Marked on the policy of everyone without one of their own; pressed, it makes this one that.
fn default_option(id: u32, is_default: bool) -> Opt {
    let everyone = Txt::from(line!("tonic.foundry_settlements.is_default", "Everyone without a policy of their own"));
    Opt::new(Txt::key("ui.foundry_settlements.tonic_default"), Click::Tonic(TonicClick::Default { policy: id })).tip(everyone.clone()).marked(is_default).ok_or(!is_default, everyone)
}

pub(super) fn page(mut b: Rows<'_>) -> Sheet<'_> {
    let camp = b.camp;
    let book = &camp.tonic_policies;
    if let Some(ready) = camp.casks.iter().map(|c| c.ready).min() {
        let count: u32 = camp.casks.iter().map(|c| c.count).sum();
        let left = hours(ready, camp.rt.last_tick.unwrap_or(0));
        let tip = Txt::from(line!("tonic.foundry_settlements.fermenting", "Mash in the barrels: %s; the next lot is ale in %s hours", count, left));
        let next = Txt::Key { key: "ui.foundry_settlements.tonic_next_in".into(), args: vec![Txt::lit(left.to_string())] };
        b.tiles(2, vec![
            (Tile::new(HEARTH_MASH, Txt::key("ui.foundry_settlements.tonic_mash"), Txt::lit(count.to_string())).tip(tip.clone()), Click::Nothing),
            (Tile::new(Tonic::HearthAle.item(), Txt::key("ui.foundry_settlements.tonic_next"), next).tip(tip), Click::Nothing),
        ]);
    }
    b.push(Row::Header(title()));
    for p in &book.list {
        let followers = camp.colonists.iter().filter(|c| c.prisoner.is_none() && camp.tonic_policy_of(c).id == p.id).count();
        let sub = Txt::Key { key: "ui.foundry_settlements.tonic_followers".into(), args: vec![Txt::lit(followers.to_string())] };
        b.entry(Tonic::HearthAle.item(), Txt::from(p.line()), sub, Tone::Muted, None, vec![default_option(p.id, p.id == book.default), details(Screen::TonicPolicy(p.id))]);
    }
    let full = Txt::Key { key: "ui.foundry_settlements.tonic_policies_full".into(), args: vec![Txt::lit(MAX_POLICIES.to_string())] };
    let add = Opt::new(Txt::from(line!("tonic.foundry_settlements.add_policy", "Add a policy")), Click::Tonic(TonicClick::Add)).ok_or(book.list.len() < MAX_POLICIES, full);
    b.choice(Txt::lit(""), None, vec![add]);
    sheet(b, title(), Screen::Orders)
}

fn summary(rule: Rule) -> Txt {
    Txt::from(if rule.every > 0 {
        line!("tonic.foundry_settlements.rule_scheduled", "Every %s day(s)", rule.every)
    } else if rule.recreation {
        line!("tonic.foundry_settlements.rule_recreation", "For recreation")
    } else if rule.dependence {
        line!("tonic.foundry_settlements.rule_dependence", "Only when dependent")
    } else {
        line!("tonic.foundry_settlements.rule_never", "Never")
    })
}

pub(super) fn policy_page(mut b: Rows<'_>, id: u32) -> Option<Sheet<'_>> {
    let book = &b.camp.tonic_policies;
    let policy: &Policy = book.get(id)?;
    let last = if policy.preset.is_some() {
        Opt::new(Txt::from(line!("tonic.foundry_settlements.reset", "Reset")), Click::Tonic(TonicClick::Reset { policy: id }))
    } else {
        Opt::new(Txt::from(line!("tonic.foundry_settlements.delete", "Delete the policy")), Click::Tonic(TonicClick::Delete { policy: id }))
    };
    b.choice(Txt::lit(""), None, vec![default_option(id, book.default == id), last]);
    b.push(Row::Header(Txt::key("ui.foundry_settlements.tab_tonics")));
    for kind in Tonic::ALL {
        let rule = policy.rule(kind);
        let tone = if rule == Rule::default() { Tone::Off } else { Tone::Muted };
        b.entry(kind.item(), Txt::from(kind.line()), summary(rule), tone, Some(Txt::from(kind.desc_line())), vec![details(Screen::TonicRule(id, kind))]);
    }
    let title = Txt::from(policy.line());
    Some(sheet(b, title, Screen::Tonics))
}

pub(super) fn rule_page(mut b: Rows<'_>, id: u32, kind: Tonic) -> Option<Sheet<'_>> {
    let policy = b.camp.tonic_policies.get(id)?;
    let rule = policy.rule(kind);
    b.entry(kind.item(), Txt::from(kind.line()), summary(rule), Tone::Muted, Some(Txt::from(kind.desc_line())), Vec::new());
    b.push(Row::Header(Txt::key("ui.foundry_settlements.tonic_when")));
    for field in Field::ALL.into_iter().filter(|f| f.fits(kind)) {
        let click = Click::Tonic(TonicClick::Rule { policy: id, kind, field });
        let limit = |v: u8| Txt::from(if v >= 100 { line!("tonic.foundry_settlements.always", "Always") } else { line!("tonic.foundry_settlements.below", "Below %s%%", v) });
        let (label, value) = match field {
            Field::Dependence => {
                let switch = Opt::switch(rule.dependence, click).ok_or(!kind.permanent(), Txt::key("ui.foundry_settlements.tonic_always_given"));
                b.choice(Txt::from(line!("tonic.foundry_settlements.field_dependence", "When dependent")), None, vec![switch]);
                continue;
            }
            Field::Recreation => {
                b.choice(Txt::from(line!("tonic.foundry_settlements.field_recreation", "For recreation")), None, vec![Opt::switch(rule.recreation, click)]);
                continue;
            }
            Field::Every => {
                let value = if rule.every == 0 { line!("bill.foundry_settlements.off", "Off") } else { line!("tonic.foundry_settlements.rule_scheduled", "Every %s day(s)", rule.every) };
                (line!("tonic.foundry_settlements.field_every", "On a schedule"), Txt::from(value))
            }
            Field::MoodBelow => (line!("tonic.foundry_settlements.field_mood", "Schedule: mood"), limit(rule.mood_below)),
            Field::RestBelow => (line!("tonic.foundry_settlements.field_rest", "Schedule: rest"), limit(rule.rest_below)),
            Field::Carry => (line!("tonic.foundry_settlements.field_carry", "Keep in the pack"), Txt::lit(rule.carry.to_string())),
        };
        let step = |label: &str| Opt::new(Txt::lit(label), click.clone());
        b.entry("", Txt::from(label), value, Tone::Muted, None, vec![step("-").right(), step("+")]);
    }
    if kind.class() != Class::Medical {
        b.push(Row::text(Txt::from(line!("tonic.foundry_settlements.no_children", "Never given to children")), Tone::Muted));
    }
    let title = Txt::from(policy.line());
    Some(sheet(b, title, Screen::TonicPolicy(id)))
}

/// The colonist's policy, what is in its blood and what it can be told to take.
pub(super) fn colonist_rows(b: &mut Rows, c: &Colonist) {
    if c.prisoner.is_some() {
        return;
    }
    let camp = b.camp;
    let now = camp.rt.last_tick.unwrap_or(0);
    let hint = Txt::from(line!("screen.foundry_settlements.click_hint", "Left click: next, right click: back"));
    let own = c.tonics.policy.is_some();
    let source = if own { "ui.foundry_settlements.medicine_rule_own" } else { "ui.foundry_settlements.medicine_rule_default" };
    let step = Opt::new(Txt::from(camp.tonic_policy_of(c).line()), Click::Tonic(TonicClick::Policy { id: c.id })).tip(hint).marked(own);
    b.entry(Tonic::HearthAle.item(), Txt::from(line!("tonic.foundry_settlements.policy", "Tonic policy")), Txt::key(source), Tone::Muted, None, vec![step]);
    let mut pills: Vec<Pill> = Vec::new();
    for d in c.tonics.doses.iter().filter(|d| now < d.until) {
        let text = line!("tonic.foundry_settlements.active", "%s (%s hours left)", d.kind.line(), hours(d.until, now));
        pills.push(Pill::new(Txt::from(text), Tone::Good).tip(Txt::from(d.kind.desc_line())));
    }
    if c.tonics.stupor(now) > 0.0 {
        pills.push(Pill::new(Txt::from(line!("tonic.foundry_settlements.overdose", "Overdose")), Tone::Bad));
    }
    for h in &c.tonics.habits {
        let (text, tone) = if h.withdrawn(now) {
            (line!("tonic.foundry_settlements.withdrawal", "Withdrawal: %s", h.kind.line()), Tone::Bad)
        } else if h.dependent {
            (line!("tonic.foundry_settlements.dependent", "Dependent on %s", h.kind.line()), Tone::Bad)
        } else if h.tolerance >= 0.05 {
            (line!("tonic.foundry_settlements.tolerance", "Used to %s: %s%%", h.kind.line(), (h.tolerance * 100.0).round() as u32), Tone::Muted)
        } else {
            continue;
        };
        pills.push(Pill::new(Txt::from(text), tone));
    }
    b.pills(pills);
    let take = camp.rt.tonic_stock.iter().copied().filter(|k| c.takes_tonic(*k, now)).map(|kind| {
        let ordered = c.tonics.ordered == Some(kind);
        Opt::new(Txt::from(kind.line()), Click::Tonic(TonicClick::Take { id: c.id, kind })).tip(Txt::from(kind.desc_line())).marked(ordered).ok_or(!ordered, Txt::key("ui.foundry_settlements.tonic_ordered"))
    });
    let take: Vec<Opt> = take.collect();
    if !take.is_empty() {
        b.choice(Txt::from(line!("tonic.foundry_settlements.take_now", "Take now")), None, take);
    }
}

pub const ORDERS: SectionDef = SectionDef {
    tab: super::sheet::ORDERS.id,
    order: 896,
    header: None,
    visible: |_| true,
    build: |b, _| {
        let open = Opt::new(Txt::key("ui.foundry_settlements.sheet_open"), Click::Open(Screen::Tonics));
        b.entry(Tonic::HearthAle.item(), title(), Txt::key("ui.foundry_settlements.tonic_policies_sub"), Tone::Muted, None, vec![open]);
    },
};
