# Data-driven Random Events (`foundry_events`)

Foundry Settlements loads random events from server data packs at:

```text
data/<namespace>/foundry_events/<id>.json
```

Any mod or data pack can add new events or override existing ones by placing JSON files under `data/<ns>/foundry_events/`. The resulting event id is `<namespace>:<id>` (events in `foundry_settlements` can also be referenced by their short `<id>`).

## Schema

Every event file is a JSON object with the following fields:

| Field | Type | Default | Description |
| --- | --- | --- | --- |
| `category` | `"threat_big" \| "threat_small" \| "good" \| "neutral" \| "weather"` | required | Pacing bucket used by the scheduler. |
| `weight` | number (`>= 0`) | `1.0` | Relative selection weight among eligible events. |
| `cooldown_days` | integer (`>= 0`) | `0` | Minimum Foundry days (24,000 ticks each) before this event may fire again. |
| `min_colonists` | integer (`>= 0`) | `0` | Minimum non-prisoner colonists required. |
| `min_wealth` | number (`>= 0`) | `0.0` | Minimum colony wealth required. |
| `seasons` | string[] | `[]` | Season filter: `spring`, `summer`, `autumn`, `winter` (empty = any). See [Seasons](#seasons). |
| `biomes` | string[] | `[]` | Biome filter: ids (`minecraft:desert`) or tags (`#minecraft:is_jungle`); one match is enough (empty = any). |
| `dimensions` | string[] | `[]` | Optional dimension filter, e.g. `["minecraft:overworld"]` (empty = any). |
| `requires` | object | `{}` | Optional prerequisites: `buildings`, `blocks`, `research`, `rules`, `room`, `room_or_jail`, `no_active_guest`. |
| `duration` | `{ "ticks": n \| [min, max] }` or `{ "days": n \| [min, max] }` | omitted | Optional duration range rolled when the event starts. |
| `letter` | `{ "key", "fallback"?, "kind"?: "good" \| "bad" \| "neutral", "sound"? }` | omitted | Optional notification line delivered to the colony. See [Letter sound](#letter-sound). |
| `effects` | array of effect steps | required (non-empty) | Ordered list of typed effect steps run when the event fires. |

Unknown fields or unknown effect types are rejected with a clear error message.

### Seasons

The seasonal year has four seasons of 5 days each (rule `season_days`, 1 to 30), so 20 days, counted by the world's day clock from its first day: spring is days 1 to 5, summer 6 to 10, autumn 11 to 15, winter 16 to 20, then spring again; nights the players sleep away count. The town hall and `/foundry event list` show the season and its day. Seasons also change the outdoor temperature (rule `seasonal_temperature`) and stop outdoor crops in winter (rule `winter_crop_freeze`). The 60-day trade year of the caravans and birthdays is separate and stays 60 days.

### Biomes and required blocks

- `biomes` is checked at the town hall, or at the colony centre before there is one. While that spot cannot be read, the last answer stands (no match until the first read).
- `requires.blocks` lists block ids that must **all** be present. The camp looks where it already looks: within 16 blocks of the colony centre (4 up and down), and at its machines, workstations, stockpiles and finished buildings. A block anywhere else does not count. Iron Furnaces furnaces, Iron Chests chests and the Tinkers' crafting station also count as the vanilla block they stand in for.

Both are refreshed with the camp's regular passes, so a change shows within a few seconds. Like the other requirements they hold back the schedule only; `/foundry event fire` ignores them.

### Letter sound

`letter.sound` is a sound event id the server knows: a vanilla one, one another mod registered, or one of Foundry's own (`foundry_settlements:raid.raid_alert`). A sound that only a resource pack defines is not known to the server. A file with an unknown sound is not loaded, and the server log says why. The sound plays once, when the event fires, for the players who receive the colony's messages, under the **Jukebox/Note Blocks** volume slider.

## Effect steps

Each entry in `effects` is tagged by `"type"`:

- **`mood`**: adds a timed thought to colonists.
  - `thought` (string, required): known thought key or custom thought id.
  - `raw` (integer, optional): raw mood points override (doubled to Foundry mood scale).
  - `duration_days` (integer, optional): duration override in days.
  - `targets` (`"all"` or `{ "random": n }`, default `"all"`).
  - `area` (integer radius in blocks, optional): restrict to colonists within `area` of the event spot.
- **`spawn_mobs`**: spawns mobs at the colony edge or event point.
  - `entity` (string, required): entity type id (e.g. `"minecraft:wolf"`).
  - `count` (integer or `[min, max]`, required): number of mobs to spawn.
  - `disposition` (`"hostile" | "frenzied" | "tame"`, default `"hostile"`). Tame animals join the colony's herd.
  - `also` (string[], optional): other entity ids, one of which may come instead of `entity`.
  - `at` (`"edge" | "point"`, default `"edge"`).
- **`spawn_items`**: drops items from a loot table or an explicit item id.
  - `loot_table` (string, optional): loot table id to roll.
  - `item` (string, optional): item id to drop.
  - `count` (integer or `[min, max]`, optional, default `1`): stack count when using `item`.
  - `crates` (boolean, default `false`): when `true`, drops from overhead sky height.
  - `at` (`"edge" | "point"`, default `"edge"`).
- **`temperature_offset`**: shifts outdoor temperature around the colony for a duration.
  - `delta_c` (number, required): temperature shift in degrees Celsius (negative for cold snaps, positive for heat waves). At -10 or lower, crops under the open sky stop growing.
  - `duration_ticks` (integer, optional): overrides the event's rolled `duration` (defaults to 1 day).
- **`light_offset`**: shifts effective daylight within 128 blocks of the colony for a duration: crops and colonists see the darker sky, lamps still light. At -10 or lower it is an eclipse: solar panels stop and players near the colony see dark fog (the sky itself cannot be dimmed by a mod).
  - `delta` (integer `-15..=15`, required): light level offset.
  - `duration_ticks` (integer, optional): overrides the event's rolled `duration` (defaults to 1 day).
- **`festival_lights`**: shows a colour-cycling light at the town hall (visual only, needs `lights_colored`; the cycle needs `lights_flicker`).
  - `duration_ticks` (integer, optional): overrides the event's rolled `duration` (defaults to 0.25 days).
- **`feast`**: a free colonist hosts a gathering at the Tavern, else the Town Hall; idle colonists walk there and everyone who comes remembers it for 10 days. Colour-cycling lights mark the spot.
  - `duration_ticks` (integer, optional): overrides the event's rolled `duration` (defaults to 4000).
- **`sky_lights`**: four colour-cycling lights above the colony; colonists under open sky get the night-lights mood. A scheduled pick waits for night; a scheduled feast waits for the evening.
  - `duration_ticks` (integer, optional): overrides the event's rolled `duration` (defaults to 6000).
- **`grass_fire`**: with `chance` percent, sets fire to one tuft of grass near the colony edge, outside every claim.
- **`wild_animal`**: tames into the herd (`change: "tame"`) or maddens (`change: "mad"`) one loaded wild animal within `radius` blocks (`1..=128`) of the town hall.
- **`power_effect`**: disrupts the colony's electric grid.
  - `action` (`"outage" | "short_circuit"`, required): `"outage"` pauses the electric grid while batteries hold; `"short_circuit"` sparks a small fire beside an exposed power part, or burns a cable lying in water.
  - `duration_ticks` (integer, optional): outage duration override (defaults to rolled `duration` or 0.25 days).
  - `radius` (integer `1..=64`, optional): search radius for `"short_circuit"` (default `24`).
- **`crop_effect`**: affects planted crops at the town hall or colony centre. Crops in another colony's claim are left alone.
  - `action` (`"blight" | "wither" | "growth_stop"`, required):
    - `"blight"` kills one planted crop; every 1200 ticks the infected crops die and infect the crops within `radius` blocks, up to 48 in all. A crop a colonist harvests in time passes nothing on; one a player harvests and replants before the next step still counts as sick.
    - `"wither"` kills one planted crop and the crops within `radius` blocks of it at once, up to 48 in all. The step fails when there is no crop within 32 blocks.
    - `"growth_stop"` stops planted crops within `radius` blocks from growing on their own; bone meal still works. Like the other crop rules it reaches the game within 200 ticks.
  - `radius` (integer, optional): for `blight` and `wither` `1..=32`, default `3`; for `growth_stop` `1..=128`, default `128`.
  - `duration_ticks` (integer, `growth_stop` only): overrides the event's rolled `duration` (defaults to 1 day).
- **`lightning_storm`**: strikes lightning over one area and lights what burns there.
  - `radius` (integer `1..=64`, optional, default `24`).
  - `duration_ticks` (integer, optional): overrides the event's rolled `duration` (defaults to 9000, about 9 game hours).
  - One strike every 120 to 359 ticks, on the surface or the nearest lightning rod; unloaded columns are skipped, and so is a bolt that would land within 8 blocks of another settlement's claim or of a player, colonist or tamed animal that is not this settlement's. It is dry lightning: no rain.
- **`ash_fall`**: toxic ash over the settlement's land. Unroofed colonists and tamed animals of the settlement and its residents sicken (dead after 48000 ticks in the open), and unroofed crops wither.
  - `duration_ticks` (integer, optional): overrides the event's rolled `duration` (defaults to 48000).
- **`hum`**: a mood that holds for the settlement's colonists while they are on its land.
  - `kind` (`"dread" | "soothe"`, required).
  - `tier` (`"low" | "medium" | "high"`, optional): mood -12, -22, -40 or +8, +14, +20; rolled when it starts if left out.
  - `duration_ticks` (integer, optional): overrides the event's rolled `duration` (defaults to 24000).
- **`drought`**: keeps the weather clear and halves crop growth on dry farmland (`moisture` 0) within 128 blocks of the camp.
  - `duration_ticks` (integer, optional): overrides the event's rolled `duration` (defaults to 14 days).
- **`faction_politics`**: one world change (at most every 10 days): an alliance forms or breaks (goodwill +5/-5 with both factions), a faction hostile to a colony turns neutral there, or a leader dies (goodwill +8 or -8; the successor is named 3 days later). Permanent enemies take no part.
  - Events with a `rain` or `thunder` weather step are skipped while it lasts.
- **`faction_goodwill`**: shifts goodwill with a world faction.
  - `faction` (`"random_friendly" | "random_non_hostile" | "random_any"` or `{ "named": "<name>" }`, default `"random_friendly"`).
  - `delta` (number, required): goodwill change.
- **`marker`**: places a timed map marker (synced to Frontier and lodestone compasses).
  - `label_key` (string, required): translation key for the marker label.
  - `label_fallback` (string, optional): fallback English label.
  - `colour` (integer RGB, optional, default `0xF1C40F`).
  - `duration_hours` (integer, optional): marker lifetime in game hours (1,000 ticks each).
  - `at` (`"edge" | "point"`, default `"edge"`).
- **`guest`**: runs one of the built-in guest arrival flows (`"wanderer"`, `"refugee"`, `"crash"`, `"visitor"`).

Weather and health steps:

- `{"type":"weather","kind":"clear","duration_ticks":12000}` sets the event level's weather. Kinds are `clear`, `rain`, and `thunder`; duration is a fixed integer or inclusive `[min,max]` tick range from 1 to 2147483647. The step fails if the level rejects the change.
- `{"type":"health","kind":"food_poisoning","targets":{"random":1}}` applies the existing food poisoning condition. `targets` is `"all"` (default) or `{"random":N}` with N at least 1. Prisoners, departing colonists and dead colonists are excluded. Already poisoned colonists are not reinfected.
- `{"type":"health","kind":"heart_attack"}` (shipped as `heart_attack`: `threat_small`, weight 0.5, cooldown 30 days, 4 colonists) takes no `amount` and ignores `targets`: one adult from the earlier-joined half of the loaded ones (tenure stands in for age) is downed and dies of heart failure unless a doctor treats them within 6 game hours (6000 ticks). With nobody to strike, the event counts as fired and does nothing.
  - **Timer:** only time the camp observes counts. Event passes (every 20 ticks) record when they last saw the colonist; a longer gap (unloaded, carried off, or no passes because every colonist was a prisoner) is added back to the deadline, less one pass interval. The first pass after a gap never fails the attack and leaves at least 21 ticks. A gap too short to span a pass is not seen, so each interruption shifts the window by less than 20 ticks. A save without the last-seen time starts observing at its first pass, with its deadline unchanged.
  - **Treatment:** it cures when it completes before the attack is marked failed. That happens on the last pass before the deadline (original or restored), so at least 5980 loaded ticks are usable and a treatment at or after the deadline never cures.
  - **Captivity:** captors tend a kidnapped patient's wounds but cannot treat the attack.
  - **Follow-up:** the body screen only counts the attack in the generic "Untended wounds: 1" line and does not name it; a UI change is needed.
  - **Empty strikes:** `/foundry event fire heart_attack` with nobody to strike still reports that the event is starting, and nothing happens. In an event with several effects an empty heart attack step counts as done, so the event sends its letter and takes its cooldown even if no other step did anything.
- `{"type":"health","kind":"cut","amount":4,"targets":"all"}` applies body injury. Injury kinds are `cut`, `stab`, `bullet`, `blunt`, `burn`, and `bite`; amount must be finite and greater than zero, at most 100. A health step fails if no eligible colonist is affected.

World steps:

- `{"type":"structure","template":"my_pack:camp","min_distance":8,"max_distance":32}` places a structure template on the ground near the colony (distances default `8` and `32`, at most `64`). It tries up to 12 spots in a ring around the event spot and places at the first where the whole volume is loaded, inside the world border, completely air, and inside the colony's own claim, and clear of every hut plot, zone, workstation, machine, memorial and the town hall (one block padded). Templates up to 65,536 blocks are accepted. A template holding a command, chain or repeating command block, structure block, jigsaw or test block is refused. The step fails when no spot fits, so the event does not count as fired if it was the only effect.
- `{"type":"run_function","function":"my_pack:events/boom"}` runs one datapack function (`function my_pack:events/boom`) on the next level tick, once the colony state is free. The id must be a single lowercase `namespace:path`: no tags (`#`), arguments, spaces or `..`. At most 32 calls wait at once. The function runs with the server console's permissions, as any datapack function does, so only install event packs you trust.
- `{"type":"war_machine"}` crashes a sleeping relic on free ground in the claim, one at a time. It is one of two, picked when it lands and kept in the save. A Dread Spire lowers the mood of loaded colonists within 100 blocks, more every 12000 ticks (-5, -10, -16, -24). A Blight Hulk withers plants in a ring that grows from 16 to 100 blocks in 48000 ticks: crops, saplings, flowers, grass, bushes, cane and mushrooms, but no wood, leaves or soil, at most 48 plants and 128 columns per event pass (20 ticks) and only in loaded chunks. Neither touches another settlement's claim. Breaking any part, or a player within 6 blocks, wakes 3 vindicators on free ground up to 4 blocks out (one with nowhere to stand is tried again 200 ticks later); breaking the core ends it, clears the rest of the hull and drops plasteel, steel and one advanced bionic part.
- `{"type":"wildlife","percent":50}` lets only that share (0 to 100) of new wild animal spawns happen within 128 blocks of the camp, for `duration_ticks` or the event's duration. It applies to overworld `natural` and `chunk_generation` spawns of creature, ambient, axolotl and water mobs that the animal data map does not mark hostile. Existing animals stay, and monsters, spawners, breeding, eggs and commands are not affected. Where affected camps overlap the lowest share applies once. The spawn check reads a snapshot refreshed every 200 ticks, so it starts and ends up to 200 ticks late.

`long_winter` (`weather`, weight 0.5, 2 colonists), told as volcanic haze, lasts 48000 to 96000 ticks (2 to 4 days of 24000 ticks):

- **Temperature:** -7 C.
- **Light:** 30% of the 15 light levels is 4.5. The offset is a whole number, and -4 (26.7%) and -5 (33.3%) are equally close; -4 is used so that two stacked forced winters (-8) stay above the -10 solar cut.
- **Wildlife:** `percent` 50 stands in for "half the wild animals": only new spawns are halved.
- **Solar panels:** any `light_offset` below 0 that is no eclipse dims the fog and cuts solar panels under it to their rain rate.
- **Cooldown:** `cooldown_days` counts days of 24000 ticks from the firing, so 40 is 40 days, including the event's own duration.

- `{"type":"tax_collector"}` brings a tax collector caravan from the civil settlement. #174 asks for an empire faction's collectors; there is no empire faction yet, so a `CivilSettlement` that is not hostile stands in for it. The step fails, and the scheduler skips the event, when there is no such faction or a caravan or trader is already here.

`tax_collector` (`neutral`, weight 5, cooldown 25 days, 3 colonists, overworld) is the shipped event:

- **Cadence:** a 60-day year holds at most three visits; with an event about every 2 days and a total weight near 20, expect about two.
- **Trade:** the collector sells nothing and buys only gold (ingot, nugget, block, raw gold) and prisoners. It carries 120 to 199 emeralds; value sold beyond that counts as a gift. Trades give goodwill like any caravan's.
- **Ordinary caravans:** their schedule and stock are unchanged. Because only one caravan is in the colony at a time, one that is due waits until the collector has left.

## Pacing and rules

The scheduler maintains a **threat budget** that scales with colony population, colony wealth, days survived, and difficulty:

- `events_enabled` (`true` / `false`, default `true`): enables or pauses automatic random events (forced `/foundry event fire` still runs).
- `events_difficulty` (`"easy"` / `"normal"` / `"hard"`, default `"normal"`): scales the threat budget (`0.65x`, `1.0x`, `1.45x`) and spacing between events.
- `events_min_gap_days` (`0..=30`, default `2`): minimum days between two `threat_big` events so major threats never stack back-to-back.
- `events_narrator` (`"steady"` / `"rising"` / `"chaotic"`, default `"steady"`): pacing style; gaps are before the difficulty scale. `steady`: one event every 2 days; the event files' own weights. `rising`: tension grows over 8 days without a big threat (gap 2.5 to 1.25 days, big 0.25 to 2.0, small 0.5 to 1.5, good 1.5 to 0.5) and a big threat resets it. `chaotic`: random gap of 0.5 to 3.5 days; big and small threats 1.25, neutral 0.75, others 1.0.

## Commands

- `/foundry event list`: shows the season, then every registered event, its category, and whether it is ready, cooling down, or waiting for its season, biome or blocks.
- `/foundry event fire <id> [here]` (op 2): queues an event to fire on the next pass, optionally centred at your current position.
- `/foundry event next` (op 2): displays the next planned event and approximate time until it fires.

## Worked examples

### Example 1: Supply drop (`data/example_pack/foundry_events/supply_drop.json`)

A colony with a bell may get supplies: a bell rings, they drop from the sky at the colony edge, the drop site is marked on the map, and all colonists get a short mood boost:

```json
{
  "category": "good",
  "weight": 1.2,
  "cooldown_days": 5,
  "min_colonists": 2,
  "requires": { "blocks": ["minecraft:bell"] },
  "duration": { "days": 1 },
  "letter": {
    "key": "message.example_pack.supply_drop",
    "fallback": "A supply crate fell near the colony!",
    "kind": "good",
    "sound": "minecraft:block.bell.use"
  },
  "effects": [
    {
      "type": "spawn_items",
      "item": "minecraft:bread",
      "count": [6, 12],
      "crates": true,
      "at": "edge"
    },
    {
      "type": "marker",
      "label_key": "marker.example_pack.supply_drop",
      "label_fallback": "Supply drop",
      "colour": 3066993,
      "duration_hours": 12,
      "at": "edge"
    },
    {
      "type": "mood",
      "thought": "supply_drop_boost",
      "raw": 4,
      "duration_days": 1,
      "targets": "all"
    }
  ]
}
```

### Example 2: Sudden cold snap (`data/example_pack/foundry_events/cold_snap.json`)

In the cold half of the year, in cold country: outdoor temperatures drop by 18 C for 1-2 days, crops stop growing within 64 blocks for as long, and a small pack of frenzied wolves comes to the edge:

```json
{
  "category": "weather",
  "weight": 0.8,
  "cooldown_days": 8,
  "min_colonists": 3,
  "min_wealth": 500.0,
  "seasons": ["autumn", "winter"],
  "biomes": ["#minecraft:is_taiga", "minecraft:snowy_plains"],
  "dimensions": ["minecraft:overworld"],
  "duration": { "days": [1, 2] },
  "letter": {
    "key": "message.example_pack.cold_snap",
    "fallback": "A bitter cold snap has settled over the colony.",
    "kind": "bad"
  },
  "effects": [
    {
      "type": "temperature_offset",
      "delta_c": -18.0
    },
    {
      "type": "crop_effect",
      "action": "growth_stop",
      "radius": 64
    },
    {
      "type": "spawn_mobs",
      "entity": "minecraft:wolf",
      "count": [2, 4],
      "disposition": "frenzied",
      "at": "edge"
    }
  ]
}
```
