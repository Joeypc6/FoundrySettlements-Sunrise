"""Check power and fixture block models for intersecting parts and duplicate face area."""
import argparse
import itertools
import json
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
MODEL_DIRECTORY = Path("assets/foundry_settlements/models/block")
POWER = (
    "steam_turbine_lv", "combustion_generator_*", "solar_panel_ulv", "transformer_*",
    "electric_freezer", "electric_furnace", "electric_workshop", "rf_converter",
)
FIXTURES = (
    "battery_buffer_*", "colored_lamp_*", "electric_light_*", "raid_alarm_light_*",
    "hut_barracks", "hut_smith",
)
AXIS_FACES = (("west", "east"), ("down", "up"), ("north", "south"))
EPSILON = 1e-8


def check_model(path):
    elements = json.loads(path.read_text(encoding="utf-8")).get("elements")
    if not elements:
        return None
    if any("rotation" in element for element in elements):
        raise ValueError(f"{path.stem}: rotated elements need a rotation-aware overlap check")

    volumes = []
    faces = []
    for (i, first), (j, second) in itertools.combinations(enumerate(elements), 2):
        overlap = [
            min(first["to"][axis], second["to"][axis]) - max(first["from"][axis], second["from"][axis])
            for axis in range(3)
        ]
        if all(depth > EPSILON for depth in overlap):
            volumes.append((i, j))
        for axis, sides in enumerate(AXIS_FACES):
            if any(depth <= EPSILON for other, depth in enumerate(overlap) if other != axis):
                continue
            for side, boundary in zip(sides, ("from", "to")):
                if (side in first["faces"] and side in second["faces"]
                        and abs(first[boundary][axis] - second[boundary][axis]) <= EPSILON):
                    faces.append((i, j, side))
    return volumes, faces


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--worktree", type=Path, default=ROOT)
    parser.add_argument("--suite", choices=("power", "fixtures", "all"), default="power")
    parser.add_argument("--strict-volume", action="store_true", help="also reject interior volume intersections")
    args = parser.parse_args()
    directory = args.worktree / MODEL_DIRECTORY
    patterns = {"power": POWER, "fixtures": FIXTURES, "all": POWER + FIXTURES}[args.suite]
    checked = 0
    failures = 0
    volume_models = 0
    for pattern in patterns:
        paths = sorted(directory.glob(f"{pattern}.json"))
        if not paths:
            print(f"Missing model matching {pattern}.json")
            failures += 1
        for path in paths:
            result = check_model(path)
            if result is None:
                # Some blockstate aliases refer to a parent model with the actual elements.
                continue
            checked += 1
            volumes, faces = result
            volume_models += bool(volumes)
            if faces or (args.strict_volume and volumes):
                failures += 1
                print(f"{path.stem}: {len(volumes)} volume overlaps {volumes[:3]}, "
                      f"{len(faces)} same-facing coplanar overlaps {faces[:3]}")
    print(f"Checked {checked} multipart models; {failures} findings. "
          f"{volume_models} have volume intersections.")
    return int(failures > 0 or checked == 0)


if __name__ == "__main__":
    raise SystemExit(main())
