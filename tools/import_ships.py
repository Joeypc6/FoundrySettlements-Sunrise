import base64
import collections
import json
import os
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
if not os.environ.get("SUNRISE_RESOURCES") and os.environ.get("SUNRISE_TEST_RESOURCES"):
    os.environ["SUNRISE_RESOURCES"] = os.environ["SUNRISE_TEST_RESOURCES"]
import import_blueprints as ib  # noqa: E402

SHIPS = [
    "small_pirate_ship",
    "medium_pirate_ship",
    "big_pirate_ship",
    "small_norsemen_ship",
    "medium_norsemen_ship",
    "big_norsemen_ship",
]
SPAWNER_TAGS = {"normal", "archer", "boss"}
OUT = os.path.join(ROOT, "data", "foundry_settlements", "raid_ships")


def read_tags(b, primary):
    px, py, pz = primary
    ground_y = 3
    spawners = set()
    for te in b.get("tile_entities", []):
        if (te.get("x"), te.get("y"), te.get("z")) != (px, py, pz):
            continue
        provider = te.get("blueprintDataProvider", {})
        for entry in provider.get("posTagMap", []):
            pos = entry.get("tagPos", {})
            abs_pos = (px + pos.get("x", 0), py + pos.get("y", 0), pz + pos.get("z", 0))
            tags = {t.get("tagName", "") for t in entry.get("tagNameList", [])}
            if "groundlevel" in tags:
                ground_y = abs_pos[1]
            if tags & SPAWNER_TAGS:
                spawners.add(abs_pos)
    return ground_y, spawners


def convert_ship(path, stats):
    b, (sx, sy, sz), shorts, tex, primary = ib.read_blueprint(path)
    ground_y, spawner_set = read_tags(b, primary)
    anchor = [primary[0], ground_y, primary[2]]
    palette, index = [], {}
    early, later, spawners = [], [], []
    for y in range(sy):
        for z in range(sz):
            for x in range(sx):
                i = y * sz * sx + z * sx + x
                if i >= len(shorts):
                    continue
                entry = b["palette"][shorts[i]]
                name, props = entry["Name"], dict(entry.get("Properties", {}))
                props.pop("waterlogged", None)
                if (x, y, z) in spawner_set and name == "minecraft:gold_block":
                    block, props = "minecraft:spawner", {}
                    spawners.append([x, y, z])
                else:
                    got = ib.convert(name, props, tex.get((x, y, z), {}))
                    if not got:
                        stats["skipped:" + name] += 1
                        continue
                    block, props = got
                    if block.startswith("minecraft:") and block[10:] not in ib.VANILLA:
                        stats["unknown:" + block] += 1
                        block, props = ib.real_block(block[10:], props)
                key = (block, json.dumps(props, sort_keys=True))
                if key not in index:
                    index[key] = len(palette)
                    palette.append([block, props])
                (later if ib.late(block) else early).append((x, y, z, index[key]))
                stats["blocks"] += 1
    raw = bytearray()
    for x, y, z, idx in early + later:
        raw += bytes([x, y, z]) + idx.to_bytes(2, "little")
    return {
        "size": [sx, sy, sz],
        "anchor": anchor,
        "palette": palette,
        "parts": base64.b64encode(bytes(raw)).decode(),
        "spawners": spawners,
    }


def main():
    src = sys.argv[1] if len(sys.argv) > 1 else os.environ.get("MINECOLONIES_SRC", "../minecolonies")
    ship_dir = os.path.join(src, "src/main/resources/blueprints/minecolonies/original/decorations/ships")
    os.makedirs(OUT, exist_ok=True)
    stats = collections.Counter()
    total_bytes = 0
    for name in SHIPS:
        bp = convert_ship(os.path.join(ship_dir, f"{name}.blueprint"), stats)
        out = os.path.join(OUT, f"{name}.json")
        text = json.dumps(bp, separators=(",", ":"))
        total_bytes += len(text)
        with open(out, "w", encoding="utf-8", newline="\n") as f:
            f.write(text)
        print(f"  {name}: size={bp['size']} anchor={bp['anchor']} spawners={len(bp['spawners'])} bytes={len(text)}")
    print(f"total {total_bytes / 1024:.1f} KB, {stats['blocks']} blocks")
    for k, v in stats.most_common(20):
        if k != "blocks":
            print(f"  {v:6d} {k}")


if __name__ == "__main__":
    main()
