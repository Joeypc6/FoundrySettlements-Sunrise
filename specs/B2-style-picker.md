# B2-style-picker: choose the building style from a menu (colony default and per next hut)

Rows: MINECOLONIES-PLAN B2 (Styles); FEATURES: add row 93 (style picker UI).
Sources: research A section 4; MineColonies `WindowMainPage.java:104` (`BUTTON_COLONY_SWITCH_STYLE` shows `colony.getStructurePack()`), style `pack.json` (`icon`, `name`, `authors`, `desc`).

## Header: stale rows, correct state (verified 2026-12-06)

- Research A says "Style choice is `Camp::style` ... `/foundry style <name>` ... No player UI picks it". Verified (`engine/commands.rs:504`): `foundry style [style:word]` lists names (all of `buildings::styles`) or sets one; `none` = "Foundry's own huts"
  (`camp.style = None`, the generated vanilla huts of `blueprint::hut`). Per-building fallback to medievaloak already works. The list command prints names only (no authors, descriptions or icons).
- Research A says "per-hut style override at place time". A building keeps the style it was built in (`Workplace::style`, `camp.rs:417`) and upgrades use it (`camp.rs:1085-1087`); the camp default changes only new orders.

## Behaviour

1. **Style screen** (`Screen::Styles`, opened from the town hall Overview style slot, the hut page, and `/foundry menu styles`): one icon per style (23 + "none" = 24, paged 18 per page with `nav`). Icon = the style's
   `pack.json` icon is a PNG; chest UIs draw items, so the slot item is a **representative block** of the style (`oak_planks` for medievaloak, `spruce_planks` for nordic, `sandstone` ...: a table in `styles.json` key `item`, filled by
   `import_blueprints.py` from the style's most frequent non-air block, H1-styles.md owns that script) and the PNG is used only where the client UI can draw textures (stretch goal, flagged).
   Lore: name, authors ("Carlansor"; from `styles.json` after H1-styles), description (`desc`), "H1 huts: yes/no", "Current".
2. **Left click** = set the **colony default** (new orders; existing buildings keep theirs); needs `MANAGE_HUTS` (H2-permissions.md). **Right click** = set a **one-shot style for the next order only**
   (`Camp.next_style: Option<String>`, consumed by `place_order`, cleared on any other style change): MineColonies picks a style per build.
3. A style with `h1: false` (size gate dropped it in H1-styles.md) still works; the lore says "H1 huts use medievaloak".
4. `/foundry style` output is extended with authors and the current style marked; `foundry style <name>` unchanged.
5. A building's hut page shows its style and a **Rebuild in <style>** button: out of scope (MineColonies has none; research A lists nothing).
6. Credit lines: the screen's header lore says "Blueprints: MineColonies (GPL-3.0), authors above"; NOTICE gains the authors list by style (H1-styles.md writes the sentence; this spec reads `styles.json`).

## Data model

`Camp.next_style: Option<String>` (`serde(default)`). `Click::SetStyle { style: Option<String>, one_shot: bool }`, `Screen::Styles` (new variants in the marked block of `screens.rs`).
`engine/buildings.rs::styles(host)` returns `(name, listing)`; add `StyleInfo { name, authors, desc, item, h1 }` read from `styles.json` (new fields, defaults empty).

## Owned files

- `src/core/style_picker.rs` (new: `styles_page(camp, infos) -> Page`, `apply_style(camp, click)`), `src/core/style_picker_tests.rs` (new).
- `src/core/screens.rs`: `Screen::Styles` and `Click::SetStyle` in the marked block. `src/core/camp.rs`: `next_style` field and its consumption in `place_order` (one line; B3-construction.md owns `BuildOrder`, T2-plots.md owns the plot lines of `place_order`; this is a third, disjoint line: `let style = self.next_style.take().or(self.style.clone());`).
- `src/engine/buildings.rs`: `styles()` return type and `StyleInfo` parsing. `src/engine/commands.rs`: the body of `foundry style` only.

## UI / menus

As above. Page title "%s - building style".

## Assets

Style item mapping via `styles.json` (no new files). Optional PNG icons copied by H1-styles.md.

## Unit tests (`style_picker_tests.rs`)

- `left_click_sets_the_default_and_keeps_existing_buildings_styles`.
- `right_click_sets_a_one_shot_used_by_the_next_order_only`.
- `none_is_listed_and_selects_foundry_huts`.
- `manage_huts_is_required` (mock permissions).
- `style_infos_have_authors_and_items_for_every_style`.
- `the_page_pages_24_entries_in_two_pages`.

## PC test step (the PC test script)

Open `/foundry menu styles`, left click "nordic" (default set: chat line), place a hut: it builds in nordic (`/foundry order <id>` blueprint name has the nordic style); right click "colonial" then place another hut: it builds colonial,
and the third hut is nordic again. Evidence: chat lines + order reports + a screenshot of the page.

## Dependencies

H1-styles.md (authors, descriptions, items in `styles.json`), H2-permissions.md (MANAGE_HUTS). M1-townhall-overview.md links the style slot here.
