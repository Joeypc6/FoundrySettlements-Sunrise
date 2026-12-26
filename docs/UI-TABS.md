# Adding tabs and sections to the windows

The paper windows take three kinds of addition:

| You want | Add | Needs Rust |
| --- | --- | --- |
| A new page in a window | a `TabDef` in `TABS` | yes |
| More rows on a page that exists | a `SectionDef` in `SECTIONS` | yes |
| A read-only list page from a datapack | a JSON file | no |

Both lists are in `src/core/ui/registry.rs`. Keep each definition in its feature's own module; the registry gets one line.

## How a player gets there

The icon rail beside the window shows one entry per *group* of tabs. The open group's tabs stand as labelled chips in the
header. So every page is at most two presses away, and a new tab adds a chip, not a rail icon: the rail never shrinks.

| Window | Groups |
| --- | --- |
| Town hall | `Home`, `People`, `Build`, `Stores`, `Research`, `World` |
| Colonist | `Summary`, `Health`, `Mind`, `Work`, `Gear` |

Tabs from datapacks share `More`, the last entry. A tab without a group (`Group::Own`, the default) gets a rail icon of its own;
that is meant for the hut and build windows, which have few tabs. Prefer an existing group in the town hall and colonist windows.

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
3. Add the four lang keys to all four lang files (`en_us`, `de_de`, `tr_tr`, `ar_sa`), with the same placeholders.

The arguments of `TabDef::rows` are:

- `window`: `Hut`, `Body` (the colonist sheet) or `Colony` (the town hall's sheets). `Build` window tabs open screens of their own.
- `id`: a stable name, unique among all tabs. Sections and code refer to a tab by it, never by its slot.
- `icon`: a texture in `assets/foundry_settlements/textures/gui/window/` that `layout::texture_size` knows.
- `title`: the tab's lang key. It is also the chip's label, so one or two words.
- `order`: the place among the window's tabs, unique within the window. An order after the existing ones leaves their slots as
  they are.
- `row_h`: the row height.
- `build`: fills the rows. `TabCtx` gives the camp, the viewer, live data and the hut or colonist shown.

`.group(Group::World)` puts the tab under that group. `.visible(|x| ..)` leaves a tab out when it does not apply, and `.hidden()`
never shows it. A hidden tab can still be opened by a button.

A tab that opens a screen with its own builder uses `TabDef::opens(window, id, icon, title, order, screen)` instead.

### Rows

A page should be readable at a glance. Use the visual rows before `Row::text`; details go into tooltips.

| Row | For |
| --- | --- |
| `b.tiles(per, vec![(Tile, Click)])` | Cards with an icon, a label, a value and an optional bar, up to four to a row. A card with a click opens its page. |
| `b.entry(icon, title, sub, tone, tip, options)` | An entry of a list with its buttons on the same row. |
| `b.choice(title, tip, options)` | One setting: the choices side by side, the current one `.marked(true)`, or one `Opt::switch(on, click)`. |
| `b.pills(vec![Pill])` | Short coloured facts, such as "Hungry" or "No power". |
| `Row::Meter { .. }` | A labelled bar with a value. |
| `b.empty(icon, title_key, hint_key)` | A list without entries: what is missing, and what to press or build. |
| `b.button(..)` | The page's main action, or one that needs a full line. |

At most two plain text rows may follow each other, each of up to 90 characters; `kit_tests` checks the built-in pages.

A colour never says something alone: the label or value says it too.

### Buttons

Cards, options and buttons all take a `Click`:

- To open another screen, use `Click::Open(screen)`.
- To change the camp, use `Click::Custom` with the tab's id, and handle it in `.on_click`. `code` and `arg` are yours.

A click the viewer's rank does not allow is greyed out by itself, and its tooltip names the missing right. When a click can't work
for another reason, say why: `Opt::new(label, click).ok_or(can, why)`.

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

Add it to `SECTIONS`, and add the header's lang key to all four lang files. Sections of one page are drawn by `order`.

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

- `registry_tests` checks unique ids and orders, that each section's page takes rows, that titles and headers are in the lang
  files, and that tab icons exist.
- `kit_tests` checks that every tab is at most two presses away, that rail and chips fit in all four languages, that nothing
  overlaps or leaves the window, that a press does what is drawn, and that no rank gets a button it has no right to.
- `no_cut_tests` checks that shortened text shows in full on hover, with the game's own font widths.
- `tab_snapshot_tests` compares navigation, rows and clicks with `src/core/ui/tab_snapshot.txt`, and `paper_tests` the drawn pages
  with `paper_pin.txt`. After an intended change, run them once with `FOUNDRY_UI_PIN=1` to rewrite the files, and read the diff.
  Copies are in `target/ui/`.
- `python tools/ui_preview.py` draws the sample windows from `tools/ui_preview_cmds*.json` to `target/ui-preview/`.

Then open the window in game and press the new tab and buttons, also as a player without `ManageHuts`.
