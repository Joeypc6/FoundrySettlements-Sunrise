"""ANIMALS H4: multipart animal bed using the prisoner's cot material set."""
import json
import os

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
NS = "foundry_settlements"
MATERIALS = {
    "wood": f"{NS}:block/prison_wood",
    "iron": f"{NS}:block/prison_iron",
    "mattress": f"{NS}:block/prisoner_mattress",
    "blanket": f"{NS}:block/prisoner_blanket",
    "pillow": f"{NS}:block/prisoner_pillow",
    "particle": f"{NS}:block/prisoner_blanket",
}


def box(lo, hi, material, face_materials=None):
    faces = {}
    for side in ("north", "south", "east", "west", "up", "down"):
        key = (face_materials or {}).get(side, material)
        faces[side] = {"texture": f"#{key}"}
    return {"from": list(lo), "to": list(hi), "faces": faces}


def elements():
    parts = []
    for x in (1, 13):
        for z in (1, 13):
            parts.append(box((x, 0, z), (x + 2, 7, z + 2), "wood"))
            parts.append(box((x - 0.2, 3.4, z - 0.2), (x + 2.2, 5.2, z + 2.2), "iron"))
    parts.extend([
        box((1, 3.5, 2.5), (3, 5.5, 13.5), "wood"),
        box((13, 3.5, 2.5), (15, 5.5, 13.5), "wood"),
        box((3, 3.5, 1), (13, 5.5, 3), "wood"),
        box((3, 3.5, 13), (13, 5.5, 15), "wood"),
        box((3, 5.5, 3), (13, 6.5, 13), "wood"),
        box((3, 4.8, 4), (13, 5.5, 4.8), "wood"),
        box((3, 4.8, 6.2), (13, 5.5, 7), "wood"),
        box((3, 4.8, 9), (13, 5.5, 9.8), "wood"),
        box((3, 4.8, 11.2), (13, 5.5, 12), "wood"),
        box((2.5, 6.5, 2.5), (13.5, 8, 13.5), "mattress"),
        box((3, 7.8, 3), (13, 8.5, 12), "blanket"),
        box((4, 8, 11), (12, 9, 13), "pillow"),
    ])
    return parts


def main():
    model = {
        "parent": "minecraft:block/block",
        "textures": MATERIALS,
        "elements": elements(),
    }
    path = os.path.join(ROOT, "assets", NS, "models", "block", "animal_bed.json")
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8", newline="\r\n") as fh:
        json.dump(model, fh, indent=2)
        fh.write("\n")
    print(f"Wrote multipart animal bed model ({len(model['elements'])} parts), reusing cot materials.")


if __name__ == "__main__":
    main()
