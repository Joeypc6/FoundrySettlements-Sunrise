//! The trade window: a two-sided paper trade sheet showing colony stock on the left, trader stock
//! on the right, negotiator-adjusted prices with category sell multipliers, per-row quantity
//! controls, silver total with trader purse cap (excess becomes a gift), Accept/Reset, prisoners,
//! tamed animals, slaver captives, and hirelings.

use std::collections::BTreeMap;

use super::paper::{Row, RowButton, Rows, Tone};
use super::sheet::{NO_TAB, Sheet, goods};
use super::view::{Body, Txt};
use crate::core::events::{self, Role};
use crate::core::mobs::piglins::{SADDLED_STRIDER, STRIDER_ICON};
use crate::core::mobs::seller::{Held, SellerData, plain_count};
use crate::core::modules::item_name;
use crate::core::screens::{Click, Live, Screen};
use crate::core::traders::{
    Act, BUY_MULT, SILVER, FURNITURE_SELL_MULT, SCULPTURE_SELL_MULT, SELL_MULT, WEAPON_SELL_MULT,
    Terms, animal_sell_price, parse_book_move, prisoner_sell_price, sell_kind_mult, social_mult,
    unit_buy_value, unit_sell_value, value,
};
use crate::line;

/// Visitor rows shown per page so converted trading halls never hit the sheet row cap.
pub const GUESTS_PER_PAGE: usize = 20;

fn roman(level: u32) -> &'static str {
    match level {
        1 => "I",
        2 => "II",
        3 => "III",
        4 => "IV",
        5 => "V",
        _ => "I",
    }
}

fn button(label: &str, tip: Option<Txt>, right: bool, enabled: bool) -> RowButton {
    RowButton { label: Txt::key(label), tip, right, enabled, marked: false }
}

fn lit(s: impl Into<String>) -> Txt {
    Txt::lit(s)
}

fn fmt_price(v: f64) -> String {
    if v >= 10.0 || (v - v.round()).abs() < 0.05 {
        format!("{}", v.round() as u32)
    } else {
        format!("{v:.1}")
    }
}

pub fn sell_price_tone(item: &str, terms: impl Into<Terms>) -> Tone {
    let km = sell_kind_mult(item);
    let eff = SELL_MULT * km * terms.into().mult();
    if km < 0.8 {
        Tone::Bad
    } else if eff >= SELL_MULT * 1.05 {
        Tone::Good
    } else {
        Tone::Ink
    }
}

pub fn buy_price_tone(terms: impl Into<Terms>) -> Tone {
    let eff = BUY_MULT / terms.into().mult();
    if eff <= BUY_MULT * 0.92 {
        Tone::Good
    } else if eff >= BUY_MULT * 0.99 {
        Tone::Bad
    } else {
        Tone::Ink
    }
}

fn item_tip(item: &str, terms: Terms, talker: &str, accepted: bool, colony: u32, trader: u32) -> Txt {
    let bonus_pct = ((social_mult(terms.level) - 1.0) * 100.0).round() as u32;
    let mut lines = Vec::new();
    if let Some(base) = value(item) {
        if colony > 0 {
            if accepted {
                if let Some(sv) = unit_sell_value(item, terms) {
                    lines.push(format!("Sell: {} silver each", fmt_price(sv)));
                }
            } else {
                lines.push("Trader will not buy this item".to_owned());
            }
        }
        if trader > 0 {
            if let Some(bv) = unit_buy_value(item, terms) {
                lines.push(format!("Buy: {} silver each", fmt_price(bv)));
            }
        }
        let km = sell_kind_mult(item);
        if (km - WEAPON_SELL_MULT).abs() < 1e-6 {
            lines.push("Weapon sell modifier: x0.2".to_owned());
        } else if (km - FURNITURE_SELL_MULT).abs() < 1e-6 {
            lines.push("Furniture sell modifier: x0.7".to_owned());
        } else if (km - SCULPTURE_SELL_MULT).abs() < 1e-6 {
            lines.push("Sculpture sell modifier: x1.1".to_owned());
        }
        lines.push(format!("Base value: {:.0} silver", f64::from(base)));
    } else {
        lines.push("Trader will not buy this item".to_owned());
    }
    let who = if talker.is_empty() { "Negotiator" } else { talker };
    lines.push(format!("{who} (Lv {}): +{bonus_pct}% social bonus", terms.level));
    lit(lines.join("\n"))
}

