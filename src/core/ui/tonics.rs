//! DRUGS3 (#901): the tonic policies of the settlement, and a colonist's doses and policy on the Health tab.

use super::paper::{Row, RowButton, Rows, Tone};
use super::registry::SectionDef;
use super::sheet::{NO_TAB, Sheet};
use super::view::{Body, Txt};
use crate::core::camp::Colonist;
use crate::core::screens::{Click, Screen};
use crate::core::timing::MC_HOUR;
use crate::core::tonic_policy::{Field, Policy, Rule, TonicClick};
use crate::core::tonics::{Class, Tonic};
use crate::line;

fn sheet<'a>(rows: Rows<'a>, title: Txt, back: Screen) -> Sheet<'a> {
    let sub = Txt::lit(rows.camp.name.clone());
    Sheet { rows, title, sub, tab: NO_TAB, row_h: 20, back, body: Body::Bench }
}

fn title() -> Txt {
    Txt::from(line!("tonic.foundry_settlements.policies", "Tonic policies"))
}

fn on_off(on: bool) -> Txt {
    Txt::from(if on { line!("bill.foundry_settlements.on", "On") } else { line!("bill.foundry_settlements.off", "Off") })
}

fn hours(until: u64, now: u64) -> u64 {
    until.saturating_sub(now).div_ceil(MC_HOUR)
}

