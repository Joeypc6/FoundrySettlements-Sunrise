# B-6 trade: faction-based caravans, price classes, goodwill from trade, call a caravan

Rows: FEATURES 78 (RC2). Proposed new row **NEW-B15** "Trade: neighbour factions, calling caravans, item classes".
Research: `specs/research/B-people.md` section 4 and 7 (wiring). Conventions: `B-1-thoughts.md`. Lead decisions: the faction model replaces `TradeState.goodwill`; O12 (1 goodwill per 50 emeralds), O13 (player picks which faction's caravan to call: yes), O7 is in B-8.

## Behaviour

### Prices (colony-sim wiki "Trade")
* Kept: `SELL_MULT` 0.6 (colony sells at 60%), `BUY_MULT` 1.4; `social_mult` 3% per Social level 1..10 **[unsourced curve; wiki: negotiator Social improves both]**.
* **New item-class multipliers (colony sells only):** furniture x0.7, sculptures x1.1, weapons x0.2, techprints x0.1 (n/a). `ItemClass { Furniture, Sculpture, Weapon, Other }` from `traders::class_of(item)`: furniture = beds, chests, crafting/smithing/loom tables, lecterns, banners, Foundry furniture blocks; sculpture = the three RM5 sculpture blocks (`sculpture.rs` ids); weapon = swords, axes, bows, crossbows, tridents, maces, spears **[Foundry choice for item membership]**. `sell_price(item, n, level, bonus)` multiplies the class; `bonus: f64` (default 1.0) is B-10's inspired-trade +18%.
* **Trader categories.** Each kind buys only its own: Bulk = food, materials, tools; Combat = weapons, armour; Exotic = rare items (diamond, netherite, enchanted, Foundry research items); Slaver = prisoners only **[Foundry choice, wiki names the kinds only]**. `Kind::accepts(item)`; `trade_act(Act::Sell)` refuses others with a status line.

### Caravans from factions
* `friendly_chance(goodwill)` is replaced by `factions.visit_chance(non_hostile_count)` (0/60/73.3/86.7/100%, Trade page). The schedule (`arrival_day`: 6 + roll%13 days, `FIRST_DAY` 5, `YEAR_DAYS` 60, `MIN_GAP_DAYS` 6) stays: it gives about five a 60-day year, a fair match for "five dates, 6+ days apart".
* A caravan that is due picks a **non-hostile faction** weighted equally; its trader kind comes from the faction kind (B-2 table). A caravan carries `faction: u8`. `Kind::Slaver` captives and hirelings carry it too (prisoners bought become `Prisoner.faction = civil`).
* **Call a caravan (O13):** `Act::Call(faction)` -> `factions.call(id, now)` (-15 goodwill, once per faction per 4 days; B-2) and a caravan of that faction arrives within a day (`begin_caravan`). Button per non-hostile faction on the trade page, greyed with "Called %s ago" in the cooldown. Source: Trade page.
* **Goodwill from trade:** each sale/purchase adds its emerald value to `factions.add_trade(id, emeralds)` (+1 per 50 emeralds; replaces the old +1 per click at `traders.rs:643,666`).
* **Killing the lead trader:** `factions.change(id, -20)` (replaces `trade.goodwill -20` at line 586).
* **Selling a prisoner:** new `Act::SellPrisoner(id)` to a slaver: `Camp::sell_prisoner` (B-3), pays emeralds at the captive's value (**[Foundry choice]** 40 emeralds base + 8 per remaining resistance point), `-3 mood 4 days` via B-3's `Sold` event.
* **Purses** unchanged (bulk 80-139, combat 60-109, exotic 160-259, slaver 100-179 emeralds; wiki faction bases 800-3000 silver = 80-300 emeralds at 10 silver per emerald: consistent).
* Not built (the wiki lists them, Foundry's medieval start does not need them): shaman merchant, orbital traders, settlement trade (2% discount), trade requests (+12; a quest system is parked).

### Neighbours section (the UI the factions need)
The trade page (`traders.rs::page`) gets a "Neighbours" part: per faction name, kind, status colour, goodwill bar (-100..100), "Last called". Shown even with no caravan present. If `Page` cannot hold it, B-6 adds `Screen::Neighbours` (integrator hook in `screens.rs`) opened from the hall.

## Data model
`TradeState.goodwill` removed (old saves: `ensure` in B-2 reads it once; `#[serde(default)]` keeps loading). `Caravan.faction: u8` (`#[serde(default)]` = 0), `Captive.faction`. `Act` gets `Call(u8)` and `SellPrisoner(ColonistId)`.

## Owned files (exclusive)
- `src/core/traders.rs`, `src/core/trade_tests.rs` (the existing goodwill tests at ~422-450 and ~764-768 are rewritten; **the event tests in this file move to `src/core/tests/events_tests.rs` as this lane's first commit; B-8 owns that file afterwards**)
- Integrator hooks: `engine/commands.rs` (`/foundry call <faction>`), `screens.rs` (only if `Screen::Neighbours`), `engine/screens.rs` trade UI rows, lang.

## Unit tests (`trade_tests.rs`)
1. `visit_chance_uses_non_hostile_factions` (seeded: 1 -> 60%, 3 -> 86.7%).
2. `caravan_comes_from_a_friendly_faction`; never from a hostile one; kind follows the faction.
3. `call_costs_fifteen_and_locks_four_days`.
4. `item_class_multipliers`: furniture 0.7, sculpture 1.1, weapon 0.2 of the 0.6 base; non-sold items unaffected.
5. `trader_refuses_foreign_categories`.
6. `goodwill_per_fifty_emeralds`: 99 emeralds -> +1, 100 -> +2.
7. `killing_the_trader_costs_twenty`.
8. `sell_prisoner_pays_and_emits_sold`.
9. `bonus_param_scales_sell_price` (1.18).
10. `old_save_without_faction_loads`.

## PC test step (mode `trade`, step P6)
`/foundry factions` shows neighbours; open the trade page: Neighbours part lists four; press "Call" on a civil faction: caravan arrives within a day (tick fast-forward); sell 100 emeralds of goods: goodwill +2; `/foundry call` again is refused for 4 days (`evidence/trade-p6.png`).

## Dependencies
B-2 (factions). Uses B-3 (`sell_prisoner`). B-10 uses the `bonus` parameter. B-8 consumes `events_tests.rs`.
