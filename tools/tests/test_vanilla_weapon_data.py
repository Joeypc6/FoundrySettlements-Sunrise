import json
import os
from pathlib import Path
import unittest


ROOT = Path(__file__).resolve().parents[2]
DATA = ROOT / "data/foundry_settlements"
EXPORT = Path(os.environ.get("SUNRISE_ITEMS_EXPORT", "Z:/AE2Converter-build/sunrise-resources/26.3/items.json"))


class VanillaWeaponDataTest(unittest.TestCase):
    def test_export_coverage_and_profiles(self):
        exported = json.loads(EXPORT.read_text(encoding="utf-8"))
        tiers = ("wooden", "stone", "copper", "iron", "golden", "diamond", "netherite")
        kinds = ("sword", "axe", "pickaxe", "shovel", "hoe", "spear")
        expected = {f"minecraft:{tier}_{kind}" for tier in tiers for kind in kinds}
        expected |= {"minecraft:bow", "minecraft:crossbow", "minecraft:trident", "minecraft:mace"}
        self.assertEqual(len(expected), 46)
        self.assertFalse(expected - exported.keys())
        rows = json.loads((DATA / "foundry_weapon_bindings/vanilla.json").read_text(encoding="utf-8"))
        bindings = {row["item"]: row["profile"] for row in rows}
        self.assertEqual(len(rows), len(bindings))
        self.assertEqual(set(bindings), expected)
        damage_types = json.loads((DATA / "foundry_damage_types/profiles.json").read_text(encoding="utf-8"))
        for item, profile_id in bindings.items():
            namespace, name = profile_id.split(":")
            self.assertEqual(namespace, "foundry_settlements")
            profile = json.loads((DATA / "foundry_weapons" / f"{name}.json").read_text(encoding="utf-8"))
            self.assertEqual(set(profile), {"damage", "damage_type", "penetration", "cooldown_ticks", "range", "accuracy"})
            self.assertIn(profile["damage_type"], damage_types)
            for field in ("damage", "penetration", "cooldown_ticks", "range", "accuracy"):
                self.assertEqual(profile[field], "native", (item, field))
            kind = item.removeprefix("minecraft:")
            injury = "cut" if kind.endswith(("_sword", "_axe")) else "stab" if kind.endswith(("_pickaxe", "_shovel", "_spear")) or kind in ("bow", "crossbow", "trident") else "blunt"
            self.assertEqual(profile["damage_type"], f"foundry_settlements:{injury}", item)


if __name__ == "__main__":
    unittest.main()
