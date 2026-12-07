"""Copies MineColonies' research tree (GPL-3.0, ldtteam) into Foundry Settlements.

MineColonies has no research JSON in its repo: datagen writes it from
`core/generation/defaults/DefaultResearchProvider.java`. This tool parses that file (regex and a
small balanced-parenthesis scanner, no Java run) and writes

  data/foundry_settlements/research/tree.json     branches + 217 nodes
  data/foundry_settlements/research/effects.json  106 effect definitions
  tools/research_report.txt                       counts and every mapping it had to make

The report must print 217 nodes, 106 effects, 4 branches and 68/68/77/4 nodes per branch, or the
tool exits with an error (the tree is not the one the spec was written against).

Usage: python tools/import_research.py MINECOLONIES_SRC
"""

import json
import os
import re
import shutil
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
PROVIDER = "src/main/java/com/minecolonies/core/generation/defaults/DefaultResearchProvider.java"
CONSTANTS = "src/main/java/com/minecolonies/api/research/util/ResearchConstants.java"
BUILDINGS = "src/main/java/com/minecolonies/api/colony/buildings/ModBuildings.java"
CITIZEN = "src/main/java/com/minecolonies/api/util/constant/CitizenConstants.java"

BASE_RESEARCH_TIME = 72  # 60*60/25/2

# MineColonies items Foundry (vanilla only) lacks: replaced by the nearest vanilla item. Listed in the report.
ITEM_MAP = {
    "ModItems.mistletoe": "minecraft:sweet_berries",
    "ModItems.compost": "minecraft:bone_meal",
    "ModItems.ancientTome": "minecraft:enchanted_book",
    "ModBlocks.blockRack": "minecraft:chest",
    "ModItems.sifterMeshString": "minecraft:string",
    "ModBlocks.blockBarrel": "minecraft:barrel",
    "ModBlocks.blockGrave": "minecraft:cobblestone_wall",
    "ModItems.assistantHammer_Diamond": "minecraft:diamond_pickaxe",
    "ModItems.bannerRallyGuards": "minecraft:white_banner",
    "ModItems.chorusBread": "minecraft:chorus_fruit",
    "ModItems.clipboard": "minecraft:writable_book",
    "ModItems.firearrow": "minecraft:arrow",
    "ModItems.irongate": "minecraft:iron_bars",
    "ModItems.woodgate": "minecraft:oak_fence_gate",
    "ModItems.pirateBoots_1": "minecraft:leather_boots",
    "ModItems.pirateBoots_2": "minecraft:chainmail_boots",
    "ModItems.plateArmorHelmet": "minecraft:iron_helmet",
    "ModItems.scimitar": "minecraft:iron_sword",
    "ModItems.scrollHighLight": "minecraft:paper",
}
# Tags: MineColonies' own concrete tag becomes the vanilla item tag set Foundry has.
TAG_MAP = {
    "ModTags.concreteItems": "#foundry_settlements:concrete",
}


def balanced(text, start):
    """Index just past the ')' matching the '(' at `start`; string-aware."""
    depth = 0
    i = start
    in_str = False
    while i < len(text):
        ch = text[i]
        if in_str:
            if ch == "\\":
                i += 1
            elif ch == '"':
                in_str = False
        elif ch == '"':
            in_str = True
        elif ch == "(":
            depth += 1
        elif ch == ")":
            depth -= 1
            if depth == 0:
                return i + 1
        i += 1
    raise ValueError("unbalanced")


def split_args(s):
    """Top-level comma split of an argument list."""
    out, depth, cur, in_str = [], 0, "", False
    i = 0
    while i < len(s):
        ch = s[i]
        if in_str:
            cur += ch
            if ch == "\\":
                i += 1
                cur += s[i]
            elif ch == '"':
                in_str = False
        elif ch == '"':
            in_str = True
            cur += ch
        elif ch in "({[":
            depth += 1
            cur += ch
        elif ch in ")}]":
            depth -= 1
            cur += ch
        elif ch == "," and depth == 0:
            out.append(cur.strip())
            cur = ""
        else:
            cur += ch
        i += 1
    if cur.strip():
        out.append(cur.strip())
    return out


def calls(chain):
    """Yields (method, [args]) for each `.method(args)` in a builder chain."""
    i = 0
    while True:
        m = re.compile(r"\.\s*([A-Za-z_]\w*)\s*\(").search(chain, i)
        if not m:
            return
        open_ = m.end() - 1
        end = balanced(chain, open_)
        yield m.group(1), split_args(chain[open_ + 1:end - 1])
        i = end


