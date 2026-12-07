//! The trade window: the treasury, the caravan and what it sells, its captives, the visitors looking
//! for work and what the colony can sell. Buy, Hire and Sell are rows of the server's list; "All" (or
//! a right click on Sell) sells the whole of an item.

use super::paper::{Row, RowButton, Rows, Tone};
use super::sheet::{NO_TAB, Sheet, goods};
use super::view::{Body, Txt};
use crate::core::events::{self, Role};
use crate::core::modules::item_name;
use crate::core::screens::{Click, Screen};
use crate::core::traders::{Act, BUY_MULT, EMERALD, SELL_MULT, buy_price, sell_lot, sell_price, social_mult, value};
use crate::line;

fn button(label: &str, tip: Option<Txt>, right: bool, enabled: bool) -> RowButton {
    RowButton { label: Txt::key(label), tip, right, enabled, marked: false }
}

fn lit(s: impl Into<String>) -> Txt {
    Txt::lit(s)
}

/// A row that stands for `click`, its buttons disabled when the viewer's rank may not.
fn offer(b: &mut Rows, icon: &str, title: Txt, sub: Txt, val: Txt, mut buttons: Vec<RowButton>, click: Click) {
    let allowed = click != Click::Nothing && b.allowed(&click);
    for x in &mut buttons {
        // A rank that may not trade is told so by the window, not what the press would have done.
        if click != Click::Nothing && !allowed {
            x.tip = None;
        }
        x.enabled &= allowed;
    }
    b.act(Row::Goods { icon: icon.to_owned(), title, sub, value: val, tone: Tone::Muted, buttons }, click);
}

