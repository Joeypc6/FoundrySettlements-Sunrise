"""BN1: adds the fabrication bench's lang keys to en_us.json and de_de.json (idempotent; appends only)."""
import json
import os

MOD = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
NS = "foundry_settlements"
B = f"ui.{NS}.bench_"
F = f"fabrication.{NS}."
M = f"message.{NS}.fabricate_"
G = f"guide.{NS}.bionics"
ROWS = [
    # key, English, German
    (f"block.{NS}.fabrication_bench", "Fabrication Bench", "Fertigungsbank"),
    (B + "ordered", "On order", "Bestellt"),
    (B + "recipes", "What the bench makes", "Was die Bank herstellt"),
    (B + "empty", "Nothing on order. Press Order below.", "Nichts bestellt. Unten auf Bestellen drücken."),
    (B + "ready", "A smith makes it at a free bench", "Ein Schmied baut es an einer freien Bank"),
    (B + "order", "Order", "Bestellen"),
    (B + "skill", "skill %s", "Können %s"),
    (B + "mat_stick", "%s sticks", "%s Stöcke"),
    (B + "mat_leather", "%s leather", "%s Leder"),
    (B + "mat_iron_ingot", "%s iron", "%s Eisen"),
    (B + "mat_copper_ingot", "%s copper", "%s Kupfer"),
    (B + "mat_redstone", "%s redstone", "%s Redstone"),
    (B + "mat_gold_ingot", "%s gold", "%s Gold"),
    (B + "mat_diamond", "%s diamond", "%s Diamant"),
    (B + "mat_netherite_ingot", "%s netherite", "%s Netherit"),
    (B + "mat_netherite_scrap", "%s netherite scrap", "%s Netheritplatten"),
    (F + "title", "%s - fabrication bench", "%s - Fertigungsbank"),
    (F + "on_order", "Pieces on order: %s", "Bestellte Teile: %s"),
    (F + "work", "Smith skill %s, %s s of work", "Schmiedekönnen %s, %s s Arbeit"),
    (F + "worked_by", "%s is working here", "%s arbeitet hier"),
    (F + "unknown", "The fabrication bench doesn't make that.", "Das stellt die Fertigungsbank nicht her."),
    (F + "full", "That order is full (%s pieces).", "Diese Bestellung ist voll (%s Teile)."),
    (F + "no_bench", "No bench near the town hall", "Keine Bank beim Rathaus"),
    (F + "no_smith", "Needs a smith with skill %s", "Braucht einen Schmied mit Können %s"),
    (f"job.{NS}.fabricate", "Make a %s at the fabrication bench", "%s an der Fertigungsbank herstellen"),
    (f"status.{NS}.why_order_withdrawn", "order withdrawn", "Auftrag zurückgezogen"),
    (M + "row", "%s x%s", "%s x%s"),
    (M + "head", "%s pieces on order, %s benches in reach.", "%s Teile bestellt, %s Bänke in Reichweite."),
    (M + "ordered", "%s on order: %s", "%s bestellt: %s"),
    (M + "unknown", "The bench makes: %s", "Die Bank stellt her: %s"),
    (G, "Prosthetics and bionics", "Prothesen und Bionik"),
    (G + ".0", "Place a Fabrication Bench near the town hall and click it to order parts. Smiths make them from stock.",
     "Stelle eine Fertigungsbank nahe dem Rathaus auf und klicke sie an, um Teile zu bestellen. Schmiede bauen sie aus dem Lager."),
    (G + ".1", "Peg legs and wooden hands need no research. Simple prosthetics need Prosthetics (after Metallurgy, university level 3).",
     "Holzbeine und Holzhände brauchen keine Forschung. Einfache Prothesen brauchen Prosthetics (nach Metallurgy, Universität Stufe 3)."),
    (G + ".2", "Bionic parts need Bionics (with Medicine, university level 4); advanced ones need Advanced Bionics (with a hamlet, level 5).",
     "Bionische Teile brauchen Bionics (mit Medicine, Universität Stufe 4), fortschrittliche Advanced Bionics (mit Weiler, Stufe 5)."),
    (G + ".3", "To fit a part, open a colonist's Operations page and click the body part: a doctor installs it in a bed.",
     "Zum Einsetzen die Operationsseite eines Siedlers öffnen und das Körperteil anklicken: Ein Arzt setzt es im Bett ein."),
]


def main():
    for column, name in ((1, "en_us"), (2, "de_de")):
        path = os.path.join(MOD, "assets", NS, "lang", f"{name}.json")
        with open(path, encoding="utf-8", newline="") as f:
            text = f.read()
        have = json.loads(text)
        add = [(r[0], r[column]) for r in ROWS if r[0] not in have]
        if not add:
            continue
        eol = "\r\n" if "\r\n" in text else "\n"
        body = text.rstrip()
        assert body.endswith("}")
        body = body[:-1].rstrip()
        lines = ("," + eol).join(f"  {json.dumps(k)}: {json.dumps(v, ensure_ascii=False)}" for k, v in add)
        with open(path, "w", encoding="utf-8", newline="") as f:
            f.write(body + "," + eol + lines + eol + "}" + eol)
        json.loads(open(path, encoding="utf-8").read())


if __name__ == "__main__":
    main()
