"""Adds the window kit's lang keys to en_us.json and de_de.json (idempotent)."""
import json, os
MOD = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
P = "ui.foundry_settlements."
S = "screen.foundry_settlements."
ROWS = [
    # key, English, German
    (P + "tab_overview", "Overview", "Übersicht"),
    (P + "tab_citizens", "Citizens", "Bürger"),
    (P + "tab_permissions", "Permissions", "Berechtigungen"),
    (P + "tab_work_orders", "Work orders", "Bauaufträge"),
    (P + "tab_rooms", "Rooms", "Räume"),
    (P + "tab_stock", "Stock", "Lager"),
    (P + "overview_colonists", "Colonists", "Kolonisten"),
    (P + "overview_happiness", "Happiness", "Stimmung"),
    (P + "overview_food", "Food", "Nahrung"),
    (P + "overview_beds", "Beds", "Betten"),
    (P + "overview_research", "Research", "Forschung"),
    (P + "overview_running", "%s running", "%s laufen"),
    (P + "overview_defence", "Defence", "Verteidigung"),
    (P + "defence_value", "%s guards, %s hostile", "%s Wachen, %s Feinde"),
    (P + "events_title", "Recent events", "Letzte Ereignisse"),
    (P + "events_none", "Nothing yet.", "Noch nichts."),
    (P + "event_died", "%s died", "%s ist gestorben"),
    (P + "event_caravan", "%s's caravan is trading", "Karawane von %s handelt"),
    (P + "event_threats", "%s hostiles near the camp", "%s Feinde nahe dem Lager"),
    (P + "overview_current", "Researching:", "Erforscht:"),
    (P + "overview_no_topic", "None", "Keine"),
    (P + "actions_title", "More pages", "Weitere Seiten"),
    (P + "link_orders", "Orders", "Aufträge"),
    (P + "link_research", "Research", "Forschung"),
    (P + "link_requests", "Requests", "Anfragen"),
    (P + "link_prison", "Prison", "Gefängnis"),
    (P + "citizens_title", "Citizens (%s)", "Bürger (%s)"),
    (P + "citizens_empty", "Nobody lives here yet.", "Hier wohnt noch niemand."),
    (P + "citizens_hint", "Point at a citizen to see them here. Click to open their body sheet.", "Zeige auf einen Bürger, um ihn hier zu sehen. Klicke für sein Körperblatt."),
    (P + "detail_job", "Job: %s", "Beruf: %s"),
    (P + "detail_health", "Health: %s / %s", "Gesundheit: %s / %s"),
    (P + "detail_food", "Food: %s of 100", "Nahrung: %s von 100"),
    (P + "perms_title", "%s permissions", "Rechte: %s"),
    (P + "perms_players", "Named players", "Benannte Spieler"),
    (P + "no_rights", "Your rank may not do this.", "Dein Rang darf das nicht."),
    (P + "prisoner_fed", "Fed %s", "Satt %s"),
    (P + "order_recruit", "Recruit", "Anwerben"),
    (P + "order_persuade", "Persuade", "Überzeugen"),
    (P + "order_release", "Release", "Freilassen"),
    (P + "order_execute", "Execute", "Hinrichten"),
    (P + "ops_short", "Body", "Körper"),
    (P + "arrest_short", "Arrest", "Festnehmen"),
    (S + "window_title", "Foundry Settlements", "Foundry Settlements"),
    (S + "operations_prisoner_lore", "Operate on the prisoner: remove or harvest parts", "Den Gefangenen operieren: Teile entfernen oder entnehmen"),
    (S + "perm_not_enforced", "Not enforced yet", "Wird noch nicht durchgesetzt"),
    ("perm.rank.owner", "Owner", "Besitzer"),
    ("perm.rank.officer", "Officer", "Offizier"),
    ("perm.rank.friend", "Friend", "Freund"),
    ("perm.rank.neutral", "Neutral", "Neutral"),
    ("perm.rank.hostile", "Hostile", "Feindlich"),
]
ACTIONS = [
    ("access_huts", "Access huts", "Hütten benutzen"),
    ("reserved_1", "Reserved (1)", "Reserviert (1)"),
    ("place_huts", "Place huts", "Hütten platzieren"),
    ("break_huts", "Break huts", "Hütten abbauen"),
    ("edit_permissions", "Edit permissions", "Berechtigungen ändern"),
    ("manage_huts", "Manage huts", "Hütten verwalten"),
    ("receive_messages", "Receive messages", "Nachrichten erhalten"),
    ("use_scan_tool", "Use the scan tool", "Scanwerkzeug benutzen"),
    ("place_blocks", "Place blocks", "Blöcke platzieren"),
    ("break_blocks", "Break blocks", "Blöcke abbauen"),
    ("toss_item", "Drop items", "Gegenstände fallen lassen"),
    ("pickup_item", "Pick up items", "Gegenstände aufheben"),
    ("fill_bucket", "Fill buckets", "Eimer füllen"),
    ("open_container", "Open containers", "Behälter öffnen"),
    ("rightclick_block", "Right-click blocks", "Blöcke rechtsklicken"),
    ("rightclick_entity", "Right-click creatures", "Wesen rechtsklicken"),
    ("throw_potion", "Throw potions", "Tränke werfen"),
    ("shoot_arrow", "Shoot arrows", "Pfeile schießen"),
    ("attack_citizen", "Attack citizens", "Bürger angreifen"),
    ("attack_entity", "Attack creatures", "Wesen angreifen"),
    ("reserved_20", "Reserved (20)", "Reserviert (20)"),
    ("teleport_to_colony", "Teleport to the colony", "Zur Kolonie teleportieren"),
    ("explode", "Cause explosions", "Explosionen auslösen"),
    ("reserved_23", "Reserved (23)", "Reserviert (23)"),
    ("reserved_24", "Reserved (24)", "Reserviert (24)"),
    ("rally_guards", "Rally the guards", "Wachen zusammenrufen"),
    ("hurt_citizen", "Hurt citizens", "Bürger verletzen"),
    ("hurt_visitor", "Hurt visitors", "Besucher verletzen"),
    ("map_border", "Show the border on maps", "Grenze auf Karten zeigen"),
    ("map_deaths", "Show deaths on maps", "Tode auf Karten zeigen"),
    ("access_toggleables", "Use levers and doors", "Hebel und Türen benutzen"),
]
ROWS += [("perm.action." + k, e, d) for k, e, d in ACTIONS]


def patch(name, col):
    path = os.path.join(MOD, f"assets/foundry_settlements/lang/{name}.json")
    text = open(path, encoding="utf-8").read()
    data = json.loads(text)
    new = [(r[0], r[col]) for r in ROWS if r[0] not in data]
    if not new:
        return 0
    body = text.rstrip()
    assert body.endswith("}")
    body = body[:-1].rstrip()
    extra = ",\n".join(f"  {json.dumps(k, ensure_ascii=False)}: {json.dumps(v, ensure_ascii=False)}" for k, v in new)
    open(path, "w", encoding="utf-8", newline="\n").write(body + ",\n" + extra + "\n}\n")
    return len(new)


print("en_us", patch("en_us", 1), "de_de", patch("de_de", 2))