pub(super) fn page(mut b: Rows) -> Sheet {
    let camp = b.camp;
    let level = camp.social_level();
    let emeralds = camp.rt.trade.stock.get(EMERALD).copied().unwrap_or(0);
    b.push(goods(
        EMERALD,
        Txt::from(line!("screen.foundry_settlements.trade_treasury", "Treasury: %s emeralds", emeralds)),
        Txt::from(line!("screen.foundry_settlements.trade_treasury_lore", "Emeralds in the stockpile pay for trade")),
        lit(""),
    ));
    // A caravan that is packing up deals no more.
    let trading = camp.trade.caravan.as_ref().is_some_and(|c| !c.departing);
    let gone = || Some(Txt::from(line!("message.foundry_settlements.no_caravan", "No trader is here.")));
    let sub: Txt = match &camp.trade.caravan {
        Some(car) => {
            // The purse stands on the second line: the value column is too narrow for the sentence.
            let purse = Txt::from(line!("screen.foundry_settlements.trade_purse", "Carries %s emeralds", car.purse));
            let kind = Txt::Template { en: "%s - %s".into(), args: vec![Txt::from(car.kind.title()), purse] };
            b.push(goods("minecraft:villager_spawn_egg", lit(car.name.clone()), kind, lit("")));
            let talker = camp.talker().map_or(String::new(), |t| t.0.to_owned());
            b.push(Row::text(Txt::from(line!("ui.foundry_settlements.trade_talks", "%s talks for you (level %s)", talker, level)), Tone::Muted));
            let sell = format!("{}%", (SELL_MULT * social_mult(level) * 100.0).round() as u32);
            let buy = format!("{}%", (BUY_MULT / social_mult(level) * 100.0).round() as u32);
            b.push(Row::text(Txt::from(line!("ui.foundry_settlements.trade_rates", "You sell at %s of the value and buy at %s", sell, buy)), Tone::Muted));
            if car.departing {
                b.push(Row::text(Txt::key("ui.foundry_settlements.trade_leaving"), Tone::Bad));
            }
            b.push(Row::Header(Txt::key("ui.foundry_settlements.trade_for_sale")));
            for (i, o) in car.offers.iter().enumerate() {
                let price = buy_price(&o.item, o.lot, level).unwrap_or(0);
                let tip = if o.left == 0 {
                    Some(Txt::from(line!("message.foundry_settlements.sold_out", "Sold out.")))
                } else if !trading {
                    gone()
                } else {
                    None
                };
                offer(
                    &mut b,
                    &o.item,
                    lit(item_name(&o.item)),
                    Txt::from(line!("screen.foundry_settlements.trade_buy_lore", "Buy %s for %s emeralds", o.lot, price)),
                    Txt::from(line!("screen.foundry_settlements.trade_left", "%s lots left", o.left)),
                    vec![button("ui.foundry_settlements.trade_buy", tip, false, trading && o.left > 0)],
                    if o.left == 0 { Click::Nothing } else { Click::Trade(Act::Buy(i)) },
                );
            }
            if !car.captives.is_empty() {
                b.push(Row::Header(Txt::key("ui.foundry_settlements.trade_captives")));
                for (i, c) in car.captives.iter().enumerate() {
                    offer(
                        &mut b,
                        "minecraft:iron_bars",
                        lit(c.name.clone()),
                        Txt::from(line!("screen.foundry_settlements.trade_captive_lore", "A %s captive: %s emeralds, goes to a free cell", c.kind.title(), c.price)),
                        lit(""),
                        vec![button("ui.foundry_settlements.trade_buy", if trading { None } else { gone() }, false, trading)],
                        Click::Trade(Act::Captive(i)),
                    );
                }
            }
            Txt::Template { en: "%s - %s".into(), args: vec![lit(car.name.clone()), Txt::from(car.kind.title())] }
        }
        None => {
            b.push(Row::text(Txt::from(line!("screen.foundry_settlements.trade_nobody_lore", "Caravans come about five times a year")), Tone::Muted));
            Txt::from(line!("screen.foundry_settlements.trade_nobody", "No trader is here"))
        }
    };
    let hirelings: Vec<_> = camp.trade.guests.iter().filter(|g| matches!(g.role, Role::Hireable { .. })).collect();
    if !hirelings.is_empty() {
        b.push(Row::Header(Txt::key("ui.foundry_settlements.trade_workers")));
    }
    for g in hirelings {
        let Role::Hireable { skill, level, fee, .. } = &g.role else { continue };
        let free = events::stay_done(g, camp.rt.trade.last.unwrap_or(0));
        let cost = if free { line!("screen.foundry_settlements.trade_hire_free", "Free: stayed long enough") } else { line!("screen.foundry_settlements.trade_hire_fee", "Fee: %s emeralds", *fee) };
        let lore = line!("screen.foundry_settlements.trade_hire_lore", "Level %s %s", *level, skill.title_line());
        offer(
            &mut b,
            "minecraft:name_tag",
            lit(g.name.clone()),
            Txt::Template { en: "%s - %s".into(), args: vec![Txt::from(lore), Txt::from(cost)] },
            lit(""),
            vec![button("ui.foundry_settlements.trade_hire_short", None, false, true)],
            Click::Trade(Act::Hire(g.uuid)),
        );
    }
    b.push(Row::Header(Txt::key("ui.foundry_settlements.trade_sell_header")));
    let mut items: Vec<(&String, u32)> = camp.rt.trade.stock.iter().filter(|(k, n)| k.as_str() != EMERALD && **n > 0 && value(k).is_some()).map(|(k, n)| (k, *n)).collect();
    items.sort_by_key(|(k, n)| std::cmp::Reverse(u64::from(value(k).unwrap_or(0)) * u64::from(*n)));
    for (item, have) in &items {
        let (have, lot) = (*have, (*have).min(sell_lot(item)));
        let price = sell_price(item, have, level).unwrap_or(0);
        let all = Txt::from(line!("screen.foundry_settlements.trade_sell_all", "Right-click: sell all %s for %s", have, price));
        let all_tip = Txt::from(line!("ui.foundry_settlements.trade_sell_all_tip", "Sell all %s for %s emeralds", have, price));
        offer(
            &mut b,
            item,
            lit(item_name(item)),
            Txt::from(line!("screen.foundry_settlements.trade_sell_lore", "Sell %s for %s emeralds", lot, sell_price(item, lot, level).unwrap_or(0))),
            lit(format!("x{have}")),
            vec![
                button("ui.foundry_settlements.trade_sell", if trading { Some(all) } else { gone() }, false, trading),
                button("ui.foundry_settlements.trade_all", if trading { Some(all_tip) } else { gone() }, true, trading),
            ],
            Click::Trade(Act::Sell((*item).clone())),
        );
    }
    if items.is_empty() {
        b.push(Row::text(Txt::key("ui.foundry_settlements.trade_nothing_to_sell"), Tone::Muted));
    }
    Sheet {
        rows: b,
        title: Txt::from(line!("screen.foundry_settlements.trade_title", "%s - trade", camp.name.clone())),
        sub,
        tab: NO_TAB,
        row_h: 20,
        back: Screen::Camp,
        body: Body::Trade,
    }
}
