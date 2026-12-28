//! The trade window: a two-sided paper trade sheet showing colony stock on the left, trader stock
//! on the right, negotiator-adjusted prices with category sell multipliers, per-row quantity
//! controls, silver total with trader purse cap (excess becomes a gift), Accept/Reset, prisoners,
//! tamed animals, slaver captives, and hirelings.

use std::collections::BTreeMap;

use super::paper::{Opt, Pill, Row, Rows, Tile, Tone};
use super::sheet::{NO_TAB, Sheet, tab_of};
use super::view::{Body, Txt};
use crate::core::events::{self, Role};
use crate::core::mobs::piglins::{SADDLED_STRIDER, STRIDER_ICON};
use crate::core::mobs::seller::{Held, SellerData, plain_count};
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

/// The balance of the deal with the buttons that close it.
fn deal(b: &mut Rows, title: Txt, total: Txt, tone: Tone, accept: Opt, reset: Opt) {
    b.entry("minecraft:gold_nugget", title, total, tone, None, vec![reset, accept]);
}

/// An enchanted book by the name of what is in it.
fn book_title(id: &str, enchantment: &str, level: u32) -> Txt {
    let (space, path) = enchantment.split_once(':').unwrap_or(("minecraft", enchantment));
    let kind = Txt::Key { key: format!("enchantment.{space}.{path}"), args: Vec::new() };
    Txt::Template { en: "%s (%s %s)".into(), args: vec![Txt::item(id), kind, lit(roman(level))] }
}

fn card(icon: &str, label: Txt, value: impl Into<String>) -> Tile {
    Tile::new(icon, label, lit(value))
}

/// A colony animal for sale: its species, after its own name if it has one.
fn animal_label(name: &str, kind: &str) -> Txt {
    if name.is_empty() { Txt::entity(kind) } else { crate::core::animals::ui_tab::named_kind(name, kind) }
}

