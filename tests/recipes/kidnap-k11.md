# KIDNAP K11: commands, guide, German and final proof

Not yet run on the PC. One game, 15 minutes at most. Evidence (raw chat lines, shots) as `evidence/kidnap-*`.
Covers the end-to-end kidnap, Social tab, rumour letter, spy, guarded outpost rescue, rescue mood buffs, save/reload and `/foundry guide captives` proof from `specs/KIDNAP.md` ("Final PC proof").

## PAD: run this at the start of EVERY game, after the usual day/advance_time/heal setup

The test world is not flat. Clear a 65x65 pad around 0 100 0:

    /tp @s 0 100 0
    /fill -32 100 -32 32 106 32 minecraft:air
    /fill -32 107 -32 32 113 32 minecraft:air
    /fill -32 114 -32 32 120 32 minecraft:air
    /fill -32 98 -32 32 99 32 minecraft:stone
    /kill @e[type=minecraft:item]
    /gamerule minecraft:spawn_mobs false
    /weather clear

Any fill that fails (for example "too many blocks") is a setup FAIL: stop and report it. Found the camp only AFTER
the pad is done, on it, near 0 100 0. Everything below takes place on the pad. Where a recipe says "y=100", the
ground top is 99.

## Setup (2 min)
Usual day/advance_time/heal setup, `/difficulty normal` (NOT peaceful), `/gamemode creative`, and PAD above, then:

    /foundry found Kidnap
    /foundry recruit            (six times: A, B, C, D, E, F; hire NO guards)
    /foundry kin A B lover
    /foundry config captive_tend_percent 100

Place at least 6 home beds on the pad (so losing B stays under the 50% mercy rule), and a stockpile chest with emeralds for the spy check:

    /setblock 8 100 6 minecraft:chest
    /item replace block 8 100 6 container.0 with minecraft:emerald 64
    /foundry zone stockpile 8 100 6 8 100 6

## 1. Real kidnap (3 min)
Start a forced raid, move B to the side the raiders approach from (away from A, C, D, E, F so no standing defender is within 6 blocks), and down B:

    /foundry raid barbarian 10
    /foundry move B <raider-side x> 100 <raider-side z>
    /foundry body down B

Wait for a kidnapper raider to pick B up and carry B off the map. If B is freed or dies, repeat with a healed or newly recruited colonist. Once B is carried off:

    /foundry raid end

PASS: chat shows `B was carried off by raiders!` and B leaves `/foundry roster`.

## 2. Social tab and kidnapped mood (1 min)
    /foundry menu A social
    /foundry menu A mood

PASS:
- A's Social tab shows B as `Kidnapped by <faction> (alive)`. Shot `evidence/kidnap-1-social.png`.
- A's Mood tab shows `My lover was kidnapped` (-28). Shot `evidence/kidnap-2-mood.png`.

## 3. Caravan rumour, letter, compass and spy (3 min)
    /foundry caravan
    /foundry captive rumour B

Wait for the caravan's lead trader to show a `?` over their head, then right-click them.

PASS:
- The parchment letter opens with B's name, the captor faction, guard count `N`, `9` days left and coordinates `x z`. Shot `evidence/kidnap-3-letter.png`.
- `/foundry captives` lists the same coordinates, and a lodestone compass named `Camp of B` is in your inventory (`/foundry captive compass B` gives another if needed).
- Click the spy button (`Pay 20 emeralds`) on the letter: 20 emeralds are taken from the stockpile once and the loyalty answer appears on the letter and Social tab.
- Run `/foundry captive sleeper B 0` so this run is loyal (K7b's own proof covers the sleeper turn).
- If a Frontier release on this build is installed, verify the outpost marker also appears on its map.

## 4. Guarded outpost and rescue (3 min)
Teleport to within 100 blocks of the coordinates `x z` from the letter:

    /tp @s <x> 120 <z>

PASS:
- The guarded outpost builds on loaded ground (campfire, palisade with opening, watch post, iron-bars cage with gate, two tents, guards and B inside). Shot `evidence/kidnap-4-camp.png`.
- Defeat all guards, then right-click B to free and escort B home (or teleport back to camp and run `/foundry config debug_captive_speed 20` until B arrives).

## 5. Home again: mood and Social tab (1 min)
    /foundry menu A mood
    /foundry menu B mood
    /foundry menu A social

PASS:
- A's Mood tab shows `My lover came home` (+30) and `My lover was kidnapped` is gone.
- B's Mood tab shows `Rescued from captivity` (+36) and `Kidnapped colonist came home` (+8).
- A's Social tab shows B as partner at home. Shot `evidence/kidnap-5-home.png`.

## 6. Save, reload and guide check (2 min)
    /foundry captive truth
    /foundry guide captives

Save and quit, reload the world, and check `/foundry roster` and `/foundry captive truth`.

PASS:
- One B in `/foundry roster`, no duplicate captive, guards or outpost blocks.
- `/foundry captive truth` is empty (`No captives.`).
- `/foundry guide captives` displays all 6 lines cleanly (and in German when the client language is `de_de`).
- TPS stays at 20 throughout.

Report steps 1-6 PASS/FAIL, screenshots `kidnap-1-social.png` through `kidnap-5-home.png`, and any `foundry:` warning lines from the log.
