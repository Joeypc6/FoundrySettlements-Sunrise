"""Adds the colony sheets' lang keys (stock, orders and zones, trade, operations) to en_us.json and
de_de.json (idempotent)."""
import json, os

MOD = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
P = "ui.foundry_settlements."
ROWS = [
    # key, English, German
    ("sheet_more", "... and %s more", "... und %s weitere"),
    ("sheet_open", "Open", "Öffnen"),
    ("stock_sum", "Kinds: %s, items: %s", "Sorten: %s, Gegenstände: %s"),
    ("zones_workplaces", "Workplaces", "Arbeitsstätten"),
    ("zones_no_workplaces", "No workplaces yet: place a hut block on your land", "Noch keine Arbeitsstätten: setze einen Hüttenblock"),
    ("zones_zones", "Zones", "Zonen"),
    ("zones_no_zones", "No zones yet: /foundry zone <kind> <from> <to>", "Noch keine Zonen: /foundry zone <Art> <von> <bis>"),
    ("zones_sum", "Workplaces: %s, zones: %s", "Arbeitsstätten: %s, Zonen: %s"),
    ("trade_talks", "%s talks for you (level %s)", "%s verhandelt für dich (Stufe %s)"),
    ("trade_rates", "You sell at %s of the value and buy at %s", "Du verkaufst zu %s des Werts und kaufst zu %s"),
    ("trade_leaving", "The caravan is packing up", "Die Karawane bricht auf"),
    ("trade_for_sale", "For sale", "Im Angebot"),
    ("trade_captives", "Captives", "Gefangene"),
    ("trade_workers", "Looking for work", "Suchen Arbeit"),
    ("trade_sell_header", "Sell from the stockpile", "Aus dem Lager verkaufen"),
    ("trade_buy", "Buy", "Kaufen"),
    ("trade_hire_short", "Hire", "Anwerben"),
    ("trade_sell", "Sell", "Verkaufen"),
    ("trade_all", "All", "Alle"),
    ("trade_sell_all_tip", "Sell all %s for %s emeralds", "Alle %s für %s Smaragde verkaufen"),
    ("trade_nothing_to_sell", "Nothing in the stockpile that a trader buys", "Nichts im Lager, das ein Händler kauft"),
    ("ops_ordered", "Ordered operations", "Angeordnete Operationen"),
    ("ops_cancel", "Cancel", "Abbrechen"),
    ("ops_order", "Order", "Anordnen"),
    ("ops_here", "Operations on this part", "Eingriffe an diesem Körperteil"),
    ("ops_none_here", "Nothing can be done to this part", "An diesem Teil ist nichts zu tun"),
]


def patch(name, col):
    path = os.path.join(MOD, f"assets/foundry_settlements/lang/{name}.json")
    text = open(path, encoding="utf-8", newline="").read()
    nl = "\r\n" if "\r\n" in text else "\n"
    data = json.loads(text)
    new = [(P + r[0], r[col]) for r in ROWS if P + r[0] not in data]
    if not new:
        return 0
    body = text.rstrip()
    assert body.endswith("}")
    body = body[:-1].rstrip()
    extra = ("," + nl).join(f"  {json.dumps(k, ensure_ascii=False)}: {json.dumps(v, ensure_ascii=False)}" for k, v in new)
    open(path, "w", encoding="utf-8", newline="").write(body + "," + nl + extra + nl + "}" + nl)
    return len(new)


print("en_us", patch("en_us", 1), "de_de", patch("de_de", 2))
