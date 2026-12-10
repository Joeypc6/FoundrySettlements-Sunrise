# Weapon family mapping and integration seam

Each JSON file under `data/<namespace>/foundry_weapons` defines a namespaced weapon family. The server reload listeners load families and exact item bindings from `foundry_weapon_bindings`. Lookup also requires the named damage profile in the current damage registry. Missing or invalid data retains native behavior. This slice adds no item registrations and does not change native combat.

The profiles use a representative primary attack at normal quality. Damage is in the reference health scale. Penetration is a fraction and the cooldown is stored at 20 ticks per second, rounded to the nearest tick. The shipped cooldown and penetration columns follow #237; the bow cooldown excludes its separate warm-up. Bow accuracy is sampled at 3, 12, 25 and 40 blocks. Points beyond maximum range define interpolation only. Melee damage estimates and the two-block reach remain provisional. No vanilla item is bound. Vanilla gear, modded gear with no binding, and crossbows keep their existing behavior.

Sources: [weapon formulas](https://rimworldwiki.com/wiki/Weapon), [knife](https://rimworldwiki.com/wiki/Knife), [ikwa](https://rimworldwiki.com/wiki/Ikwa), [longsword](https://rimworldwiki.com/wiki/Longsword), [mace](https://rimworldwiki.com/wiki/Mace), [warhammer](https://rimworldwiki.com/wiki/Warhammer), [breach axe](https://rimworldwiki.com/wiki/Breach_axe), [short bow](https://rimworldwiki.com/wiki/Short_bow), [recurve bow](https://rimworldwiki.com/wiki/Recurve_bow), [greatbow](https://rimworldwiki.com/wiki/Greatbow). The other melee rows are provisional estimates pending equivalent-specific research.

Native behavior today: `camp::is_weapon` recognizes swords and axes; `gear_matches` also accepts bow, crossbow, trident and mace. `ranged::ShotSpec` uses bow 15 blocks/30 ticks and crossbow 18 blocks/45 ticks, with skill-based angular spread. `engine::weapon_stats::melee_pace` reads actual equipped stack attack-speed modifiers and falls back through its caller; it does not use these profiles. `raid_fate::damage_of` currently classifies names separately. Future integration must reconcile damage scaling, equipment components, hands, projectile handling, and these separate call sites; do not overwrite native behavior until it does.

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
