# AP3-tailor-stock: the Tailor keeps N garments of each kind in stock

Rows: FEATURES 61 ("bench job, policy field and picker pending"). Research: `specs/research/D-apparel-visuals.md` section 4 and decision 7
(2026-12-06: per-kind "keep N in stock" in the H2 hut settings module, `src/core/modules.rs`). The colony sim analogue: a tailor bill "make until you have N" (RW Apparel/Bills; research D section 4).

## Behaviour

* The Tailor hut (`Work::Tailor`) gets 8 more settings, `stock_thermals`, `stock_shirt`, `stock_trousers`, `stock_jacket`, `stock_duster`, `stock_parka`, `stock_hat`, `stock_cap`.
  Values (cycled with left/right click like every setting):
  * kinds in `wardrobe::AUTO_KINDS` (shirt, trousers, jacket, cap): `auto` (default, = today's need-driven rule, unchanged), `0`, `1`, `2`, `4`, `8`, `16`;
  * the other four (thermals, duster, parka, hat): `0` (default; no need signal exists before TS1), `1`, `2`, `4`, `8`, `16`, `auto` (last option = the same need rule applied to that kind: one per colonist whose policy allows it and who is short of it).
  The option sets are static slices per kind, so `SettingDef` (static `options`) is unchanged in shape; defaults = `options[0]` (existing `get` rule).
* Stock of a kind = pieces of that kind in the wardrobe ledger (`Camp::wardrobe`: stockpile and hauler cargo), any material, any quality, **excluding tainted**; pieces worn do not count.
* With a numeric N the Tailor sews one piece of the kind whenever `stock < N` and materials for some material exist (one job at a time, as `plan_sewing` does today). `0` = never sews that kind.
  `auto` = today's rule (`worn + held < want`). A numeric N **replaces** `auto` for that kind (no extra need check; a player who sets 0 accepts naked-layer colonists; the setting's lore says so).
* **Which kind first:** the kind with the largest deficit `N - stock`; ties by `GarmentKind::ALL` order (thermals, shirt, trousers, jacket, duster, parka, hat, cap). `auto` kinds count as deficit 1 when short.
* **Which material:** first material in the order below whose recipe inputs are in the stockpile (`garments::tailor_recipes()` inputs): (Foundry choice, from RW material 'cold/heat' character, research D section 2)

  | Kinds | Order |
  |---|---|
  | thermals, jacket, parka, cap (cold garments) | wool, leather, cloth |
  | hat, duster (heat garments) | cloth, leather, wool |
  | shirt, trousers | cloth, wool, leather |

  Existing override kept: if any colonist with `outfit.leather_first` allows the kind, leather goes first (soldier policy, as in `plan_sewing`).
* The Tailor produces quality by `garment_crafted` (unchanged). Output goes to the stockpile like today.
* A hut with `enabled = off` does nothing (existing).

## Data model

* Settings live in `camp.modules.settings[wp]` (existing `HutSettings`: only non-default values are saved). No new saved structure; old saves default correctly.
* `modules.rs`: 8 new `SettingDef` consts (keys above, `title_key` `screen.foundry_settlements.set_stock_<kind>`, title `"Keep <Kind>s in stock"`; options per above) and in `defs()`:
  `Work::Tailor => { out.push(S_RECIPES); out.extend(STOCK_DEFS); }`.
* `pub fn stock_target(camp: &Camp, wp: u32, kind: GarmentKind) -> StockTarget` with `enum StockTarget { Auto, Keep(u32) }` (parses the setting string).
* New `src/core/tailor_stock.rs`: `impl Camp { pub(crate) fn plan_stock_sewing(&self, wp: u32, at: Pos, stock: &Counts, board: &mut Vec<Job>) -> bool }`, implementing the rules above;
  for `Auto` kinds it calls the existing `plan_sewing` logic per kind (the function stays in `wardrobe.rs` unchanged; AP-quality-stack owns that file and does not change it).
  Helper pure fns (unit-tested): `deficit(kind, target, stock_count, worn, want)`, `material_order(kind, leather_first) -> [Material; 3]`.
* `chores.rs plan_tailoring`: the one call `self.plan_sewing(at, stock, board)` becomes `self.plan_stock_sewing(wp, at, stock, board)` where `wp` is the Tailor workplace id of the bench (look up via the
  existing `self.bench(Work::Tailor)` workplace; if no workplace id is derivable, fall back to `plan_sewing`).

## UI / menus

