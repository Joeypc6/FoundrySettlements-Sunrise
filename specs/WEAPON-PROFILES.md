# Weapon family mapping and integration seam

Each JSON file under `data/<namespace>/foundry_weapons` defines a namespaced weapon family. The server reload listeners load families, and item and entity bindings from `foundry_weapon_bindings`. The families load after the damage types of the same reload, and a family whose `damage_type` or `second_damage_type` is not in that registry is refused with an error in the log. Missing or invalid data keeps native behavior. Vanilla items are bound with `native` fields (`vanilla.json`), so the game decides their numbers.

The profiles use the main attack at normal quality in steel. Damage is in the reference health scale, penetration is a fraction, and the cooldown is stored at 20 ticks per second, rounded to the nearest tick. `damage_type` is the first type in the #237 table and picks the material factor; the optional `second_damage_type` is what one blow in three does instead. That type is rolled once, when the hit is captured, and armour, wound and reaction all use it. One in three is Foundry's own simplification of the chances below. Bow cooldown excludes the separate warm-up. Bow accuracy is given at 3, 12, 25 and 40 blocks; points beyond maximum range define interpolation only. When a colonist looses one of these bows the chance is read between the points; a failed roll sends the arrow over the target, and skill spread applies as well.

`names` holds one name pattern per locale with one `%s` for the material's word, and `recipe_pattern` marks a family that is made in every material. `tools/generate_material_weapons.py` turns each such family and each `foundry_materials` row into the item, recipe, binding, model and names.

## Researched attacks

Each weapon's own attacks, base values (steel at normal quality leaves them unchanged), as given on the linked page (read 2026-12-24). Chance is how often the page says that attack is picked; the rest up to 100% are the wielder's fists.