def unquote(s):
    m = re.fullmatch(r'"(.*)"', s.strip(), re.S)
    return m.group(1).replace('\\"', '"') if m else s.strip()


def snake(name):
    return re.sub(r"(?<!^)(?=[A-Z])", "_", name).lower()


class Importer:
    def __init__(self, src):
        self.src = src
        read = lambda p: open(os.path.join(src, p), encoding="utf-8").read()
        self.java = read(PROVIDER)
        self.consts = read(CONSTANTS)
        self.buildings = read(BUILDINGS)
        self.citizen = read(CITIZEN)
        self.report = []
        self.unmapped_items = set()
        self.unmapped_tags = set()
        self.building_ids = dict(re.findall(r'(\w+_ID)\s*=\s*"(\w+)"', self.buildings))
        self.effect_ids = {}
        for name, path in re.findall(r'(\w+)\s*=\s*new ResourceLocation\(Constants\.MOD_ID,\s*"([^"]+)"\)', self.consts):
            self.effect_ids[name] = "minecolonies:" + path
        self.citizen_limits = {k: int(v) for k, v in re.findall(r"(CITIZEN_LIMIT_\w+)\s*=\s*(\d+)", self.citizen)}

    # --- names -------------------------------------------------------------------------------
    def building_of(self, arg):
        """`new ResourceLocation(Constants.MOD_ID, ModBuildings.X_ID | "name")` -> building id."""
        m = re.search(r"ModBuildings\.(\w+_ID)", arg)
        if m:
            return self.building_ids[m.group(1)]
        m = re.search(r'MOD_ID,\s*"(\w+)"', arg)
        return m.group(1)

    def effect_id(self, arg):
        arg = arg.strip()
        arg = re.sub(r"^ResearchConstants\.", "", arg)
        m = re.fullmatch(r"ModBuildings\.(\w+)\.get\(\)\.getBuildingBlock\(\)", arg)
        if m:
            # ModBuildings field names that differ from the building ids Foundry (and MineColonies' schematics) use.
            b = {"stonesmelter": "stonesmeltery"}.get(m.group(1).lower(), m.group(1).lower())
            return "minecolonies:effects/blockhut" + b, b
        m = re.search(r'MOD_ID,\s*"([^"]+)"', arg)
        if m:
            return "minecolonies:" + m.group(1), None
        if arg in self.effect_ids:
            return self.effect_ids[arg], None
        raise ValueError("effect " + arg)

    def item_id(self, arg):
        arg = re.sub(r"\.asItem\(\)$", "", arg.strip())
        m = re.fullmatch(r"Items\.(\w+)", arg)
        if m:
            return "minecraft:" + m.group(1).lower()
        if arg in ITEM_MAP:
            return ITEM_MAP[arg]
        self.unmapped_items.add(arg)
        return "minecraft:barrier"

    # --- branches and effects ----------------------------------------------------------------
    def branches(self):
        out = []
        for m in re.finditer(r'new ResearchBranch\((\w+)\)(.*?);', self.java, re.S):
            chain = m.group(2)
            key = {"CIVIL": "civilian", "COMBAT": "combat", "TECH": "technology", "UNLOCK": "unlockable"}[m.group(1)]
            b = {"id": key, "name": "", "time_multiplier": 1.0, "sort": 0, "hidden": False, "type": "default"}
            for meth, args in calls(chain):
                if meth == "setTranslatedBranchName":
                    b["name"] = unquote(args[0])
                elif meth == "setBranchTimeMultiplier":
                    b["time_multiplier"] = float(args[0])
                elif meth == "setBranchSortOrder":
                    b["sort"] = int(args[0])
                elif meth == "setHidden":
                    b["hidden"] = True
                elif meth == "setBranchType":
                    b["type"] = args[0].split(".")[-1].lower()
            out.append(b)
        return out

    def effects(self):
        out = []
        i = 0
        while True:
            j = self.java.find("effects.add(new ResearchEffect(", i)
            if j < 0:
                break
            open_ = self.java.find("(", j)
            end = balanced(self.java, open_)
            inner = self.java[open_ + 1:end - 1]
            m = re.match(r"\s*new ResearchEffect\((.*?)\)\s*(\..*)$", inner, re.S)
            # the ResearchEffect(...) argument can itself contain parens: scan it
            k = inner.find("new ResearchEffect(")
            a_open = inner.find("(", k)
            a_end = balanced(inner, a_open)
            eid_arg = inner[a_open + 1:a_end - 1]
            chain = inner[a_end:]
            eid, unlocks = self.effect_id(eid_arg)
            e = {"id": eid, "name": "", "subtitle": "", "levels": [], "unlocks": unlocks}
            for meth, args in calls(chain):
                if meth == "setTranslatedName":
                    e["name"] = unquote(args[0])
                elif meth == "setTranslatedSubtitle":
                    e["subtitle"] = unquote(args[0])
                elif meth == "setLevels":
                    e["levels"] = [self.number(x) for x in re.findall(r"[-\w.]+", args[0].split("{", 1)[1].rsplit("}", 1)[0])]
            out.append(e)
            i = end
        return out

    def number(self, tok):
        tok = tok.strip()
        if tok.startswith("CitizenConstants."):
            tok = tok.split(".", 1)[1]
        if tok in self.citizen_limits:
            return float(self.citizen_limits[tok])
        return float(tok)

    # --- nodes -------------------------------------------------------------------------------
    def nodes(self):
        start = self.java.index("public Collection<Research> getCivilResearch")
        body = self.java[start:]
        vars_ = {}
        nodes = []
        pat = re.compile(r"(?:(?:final\s+)?Research\s+(\w+)\s*=\s*)?new Research\(")
        pos = 0
        while True:
            m = pat.search(body, pos)
            if not m:
                break
            open_ = m.end() - 1
            end_ctor = balanced(body, open_)
            ctor = split_args(body[open_ + 1:end_ctor - 1])
            rid = re.search(r'MOD_ID,\s*"([^"]+)"', ctor[0]).group(1)
            branch = {"CIVIL": "civilian", "COMBAT": "combat", "TECH": "technology", "UNLOCK": "unlockable"}[ctor[1].strip()]
            stop = body.index(".addToList(r)", end_ctor)
            chain = body[end_ctor:stop]
            n = {
                "id": rid, "branch": branch, "parent": None, "name": "", "subtitle": "", "icon": None, "sort": 1,
                "only_child": False, "no_reset": False, "autostart": False, "instant": False, "hidden": False,
                "building_reqs": [], "research_reqs": [], "costs": [], "effects": [],
            }
            for meth, args in calls(chain):
                if meth == "setParentResearch":
                    n["parent"] = vars_[args[0].strip()]
                elif meth == "setTranslatedName":
                    n["name"] = unquote(args[0])
                elif meth == "setTranslatedSubtitle":
                    n["subtitle"] = unquote(args[0])
                elif meth == "setSortOrder":
                    n["sort"] = int(args[0])
                elif meth == "setOnlyChild":
                    n["only_child"] = True
                elif meth == "setNoReset":
                    n["no_reset"] = True
                elif meth == "setAutostart":
                    n["autostart"] = True
                elif meth == "setInstant":
                    n["instant"] = True
                elif meth == "setHidden":
                    n["hidden"] = True
                elif meth == "setIcon":
                    n["icon"] = self.icon(args)
                elif meth == "addBuildingRequirement":
                    n["building_reqs"].append({"kind": "sum", "buildings": [self.building_of(args[0])], "level": int(args[1])})
                elif meth == "addSingleBuildingRequirement":
                    n["building_reqs"].append({"kind": "single", "buildings": [self.building_of(args[0])], "level": int(args[1])})
                elif meth == "addAlternateBuildingRequirement":
                    names = re.findall(r"new ResourceLocation\([^()]*(?:\([^()]*\))?[^()]*\)", args[0])
                    n["building_reqs"].append({"kind": "alternate", "buildings": [self.building_of(x) for x in names], "level": int(args[1])})
                elif meth == "addResearchRequirement":
                    n["research_reqs"].append(re.search(r'MOD_ID,\s*"([^"]+)"', args[0]).group(1))
                elif meth == "addItemCost":
                    n["costs"].append(self.cost(args))
                elif meth == "addEffect":
                    eid, _ = self.effect_id(args[0])
                    n["effects"].append({"id": eid, "level": int(args[1])})
                else:
                    raise ValueError("unknown builder call " + meth)
            if m.group(1):
                vars_[m.group(1)] = rid
            nodes.append(n)
            pos = stop + 1
        return nodes

    def icon(self, args):
        a = args[0].strip()
        count = int(args[1]) if len(args) > 1 else 1
        m = re.search(r'"textures/icons/research/([\w/]+)\.png"', a)
        if m:
            return {"texture": m.group(1)}
        m = re.fullmatch(r"ModBlocks\.blockHut(\w+)\.asItem\(\)", a)
        if m:
            return {"item": "foundry_settlements:hut_" + m.group(1).lower(), "count": count}
        return {"item": self.item_id(a), "count": count}

    def cost(self, args):
        a = args[0].strip()
        count = int(args[1])
        if a.startswith("ItemTags."):
            return {"tag": "#minecraft:" + a.split(".")[1].lower(), "count": count}
        if a.startswith("ModTags."):
            if a not in TAG_MAP:
                self.unmapped_tags.add(a)
            return {"tag": TAG_MAP.get(a, "#" + a), "count": count}
        return {"item": self.item_id(a), "count": count}


