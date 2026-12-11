# Vanilla held weapons

The inventory covers the 46 IDs audited against the pinned 26.3 item export. Run `python -m unittest tools.tests.test_vanilla_weapon_data` to check bindings and profiles. Set `SUNRISE_ITEMS_EXPORT` to a prepared `items.json` to also verify the registered IDs.

Melee classifications follow `body::damage_kind`: swords and axes cut; pickaxes, shovels, spears and tridents stab; hoes and maces are blunt. Bow and crossbow projectile attacks stab, matching the shipped `minecraft:arrow` damage source. Trident melee and thrown attacks both stab; the binding uses the melee profile. Bow and crossbow bindings describe projectile attacks: using either as a melee weapon instead follows the blunt melee fallback. Conditional source or attacker effects, including other projectile types and mob bites, remain source-dependent. Penetration remains native for every profile because item, enchantment, and attack-path behavior is not established as uniformly zero.

# Natural mob attacks

`mobs.json` binds entity types (key `entity`, not `item`) to native profiles for their bare attack: biters (`body::damage_kind` list) use `natural_melee_bite`, the creeper explosion uses `natural_blast`, and other unarmed melee mobs use `natural_melee_blunt`. Every number stays `native` (the game decides damage, cooldown, reach); only the injury type is set. Mobs holding a weapon, ranged attackers and mobs not listed keep their current behavior.