| Weapon | Attack | Type | Damage | Penetration | Cooldown | Chance |
| --- | --- | --- | --- | --- | --- | --- |
| [Knife](https://rimworldwiki.com/wiki/Knife) | handle | blunt | 9 | 13% | 2 s | 6.25% |
|  | blade | cut | 12 | 18% | 1.5 s | 75% |
|  | point | stab | 13 | 20% | 2 s | 6.25% |
| [Gladius](https://rimworldwiki.com/wiki/Gladius) | handle | blunt | 9 | 13% | 2 s | 8.33% |
|  | point | stab | 16 | 24% | 2 s | 37.5% |
|  | edge | cut | 16 | 24% | 2 s | 37.5% |
| [Longsword](https://rimworldwiki.com/wiki/Longsword) | handle | blunt | 9 | 13% | 2 s | 8.33% |
|  | point | stab | 23 | 34% | 2.6 s | 37.5% |
|  | blade | cut | 23 | 34% | 2.6 s | 37.5% |
| [Ikwa](https://rimworldwiki.com/wiki/Ikwa) | handle | blunt | 9 | 13% | 2 s | 6.25% |
|  | handle | poke | 9 | 13% | 2 s | 6.25% |
|  | head | stab | 15 | 22% | 2 s | 37.5% |
|  | edge | cut | 15 | 22% | 2 s | 37.5% |
| [Spear](https://rimworldwiki.com/wiki/Spear) | shaft | blunt | 13 | 20% | 2.6 s | 6.25% |
|  | shaft | poke | 13 | 20% | 2.6 s | 6.25% |
|  | point | stab | 23 | 50% | 2.6 s | 75% |
| [Axe](https://rimworldwiki.com/wiki/Axe) | handle | poke | 9 | 13% | 2 s | 8.33% |
|  | edge | cut | 15 | 22% | 2 s | 75% |
| [Breach axe](https://rimworldwiki.com/wiki/Breach_axe) | handle | blunt | 9 | 13% | 2 s | 6.25% |
|  | handle | poke | 9 | 13% | 2 s | 6.25% |
|  | head | demolish | 7.5 | 11% | 1 s | 75% |
| [Club](https://rimworldwiki.com/wiki/Club) | handle | poke | 9 | 13% | 2 s | 8.33% |
|  | head | blunt | 14 | 21% | 2 s | 75% |
| [Mace](https://rimworldwiki.com/wiki/Mace) | handle | poke | 9 | 13% | 2 s | 8.33% |
|  | head | blunt | 15.7 | 24% | 2 s | 75% |
| [Warhammer](https://rimworldwiki.com/wiki/Warhammer) | handle | poke | 11 | 16% | 2.6 s | 8.33% |
|  | head | blunt | 20 | 30% | 2.6 s | 75% |

How the shipped rows use them:

- `damage` is the damage of the most used attack: the knife's blade, the spear's point, the club's head.
- `penetration` and `cooldown_ticks` are the #237 table's figures. Those are the pages' averages over every attack, fists included, which is why the spear has 41.5% and not its point's 50%.
- The breach axe's demolish attack is a cut here, as the #237 table says.
- `range` is 2 blocks for every melee family. No source gives a reach in blocks: it is Foundry's own value, and no melee code reads it. The reach of a blow comes from the game and `core::raid_move`.

| Bow | Damage | Penetration | Warm-up | Cooldown | Range | Accuracy at 3 / 12 / 25 / 40 |
| --- | --- | --- | --- | --- | --- | --- |
| [Short bow](https://rimworldwiki.com/wiki/Short_bow) | 11 | 16% | 81 ticks | 99 ticks | 22.9 | 75% / 65% / 45% / 25% |
| [Recurve bow](https://rimworldwiki.com/wiki/Recurve_bow) | 14 | 21% | 87 ticks | 99 ticks | 25.9 | 70% / 78% / 65% / 35% |
| [Greatbow](https://rimworldwiki.com/wiki/Greatbow) | 17 | 15% | 120 ticks | 90 ticks | 29.9 | 65% / 85% / 75% / 50% |

One reference tile is one block. How damage, penetration and accuracy work together: [weapon formulas](https://rimworldwiki.com/wiki/Weapon).

## Native behavior

`camp::is_weapon` recognizes swords and axes; `gear_matches` also accepts bow, crossbow, trident and mace. A weapon with no family keeps the bow's 15 blocks/30 ticks or the crossbow's 18 blocks/45 ticks in `ranged::ShotSpec`, with skill-based angular spread. `engine::weapon_stats` reads attack damage and attack speed from the held stack's own modifiers, which the generator derives from these rows. The rows themselves give a blow its damage type and penetration.

Native attack research is pinned to Sunrise revision `846e8b1944d5bfce2578a65685952165eb133aee`. The approved calibration in #491 converts comparable native damage to the reference scale by multiplying by 23/6. This is a conversion, not a claim that native attacks have the reference weapon family's other properties. The native engine reads entity attack damage from its entity attribute catalog (`crates/sunrise-sim/src/mobs/type_attributes.rs`); its API test establishes a zombie default of 3 native damage (`crates/sunrise-client/src/cut_layout/game/modding/entity_sections/tests.rs`). That default converts to 11.5 reference damage before runtime attribute changes. It does not establish penetration, a fixed reach, or a complete natural-attack profile. The engine's generic melee goal defaults to a 20-tick interval, but permits overrides and must not be attributed to every mob without verifying its actual goal and attack path (`crates/sunrise-sim/src/mobs/goals/melee.rs`).

| Generic native attack | Verified evidence | Still needed before an exact binding |
| --- | --- | --- |
| Zombie unarmed melee | Default attack attribute 3 native, or 11.5 after calibration | Applicable attack path, damage category, penetration, reach and cooldown for that path |
| Diamond sword | Equipment test identifies base attack damage modifier 6; player base is 1 | Context-specific effective damage and speed, reference category and penetration, reach, and exact handling of stack modifiers |

No numbers are shipped from these observations: the bound vanilla weapons and mob attacks keep `native` fields, which stand for a value the game decides. Missing profiles continue to use existing native behavior.

| Item ID | Family ID |
| --- | --- |
| `foundry_settlements:steel_knife` | `foundry_settlements:knife` |
| `foundry_settlements:plasteel_knife` | `foundry_settlements:knife` |
| `foundry_settlements:uranium_knife` | `foundry_settlements:knife` |
| `foundry_settlements:jade_knife` | `foundry_settlements:knife` |
| `foundry_settlements:gold_knife` | `foundry_settlements:knife` |
| `foundry_settlements:steel_gladius` | `foundry_settlements:gladius` |
| `foundry_settlements:plasteel_gladius` | `foundry_settlements:gladius` |
| `foundry_settlements:uranium_gladius` | `foundry_settlements:gladius` |
| `foundry_settlements:jade_gladius` | `foundry_settlements:gladius` |
| `foundry_settlements:gold_gladius` | `foundry_settlements:gladius` |
| `foundry_settlements:steel_longsword` | `foundry_settlements:longsword` |
| `foundry_settlements:plasteel_longsword` | `foundry_settlements:longsword` |
| `foundry_settlements:uranium_longsword` | `foundry_settlements:longsword` |
| `foundry_settlements:jade_longsword` | `foundry_settlements:longsword` |
| `foundry_settlements:gold_longsword` | `foundry_settlements:longsword` |
| `foundry_settlements:steel_ikwa` | `foundry_settlements:ikwa` |
| `foundry_settlements:plasteel_ikwa` | `foundry_settlements:ikwa` |
| `foundry_settlements:uranium_ikwa` | `foundry_settlements:ikwa` |
| `foundry_settlements:jade_ikwa` | `foundry_settlements:ikwa` |
| `foundry_settlements:gold_ikwa` | `foundry_settlements:ikwa` |
| `foundry_settlements:steel_spear` | `foundry_settlements:spear` |
| `foundry_settlements:plasteel_spear` | `foundry_settlements:spear` |
| `foundry_settlements:uranium_spear` | `foundry_settlements:spear` |
| `foundry_settlements:jade_spear` | `foundry_settlements:spear` |
| `foundry_settlements:gold_spear` | `foundry_settlements:spear` |
| `foundry_settlements:steel_axe` | `foundry_settlements:axe` |
| `foundry_settlements:plasteel_axe` | `foundry_settlements:axe` |
| `foundry_settlements:uranium_axe` | `foundry_settlements:axe` |
| `foundry_settlements:jade_axe` | `foundry_settlements:axe` |
| `foundry_settlements:gold_axe` | `foundry_settlements:axe` |
| `foundry_settlements:steel_breach_axe` | `foundry_settlements:breach_axe` |
| `foundry_settlements:plasteel_breach_axe` | `foundry_settlements:breach_axe` |
| `foundry_settlements:uranium_breach_axe` | `foundry_settlements:breach_axe` |
| `foundry_settlements:jade_breach_axe` | `foundry_settlements:breach_axe` |
| `foundry_settlements:gold_breach_axe` | `foundry_settlements:breach_axe` |
| `foundry_settlements:steel_club` | `foundry_settlements:club` |
| `foundry_settlements:plasteel_club` | `foundry_settlements:club` |
| `foundry_settlements:uranium_club` | `foundry_settlements:club` |
| `foundry_settlements:jade_club` | `foundry_settlements:club` |
| `foundry_settlements:gold_club` | `foundry_settlements:club` |
| `foundry_settlements:steel_mace` | `foundry_settlements:mace` |
| `foundry_settlements:plasteel_mace` | `foundry_settlements:mace` |
| `foundry_settlements:uranium_mace` | `foundry_settlements:mace` |
| `foundry_settlements:jade_mace` | `foundry_settlements:mace` |
| `foundry_settlements:gold_mace` | `foundry_settlements:mace` |
| `foundry_settlements:steel_warhammer` | `foundry_settlements:warhammer` |
| `foundry_settlements:plasteel_warhammer` | `foundry_settlements:warhammer` |
| `foundry_settlements:uranium_warhammer` | `foundry_settlements:warhammer` |
| `foundry_settlements:jade_warhammer` | `foundry_settlements:warhammer` |
| `foundry_settlements:gold_warhammer` | `foundry_settlements:warhammer` |
| `foundry_settlements:short_bow` | `foundry_settlements:short_bow` |
| `foundry_settlements:recurve_bow` | `foundry_settlements:recurve_bow` |
| `foundry_settlements:greatbow` | `foundry_settlements:greatbow` |
