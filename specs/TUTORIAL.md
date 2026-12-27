# Tutorial (#667)

A checklist the player works through in their own colony. No rewards. Progress is per player and saved in `world.json`. A step that already holds ticks at once. Players can skip, turn back, stop, resume and restart.

Where it shows: the Tutorial tab of the colony window, and `/foundry tutorial` (`show`, `skip`, `back`, `stop`, `resume`, `restart`). The server checks every press. A player with no colony sees only the Tutorial tab.

Conditions about a colony read the nearest colony in which the player has the manage-huts right. They are checked about once a second for online players, until the player stops or finishes.

## How to write a chapter

One file per chapter: `data/foundry_settlements/foundry_tutorial/<name>.json`. The chapter id is `foundry_settlements:<name>`. A file that does not load is left out and named in the log. `/reload` reads the files again.

```json
{
  "order": 300,
  "title_key": "tutorial.foundry_settlements.jobs.title",
  "steps": [
    {
      "id": "hire",
      "title_key": "tutorial.foundry_settlements.jobs.hire.title",
      "text_key": "tutorial.foundry_settlements.jobs.hire.text",
      "guide": "hiring",
      "done_when": { "type": "workers", "n": 1 }
    }
  ]
}
```

| Field | Needed | Meaning |
|---|---|---|
| `order` | yes | Reading order; chapters 1 and 2 use 100 and 200 |
| `title_key` | yes | Chapter title (lang key) |
| `requires_mod` | no | Mod id; the chapter is hidden while the mod is absent. Leave it out for chapters that always show |
| `steps` | yes | At least one |
| `steps[].id` | yes | Unique inside the file. Saved progress names `<chapter id>/<step id>`, so do not rename it |
| `steps[].title_key`, `text_key` | yes | Lang keys, in `en_us`, `de_de`, `ar_sa` and `tr_tr`. Keep the text to a sentence or two |
| `steps[].guide` | no | A page of `/foundry guide` (`src/engine/guide_pages.rs`, `PAGES`) |
| `steps[].requires_mod` | no | As above, for one step |
| `steps[].done_when` | yes | One condition |

Add a new file to `SHIPPED` in `src/core/tests/tutorial_tests.rs` and to the list in `src/engine/tutorial_tests.rs`.

### Conditions

`{ "type": "<name>", ...fields }`. Unknown types and fields are errors. `n` is "at least".

| Type | Fields | True when |
|---|---|---|
| `town_hall` | | The colony has a town hall |
| `colonists` | `n` | Colonists, prisoners not counted |
| `buildings` | `building`, `n` | Finished huts of that building id (`cook`, `farm`, `kitchen`, ... see `src/core/building.rs`; a work's first hut has the work's name) |
| `building_level` | `level`, `building` (optional) | A hut (of that building) stands at this level or higher |
| `workers` | `n`, `work` (optional) | Hired colonists (for that work) |
| `beds` | `n` | Beds colonists can live in, hospital beds not counted |
| `zones` | `kind`, `n` | Zones of `stockpile`, `farm`, `restricted`, `forest`, `mine` or `pasture` |
| `stock` | `items`, `n` | The stockpiles hold `n` of these item ids together |
| `meals` | `n` | The stockpiles hold `n` items colonists eat |
| `orders` | `kind`, `n` | Build orders of kind `build`, `upgrade`, `repair` or `remove`, finished ones included |
| `researching` | | A topic is running, queued or done |
| `researched` | `n` | Finished topics |
| `topic` | `id` | That research topic is done |
| `machines` | `n` | Machines registered with the colony |
| `power_generation`, `power_demand` | `eu` | The colony's power supply or use per tick |
| `armed` | `n` | Loaded colonists holding a weapon |
| `armoured` | `n` | Loaded colonists wearing armour |
| `drafted` | `n` | Drafted colonists |
| `raids` | `n` | Raids in the colony's history |
| `prisoners` | `n` | Prisoners |
| `animals` | `n` | Animals of the colony |
| `hospital_beds` | `n` | Beds kept for the sick |
| `venues` | `n` | Game tables and rings near the town hall |
| `desks` | `n` | Lecterns the colony studies at |
| `powered_machines` | `n` | Machines and lamps that have power now |
| `mood` | `at_least` | Average mood of the colonists (-100..100) |
| `did` | `action` | The player did it: `open_colony`, `open_build`, `open_hut`, `open_colonist`, `rotate_preview`, `change_priority`, `view_research`, `trade`, `view_factions` |
| `opened` | `tab` | The player opened the window tab with that registry id, such as `foundry:colony/tutorial` |
| `read_guide` | `page` | The player opened that guide page |
| `confirmed` | | The player pressed Done on the step. Use it only when nothing else can be seen |
| `all`, `any` | `of` | All or one of the listed conditions (not empty) |

For chapter 10 (other mods) give each step `requires_mod`, not the chapter, so the chapter shows whatever is installed.

A new kind of player action needs an entry in `Action` (`src/core/tutorial.rs`) and a `note` call where the server sees it.