/// A mob seller's side of the trade window: the player's count left, the seller's stock right.
pub(super) fn seller_page<'a>(mut b: Rows<'a>, data: &SellerData, cart: &BTreeMap<String, i32>, slots: &[Option<Held>]) -> Sheet<'a> {
    let money = Txt::item(&data.currency);
    let mob = crate::core::Arg::entity(&data.kind);
    let carried = plain_count(slots, &data.currency);
    b.tiles(2, vec![
        (card(&data.currency, Txt::key("ui.foundry_settlements.seller_you"), carried.to_string()).tip(money), Click::Nothing),
        (card(&data.currency, Txt::key("ui.foundry_settlements.seller_trader"), data.purse.to_string()), Click::Nothing),
    ]);
    let empty = cart.values().all(|&q| q == 0);
    let quote = data.quote(cart);
    let (total, tone) = match quote {
        Ok((charge, pay)) if charge > pay => (format!("-{}", charge - pay), if carried >= charge - pay { Tone::Ink } else { Tone::Bad }),
        Ok((charge, pay)) => (format!("+{}", pay - charge), if data.purse >= pay - charge { Tone::Good } else { Tone::Bad }),
        Err(_) => ("0".to_owned(), Tone::Muted),
    };
    let nothing = || Txt::from(line!("message.foundry_settlements.trade_empty", "Nothing selected to trade."));
    let why = quote.err().map(|r| Txt::from(r.line()));
    let accept = Opt::new(Txt::key("ui.foundry_settlements.trade_accept"), Click::Seller(Act::Accept)).ok_or(why.is_none(), why.unwrap_or_else(nothing));
    let reset = Opt::new(Txt::key("ui.foundry_settlements.trade_reset"), Click::Seller(Act::Reset)).ok_or(!empty, nothing());
    deal(&mut b, Txt::from(line!("ui.foundry_settlements.seller_balance", "Balance")), lit(total), tone, accept, reset);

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
            (item.clone(), Txt::item(&item))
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
    let trading = camp.airship_reachable() && camp.trade.caravan.as_ref().is_some_and(|c| !c.departing);
    let can_trade = trading && b.allowed(&Click::Trade(Act::Accept));
    let gone = || Txt::from(line!("message.foundry_settlements.no_caravan", "No trader is here."));
    let treasury = card(SILVER, Txt::key("ui.foundry_settlements.trade_treasury"), silver.to_string()).tip(Txt::from(line!("screen.foundry_settlements.trade_treasury_lore", "Silver in the stockpile pays for trade")));
    let sub: Txt = match &camp.trade.caravan {
        Some(car) => {
            let percent = |share: f64| format!("{}%", (share * 100.0).round() as u32);
            let talks = Txt::from(line!("ui.foundry_settlements.trade_talks", "%s talks for you (level %s)", talker.clone(), terms.level));
            b.tiles(4, vec![
                (treasury, Click::Nothing),
                (card("minecraft:gold_nugget", Txt::key("ui.foundry_settlements.trade_trader_silver"), car.purse.to_string()).tip(Txt::from(car.title())), Click::Nothing),
                (card("minecraft:emerald", Txt::key("ui.foundry_settlements.trade_sell_at"), percent(SELL_MULT * terms.mult())).tip(talks.clone()), Click::Nothing),
                (card("minecraft:paper", Txt::key("ui.foundry_settlements.trade_buy_at"), percent(BUY_MULT / terms.mult())).tip(talks), Click::Nothing),
            ]);
            let mut notes = Vec::new();
            if let Some(i) = camp.inspired_trader() {
                notes.push(Pill::new(Txt::from(line!("ui.foundry_settlements.trade_inspired", "%s is inspired: the next deal gets better prices", camp.colonists[i].name.clone())), Tone::Good));
            }
            if car.departing {
                notes.push(Pill::new(Txt::key("ui.foundry_settlements.trade_leaving"), Tone::Bad));
            }
            if let Some(why) = camp.sky_refusal() {
                notes.push(Pill::new(Txt::from(&why), Tone::Bad));
            } else if car.airborne() {
                notes.push(Pill::new(Txt::key("ui.foundry_settlements.trade_sky"), Tone::Muted));
            }
            b.pills(notes);

            let summary = camp.trade_cart_summary();
            let empty_cart = camp.rt.trade.cart.is_empty();
            let (total_txt, total_tone) = if empty_cart {
                (lit("0"), Tone::Muted)
            } else if summary.colony_pays > 0 {
                let tone = if summary.can_afford { Tone::Ink } else { Tone::Bad };
                (Txt::signed(&format!("-{}", summary.colony_pays)), tone)
            } else if summary.gift_excess > 0 {
                (Txt::from(line!("ui.foundry_settlements.trade_total_gift", "%s (%s as a gift)", crate::core::line::signed(&format!("+{}", summary.trader_pays)), summary.gift_excess)), Tone::Good)
            } else {
                (Txt::signed(&format!("+{}", summary.trader_pays)), Tone::Good)
            };
            let nothing = || Txt::from(line!("message.foundry_settlements.trade_empty", "Nothing selected to trade."));
            let why = if !trading {
                Some(gone())
            } else if empty_cart {
                Some(nothing())
            } else if !summary.can_afford {
                Some(Txt::from(line!("message.foundry_settlements.cant_afford", "The stockpile does not hold %s silver.", summary.colony_pays)))
            } else if !summary.has_cells {
                Some(Txt::from(line!("message.foundry_settlements.no_cell", "No free prison cell for a captive.")))
            } else {
                None
            };
            let accept = Opt::new(Txt::key("ui.foundry_settlements.trade_accept"), Click::Trade(Act::Accept)).ok_or(why.is_none(), why.unwrap_or_else(nothing));
            let reset = Opt::new(Txt::key("ui.foundry_settlements.trade_reset"), Click::Trade(Act::Reset)).ok_or(trading && !empty_cart, if trading { nothing() } else { gone() });
            deal(&mut b, Txt::key("ui.foundry_settlements.trade_total"), total_txt, total_tone, accept, reset);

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

            let mut standing = Vec::new();
            b.push(Row::Header(Txt::key("ui.foundry_settlements.trade_columns")));
            for (item, col, trd) in &accepted_items {
                let qty = camp.rt.trade.cart.item_qty(item);
                let (icon, name) = match parse_book_move(item) {
                    Some((id, ench, lvl)) => (id.to_owned(), book_title(id, ench, lvl)),
                    None => (item.clone(), Txt::item(item)),
                };
                let title = name.clone();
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
                standing.push((item.clone(), name, buy, sell));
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

            // Standing orders: what every caravan may bring or take without asking.
            if !standing.is_empty() {
                b.push(Row::Header(Txt::key("ui.foundry_settlements.trade_standing")));
                b.push(Row::text(Txt::key("ui.foundry_settlements.trade_standing_hint"), Tone::Muted));
            }
            for (item, name, buy, sell) in standing {
                let tip = Txt::from(line!("ui.foundry_settlements.trade_limit_tip", "Left click raises the limit; right click lowers or disables it. Buying above the sell limit pauses automatic trade."));
                let limit = |label: &str, n: String, buy: bool| {
                    let label = Txt::Key { key: format!("ui.foundry_settlements.{label}"), args: vec![lit(n)] };
                    Opt::new(label, Click::Trade(Act::AdjustLimit { item: item.clone(), buy })).tip(tip.clone()).ok_or(trading, gone())
                };
                b.entry(&item, name, lit(""), Tone::Muted, None, vec![limit("trade_buy_to", buy, true), limit("trade_sell_to", sell, false)]);
            }

            // Unaccepted colony items/prisoners/animals greyed out at the bottom.
            if !rejected_items.is_empty() || !rejected_prisoners.is_empty() || !rejected_animals.is_empty() {
                b.push(Row::Header(Txt::key("ui.foundry_settlements.trade_not_accepted")));
                for (item, col) in rejected_items {
                    let tip = Some(item_tip(&item, terms, &talker, false, col, 0));
                    b.push(Row::Trade {
                        icon: item.clone(),
                        title: Txt::item(&item),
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

            Txt::Template { en: "%s - %s".into(), args: vec![lit(car.name.clone()), Txt::from(car.title())] }
        }
        None => {
            b.tiles(2, vec![(treasury, Click::Nothing)]);
            b.empty("minecraft:chest_minecart", "screen.foundry_settlements.trade_nobody", "screen.foundry_settlements.trade_nobody_lore");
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
        let mut hire = Opt::new(Txt::key("ui.foundry_settlements.trade_hire_short"), Click::Trade(Act::Hire(g.uuid)));
        hire.tip = tip;
        b.entry("minecraft:name_tag", title, sub, Tone::Muted, None, vec![hire]);
    }
    if pages > 1 {
        // A press on the first or last page's dead end stands for nothing.
        let turn = |label: &str, to: usize, ok: bool| {
            let click = if ok { Click::Trade(Act::GuestPage(to)) } else { Click::Nothing };
            Opt { ok, ..Opt::new(Txt::key(&format!("ui.foundry_settlements.{label}")), click) }
        };
        b.choice(Txt::Key { key: "ui.foundry_settlements.storage_page".into(), args: vec![Txt::ratio(page + 1, pages)] }, None, vec![
            turn("storage_previous", page.saturating_sub(1), page > 0),
            turn("storage_next", page + 1, page + 1 < pages),
        ]);
    }

    Sheet {
        rows: b,
        title: Txt::from(line!("screen.foundry_settlements.trade_title", "%s - trade", camp.name.clone())),
        sub,
        tab: tab_of(Screen::Trade),
        row_h: 20,
        back: Screen::Camp,
        body: Body::Trade,
    }
}
