# Weapon family mapping and integration seam

Each JSON file under `data/<namespace>/foundry_weapons` defines a namespaced weapon family. The server reload listeners load families and exact item bindings from `foundry_weapon_bindings`. Lookup also requires the named damage profile in the current damage registry. Missing or invalid data retains native behavior. This slice adds no item registrations and does not change native combat.

The profiles use a representative primary attack at normal quality. Damage is in the reference health scale. Penetration is a fraction and the cooldown is stored at 20 ticks per second, rounded to the nearest tick. `damage_type` is the first type in the #237 table and picks the material factor; the optional `second_damage_type` is what one blow in three does instead. The shipped cooldown and penetration columns follow #237; the bow cooldown excludes its separate warm-up. Bow accuracy is sampled at 3, 12, 25 and 40 blocks. Points beyond maximum range define interpolation only. When a colonist looses one of these bows the chance is read between the points; a failed roll sends the arrow over the target, and skill spread applies as well. Melee damage estimates and the two-block reach remain provisional. No vanilla item is bound. Vanilla gear, modded gear with no binding, and crossbows keep their existing behavior.

Sources: [weapon formulas](https://rimworldwiki.com/wiki/Weapon), [knife](https://rimworldwiki.com/wiki/Knife), [ikwa](https://rimworldwiki.com/wiki/Ikwa), [longsword](https://rimworldwiki.com/wiki/Longsword), [mace](https://rimworldwiki.com/wiki/Mace), [warhammer](https://rimworldwiki.com/wiki/Warhammer), [breach axe](https://rimworldwiki.com/wiki/Breach_axe), [short bow](https://rimworldwiki.com/wiki/Short_bow), [recurve bow](https://rimworldwiki.com/wiki/Recurve_bow), [greatbow](https://rimworldwiki.com/wiki/Greatbow). The other melee rows are provisional estimates pending equivalent-specific research.

Native behavior today: `camp::is_weapon` recognizes swords and axes; `gear_matches` also accepts bow, crossbow, trident and mace. `ranged::ShotSpec` uses bow 15 blocks/30 ticks and crossbow 18 blocks/45 ticks, with skill-based angular spread. `engine::weapon_stats::melee_pace` reads actual equipped stack attack-speed modifiers and falls back through its caller; it does not use these profiles. `raid_fate::damage_of` currently classifies names separately. Future integration must reconcile damage scaling, equipment components, hands, projectile handling, and these separate call sites; do not overwrite native behavior until it does.

Native attack research is pinned to Sunrise revision `846e8b1944d5bfce2578a65685952165eb133aee`. The approved calibration in #491 converts comparable native damage to the reference scale by multiplying by 23/6. This is a conversion, not a claim that native attacks have the reference weapon family's other properties. The native engine reads entity attack damage from its entity attribute catalog (`crates/sunrise-sim/src/mobs/type_attributes.rs`); its API test establishes a zombie default of 3 native damage (`crates/sunrise-client/src/cut_layout/game/modding/entity_sections/tests.rs`). That default converts to 11.5 reference damage before runtime attribute changes. It does not establish penetration, a fixed reach, or a complete natural-attack profile. The engine's generic melee goal defaults to a 20-tick interval, but permits overrides and must not be attributed to every mob without verifying its actual goal and attack path (`crates/sunrise-sim/src/mobs/goals/melee.rs`).

| Generic native attack | Verified evidence | Still needed before an exact binding |
| --- | --- | --- |
| Zombie unarmed melee | Default attack attribute 3 native, or 11.5 after calibration | Applicable attack path, damage category, penetration, reach and cooldown for that path |
| Diamond sword | Equipment test identifies base attack damage modifier 6; player base is 1 | Context-specific effective damage and speed, reference category and penetration, reach, and exact handling of stack modifiers |

No new native bindings are shipped from these observations. The profile schema currently requires positive damage, cooldown and range and a penetration value; it cannot represent an unknown value. Item bindings also opt an item into equipment ranking, while the binding format has no entity-attack key. A future change needs a representation that distinguishes unknown fields and exact attack applicability, or complete verified rows, before enabling those bindings. In particular, missing accuracy is not evidence of perfect ranged accuracy. Missing profiles continue to use existing native behavior.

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
