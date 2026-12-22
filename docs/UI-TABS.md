# Adding tabs and sections to the windows

The paper windows take three kinds of addition:

| You want | Add | Needs Rust |
| --- | --- | --- |
| A new page in a window's side strip | a `TabDef` in `TABS` | yes |
| More rows on a page that exists | a `SectionDef` in `SECTIONS` | yes |
| A read-only list page from a datapack | a JSON file | no |

Both lists are in `src/core/ui/registry.rs`. Keep each definition in its feature's own module; the registry gets one line.

## A tab

This adds a "Notes" tab to the hut window: two rows and one button.

1. In a new module `src/core/ui/notes.rs`:

```rust
use super::paper::{Row, Rows, Tone};
use super::registry::{self, Press, TabCtx, TabDef, Window};
use super::view::Txt;
use crate::core::camp::Camp;
use crate::core::screens::{Click, Screen};

pub const NOTES: TabDef = TabDef::rows(Window::Hut, "foundry:hut/notes", "info", "ui.foundry_settlements.hut_tab_notes", 600, 19, notes).on_click(pressed);

const MORE_MEALS: u16 = 1;

fn notes(b: &mut Rows, x: &TabCtx) {
    let Some(w) = x.hut() else { return };
    b.push(Row::text(Txt::key("ui.foundry_settlements.notes_hint"), Tone::Muted));
    b.push(Row::pair(Txt::key("ui.foundry_settlements.notes_level"), Txt::lit(w.tier.to_string())));
    let click = Click::Custom { owner: registry::id_of(&NOTES), code: MORE_MEALS, arg: 0 };
    b.button(None, Txt::key("ui.foundry_settlements.notes_more_meals"), None, click, true, false);
}

fn pressed(camp: &mut Camp, press: &Press) -> Option<Screen> {
    if press.code == MORE_MEALS {
        camp.meal_target = camp.meal_target.saturating_add(1);
    }
    Some(press.screen)
}
```

2. Add `pub mod notes;` to `src/core/ui/mod.rs`, and `&notes::NOTES` to `TABS`.
3. Add the four lang keys to both `en_us.json` and `de_de.json`.

The arguments of `TabDef::rows` are:

- `window`: `Hut`, `Body` (the colonist sheet) or `Colony` (the town hall's sheets). `Build` window tabs open screens of their own.
- `id`: a stable name, unique among all tabs. Sections and code refer to a tab by it, never by its slot.
- `icon`: a texture in `assets/foundry_settlements/textures/gui/window/` that `layout::texture_size` knows.
- `title`: the tab's lang key.
- `order`: the place in the strip, unique within the window. An order after the existing ones leaves their slots as they are.
- `row_h`: the row height.
- `build`: fills the rows. `TabCtx` gives the camp, the viewer, live data and the hut or colonist shown.

`.visible(|x| ..)` leaves a tab out of the strip when it does not apply, and `.hidden()` never shows it. A hidden tab can still be opened by a button.

A tab that opens a screen with its own builder uses `TabDef::opens(window, id, icon, title, order, screen)` instead.

### Buttons

- To open another screen, give the button `Click::Open(screen)`.
- To change the camp, give it `Click::Custom` with the tab's id, and handle it in `.on_click`. `code` and `arg` are yours.

The server keeps each row's click and accepts only a button id from the client. A `Click::Custom` needs the `ManageHuts` permission,
and it reaches the handler only when the player is on that tab's page. The handler returns the screen to show next, or `None` to
close. It must still check that what `code` and `arg` name exists. A hut tab reads its hut id from `press.screen`, which is either
`Screen::HutTab(id, _)` or `Screen::Tab { target: id, .. }`.

## A section

A section adds rows below a page's own, without editing that page. This one shows the staff count on the hut's home page, from
level 2 up. In the feature's module:

```rust
use super::hut;
use super::paper::Row;
use super::registry::SectionDef;
use super::view::Txt;

pub const STAFF: SectionDef = SectionDef {
    tab: hut::HOME.id,
    order: 200,
    header: Some("ui.foundry_settlements.hut_staff_count"),
    visible: |x| x.hut().is_some_and(|w| w.tier >= 2),
    build: |b, x| {
        let Some(w) = x.hut() else { return };
        let staff = x.camp.colonists.iter().filter(|c| c.workplace == Some(w.id)).count();
        b.push(Row::pair(Txt::key("ui.foundry_settlements.hut_workers"), Txt::lit(staff.to_string())));
    },
};
```

Add it to `SECTIONS`, and add the header's lang key to both lang files. Sections of one page are drawn by `order`.

A section can go on:

- any `TabDef::rows` page;
- the town hall overview (`sheet::ROSTER.id`), which shows at most 24 section rows in total;
- the orders, stock and activity sheets (`sheet::ORDERS.id`, `sheet::STOCK.id`, `sheet::ACTIVITY.id`).

Other colony tabs that open a screen take no sections. A `Click::Custom` button in a section names the page's tab as its `owner`,
and that tab's `.on_click` handles it, so the tab needs one handler for its own and its sections' codes.

## A data-only tab

A datapack can add a list page to the town hall, hut or colonist window without code. As
`data/mypack/foundry_ui/tabs/food.json`:

```json
{
  "window": "colony",
  "icon": "stats",
  "title": { "literal": "Food" },
  "order": 850,
  "rows": [
    { "source": "header", "text": { "literal": "Larder" } },
    { "source": "stat", "stat": "meal_target" },
    { "source": "stat", "stat": "fed", "label": { "literal": "How fed" } },
    { "source": "rule", "rule": "raids_enabled", "label": { "literal": "Raids" } },
    { "source": "events" }
  ]
}
```

Run `/reload`. The tab's id is `mypack:food`. A rejected file is named in the server log. Every field and limit is in
[`specs/UI-DATA-TABS.md`](../specs/UI-DATA-TABS.md).

## Checking a change

```sh
cargo test --lib ui::
```

- `registry_tests` checks unique ids and orders, that each section's page takes rows, that titles and headers are in `en_us` and
  `de_de`, that tab icons exist, and that the strips fit their windows.
- `tab_snapshot_tests` compares strips, rows and clicks with `src/core/ui/tab_snapshot.txt`. After an intended change, run it once
  with `FOUNDRY_UI_SNAPSHOT=1` to rewrite the file, and read the diff.

Then open the window in game and press the new tab and buttons, also as a player without `ManageHuts`.
