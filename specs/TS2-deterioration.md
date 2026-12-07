# TS2-deterioration: unroofed storage deteriorates, faster in rain; indoors is safe

Rows: FEATURES 76. Research: `E-environment.md` section 6. Builds on the ledger of `TS2-rot-ledger.md` (`Lot.hp`, `Ledger`, the 120-tick container pass) and on `TS1-temperature.md` (`Climate.raining`). Conventions as in `RM1-dining.md`.

**Lead decisions 2026-12-06:** D9 (1 the colony sim day = 1 Minecraft day = 24000 ticks for all timers); D10 numbers verified against the colony-sim wiki or marked. D6/D7 from the research are **not overridden**: unroofed stockpile *containers* deteriorate, roof test by block above (not `can_see_sky`); the model below turns the research's "percent of the stack per day" into HP.

## Verified numbers (the colony-sim wiki Deterioration + Deterioration_Rate pages, 2026-12-06)

- Items outdoors **or unroofed** lose HP per day; items indoors do not [wiki Deterioration]. Items with no listed rate, or 0.00/d, do not deteriorate. Immune examples: metals, stone, persona cores, artifacts, minified furniture [wiki].
- **Rain x5** and **water/marsh tile x3** [wiki Deterioration]. The Deterioration_Rate page instead gives rain "x100 % to x500 %" (by intensity) and water "+300 %" (x4): **the two pages disagree on water (x3 vs x4)**; we have only a boolean rain flag (SDK gap G1) so we use the verified top rain value x5, and floor items on water are not modelled, so the water multiplier is unused.
- Quality multiplier on the rate [wiki Deterioration_Rate]: awful x2.00, poor x1.50, normal x1.00, good x0.80, excellent x0.60, masterwork x0.30, legendary x0.10.
- **Protected by an edifice or on a shelf/bookcase: x0** [wiki Deterioration_Rate]. The same page lists "unroofed +50 %" and "outdoors +50 %" offsets: their combination with the base rate is not explained; **not used** (speccer choice; the Deterioration page's "base rate when exposed" is followed).
- Base HP/day [wiki Deterioration_Rate; rows copied]: simple/fine/lavish/nutrient meals 10; packaged survival meal 0.25; pemmican 2; raw meat 6; kibble/berries/corn/potatoes/rice/hay/agave 6; raw fish 3 (wiki Food table); eggs 2; chocolate 8; beer 0.5; herbal medicine 6; standard medicines 2; cloth 4; synthread/devilstrand 3; most wools 3.4; wood 0.5; components 2; novels/textbooks/tomes/maps 5; corpse 1.
- **Not on the wiki (unverified, ours):** the max HP of each item (the colony sim uses per-item max HP), vanilla-item mapping below, leather and paper rates.

## Behaviour

### 1. Model: normalised HP
Every ledger lot has `hp` in 0..1 (new lots 1.0). **Speccer choice:** every item has max HP = 100, so `base HP/day` becomes `hp -= rate / 100` per day: a meal at 10 HP/day lasts 10 days exposed, wool at 3.4 lasts 29.4 days, wood 0.5 lasts 200 days. (the colony sim's per-item max HP are not on the wiki.)

```
rate_per_day = base_rate(item) * quality_mult(lot.q)         // lot.q None = normal (1.0)
exposed      = !roofed(container) && !shelf(container)
mult         = exposed ? (raining_at(container) ? 5.0 : 1.0) : 0.0
hp          -= (rate_per_day * mult / 100) * dt / 24000
```
At `hp <= 0` the **whole lot is destroyed** (the colony sim destroys the stack when its HP hits 0): removed from the ledger and from the container through the existing `World::take`, with the chat notice `"<n> <item> rotted away in the rain at (x y z)"` once per box per pass. Spoilage by rot (TS2-rot-ledger) and deterioration are independent; whichever reaches its end first removes the lot.

### 2. Base rate table (`deteriorate::base_rate(item) -> f32`, unlisted ids = 0)
Mapping from wiki rows to vanilla/Foundry ids is a **speccer choice**; wiki source row in brackets:

| Rate (HP/day) | Ids |
|---|---|
| 10 | cooked meals: `bread`, `baked_potato`, `cooked_*`, `mushroom_stew`, `beetroot_soup`, `rabbit_stew`, `pumpkin_pie` [meals 10] |
| 6 | `beef`, `porkchop`, `chicken`, `mutton`, `rabbit` [raw meat 6]; `potato`, `poisonous_potato`, `carrot`, `beetroot`, `wheat`, `apple`, `sweet_berries`, `glow_berries`, `melon_slice`, `hay_block`, `seeds` of crops [crops 6] |
| 3 | `cod`, `salmon`, `tropical_fish`, `pufferfish` [fish 3] |
| 2 | `egg` [eggs 2]; `dried_kelp`, `cookie` [pemmican 2]; Foundry medicine items [standard medicine 2]; `redstone`, `comparator`, `repeater` [components 2] |
| 5 | `book`, `writable_book`, `written_book`, `enchanted_book`, `paper`, `filled_map`, `map` [novels/maps 5] |
| 4 | `string`, `leather`, `rabbit_hide`, `*_carpet` **(leather unverified)**; Foundry cloth garments by material: cloth 4 [cloth 4] |
| 3.4 | `*_wool`, wool garments [most wools 3.4] |
| 3 | synthread-like: `phantom_membrane` (unverified) |
| 0.5 | `*_log`, `*_planks`, `stick`, `bamboo` [wood 0.5] |
| 0 | everything else: all metals, stone, ores, glass, gems, `iron_ingot`, tools, `foundry_settlements:*` blocks (never deteriorate) |
Foundry garment/armour items (the `make_garments.py` ids) use the material of their `GarmentKind`/`Material` (`Cloth` 4, `Wool` 3.4, `Leather` 4) and read `lot.q` for the quality factor (AP-quality-stack stores quality on the stack; the ledger caches it at `reconcile` via `item_slot` when available, else None = normal). Worn garments keep using the wardrobe wear (not this spec).

### 3. Roofed and shelf tests (D7)
`roofed(w, pos)`: any non-air block (including glass) directly above the container within **24 blocks** (**speccer choice** for the cap; matches the research's "block above"); evaluated on registration, then every 1200 ticks and whenever `rooms::changed` touches a cell within 2 blocks horizontally of the container in the same column (the existing change queue; cheap). `shelf(container)`: block id ends `_shelf`, `bookshelf`, `chiseled_bookshelf` or equals `foundry_settlements:shelf` (does not exist yet): x0 even unroofed [wiki]. Chests and barrels are **not** shelves (speccer choice: they are open crates in a stockpile; otherwise nothing could deteriorate).

### 4. What is covered
Only **tracked containers** (`rt.stockpiles`, ice boxes, station output chests) via the ledger; items lying on the ground (SDK gap G5: no hook for dropped items; vanilla despawns them at 5 minutes) and colonists' carried items are not modelled. Ice boxes are roofed by definition only if the roof test passes; an unroofed ice box deteriorates its non-ice contents like any container.

### 5. Complaints (lead row 76 "faster in rain; indoors fine")
- When an exposed container holds a lot with `rate > 0` **and** (`raining` or `hp < 0.80`), raise **one** request per container per day on the H2 board: `RequestSource::Station(pos)` (defined by TS3-icebox) kind `Item`, item `"roof"`, `Reason::Note("The storage at x y z is open to the weather")` (text key `message.foundry_settlements.storage_exposed`), cancelled automatically when the container becomes roofed (`RequestBoard::cancel`).
- Mood: while such a request is open, colonists with Haul priority > 0 get the thought "Stock is rotting in the rain" raw -2 (x2 scale = -4), expiring 24000 ticks after the last open sight **(unverified, speccer choice)**.
- No auto-building of roofs (the player or a builder order does that).

## Data model

```rust
// src/core/deteriorate.rs (new, pure)
pub fn base_rate(item: &str) -> f32;                       // HP/day, table above
pub fn quality_mult(q: Option<u8>) -> f32;                  // 2.0,1.5,1.0,0.8,0.6,0.3,0.1 (index 0..6 from AP1 Quality::index)
pub struct Site { pub roofed: bool, pub shelf: bool, pub raining: bool }
pub fn multiplier(s: Site) -> f32;                          // 0 if roofed || shelf; 5 if raining; else 1
pub fn advance(lots: &mut Vec<Lot>, item: &str, s: Site, dt: u64) -> Vec<Lot>;   // returns destroyed lots
pub fn roof_scan(above: impl Fn(i32) -> bool) -> bool;     // 24-cell upward probe, pure over a closure
// perish::Lot.hp (defined in TS2-rot-ledger), Ledger boxes gain `site: Site cache + roof_checked: u64`
```
Saved: `hp` and the roof cache are inside the ledger (no extra save keys).

## Owned files

- New: `src/core/deteriorate.rs`, `src/core/tests/deteriorate_tests.rs` (declared inside `deteriorate.rs`).
- Shared hunks (integration commit, after TS2-rot-ledger): `perish.rs` (the per-box pass calls `deteriorate::advance` right after the rot advance; this is a 6-line hunk in a file owned by TS2-rot-ledger, so **TS2-deterioration is implemented after TS2-rot-ledger by the same implementer or after its merge**), `engine/perish.rs` (reads `Climate.raining` via `climate_at`, performs the roof probe), `camp.rs` (the board request + the thought, 20 lines), `mod.rs` (`pub mod deteriorate;`).
- Not touched: `wardrobe.rs`, `garments.rs`.

## UI / menus

Jade on a container: `"Exposed to the weather"` line (key `message.foundry_settlements.jade_exposed`) + up to 2 lines `"Oak planks x32 (condition 82%)"` for lots below 100 %. Colony page "Storage" counter: number of exposed containers. Notices as above.

## Assets

None (lang keys only: `message.foundry_settlements.storage_exposed|jade_exposed|rotted_in_rain`, `thought.foundry_settlements.stock_rain`).

## Unit tests (`deteriorate_tests.rs`, VM)

1. `base_rates`: bread 10, beef 6, cod 3, egg 2, planks 0.5, wool 3.4, book 5, iron_ingot 0, stone 0, glass 0 (guards the mapping and the "unlisted = 0" rule).
2. `quality_multipliers`: index 0..6 -> 2.0, 1.5, 1.0, 0.8, 0.6, 0.3, 0.1 and None -> 1.0.
3. `multiplier_cases`: roofed 0, shelf 0 (even unroofed), exposed dry 1, exposed raining 5, roofed + raining 0.
4. `lifetimes`: exposed bread, dry: hp 0 after 10 days (240000 ticks); raining all the time: 2 days (48000); wool dry 29.4 days; planks dry 200 days; normal vs masterwork quality garment ratio 10:3.
5. `lot_destroyed_whole`: a lot of 32 hits hp 0 -> `advance` returns that lot and removes it; neighbours unaffected.
6. `roof_scan`: air x24 -> false; a block at +1 -> true; a block at +25 -> false; glass counts as roof.
7. `roof_cache_refresh`: recheck at 1200 ticks and on a `changed` event two blocks away; no recheck within 1200 ticks otherwise.
8. `complaint_once_per_day`: a container exposed and raining raises exactly one board request per 24000 ticks; roofing it cancels the open request.
9. `merge_key_includes_hp`: lots with hp 1.0 and 0.9 do not merge.

## PC test step (`the PC test script`, mode `rot`, step X2)

With the X1 debug clock scale (x1000, flagged in the log): chest A under open sky and chest B under a roof, both holding 32 `oak_planks`, 16 `bread` and 16 `white_wool`; weather `rain`: after the scaled time, A's Jade shows "Exposed to the weather" and falling condition, the board shows the request and the chat notice; B stays 100 %; build a roof over A: the request cancels and the decline stops. Shelf check: a `bookshelf` outside holding books stays 100 %. Screenshot `evidence/px2.png`.

## Dependencies

TS2-rot-ledger (`Ledger`, `Lot`), TS1-temperature (`climate_at`: raining), TS3-icebox (`RequestSource::Station`), H2 request board (done), AP-quality-stack (quality index on the stack; works without).

## SDK gaps

- **G1** no rain intensity (boolean only): the x5 is all-or-nothing, so exposed items in a drizzle are over-penalised.
- **G5** no hook for items on the ground: not modelled (above).
- Quality component read from a container slot (`item_slot`): verify on PC that `lot.q` populates; otherwise normal quality is assumed.
