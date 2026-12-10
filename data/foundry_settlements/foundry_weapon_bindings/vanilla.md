# Vanilla held weapons

The IDs are checked against `sunrise-resources/26.3/items.json` with `python -m unittest tools.tests.test_vanilla_weapon_data`; set `SUNRISE_ITEMS_EXPORT` to override the export path.

Melee classifications follow `body::damage_kind`: swords and axes cut; pickaxes, shovels, spears and tridents stab; hoes and maces are blunt. Bow and crossbow projectile attacks stab, matching the shipped `minecraft:arrow` damage source. Trident melee and thrown attacks both stab; the binding uses the melee profile. Bow and crossbow bindings describe projectile attacks: using either as a melee weapon instead follows the blunt melee fallback. Conditional source or attacker effects, including other projectile types and mob bites, remain source-dependent. Penetration remains native for every profile because item, enchantment, and attack-path behavior is not established as uniformly zero.
