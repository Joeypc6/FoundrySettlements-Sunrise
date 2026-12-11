import json
import unittest
from pathlib import Path


ROOT = Path(__file__).resolve().parents[1]
NS = "foundry_settlements"
BEDS = ("double_bed", "double_bedroll", "royal_bed")


def read(path):
    return json.loads((ROOT / path).read_text(encoding="utf-8"))


class DoubleBedDataTests(unittest.TestCase):
    def test_registered_sides_match_models_and_stay_unexposed(self):
        for base, side in [(b, s) for b in BEDS for s in ("left", "right")]:
            name = f"{base}_{side}"
            block = read(f"data/{NS}/sunrise/block/{name}.json")
            states = read(f"assets/{NS}/blockstates/{name}.json")["variants"]
            self.assertEqual(block["template"], "minecraft:white_bed")
            self.assertIs(block["item"], False)
            self.assertIs(block["properties"]["occludes"], False)
            self.assertEqual(block["properties"]["render_shape"], "MODEL")
            self.assertEqual(block["shapes"]["properties"], ["facing", "part"])
            self.assertEqual(len(states), 8)
            self.assertEqual(len(block["shapes"]["values"]), 8)
            for facing, angle in (("north", 0), ("east", 90), ("south", 180), ("west", 270)):
                for part in ("head", "foot"):
                    model_name = f"{name}{part}"
                    state = states[f"facing={facing},part={part}"]
                    self.assertEqual(state["model"], f"{NS}:block/{model_name}")
                    self.assertEqual(state.get("y", 0), angle)
                    model = read(f"assets/{NS}/models/block/{model_name}.json")
                    expected = []
                    for element in model["elements"]:
                        x, y, z = element["from"]
                        xx, yy, zz = element["to"]
                        for _ in range(angle // 90):
                            x, z, xx, zz = 16 - zz, x, 16 - z, xx
                        expected.append([v / 16 for v in (x, y, z, xx, yy, zz)])
                    self.assertEqual(block["shapes"]["values"][f"{facing},{part}"], expected)
            self.assertFalse((ROOT / f"data/{NS}/sunrise/item/{name}.json").exists())
            table = read(f"data/{NS}/loot_table/blocks/{name}.json")
            self.assertEqual(table["pools"], [])

    def test_one_item_places_the_left_pair_and_has_a_recipe(self):
        for base in BEDS:
            item = read(f"data/{NS}/sunrise/item/{base}.json")
            self.assertEqual(item["block"], f"{NS}:{base}_left")
            recipe = read(f"data/{NS}/recipe/{base}.json")
            self.assertEqual(recipe["result"], {"id": f"{NS}:{base}", "count": 1})
            self.assertEqual(read(f"assets/{NS}/items/{base}.json")["model"]["model"], f"{NS}:item/{base}")
            self.assertIn(f"{NS}:{base}", read(f"data/{NS}/sunrise/creative_tab/main.json")["items"])
            for lang in ("en_us", "de_de"):
                names = read(f"assets/{NS}/lang/{lang}.json")
                for key in (f"item.{NS}.{base}", f"block.{NS}.{base}_left", f"block.{NS}.{base}_right"):
                    self.assertIn(key, names)


if __name__ == "__main__":
    unittest.main()