* Hut page (`screens.rs hut_page`) shows `defs().take(9)` in row 1. With 11 settings that no longer fits, so for the Tailor the 8 `stock_*` settings are **not** listed in row 1; instead slot 3 is a
  button "Stock levels" (item `minecraft:white_wool`, lore "Keep this many of each garment in the stockpile") with `Click::Open(Screen::HutStock(wp))`.
* New `Screen::HutStock(u32)`: 8 icons in slots 0-7 (thermals .. cap, item = the cloth item of the kind, e.g. `foundry_settlements:cloth_thermals`), each `Click::Setting { wp, key: "stock_<kind>" }`
  (left next, right back), name = setting title, lore = "Now: <value>" (value_line: "auto" -> "As needed", numbers as-is), "In stock: <count>" (ledger count) and "Left click: next, right click: back".
  Slot 8 lore line "0 = never, As needed = one per colonist who lacks it". `p.nav(Some(Screen::Hut(wp)))` back button.
* Lang keys come from `line!` defaults; German by the generator; no hand edits of `assets/.../lang/*.json`:
  `screen.foundry_settlements.set_stock_<kind>` x8, `screen.foundry_settlements.stock_levels`, `screen.foundry_settlements.stock_in_stock`, `value.foundry_settlements.as_needed`.

## Owned files (exclusive)

- `src/core/modules.rs` (defs + stock_target + tests-facing helpers only)
- `src/core/tailor_stock.rs` (new) and `src/core/tests/tailor_stock_tests.rs` (new); the `mod` lines (`mod tailor_stock;` in `src/core/mod.rs`, test mod in `src/core/tests.rs`) are added by the integrator
- `src/core/chores.rs` (the one call site in `plan_tailoring`)
- `src/core/screens.rs` (`Screen::HutStock`, `hut_page` Tailor branch, `page()` match arm, `apply` unchanged: reuses `Click::Setting`)
- Not touched: `wardrobe.rs` (AP-quality-stack), `garments.rs` (AP1), `citizens.rs`, lang json, tools.

## Assets

None (icons use existing cloth garment item icons).

## Unit tests (`tailor_stock_tests.rs`, VM; mock world like `garments_tests`)

1. `defaults`: Tailor `defs` contain the 8 stock keys; `get(.., "stock_shirt") == "auto"`, `get(.., "stock_parka") == "0"`.
2. `options_cycle_and_wrap`: cycling `stock_hat` forward from `0` reaches `1,2,4,8,16,auto,0`; backward from `0` gives `auto`.
3. `keep_n_sews_until_n`: stock 1 jacket, N=3, wool in stock: board gets one `Sew{wool_jacket}`; with stock 3 none; tainted jacket in the ledger does not count.
4. `zero_never_sews_even_if_naked`: N=0 for shirt with a shirtless colonist: no job (explicit).
5. `auto_equals_old_rule`: stock_shirt auto with a shirtless colonist and cloth: same job as `plan_sewing`.
6. `largest_deficit_first`: thermals N=4 (stock 0) vs cap N=1 (stock 0): thermals first; tie order follows `GarmentKind::ALL`.
7. `material_order_table`: parka -> wool first; hat -> cloth first; shirt -> cloth first; `leather_first` flips to leather first; falls through when the first material is missing.
8. `screen_page_has_stock_button_and_page`: Tailor `Screen::Hut` slot 3 `Click::Open(Screen::HutStock(wp))`; `Screen::HutStock` has 8 `Click::Setting` icons; a non-Tailor hut has no such button; `HutStock` of a non-Tailor/gone hut = `None`.
9. `settings_survive_save_load` (`HutSettings` round trip).

## PC test step (the PC test script, mode `apparel`, step T1)

Camp with a staffed Tailor hut (loom block) and stockpile holding 40 white wool, 16 string, 8 leather. `/foundry menu orders` -> Tailor hut: slot 3 "Stock levels" -> set Jacket to 2 and Parka to 1 (clicks).
Let the camp run (fast-forward as in `tools/pc-scenario-h2.md`, at most 3 minutes real time); screenshot the stock page showing "In stock: 2" for jacket and "1" for parka
(`evidence/apparel-t1.png`); the stockpile status line lists 2 wool jackets and 1 wool parka (cold garments prefer wool). Set Jacket to 0 afterwards: no further jackets are sewn over a wait.

## Dependencies

None hard. Uses the wardrobe ledger (`Camp::wardrobe`) as is; richer after AP-quality-stack (per-quality ledger) but no code dependency. TS1 (temperature) later can set the `auto` need for thermals/parka/hat/duster.