/// A row that stands for `click`, its buttons disabled when the viewer's rank may not.
fn offer(b: &mut Rows, icon: &str, title: Txt, sub: Txt, val: Txt, mut buttons: Vec<RowButton>, click: Click) {
    let allowed = click != Click::Nothing && b.allowed(&click);
    for x in &mut buttons {
        if click != Click::Nothing && !allowed {
            x.tip = None;
        }
        x.enabled &= allowed;
    }
    b.act(Row::Goods { icon: icon.to_owned(), title, sub, value: val, tone: Tone::Muted, buttons, tip: None }, click);
}

/// A colony animal for sale: its species, after its own name if it has one.
fn animal_label(name: &str, kind: &str) -> Txt {
    if name.is_empty() { Txt::entity(kind) } else { crate::core::animals::ui_tab::named_kind(name, kind) }
}

/// A mob seller's side of the trade window: the player's count left, the seller's stock right.
pub(super) fn seller_page<'a>(mut b: Rows<'a>, data: &SellerData, cart: &BTreeMap<String, i32>, slots: &[Option<Held>]) -> Sheet<'a> {
    let money = item_name(&data.currency);
    let mob = crate::core::Arg::entity(&data.kind);
    let carried = plain_count(slots, &data.currency);
    b.push(goods(&data.currency, Txt::from(line!("ui.foundry_settlements.seller_money", "You carry %s: %s", money.clone(), carried)), Txt::from(line!("ui.foundry_settlements.seller_purse", "The trader carries %s", data.purse)), lit("")));

    let empty = cart.values().all(|&q| q == 0);
    let quote = data.quote(cart);
    let (total, tone) = match quote {
        Ok((charge, pay)) if charge > pay => (format!("-{}", charge - pay), if carried >= charge - pay { Tone::Ink } else { Tone::Bad }),
        Ok((charge, pay)) => (format!("+{}", pay - charge), if data.purse >= pay - charge { Tone::Good } else { Tone::Bad }),
        Err(_) => ("0".to_owned(), Tone::Muted),
    };
    b.push(Row::Pair { left: Txt::from(line!("ui.foundry_settlements.seller_balance", "Balance")), right: lit(total), tone });
    let why = quote.err().map(|r| Txt::from(r.line()));
    b.button(None, Txt::key("ui.foundry_settlements.trade_accept"), why, Click::Seller(Act::Accept), quote.is_ok(), false);
    let reset_tip = (empty && b.allowed(&Click::Seller(Act::Reset))).then(|| Txt::from(line!("message.foundry_settlements.trade_empty", "Nothing selected to trade.")));
    b.button(None, Txt::key("ui.foundry_settlements.trade_reset"), reset_tip, Click::Seller(Act::Reset), !empty, false);

    b.push(Row::Header(Txt::from(line!("ui.foundry_settlements.seller_columns", "Item \u{b7} You \u{b7} Price \u{b7} Trade \u{b7} Trader"))));
    for item in data.goods() {
        let buys = data.buys_item(&item);
        let have = if buys { plain_count(slots, &item) } else { 0 };
        let stock = data.stock_count(&item);
        let qty = cart.get(&item).copied().unwrap_or(0);
        let prices = data.unit_prices(&item);
        let price = prices.map_or_else(
            || "-".to_owned(),
            |(charge, pay)| {
                if qty > 0 || (have == 0 && stock > 0) || !buys {
                    fmt_price(charge)
                } else if qty < 0 || stock == 0 {
                    fmt_price(pay)
                } else {
                    format!("{}/{}", fmt_price(pay), fmt_price(charge))
                }
            },
        );
        let (icon, title) = if item == SADDLED_STRIDER {
            (STRIDER_ICON.to_owned(), Txt::key("ui.foundry_settlements.saddled_strider"))
        } else {
            (item.clone(), lit(item_name(&item)))
        };
        b.act(
            Row::Trade {
                icon,
                title,
                colony: have,
                trader: stock,
                price: lit(price),
                price_tone: Tone::Ink,
                qty,
                accepted: true,
                enabled: true,
                tip: None,
            },
            Click::Seller(Act::AdjustItem { item, delta: 0 }),
        );
    }

    Sheet {
        rows: b,
        title: Txt::from(line!("screen.foundry_settlements.trade_title", "%s - trade", mob)),
        sub: lit(""),
        tab: NO_TAB,
        row_h: 20,
        back: Screen::Camp,
        body: Body::Trade,
    }
}

