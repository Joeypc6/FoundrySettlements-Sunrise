"""H1-stable: medievaloak has no `stable` blueprint in MineColonies; borrow the closest wooden style's.

Candidates are the wooden styles that have a stable (hard-coded list). Each candidate's `stable1` palette
(block ids without properties) is scored by Jaccard overlap against medievaloak's `ranch1` + `haul1` palettes;
the best one's `stable1..5` are copied (already converted by import_blueprints.py's `convert()` during H1-styles,
so no re-conversion and no palette remap) to `medievaloak/stable{1..5}.json`, and `styles.json` gains
`"stable": [1,2,3,4,5]` for medievaloak.

Usage: python tools/import_stable.py
"""

import json
import os

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT = os.path.join(ROOT, "data", "foundry_settlements", "foundry_blueprints")
CANDIDATES = ["acacia", "birch", "jungle", "nordic", "original"]
TARGET = "medievaloak"
LEVELS = [1, 2, 3, 4, 5]


def palette(style, name):
    with open(os.path.join(OUT, style, f"{name}.json"), encoding="utf-8") as f:
        return {entry[0] for entry in json.load(f)["palette"]}


def jaccard(a, b):
    return len(a & b) / len(a | b) if a | b else 0.0


def scores():
    ref = palette(TARGET, "ranch1") | palette(TARGET, "haul1")
    return {c: jaccard(palette(c, "stable1"), ref) for c in CANDIDATES}


def main():
    s = scores()
    for c, v in sorted(s.items(), key=lambda kv: -kv[1]):
        print(f"{c:10s} {v:.4f}")
    winner = max(CANDIDATES, key=lambda c: (s[c], -CANDIDATES.index(c)))
    print("winner:", winner)
    for level in LEVELS:
        src = os.path.join(OUT, winner, f"stable{level}.json")
        with open(src, "rb") as f:
            data = f.read()
        with open(os.path.join(OUT, TARGET, f"stable{level}.json"), "wb") as f:
            f.write(data)
    path = os.path.join(OUT, "styles.json")
    with open(path, encoding="utf-8") as f:
        text = f.read()
    styles = json.loads(text)
    entry = styles["styles"][TARGET]
    entry["stable"] = LEVELS
    with open(path, "w", encoding="utf-8", newline="\n") as f:
        f.write(json.dumps(styles, indent=1, ensure_ascii=False) + ("\n" if text.endswith("\n") else ""))


if __name__ == "__main__":
    main()