pub(super) fn page(mut b: Rows<'_>) -> Sheet<'_> {
    let camp = b.camp;
    let book = &camp.tonic_policies;
    for p in &book.list {
        let note = if p.id == book.default { line!("tonic.foundry_settlements.is_default", "Everyone without a policy of their own") } else { line!("tonic.foundry_settlements.not_default", "Chosen per colonist") };
        let followers = camp.colonists.iter().filter(|c| c.prisoner.is_none() && camp.tonic_policy_of(c).id == p.id).count();
        let edit = RowButton { label: Txt::from(line!("bill.foundry_settlements.details", "Details")), tip: None, right: false, enabled: true, marked: p.id == book.default };
        let row = Row::Goods { icon: Tonic::HearthAle.item().to_owned(), title: Txt::from(p.line()), sub: Txt::from(note), value: Txt::lit(followers.to_string()), tone: Tone::Muted, buttons: vec![edit], tip: None };
        b.act(row, Click::Open(Screen::TonicPolicy(p.id)));
    }
    b.button(None, Txt::from(line!("tonic.foundry_settlements.add_policy", "Add a policy")), None, Click::Tonic(TonicClick::Add), book.list.len() < crate::core::tonic_policy::MAX_POLICIES, false);
    if let Some(ready) = camp.casks.iter().map(|c| c.ready).min() {
        let count: u32 = camp.casks.iter().map(|c| c.count).sum();
        let left = hours(ready, camp.rt.last_tick.unwrap_or(0));
        b.push(Row::text(Txt::from(line!("tonic.foundry_settlements.fermenting", "Mash in the barrels: %s; the next lot is ale in %s hours", count, left)), Tone::Muted));
    }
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
    let is_default = book.default == id;
    b.button(Some(Txt::from(line!("tonic.foundry_settlements.make_default", "Policy of everyone else"))), on_off(is_default), None, Click::Tonic(TonicClick::Default { policy: id }), !is_default, is_default);
    for kind in Tonic::ALL {
        let rule = policy.rule(kind);
        let open = RowButton { label: Txt::from(line!("bill.foundry_settlements.details", "Details")), tip: None, right: false, enabled: true, marked: false };
        let row = Row::Goods { icon: kind.item().to_owned(), title: Txt::from(kind.line()), sub: summary(rule), value: Txt::lit(""), tone: Tone::Muted, buttons: vec![open], tip: Some(Txt::from(kind.desc_line())) };
        b.act(row, Click::Open(Screen::TonicRule(id, kind)));
    }
    if policy.preset.is_some() {
        b.button(None, Txt::from(line!("tonic.foundry_settlements.reset", "Reset")), None, Click::Tonic(TonicClick::Reset { policy: id }), true, false);
    } else {
        b.button(None, Txt::from(line!("tonic.foundry_settlements.delete", "Delete the policy")), None, Click::Tonic(TonicClick::Delete { policy: id }), true, false);
    }
    let title = Txt::from(policy.line());
    Some(sheet(b, title, Screen::Tonics))
}

pub(super) fn rule_page(mut b: Rows<'_>, id: u32, kind: Tonic) -> Option<Sheet<'_>> {
    let policy = b.camp.tonic_policies.get(id)?;
    let rule = policy.rule(kind);
    b.push(Row::Header(Txt::from(kind.line())));
    b.push(Row::Hint { text: Txt::from(line!("tonic.foundry_settlements.what_it_does", "What it does")), tip: Txt::from(kind.desc_line()) });
    for field in Field::ALL.into_iter().filter(|f| f.fits(kind)) {
        let click = Click::Tonic(TonicClick::Rule { policy: id, kind, field });
        let limit = |v: u8| Txt::from(if v >= 100 { line!("tonic.foundry_settlements.always", "Always") } else { line!("tonic.foundry_settlements.below", "Below %s%%", v) });
        let (label, value) = match field {
            Field::Dependence => {
                b.button(Some(Txt::from(line!("tonic.foundry_settlements.field_dependence", "When dependent"))), on_off(rule.dependence), None, click, !kind.permanent(), rule.dependence);
                continue;
            }
            Field::Recreation => {
                b.button(Some(Txt::from(line!("tonic.foundry_settlements.field_recreation", "For recreation"))), on_off(rule.recreation), None, click, true, rule.recreation);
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
        let enabled = b.allowed(&click);
        let button = |label: &str, right| RowButton { label: Txt::lit(label), tip: None, right, enabled, marked: false };
        let row = Row::Goods { icon: kind.item().to_owned(), title: Txt::from(label), sub: Txt::lit(""), value, tone: Tone::Ink, buttons: vec![button("+", false), button("-", true)], tip: None };
        b.act(row, click);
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
    let policy = camp.tonic_policy_of(c).line();
    b.button(Some(Txt::from(line!("tonic.foundry_settlements.policy", "Tonic policy"))), Txt::from(policy), Some(hint), Click::Tonic(TonicClick::Policy { id: c.id }), true, c.tonics.policy.is_some());
    for d in c.tonics.doses.iter().filter(|d| now < d.until) {
        let text = line!("tonic.foundry_settlements.active", "%s (%s hours left)", d.kind.line(), hours(d.until, now));
        b.push(Row::Hint { text: Txt::from(text), tip: Txt::from(d.kind.desc_line()) });
    }
    if c.tonics.stupor(now) > 0.0 {
        b.push(Row::text(Txt::from(line!("tonic.foundry_settlements.overdose", "Overdose")), Tone::Bad));
    }
    for h in &c.tonics.habits {
        if h.withdrawn(now) {
            b.push(Row::text(Txt::from(line!("tonic.foundry_settlements.withdrawal", "Withdrawal: %s", h.kind.line())), Tone::Bad));
        } else if h.dependent {
            b.push(Row::text(Txt::from(line!("tonic.foundry_settlements.dependent", "Dependent on %s", h.kind.line())), Tone::Bad));
        } else if h.tolerance >= 0.05 {
            b.push(Row::text(Txt::from(line!("tonic.foundry_settlements.tolerance", "Used to %s: %s%%", h.kind.line(), (h.tolerance * 100.0).round() as u32)), Tone::Muted));
        }
    }
    for kind in camp.rt.tonic_stock.iter().copied().filter(|k| c.takes_tonic(*k, now)) {
        let ordered = c.tonics.ordered == Some(kind);
        b.button(Some(Txt::from(kind.line())), Txt::from(line!("tonic.foundry_settlements.take_now", "Take now")), Some(Txt::from(kind.desc_line())), Click::Tonic(TonicClick::Take { id: c.id, kind }), !ordered, ordered);
    }
}

pub const ORDERS: SectionDef = SectionDef {
    tab: super::sheet::ORDERS.id,
    order: 896,
    header: None,
    visible: |_| true,
    build: |b, _| b.button(None, title(), None, Click::Open(Screen::Tonics), true, false),
};
