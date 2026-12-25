# Health data: body plans and health scales (#217)

Every creature has a **body plan** (its parts and their base hit points) and a **health scale**.

```
part hit points = the plan's base hp x the entity's health_scale x the life stage's health factor
body size       = the entity's body_size x the life stage's size factor
```

A human is health scale 1 and body size 1.

Damage, bleeding, downing, death, corpse HP, baby butcher yield, animal hunger/training `body_size` and Jade animal hover tooltips read this data. Colonists still run on their own BP1 body.

## Entry: `data/<ns>/foundry_health/<name>.json`

```json
{
  "entity": "minecraft:cow",
  "body": "foundry_settlements:quadruped",
  "health_scale": 1.5,
  "body_size": 2.4,
  "life_stages": [ { "stage": "baby", "health_scale": 0.3, "body_size": 0.2 } ],
  "corpse_hp": "auto"
}
```

| field | meaning |
|---|---|
| `entity` | the entity type id; the file name is free |
| `body` | a body plan id |
| `health_scale` | multiplies every part's base hit points; above 0 |
| `body_size` | above 0 |
| `life_stages` | optional; `stage` is `adult`, `juvenile` or `baby`, and both numbers are factors on the entry's own |
| `corpse_hp` | optional; `"auto"` (default) or a number above 0, for the corpse rules (#215) |

A stage an entry does not list uses these factors:

| stage | health | size |
|---|---|---|
| adult | 1 | 1 |
| juvenile | 0.6 | 0.5 |
| baby | 0.3 | 0.2 |

Unknown fields are errors. A file that does not parse, or names an unknown plan, is skipped with a warning in the log.

## Body plan: `data/<ns>/foundry_health/body/<name>.json`

The plan's id is `<ns>:<name>`.

```json
{
  "bleeds": true,
  "parts": [
    { "name": "torso", "hp": 40, "coverage": 1.0, "vital": "torso" },
    { "name": "heart", "hp": 15, "coverage": 0.03, "parent": "torso", "inside": true, "vital": "heart" }
  ]
}
```

| field | meaning |
|---|---|
| `bleeds` | whether wounds lose blood |
| `name` | unique in the plan |
| `hp` | hit points at health scale 1 |
| `coverage` | share of the parent's surface, or of the whole body without a parent; in (0, 1] |
| `parent` | optional; must be listed before this part |
| `inside` | optional; only hit when a blow goes through the parent |
| `vital` | optional group name; the creature dies when every part of the group is destroyed (both lungs: both say `"lung"`) |

A plan needs at least one vital part.

Shipped plans: `humanoid`, `undead_humanoid`, `quadruped`, `bird`, `insect`, `golem`, `slime`, `fish`. The two
humanoid plans are built from the colonist body and cannot be replaced. The other six are ordinary files.

## Overriding

- Put a file at the same path as a shipped one (`data/foundry_settlements/foundry_health/cow.json`), or
- put a file in your own namespace that names the same `entity`. It wins over the mod's own entry.

If two other packs list the same entity, the later one by `namespace:name` wins and the log says so.
`/reload` applies changes.

## Adding a modded creature

1. Pick a plan, or add one under `foundry_health/body/`.
2. Add `data/<yourpack>/foundry_health/<name>.json` with its `entity` id.
3. `/reload`, then `/foundry health <entity>` (operator) shows the plan, scale, size and part hit points.
   `/foundry health <entity> baby` shows a life stage.

## Creatures with no entry

- `health_scale` = the type's default max health / 20.
- `body_size` = its box volume against a player's (0.6 x 0.6 x 1.8), kept within 0.1 to 8.
- The plan is guessed, first match wins:

| the type is | plan |
|---|---|
| in `#foundry:body/<plan>` (a mod's type often tells only its template's size) | that plan |
| in `#minecraft:arthropod` | `insect` |
| in `#minecraft:undead` and at least twice as tall as wide | `undead_humanoid` |
| aquatic (tag or water spawn group) and not undead | `fish` |
| ambient, or a small animal (at most 0.5 wide, taller than wide) | `bird` |
| a monster with a cube-shaped box under 1 block wide | `slime` |
| at least twice as tall as wide | `humanoid` |
| in the `misc` spawn group | `golem` |
| anything else | `quadruped` |

The log names each such creature once per data load. A type with no max health is not a creature.

## For other mods

`foundry_settlements::api::part_hp(host, entity, part, stage)`, `api::body_size(host, entity, stage)` and `api::corpse_hp(host, entity, stage)`.

## Limits

- The data is per entity type: slime and magma cube sizes share one entry.
- Skeleton horses, zombie horses and zoglins use the `quadruped` plan, which bleeds.

# Body parts: `data/<ns>/foundry_body_parts/<name>.json` (#238)

One file per part; its id (`<ns>:<name>`) is the part's item. A file at the same id replaces the shipped row whole.

| field | meaning |
|---|---|
| `efficiency` | share of a natural part while fitted, above 0 |
| `slot` | only for items Foundry does not define itself: `Arm`, `Hand`, `Leg`, `Eye`, `Ear`, `Spine`, `Heart` or `Stomach`. The item can then be fitted like a simple prosthetic |
| `unarmed` | optional fist: `damage`, `damage_type`, `penetration` (0 to 1), `cooldown_ticks` |

`natural_arm` is the fist of an arm with nothing fitted. A fitted part without `unarmed` gives no fist.

A bad row is refused with a log line and the row before it stays. A changed `efficiency` applies to parts fitted after the change.
