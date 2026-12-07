"""TS4 lang keys (en_us and de_de): spoil lines, warnings, thoughts, the chill-part job, Jade. Safe to run again.
Usage: python tools/ts4_lang.py"""
import json
import os

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
NS = "foundry_settlements"
KEYS = {
    f"tooltip.{NS}.spoil_rotten": ("Rotten", "Verrottet"),
    f"tooltip.{NS}.spoil_frozen": ("Frozen: does not spoil", "Gefroren: verdirbt nicht"),
    f"tooltip.{NS}.spoil_in_fast": ("Spoils in %s (carried: 4x faster)", "Verdirbt in %s (getragen: 4x schneller)"),
    f"tooltip.{NS}.spoil_in": ("Spoils in %s", "Verdirbt in %s"),
    f"tooltip.{NS}.spoil_cold_food": ("Kept fresh by the cold", "Durch die Kälte frisch gehalten"),
    f"tooltip.{NS}.spoil_in_food": ("Spoils in %s", "Verdirbt in %s"),
    f"tooltip.{NS}.span_days": ("%s days", "%s Tage"),
    f"tooltip.{NS}.span_min": ("%s min", "%s Min."),
    f"message.{NS}.part_warn_half": ("A body part in your inventory is going stale.", "Ein Körperteil in deinem Inventar wird alt."),
    f"message.{NS}.part_warn_late": ("A body part in your inventory will rot soon: put it in a freezer.", "Ein Körperteil in deinem Inventar verrottet bald: leg es in eine Kühlung."),
    f"message.{NS}.part_spoiled": ("A body part in your inventory has rotted.", "Ein Körperteil in deinem Inventar ist verrottet."),
    f"message.{NS}.food_spoiled": ("%s %s spoiled in your inventory.", "%s %s in deinem Inventar verdorben."),
    f"message.{NS}.part_cap": ("This world holds no more placed body parts.", "Diese Welt fasst keine weiteren abgelegten Körperteile."),
    f"message.{NS}.part_no_container": ("Body parts do not go in containers: carry it, or place it in a freezer.", "Körperteile gehören in keinen Behälter: trag es oder leg es in eine Kühlung."),
    f"message.{NS}.rot_spoiled": ("%s %s spoiled at (%s %s %s).", "%s %s verdorben bei (%s %s %s)."),
    f"message.{NS}.no_freezer": ("No freezer space for the remains of %s.", "Kein Platz in einer Kühlung für die Überreste von %s."),
    f"thought.{NS}.carrying_rot": ("Carrying rotten remains", "Trägt verrottete Überreste"),
    f"thought.{NS}.rot_stink": ("Rot stink", "Fäulnisgestank"),
    f"job.{NS}.chill_part": ("Carry %s to a freezer", "%s in eine Kühlung tragen"),
    f"message.{NS}.jade_part": ("%s: spoils in %s", "%s: verdirbt in %s"),
    f"message.{NS}.jade_part_frozen": ("%s: frozen, does not spoil", "%s: gefroren, verdirbt nicht"),
    f"message.{NS}.jade_part_rotten": ("%s: rotten", "%s: verrottet"),
    f"message.{NS}.jade_part_warm": ("Not in a freezer: spoiling", "Nicht in einer Kühlung: verdirbt"),
    f"message.{NS}.parts_aged": ("The %s in your hand is now at %s%% rot.", "Das %s in deiner Hand ist jetzt zu %s%% verrottet."),
    f"message.{NS}.parts_aged_none": ("Hold a body part or food that spoils.", "Halte ein Körperteil oder Essen, das verdirbt."),
    f"message.{NS}.jade_carrying_part": ("Carrying %s (%s)", "Trägt %s (%s)"),
}


def main():
    for lang, idx in (("en_us", 0), ("de_de", 1)):
        path = os.path.join(ROOT, "assets", NS, "lang", f"{lang}.json")
        with open(path, encoding="utf-8") as f:
            text = json.load(f)
        for k, v in KEYS.items():
            text[k] = v[idx]
        with open(path, "w", encoding="utf-8", newline="\n") as f:
            f.write(json.dumps(text, indent=2, ensure_ascii=False) + "\n")


if __name__ == "__main__":
    main()
