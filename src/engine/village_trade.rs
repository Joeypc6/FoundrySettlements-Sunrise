//! Villager and wandering trader offers as colonists see and use them.

use crate::core::Pos;
use crate::core::village_trade::{Deal, Merchant};
use mod_api::*;
use std::ops::ControlFlow;

/// Blocks above and below the colony searched for merchants.
const HEIGHT: f64 = 32.0;

fn named(host: &dyn Host, stack: &ItemStack) -> Option<String> {
    super::state::logical_item_id(host, &ItemResource::of(stack))
}

fn deal_of(host: &dyn Host, index: u32, offer: &MerchantOffer) -> Option<Deal> {
    let cost_b = match &offer.cost_b {
        Some(cost) => Some((named(host, &cost.stack)?, cost.stack.count())),
        None => None,
    };
    Some(Deal {
        index,
        cost_a: (
            named(host, &offer.base_cost_a.stack)?,
            offer.cost_a_count(host)?,
        ),
        cost_b,
        result: (named(host, &offer.result)?, offer.result.count()),
        left: u32::try_from(offer.max_uses - offer.uses).unwrap_or(0),
    })
}

fn stack(host: &dyn ServerHost, id: &str, n: u32) -> Option<ItemStack> {
    ItemStack::new(host.item_key(&Identifier::parse(id).ok()?)?, n)
}

/// Offers no player has seen yet read as empty; adding one rolls them first.
fn roll(host: &mut dyn ServerHost, merchant: MerchantRef) {
    let (Some(price), Some(goods)) = (
        stack(host, "minecraft:diamond", 64),
        stack(host, "minecraft:dirt", 1),
    ) else {
        return;
    };
    let dummy = MerchantOffer::new(ItemCost::new(price), None, goods, 0, 0, 0.0);
    if !matches!(merchant.add_offer(host, dummy), Ok(true)) {
        return;
    }
    if let Some(last) = merchant.offers(&*host).and_then(|o| o.len().checked_sub(1)) {
        merchant.remove_offer(host, last as u32);
    }
}

fn merchant(host: &mut dyn ServerHost, entity: EntityRef) -> Option<Merchant> {
    if entity.is_alive(&*host) != Some(true) {
        return None;
    }
    let handle = host.merchant(entity)?;
    if handle.trading_player(&*host).is_some() {
        return None;
    }
    let jobless = handle
        .profession(&*host)
        .is_some_and(|p| p == "minecraft:none" || p == "minecraft:nitwit");
    if !jobless && handle.offers(&*host)?.is_empty() {
        roll(host, handle);
    }
    let offers = handle.offers(&*host)?;
    let deals: Vec<Deal> = offers
        .iter()
        .zip(0u32..)
        .filter_map(|(offer, i)| deal_of(&*host, i, offer))
        .collect();
    if deals.is_empty() {
        return None;
    }
    let pos = entity.position(&*host)?;
    Some(Merchant {
        uuid: entity.uuid(host)?,
        pos,
        deals,
    })
}

pub(super) fn merchants(
    host: &mut dyn ServerHost,
    level: LevelRef,
    around: Pos,
    radius: i32,
) -> Vec<Merchant> {
    let centre = around.map(|v| f64::from(v) + 0.5);
    let reach = f64::from(radius);
    let min = [centre[0] - reach, centre[1] - HEIGHT, centre[2] - reach];
    let max = [centre[0] + reach, centre[1] + HEIGHT, centre[2] + reach];
    let mut found = Vec::new();
    let _ = level.visit_entities_in(&*host, min, max, &mut |e| {
        let kind = e
            .kind(&*host)
            .and_then(|k| k.id(&*host))
            .map(|n| n.as_str().to_owned());
        if matches!(
            kind.as_deref(),
            Some("minecraft:villager" | "minecraft:wandering_trader")
        ) {
            found.push(e);
        }
        ControlFlow::Continue(())
    });
    found
        .into_iter()
        .filter_map(|e| merchant(host, e))
        .collect()
}

/// Moves the payment out of `take` and the offer's result into `into`, all or nothing; the containers used.
fn exchange(
    host: &mut dyn ServerHost,
    level: LevelRef,
    offer: &MerchantOffer,
    take: &[(Pos, String, u32)],
    into: &[Pos],
) -> Option<Vec<Pos>> {
    let costs: Vec<&ItemCost> = std::iter::once(&offer.base_cost_a)
        .chain(offer.cost_b.as_ref())
        .collect();
    let goods = ItemResource::of(&offer.result);
    let mut used: Vec<Pos> = take.iter().map(|t| t.0).collect();
    let moved = host.transaction(|h, tx| {
        for (pos, item, count) in take {
            let cap = level
                .capability(h, &ITEMS, *pos, Some(Direction::Up))
                .ok_or(())?;
            let mut left = *count;
            for slot in 0..cap.size(h) {
                if left == 0 {
                    break;
                }
                let Some(res) = cap.resource(h, slot) else {
                    continue;
                };
                let Some(one) = res.to_stack(1) else { continue };
                if super::state::logical_item_id(h, &res).as_deref() != Some(item.as_str())
                    || !costs.iter().any(|c| c.test(&one))
                {
                    continue;
                }
                let got = cap.extract_at(h, tx, slot, &res, left).map_err(|_| ())?;
                left = left.saturating_sub(got);
            }
            if left != 0 {
                return Err(());
            }
        }
        let mut left = offer.result.count();
        for pos in into {
            if left == 0 {
                break;
            }
            let Some(cap) = level.capability(h, &ITEMS, *pos, Some(Direction::Up)) else {
                continue;
            };
            let put = cap.insert(h, tx, &goods, left).map_err(|_| ())?;
            left = left.saturating_sub(put);
            if put > 0 {
                used.push(*pos);
            }
        }
        if left != 0 { Err(()) } else { Ok(()) }
    });
    moved.ok().map(|()| used)
}

/// Trades `deal` with the merchant once, counting the use, if it still offers exactly that.
pub(super) fn trade(
    host: &mut dyn ServerHost,
    level: LevelRef,
    uuid: u128,
    deal: &Deal,
    take: &[(Pos, String, u32)],
    into: &[Pos],
    now: u64,
) -> bool {
    let Some(entity) = level.entity_by_uuid(&*host, EntityUuid(uuid)) else {
        return false;
    };
    let Some(handle) = host.merchant(entity) else {
        return false;
    };
    if handle.trading_player(&*host).is_some() {
        return false;
    }
    let Some(offer) = handle
        .offers(&*host)
        .and_then(|o| o.get(deal.index as usize).cloned())
    else {
        return false;
    };
    if offer.out_of_stock() || deal_of(&*host, deal.index, &offer).as_ref() != Some(deal) {
        return false;
    }
    let mut used = offer.clone();
    used.uses += 1;
    if !matches!(handle.set_offer(host, deal.index, used), Ok(true)) {
        return false;
    }
    let Some(used) = exchange(host, level, &offer, take, into) else {
        let _ = handle.set_offer(host, deal.index, offer);
        return false;
    };
    for pos in used {
        super::lids::used(host, level, pos, now);
    }
    if offer.reward_exp && handle.profession(&*host).is_some() {
        let xp = handle.xp(&*host).unwrap_or(0);
        handle.set_xp(host, xp + offer.xp);
    }
    true
}
