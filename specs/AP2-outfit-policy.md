# AP2-outfit-policy: outfit policies, the per-colonist picker, tainted apparel in the camp

Rows: FEATURES **61** (outfit policies: policy field and picker) and **60** (tainted apparel: camp hooks). Closes the two gaps REVIEW.md section 1 finding 8 / coverage table found. Written 2026-12-06 against main `776abf12`.
Order: after AP1-insulation (owns `garments.rs`) and AP3-tailor-stock; see Dependencies.

## Sources (colony-sim wiki, fetched 2026-12-06)

| Tag | Page | Fact |
|---|---|---|
| [AP] | colony-sim wiki "Apparel_policies" | Default policies: **Anything** "allows literally any apparel, included tainted apparel"; **Nudist** "allows only untainted headgear and utility items"; **Worker** "excludes any type of armor but allows most everything else"; **Soldier** "includes armor and clothing suited for cold weather". Colonists "automatically wear the best apparel their assigned outfit allows, adjusted for the weather", swap out damaged gear for better items and poor quality for high quality; the player can edit these or create new ones. A hit point slider exists (rounded to a whole percent, v1.6.4518). Forced apparel keeps a pawn from removing the item until the assignment is cleared, the item's HP runs out, or it is forced into different apparel on the same body part. Page is a stub: the quality slider and assignment UI are **not documented**. |
| [Ap] | colony-sim wiki "Apparel" | Tainted: apparel worn by a human as they die; utility items never become tainted; can be worn; mood while worn **-5 (1 item), -8 (2), -11 (3), -14 (4 or more)**; Bloodlust trait unaffected; value -90%; traders do not buy it. Auto-select: favours items that need no removal of a worn piece; switches only when the gain is significant; check about every 0.1-0.15 days **[Verify]** on the wiki. Forced item stays regardless of policy. |
| [Th] | colony-sim wiki "Thoughts" | (REVIEW.md finding 5) same tainted table. |

**Nudist is NOT implemented, by the owner's rule (no nudity in Foundry; underwear is always worn, `core::apparel`).** Foundry choices (no wiki value) are marked `[Foundry choice]`.

## What exists today (checked in code, commit `10903fa9`; FEATURES rows 60/61 text is stale)

* `garments.rs`: `Preset {Anything, Worker, Soldier, Custom}`, `Policy {preset, allowed, min_quality, allow_tainted, leather_first}`, `choose_outfit`, `score` (untainted beats tainted by -1000), `on_death`, `strip_corpse`, `mood_offset`; tests in `garments_tests.rs`.
* `Colonist.outfit: Policy` (`camp.rs` struct `Colonist`), `wardrobe.rs` `policy_named`/`policy_name`/`next_policy`/`set_outfit`/`plan_outfit` (called from the colonist job planner in `camp.rs`), `do_dress`/`do_undress`/`take_off`, `bury_garments` (called from `Camp::died`), `mood_offset` fed into `c.mood` in the mood update, and the colonist page slot 8 "Outfit: %s" whose click cycles anything -> worker -> soldier (`screens.rs`, `Click::Outfit`).
* **So the "camp hooks" of row 60 (prefer untainted, strip when the policy forbids, taint on death, mood) and the policy field of row 61 exist; what is missing is below.** The implementer re-verifies each on the PC before moving the rows.

## Behaviour (what is added)