pub(super) fn page<'a>(mut b: Rows<'a>, live: &Live) -> Sheet<'a> {
    let camp = b.camp;
    let terms = camp.trade_terms();
    let talker = camp.talker().map_or(String::new(), |t| t.0.to_owned());
    // A ship takes only the silver its beacons list.
    let elsewhere = if camp.airship_overhead() { 0 } else { live.stock.get(SILVER).copied().unwrap_or(0) };
    let silver = camp.rt.trade.stock.get(SILVER).copied().unwrap_or(elsewhere);
    b.push(goods(
        SILVER,
        Txt::from(line!("screen.foundry_settlements.trade_treasury", "Treasury: %s silver", silver)),
        Txt::from(line!("screen.foundry_settlements.trade_treasury_lore", "Silver in the stockpile pays for trade")),
        lit(""),
    ));
    let trading = camp.airship_reachable() && camp.trade.caravan.as_ref().is_some_and(|c| !c.departing);
    let can_trade = trading && b.allowed(&Click::Trade(Act::Accept));
    let gone = || Some(Txt::from(line!("message.foundry_settlements.no_caravan", "No trader is here.")));
    let sub: Txt = match &camp.trade.caravan {
        Some(car) => {
            let purse = Txt::from(line!("screen.foundry_settlements.trade_purse", "Carries %s silver", car.purse));
            let kind = Txt::Template { en: "%s - %s".into(), args: vec![Txt::from(car.title()), purse] };
            b.push(goods("minecraft:villager_spawn_egg", lit(car.name.clone()), kind, lit("")));
            b.push(Row::text(Txt::from(line!("ui.foundry_settlements.trade_talks", "%s talks for you (level %s)", talker.clone(), terms.level)), Tone::Muted));
            let sell_pct = format!("{}%", (SELL_MULT * terms.mult() * 100.0).round() as u32);
            let buy_pct = format!("{}%", (BUY_MULT / terms.mult() * 100.0).round() as u32);
            b.push(Row::text(Txt::from(line!("ui.foundry_settlements.trade_rates", "You sell at %s of the value and buy at %s", sell_pct, buy_pct)), Tone::Muted));
            if let Some(i) = camp.inspired_trader() {
                b.push(Row::text(Txt::from(line!("ui.foundry_settlements.trade_inspired", "%s is inspired: the next deal gets better prices", camp.colonists[i].name.clone())), Tone::Good));
            }
            if car.departing {
                b.push(Row::text(Txt::key("ui.foundry_settlements.trade_leaving"), Tone::Bad));
            }
            if let Some(why) = camp.sky_refusal() {
                b.push(Row::text(Txt::from(&why), Tone::Bad));
            } else if car.airborne() {
                b.push(Row::text(Txt::key("ui.foundry_settlements.trade_sky"), Tone::Muted));
            }

            let summary = camp.trade_cart_summary();
            let empty_cart = camp.rt.trade.cart.is_empty();
            let (total_txt, total_tone) = if empty_cart {
                (lit("0"), Tone::Muted)
            } else if summary.colony_pays > 0 {
                let tone = if summary.can_afford { Tone::Ink } else { Tone::Bad };
                (Txt::signed(&format!("-{}", summary.colony_pays)), tone)
            } else if summary.gift_excess > 0 {
                (lit(format!("+{} ({} gift)", summary.trader_pays, summary.gift_excess)), Tone::Good)
            } else {
                (Txt::signed(&format!("+{}", summary.trader_pays)), Tone::Good)
            };
            b.push(Row::Pair { left: Txt::key("ui.foundry_settlements.trade_total"), right: total_txt, tone: total_tone });

            let accept_ok = trading && !empty_cart && summary.can_afford && summary.has_cells;
            let accept_tip = if !trading {
                gone()
            } else if empty_cart {
                Some(Txt::from(line!("message.foundry_settlements.trade_empty", "Nothing selected to trade.")))
            } else if !summary.can_afford {
                Some(Txt::from(line!("message.foundry_settlements.cant_afford", "The stockpile does not hold %s silver.", summary.colony_pays)))
            } else if !summary.has_cells {
                Some(Txt::from(line!("message.foundry_settlements.no_cell", "No free prison cell for a captive.")))
            } else {
                None
            };
            b.button(None, Txt::key("ui.foundry_settlements.trade_accept"), accept_tip, Click::Trade(Act::Accept), accept_ok, false);
            let reset_tip = if !trading {
                gone()
            } else {
                (empty_cart && b.allowed(&Click::Trade(Act::Reset))).then(|| Txt::from(line!("message.foundry_settlements.trade_empty", "Nothing selected to trade.")))
            };
            b.button(None, Txt::key("ui.foundry_settlements.trade_reset"), reset_tip, Click::Trade(Act::Reset), !empty_cart && trading, false);

            // Merge colony stock and caravan offers into one two-sided list.
            let mut merged: BTreeMap<String, (u32, u32)> = BTreeMap::new();
            if car.airborne() || !camp.rt.trade.stock.is_empty() {
                for (item, &n) in &camp.rt.trade.stock {
                    if item != SILVER && n > 0 {
                        merged.entry(item.clone()).or_default().0 += n;
                    }
                }
            } else {
                for e in &live.stock_entries {
                    if e.item != SILVER && e.count > 0 {
                        merged.entry(e.item.clone()).or_default().0 += e.count;
                    }
                }
            }
            for o in &car.offers {
                let cnt = o.lot.saturating_mul(o.left);
                if cnt > 0 {
                    merged.entry(o.item.clone()).or_default().1 += cnt;
                }
            }

            let mut accepted_items: Vec<(String, u32, u32)> = Vec::new();
            let mut rejected_items: Vec<(String, u32)> = Vec::new();
            for (item, (col, trd)) in merged {
                if trd > 0 || car.kind.accepts_item(&item) {
                    accepted_items.push((item, col, trd));
                } else if col > 0 {
                    rejected_items.push((item, col));
                }
            }

            b.push(Row::Header(Txt::key("ui.foundry_settlements.trade_columns")));
            for (item, col, trd) in &accepted_items {
                let qty = camp.rt.trade.cart.item_qty(item);
                let (icon, name) = match parse_book_move(item) {
                    Some((id, ench, lvl)) => (id.to_owned(), format!("{} ({} {})", item_name(id), crate::core::short(ench).replace('_', " "), roman(lvl))),
                    None => (item.clone(), item_name(item)),
                };
                let title = lit(name.clone());
                let (price_str, price_tone) = if qty > 0 || (*col == 0 && *trd > 0) {
                    (unit_buy_value(item, terms).map_or_else(|| "-".to_owned(), fmt_price), buy_price_tone(terms))
                } else if qty < 0 || (*col > 0 && *trd == 0) {
                    (unit_sell_value(item, terms).map_or_else(|| "-".to_owned(), fmt_price), sell_price_tone(item, terms))
                } else {
                    let s = unit_sell_value(item, terms).map_or_else(|| "-".to_owned(), fmt_price);
                    let bv = unit_buy_value(item, terms).map_or_else(|| "-".to_owned(), fmt_price);
                    (format!("{s}/{bv}"), sell_price_tone(item, terms))
                };
                let tip = Some(item_tip(item, terms, &talker, true, *col, *trd));
                b.act(
                    Row::Trade {
                        icon,
                        title,
                        colony: *col,
                        trader: *trd,
                        price: lit(price_str),
                        price_tone,
                        qty,
                        accepted: true,
                        enabled: can_trade,
                        tip,
                    },
                    Click::Trade(Act::AdjustItem { item: item.clone(), delta: 0 }),
                );
                let limit = camp.trade.limits.get(item);
                let buy = limit.and_then(|l| l.buy_to).map_or_else(|| "-".to_owned(), |n| n.to_string());
                let sell = limit.and_then(|l| l.sell_to).map_or_else(|| "-".to_owned(), |n| n.to_string());
                let tip = Some(Txt::from(line!("ui.foundry_settlements.trade_limit_tip", "Left click raises the limit; right click lowers or disables it. Buying above the sell limit pauses automatic trade.")));
                b.button(None, Txt::from(line!("ui.foundry_settlements.trade_buy_limit", "Buy %s up to %s", name.clone(), buy)), tip.clone(), Click::Trade(Act::AdjustLimit { item: item.clone(), buy: true }), can_trade, false);
                b.button(None, Txt::from(line!("ui.foundry_settlements.trade_sell_limit", "Sell %s above %s", name, sell)), tip, Click::Trade(Act::AdjustLimit { item: item.clone(), buy: false }), can_trade, false);
            }

            // Slaver captives (buyable on trader side).
            if !car.captives.is_empty() {
                b.push(Row::Header(Txt::key("ui.foundry_settlements.trade_captives")));
                for (i, c) in car.captives.iter().enumerate() {
                    let qty = if camp.rt.trade.cart.buy_captives.contains(&i) { 1 } else { 0 };
                    let tip = Some(Txt::from(line!(
                        "screen.foundry_settlements.trade_captive_lore",
                        "A %s captive: %s silver, goes to a free cell",
                        c.kind.title(),
                        c.price
                    )));
                    b.act(
                        Row::Trade {
                            icon: "minecraft:iron_bars".to_owned(),
                            title: lit(c.name.clone()),
                            colony: 0,
                            trader: 1,
                            price: lit(c.price.to_string()),
                            price_tone: Tone::Ink,
                            qty,
                            accepted: true,
                            enabled: can_trade,
                            tip,
                        },
                        Click::Trade(Act::ToggleCaptive(i)),
                    );
                }
            }

            // Colony prisoners (sellable to slavers, greyed out for others).
            let prisoners: Vec<_> = camp.colonists.iter().filter(|c| !camp.pvp.holds(c.id)).filter_map(|c| c.prisoner.as_ref().map(|p| (c.id, c.name.clone(), p.kind))).collect();
            let mut rejected_prisoners = Vec::new();
            if !prisoners.is_empty() {
                if car.accepts_prisoners() {
                    b.push(Row::Header(Txt::key("ui.foundry_settlements.trade_prisoners")));
                    for (pid, name, pkind) in prisoners {
                        let price = prisoner_sell_price(pkind, terms);
                        let qty = if camp.rt.trade.cart.sell_prisoners.contains(&pid) { -1 } else { 0 };
                        let tip = Some(lit(format!("Prisoner: sell for {price} silver\nSelling a prisoner causes a colony mood penalty")));
                        b.act(
                            Row::Trade {
                                icon: "minecraft:iron_bars".to_owned(),
                                title: lit(name),
                                colony: 1,
                                trader: 0,
                                price: lit(price.to_string()),
                                price_tone: Tone::Ink,
                                qty,
                                accepted: true,
                                enabled: can_trade,
                                tip,
                            },
                            Click::Trade(Act::TogglePrisoner(pid)),
                        );
                    }
                } else {
                    rejected_prisoners = prisoners;
                }
            }

            // Colony tamed animals (sellable from anywhere in the colony).
            let animals: Vec<_> = camp.herd.iter().filter(|a| a.data.corpse.is_none() && !camp.animal_on_caravan(a.uuid)).collect();
            let mut rejected_animals = Vec::new();
            if !animals.is_empty() {
                if car.accepts_animals() {
                    b.push(Row::Header(Txt::key("ui.foundry_settlements.trade_animals")));
                    for a in animals {
                        let price = animal_sell_price(&a.kind, terms);
                        let qty = if camp.rt.trade.cart.sell_animals.contains(&a.uuid) { -1 } else { 0 };
                        let label = animal_label(&a.name, &a.kind);
                        let tip = Some(lit(format!("Tamed animal: sell for {price} silver")));
                        b.act(
                            Row::Trade {
                                icon: "minecraft:lead".to_owned(),
                                title: label,
                                colony: 1,
                                trader: 0,
                                price: lit(price.to_string()),
                                price_tone: Tone::Ink,
                                qty,
                                accepted: true,
                                enabled: can_trade,
                                tip,
                            },
                            Click::Trade(Act::ToggleAnimal(a.uuid)),
                        );
                    }
                } else {
                    rejected_animals = animals;
                }
            }

            // Unaccepted colony items/prisoners/animals greyed out at the bottom.
            if !rejected_items.is_empty() || !rejected_prisoners.is_empty() || !rejected_animals.is_empty() {
                b.push(Row::Header(Txt::key("ui.foundry_settlements.trade_not_accepted")));
                for (item, col) in rejected_items {
                    let tip = Some(item_tip(&item, terms, &talker, false, col, 0));
                    b.push(Row::Trade {
                        icon: item.clone(),
                        title: lit(item_name(&item)),
                        colony: col,
                        trader: 0,
                        price: lit("-"),
                        price_tone: Tone::Off,
                        qty: 0,
                        accepted: false,
                        enabled: false,
                        tip,
                    });
                }
                for (_, name, _) in rejected_prisoners {
                    b.push(Row::Trade {
                        icon: "minecraft:iron_bars".to_owned(),
                        title: lit(name),
                        colony: 1,
                        trader: 0,
                        price: lit("-"),
                        price_tone: Tone::Off,
                        qty: 0,
                        accepted: false,
                        enabled: false,
                        tip: Some(Txt::key("ui.foundry_settlements.trade_not_accepted")),
                    });
                }
                for a in rejected_animals {
                    let label = animal_label(&a.name, &a.kind);
                    b.push(Row::Trade {
                        icon: "minecraft:lead".to_owned(),
                        title: label,
                        colony: 1,
                        trader: 0,
                        price: lit("-"),
                        price_tone: Tone::Off,
                        qty: 0,
                        accepted: false,
                        enabled: false,
                        tip: Some(Txt::key("ui.foundry_settlements.trade_not_accepted")),
                    });
                }
            }

            Txt::Template { en: "%s - %s".into(), args: vec![lit(car.name.clone()), Txt::from(car.kind.title())] }
        }
        None => {
            b.push(Row::text(Txt::from(line!("screen.foundry_settlements.trade_nobody_lore", "Caravans come about five times a year")), Tone::Muted));
            Txt::from(line!("screen.foundry_settlements.trade_nobody", "No trader is here"))
        }
    };

    let hirelings: Vec<_> = camp.trade.guests.iter().filter(|g| g.role.hire_fee().is_some()).collect();
    if !hirelings.is_empty() {
        b.push(Row::Header(Txt::key("ui.foundry_settlements.trade_workers")));
    }
    let pages = hirelings.len().div_ceil(GUESTS_PER_PAGE).max(1);
    let page = camp.rt.trade.guest_page.min(pages - 1);
    let start = page * GUESTS_PER_PAGE;
    let end = (start + GUESTS_PER_PAGE).min(hirelings.len());
    for g in &hirelings[start..end] {
        let (title, sub) = match &g.role {
            Role::Hireable { skill, level, fee, .. } => {
                let free = events::stay_done(g, camp.rt.trade.last.unwrap_or(0));
                let cost = if free { line!("screen.foundry_settlements.trade_hire_free", "Free: stayed long enough") } else { line!("screen.foundry_settlements.trade_hire_fee", "Fee: %s silver", *fee) };
                let lore = line!("screen.foundry_settlements.trade_hire_lore", "Level %s %s", *level, skill.title_line());
                (lit(g.name.clone()), Txt::Template { en: "%s - %s".into(), args: vec![Txt::from(lore), Txt::from(cost)] })
            }
            Role::Settler { skill, level } => {
                let title = Txt::from(line!("gui.foundry_settlements.trade.settler", "Settler: %s %s", g.name.clone(), skill.title_line()));
                let lore = line!("screen.foundry_settlements.trade_hire_lore", "Level %s %s", *level, skill.title_line());
                let cost = line!("screen.foundry_settlements.trade_hire_fee", "Fee: %s silver", 0u32);
                (title, Txt::Template { en: "%s - %s".into(), args: vec![Txt::from(lore), Txt::from(cost)] })
            }
            Role::Cured => {
                let title = Txt::from(line!("gui.foundry_settlements.trade.cured", "Cured: %s", g.name.clone()));
                let cost = Txt::from(line!("screen.foundry_settlements.trade_hire_fee", "Fee: %s silver", 0u32));
                (title, cost)
            }
            _ => continue,
        };
        let tip = g.role.offers().and_then(|(skill, _)| super::person::newcomer_tip(g.uuid, skill));
        offer(
            &mut b,
            "minecraft:name_tag",
            title,
            sub,
            lit(""),
            vec![button("ui.foundry_settlements.trade_hire_short", tip, false, true)],
            Click::Trade(Act::Hire(g.uuid)),
        );
    }
    if pages > 1 {
        let prev = page.saturating_sub(1);
        let next = (page + 1).min(pages - 1);
        b.act(
            Row::Button { lead: Some(lit(format!("{}/{}", page + 1, pages))), label: lit("<"), tip: None, enabled: page > 0, marked: false },
            if page > 0 { Click::Trade(Act::GuestPage(prev)) } else { Click::Nothing },
        );
        b.act(
            Row::Button { lead: None, label: lit(">"), tip: None, enabled: page + 1 < pages, marked: false },
            if page + 1 < pages { Click::Trade(Act::GuestPage(next)) } else { Click::Nothing },
        );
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