def main():
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    imp = Importer(sys.argv[1])
    branches = imp.branches()
    effects = imp.effects()
    nodes = imp.nodes()
    ids = {n["id"] for n in nodes}
    effect_ids = {e["id"] for e in effects}
    errors = []
    for n in nodes:
        if n["parent"] and n["parent"] not in ids:
            errors.append(f"{n['id']}: parent {n['parent']} missing")
        for e in n["effects"]:
            if e["id"] not in effect_ids:
                errors.append(f"{n['id']}: effect {e['id']} undefined")
        for r in n["research_reqs"]:
            if r not in ids:
                errors.append(f"{n['id']}: research requirement {r} missing")
    per = {}
    for n in nodes:
        per[n["branch"]] = per.get(n["branch"], 0) + 1
    want = {"civilian": 68, "combat": 68, "technology": 77, "unlockable": 4}
    lines = [
        "MineColonies research import (DefaultResearchProvider.java)",
        f"branches: {len(branches)}",
        f"nodes: {len(nodes)}  (civilian {per.get('civilian')}, combat {per.get('combat')}, technology {per.get('technology')}, unlockable {per.get('unlockable')})",
        f"effects: {len(effects)}",
        "",
        "items replaced by a vanilla equivalent:",
    ]
    for k, v in sorted(ITEM_MAP.items()):
        lines.append(f"  {k} -> {v}")
    lines.append("tags mapped:")
    for k, v in sorted(TAG_MAP.items()):
        lines.append(f"  {k} -> {v}")
    lines.append("unresolved items (became minecraft:barrier): " + (", ".join(sorted(imp.unmapped_items)) or "none"))
    lines.append("unresolved tags: " + (", ".join(sorted(imp.unmapped_tags)) or "none"))
    lines.append("consistency errors: " + (str(len(errors)) if errors else "none"))
    lines += ["  " + e for e in errors]
    report = "\n".join(lines) + "\n"
    with open(os.path.join(HERE, "research_report.txt"), "w", encoding="utf-8", newline="\n") as f:
        f.write(report)
    print(report)
    if len(branches) != 4 or len(nodes) != 217 or len(effects) != 106 or per != want or errors or imp.unmapped_items:
        sys.exit("the extraction does not match the spec's counts: rejected")
    # The research icons the tree's nodes name (copied unchanged; NOTICE credits MineColonies, GPL-3.0).
    icons = os.path.join(sys.argv[1], "src/main/resources/assets/minecolonies/textures/icons/research")
    dest = os.path.join(ROOT, "assets", "foundry_settlements", "textures", "icons", "research")
    if os.path.isdir(icons):
        os.makedirs(dest, exist_ok=True)
        for f in sorted(os.listdir(icons)):
            if f.endswith(".png"):
                shutil.copyfile(os.path.join(icons, f), os.path.join(dest, f))
    out = os.path.join(ROOT, "data", "foundry_settlements", "research")
    os.makedirs(out, exist_ok=True)
    for name, data in (("tree.json", {"branches": branches, "nodes": nodes}), ("effects.json", {"effects": effects})):
        with open(os.path.join(out, name), "w", encoding="utf-8", newline="\n") as f:
            json.dump(data, f, indent=1, ensure_ascii=False)
            f.write("\n")


if __name__ == "__main__":
    main()
