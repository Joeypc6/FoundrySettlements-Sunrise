"""Check the fixture owner and the closed world's horse relation/recovery attachment."""
import argparse
import gzip
import json
import math
from pathlib import Path
import struct
import sys
import uuid
import zlib

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "tools"))
import nbt

OWNER = uuid.UUID("2523ce18-894e-308b-9e74-ba66e669b672")
DIMENSION = "minecraft:overworld"


def require(condition, message):
    if not condition:
        raise ValueError(message)


def uuid_words(words):
    return uuid.UUID(bytes=struct.pack(">4i", *words))


def witness_uuid(text):
    return uuid_words([int(part) for part in text.split(",")])


def level_directory(world):
    return world / "dimensions/minecraft/overworld"


def attachments(world):
    path = level_directory(world) / "data/sunrise/attachments.dat"
    return nbt.read(path)["data"]["foundry_settlements"]


def verify_owner(world, origin, rider):
    camps = json.loads(attachments(world)["camps"]["value"]["json"])
    eligible = [camp for camp in camps if camp["owner"] == OWNER.int
                and sum(colonist["name"] == rider for colonist in camp["colonists"]) == 1]
    require(len(eligible) == 1, "Fixture does not have one matching owned colony.")
    camp = eligible[0]
    heart = camp.get("hall") or camp["center"]
    for x in (origin[0], origin[0] + 8):
        require(max(abs(x // 16 - heart[0] // 16), abs(origin[2] // 16 - heart[2] // 16))
                <= camp["claim_radius"], "Fixture origin or mount is outside the claim.")
    rules = json.loads(attachments(world)["camps"]["value"]["rules"])
    require(not rules.get("horse_riding", False), "Fixture riding rule is already enabled.")
    print(f"fixture owner={OWNER} colony={camp['name']} rider={rider} horse_riding=false")


def region_chunks(path):
    region_x, region_z = map(int, path.stem.split(".")[1:])
    with path.open("rb") as region:
        header = region.read(4096)
        require(len(header) == 4096, f"Truncated entity region header: {path}")
        for index, (location,) in enumerate(struct.iter_unpack(">I", header)):
            if not location:
                continue
            offset, sectors = location >> 8, location & 255
            region.seek(offset * 4096)
            length, codec = struct.unpack(">IB", region.read(5))
            require(offset >= 2 and 1 <= length <= sectors * 4096 - 4, f"Invalid entity region sector: {path}")
            if codec & 128:
                cx, cz = region_x * 32 + index % 32, region_z * 32 + index // 32
                payload = path.with_name(f"c.{cx}.{cz}.mcc").read_bytes()
            else:
                payload = region.read(length - 1)
                require(len(payload) == length - 1, f"Truncated entity region record: {path}")
            decode = {1: gzip.decompress, 2: zlib.decompress, 3: bytes}.get(codec & 127)
            require(decode is not None, f"Unsupported entity region compression {codec & 127}: {path}")
            chunk, _ = nbt._named(decode(payload), 0)
            yield chunk["Entities"]


def walk_entities(entities, parent=None):
    for entity in entities:
        yield entity, parent
        yield from walk_entities(entity.get("Passengers", []), entity)


def verify_saved(world, witness, mounted):
    rider_id = witness_uuid(witness["rider"])
    horse_id = witness_uuid(witness["horse"])
    matches = {rider_id: [], horse_id: []}
    for path in sorted((level_directory(world) / "entities").glob("r.*.*.mca")):
        for roots in region_chunks(path):
            for entity, parent in walk_entities(roots):
                if "UUID" in entity:
                    identity = uuid_words(entity["UUID"])
                    if identity in matches:
                        matches[identity].append((entity, parent))
    require(all(len(found) == 1 for found in matches.values()), "Closed save lacks unique rider/horse entities.")
    rider, vehicle = matches[rider_id][0]
    horse, horse_vehicle = matches[horse_id][0]
    require(rider["id"] == "foundry_settlements:colonist" and horse["id"] == "minecraft:horse", "Wrong saved entity kinds.")
    require(horse_vehicle is None, "Saved horse is itself a passenger.")
    attachment = attachments(world).get("horse_recovery")
    records = json.loads(attachment["value"]["records"]) if attachment is not None else []
    related = [record for record in records if record["dimension"] == DIMENSION
               and (int(record["rider_uuid"]) == rider_id.int or int(record["horse_uuid"]) == horse_id.int)]
    if mounted:
        require(vehicle is horse and len(horse.get("Passengers", [])) == 1, "Closed save lacks the exact mounted pair.")
        require(math.dist(horse["Pos"], witness["position"]) <= 1, "Closed save is not at the frozen horse position.")
        require(len(related) == 1 and int(related[0]["rider_uuid"]) == rider_id.int
                and int(related[0]["horse_uuid"]) == horse_id.int, "Closed save lacks the exact recovery record.")
        order = witness["remainingOrder"]
        order_center = [order[0] + 0.5, order[1], order[2] + 0.5]
        require(2 < math.dist(order_center, horse["Pos"]) <= 16, "Witness does not contain a short remaining order.")
        camps = json.loads(attachments(world)["camps"]["value"]["json"])
        saved_colonists = [colonist for camp in camps for colonist in camp["colonists"]
                           if colonist["uuid"] == rider_id.int]
        require(len(saved_colonists) == 1 and saved_colonists[0].get("order") == {"MoveTo": order},
                "Closed save did not persist the rider's short remaining movement order.")
    else:
        require(vehicle is None and not horse.get("Passengers") and not related,
                "Recovery left a rider, horse passenger, or recovery record in the closed save.")
        require(bool(rider.get("OnGround")) and math.dist(rider["Pos"], witness["position"]) <= 8,
                "Recovered rider did not persist on the ground near the saved position.")
    print(f"closed save mounted={mounted} rider={rider_id} horse={horse_id} recovery_records={len(related)}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("mode", choices=("owner", "mounted", "recovered"))
    parser.add_argument("world", type=Path)
    parser.add_argument("--origin", nargs=3, type=int)
    parser.add_argument("--rider", default="Ada")
    parser.add_argument("--witness", type=Path)
    args = parser.parse_args()
    if args.mode == "owner":
        verify_owner(args.world, args.origin, args.rider)
    else:
        verify_saved(args.world, json.loads(args.witness.read_text(encoding="utf-8-sig")), args.mode == "mounted")


if __name__ == "__main__":
    main()