### 1. A policy library (the colony-sim model: named policies, assigned to colonists)
* `OutfitDef { id: u8, name: String, policy: Policy, builtin: bool }`; `Camp.outfits: Vec<OutfitDef>` (serde default = the three built-ins). Built-ins: **0 Anything**, **1 Worker**, **2 Soldier** (ids fixed, never reused). Max **8** policies per camp `[Foundry choice]`. New colonists get Anything (the colony sim default). No Nudist.
* Built-in definitions follow [AP]: Anything = every kind, no filters, tainted allowed. **Worker** = "excludes armour, allows most everything else": today's list, unchanged: shirt, trousers, jacket, hat, cap (no thermals, duster or parka) and, with the optional armour flag (decision D2), no equipment armour. **Soldier** = armour and cold-weather clothing: shirt, trousers, jacket, duster, cap, **plus thermals and parka** (today's soldier list lacks them: **change**: add `Thermals` and `Parka` so Soldier "includes cold-weather clothing"), min quality Poor, tainted forbidden, leather first (today's values `[Foundry choice]` kept).
* Built-ins are editable and have a **Reset** button (the colony sim: edit or create new; reset is a convenience). User policies are named "Policy 1..": no text input in chest UIs; rename by `/foundry outfit rename <id> <name>`.
* `Policy` gains **`min_health: f32`** (0.0..=1.0, step 0.1; default 0.0): the hit point slider [AP]. `allows(g)` adds `g.health() >= min_health` for **equipping from stock**; a worn piece that falls below it is *replaced* when an allowed piece exists (the colony sim swaps damaged gear) and **never stripped bare** (it stays like a worn-out piece; test pins it). `[Foundry choice]` for the exact rule; the wiki gives none.
* Weather adjustment [AP] ("adjusted for the weather") is **not** a policy filter in Foundry: AP1-insulation/TS1-comfort own it (`comfort_range`); this spec adds nothing.
* Forced apparel [AP] is out of scope (no manual equip path in Foundry); noted as a later row.

### 2. Per-colonist assignment and picker
* `Colonist.outfit_id: u8` (serde default 0). **Save migration:** the old field `outfit: Policy` stays readable (`#[serde(default, skip_serializing)] outfit: Option<Policy>`): on load, a preset Anything/Worker/Soldier maps to id 0/1/2; a `Custom` policy creates an `OutfitDef` "Migrated" (if the library has room, else Anything). `Camp::policy_of(i) -> &Policy` replaces direct `c.outfit` uses (`plan_outfit`, `colonist_page`, tests).
* **Colonist page** (`screens.rs` `colonist_page`, slot 8, existing block): the leather-chestplate icon keeps its place and shows "Outfit: <name>" with lore = `summary(policy)` ("12 kinds, quality Poor+, health 40%+, no tainted"); **left click opens `Screen::OutfitPick { id }`** (replaces the cycle click); shift-click keeps one-click cycling through the library (so existing muscle memory still works).
* **`Screen::OutfitPick { id }`**: one icon per policy (slot per `OutfitDef`, built-ins first), the current one enchant-glinted; click assigns (`Camp::set_outfit_id`), message "<name> now wears <policy>", back to the colonist page. A button "Edit policies" opens `Screen::OutfitEdit { def }` (ops and the owner only per H2-permissions action `EDIT_OUTFITS`, **add to H2's 31 actions: owner decision D3**; until then any camp member).
* **`Screen::OutfitEdit { def }`**: eight toggles (one per `GarmentKind`, icon = the item), quality cycle Awful..Legendary, health cycle 0..90%, tainted toggle (**the "allow tainted" filter** [AP]), leather-first toggle, Reset (built-in) or Delete (user policy; colonists using it fall back to Anything), "New policy" on the pick page (copies Anything).
* **Command:** `/foundry outfit <colonist> <policy name|id>`, `/foundry outfit list`, `/foundry outfit rename <id> <name>`; `set_outfit(name)` keeps its name-lookup signature and now searches the library (case-insensitive; `custom` is no longer a name).
* Auto-swap cadence: unchanged (`OUTFIT_RECHECK`); wiki's 0.1-0.15 day is marked [Verify] there, so no change.

### 3. Tainted apparel: mood and camp hooks
* **Mood [Ap]/[Th]: -5 / -8 / -11 / -14 by count (1 / 2 / 3 / 4+), x2 for Foundry's scale = -10 / -16 / -22 / -28.** `garments.rs`: delete `TAINTED_MOOD = -4` and `TAINTED_FLOOR = -8`; add `pub const TAINTED_MOODS: [i32; 4] = [-10, -16, -22, -28];` and `pub fn tainted_mood(count: usize) -> i32` (0 -> 0; n -> `TAINTED_MOODS[min(n,4)-1]`). `mood_offset(worn)` uses it for the tainted part; the worn-out part is **unchanged** (`WORN_OUT_MOOD = -2`, floor -6: no wiki number was fetched, left alone). **Lead-approved change to `garments.rs` and `garments_tests.rs`.**
* **Bloodlust:** [Ap] unaffected. `mood_offset(worn, ignores_taint: bool)`; the single call site (the mood update in `camp.rs`, the line summing `garments::mood_offset(c.apparel.worn())`) passes `c.traits` has `T::Bloodlust` (accessor by name in `traits.rs`, as BP2 does for the "knows" thought). Psychopath is not listed on the wiki page: not exempt.
* **Mood display:** `colonist_page` mood lore gains the line "Tainted apparel x N: -X" while worn (the `tainted_mood(count)` value) so the number is explainable; when B-1's thoughts engine lands this becomes a `ThoughtDef` row `tainted_apparel` (no timer, value from `tainted_mood`), implemented with it, not here.
* **Camp hooks that remain, all small:**
  1. **Prefer untainted / strip when better exists** (row 60): already in `choose_outfit` (tests 209-240); the spec adds the **stock side**: a tainted garment in the wardrobe ledger is offered only after every untainted allowed one of its layer (already by `score`), and the Tailor's AP3 stock count **excludes tainted** (AP3 line, kept).
  2. **Strip rule vs corpse:** B-corpses owns `Strip`; garments it returns keep `tainted = true` (unchanged); this spec adds no code there.
  3. **Traders do not buy tainted apparel** [Ap]: one filter in the sell offer builder (`traders.rs`, function that lists sellable stock; hunk owned here, one `!g.tainted` guard) and a lore line "Tainted: nobody buys it". Value -90% is **not** modelled (no per-item value for garments yet).
  4. **Tainted-count line in Jade for the colonist entity**: not added (page line is enough).
* **No utility kind exists** in `GarmentKind`, so "utility never tainted" [Ap] holds trivially.

## Data model

```rust
// garments.rs (AP1 owns; hunks listed below)
pub struct Policy { /* existing */ pub min_health: f32 }            // serde default 0.0
pub const TAINTED_MOODS: [i32; 4] = [-10, -16, -22, -28];
pub fn tainted_mood(count: usize) -> i32;
pub fn mood_offset(worn: &[Garment], ignores_taint: bool) -> i32;
// wardrobe.rs
pub struct OutfitDef { pub id: u8, pub name: String, pub policy: Policy, pub builtin: bool }
impl Camp { pub fn policy_of(&self, i: usize) -> &Policy; pub fn set_outfit_id(&mut self, id: ColonistId, def: u8) -> bool;
            pub fn upsert_outfit(&mut self, def: OutfitDef) -> Result<u8, Line>; pub fn delete_outfit(&mut self, id: u8) -> bool; }
// camp.rs: Camp.outfits: Vec<OutfitDef>; Colonist.outfit_id: u8
```

## Owned files and hunks (function-level, per the lead rule)

* `src/core/garments.rs`: `TAINTED_*` consts, `mood_offset`, `Policy` (+`min_health`, `allows`), `Policy::soldier` (add thermals + parka), `Policy::summary`. `src/core/garments_tests.rs`: the tests listed under Unit tests (existing 133-143 rewritten).
* `src/core/wardrobe.rs`: `policy_named`, `policy_name`, `next_policy` (kept for shift-click, library-aware), `set_outfit`, `plan_outfit` (reads `policy_of`), new `OutfitDef` + library fns, migration helper.
* `src/core/camp.rs` (by name only): `Colonist.outfit` -> `outfit_id` (+migration field), `Camp.outfits` and `Camp::new`, the mood sum line (one call with `ignores_taint`), loader migration hook.
* `src/core/screens.rs`: `colonist_page` outfit block (slot 8), the `Click::Outfit` arm, new `Screen::OutfitPick`, `Screen::OutfitEdit` and their `Click` variants (own block; each theme adds its variants in its own block).
* `src/core/traders.rs`: the sell-stock filter guard only. `src/engine/commands.rs`: new `cmd_outfit` arm (marked block). `lang/*.json` via the generator ("Outfit", "Tainted apparel", German "Kleidungsstil", "Befleckte Kleidung" proposed).
* Not touched: `garments.rs` kinds/quality, AP1 insulation, AP-quality-stack (`Quality::index` is theirs), `B-corpses` `Strip`, `citizens.rs`.

## UI

Colonist page slot 8 (existing), `OutfitPick` (<= 8 policy icons + Edit + New), `OutfitEdit` (8 kind toggles, quality, health, tainted, leather-first, Reset/Delete); navigation `p.nav` back to the previous page. Lang keys `screen.foundry_settlements.outfit*`.

## Assets

None (vanilla item icons: leather chestplate for policies, the garment items for kinds, barrier for Delete, structure void for Reset by existing icon helpers).

## Unit tests (VM)

`garments_tests.rs`: 1. `tainted_mood_by_count_x2`: 0 -> 0, 1 -> -10, 2 -> -16, 3 -> -22, 4 -> -28, 9 -> -28 (wiki -5/-8/-11/-14 x2). 2. `tainted_mood_offset_with_worn_out` (-2 worn-out + -10 tainted = -12; worn-out floor -6 unchanged). 3. `bloodlust_ignores_tainted_mood` (`ignores_taint = true` -> 0 from taint, worn-out still counts). 4. `min_health_filters_stock_not_worn`: stock garment at 30% refused by a 50% policy; a worn one at 30% is replaced when an allowed piece exists and **kept when none** (never bare). 5. `soldier_includes_cold_weather_kinds` (thermals, parka allowed; hat still not). 6. `worker_excludes_heavy_kinds`; `anything_allows_tainted`. 7. `policy_summary_text`.
`wardrobe` tests (`tests.rs` outfit block): 8. `library_has_three_builtins_no_nudist` (names exactly anything/worker/soldier; no "nudist" id; assert that no policy `allowed` set is empty-and-bare: **every policy leaves underwear in place** (`choose_outfit` never emits a strip of underwear)). 9. `set_outfit_by_name_and_id`; unknown refused; max 8 refused with the message. 10. `delete_policy_moves_users_to_anything`. 11. `old_save_outfit_policy_migrates` (Anything/Worker/Soldier/Custom). 12. `shift_click_cycles_library`. 13. `colonist_with_forbidden_tainted_piece_is_restripped_after_assignment` (existing 232 behaviour through the id path). 14. `trader_refuses_tainted_apparel`. 15. `tainted_line_in_colonist_page` (page lines contain "Tainted apparel x2: -16").

## PC test steps (`the PC test script`)

1. Camp with 3 colonists, a wardrobe of shirts/jackets/parkas incl. 2 tainted (kill a raider-stripped garment via B-corpses or `/foundry garment taint <name>` debug): set colonist A to Anything, B to Worker, C to Soldier through the picker (screenshot of the pick page and the edit page); verify by sight what each wears after the auto-swap (A may wear tainted, C never, B no parka).
2. Colonist wearing 1, then 2, then 4 tainted pieces: colonist page mood lines show -10, -16, -28 (screenshot of each); a Bloodlust colonist shows none.
3. Edit Worker: min health 50%, forbid jackets; a 30%-hp jacket stays worn (never bare) but no new jacket is fetched; Reset restores.
4. Save and reload the world: assignments and custom policies persist; load a pre-AP2 save (the tests' fixture) and confirm migrated policies.
5. Sell test: a trader does not list tainted apparel.

## Dependencies

AP1-insulation (garments.rs owner; its `comfort_range` handles weather), AP3-tailor-stock (hut settings, excludes tainted), B-corpses (`Strip`, keeps `tainted`), B-1-thoughts (later: tainted becomes a thought def), H2-permissions (`EDIT_OUTFITS`, decision D3), traits.rs `T::Bloodlust`, `traders.rs` (B-6-trade owns the module; this is one guard).

## FEATURES rows (proposals; the lead renumbers)

| # | Area | Feature | Status | Evidence |
|---|---|---|---|---|
| 60 (re-word) | Apparel | Tainted apparel: mood -10/-16/-22/-28 by count (wiki -5/-8/-11/-14 x2), Bloodlust immune, prefer untainted, strip by policy, traders refuse | Partial | code present from `10903fa9`; table change + trader guard + PC pending |
| 61 (re-word) | Apparel | Tailor work + bench; outfit policy library (Anything/Worker/Soldier + custom, editable, hit-point and quality filters, tainted filter), per-colonist picker; no Nudist | Partial | unit `garments_tests`; library, picker pages and PC pending |

## Decisions for the owner

* **D1:** Soldier gets thermals and parka (wiki: "armor and clothing suited for cold weather"); today's soldier list lacks them. Recommend yes (in this spec).
* **D2:** Worker "excludes armour" [AP]: implement as a flag that stops `plan_gear` equipping armour for Worker colonists? It changes raid defence for workers. Recommend **defer** (not in this spec's tests); say yes to add a `no_armour` flag.
* **D3:** a permission action `EDIT_OUTFITS` in H2-permissions (31 -> 32 actions) or leave editing open to all members. Recommend add.
* **D4:** the 8-policy cap and "Policy N" names are Foundry choices.
