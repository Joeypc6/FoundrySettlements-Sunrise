# KIDNAP K11: commands, guide, German and final proof

Final proof is pending. Use a dedicated, fully muted Windows test profile and control socket. Each game slot is at most 10 minutes. If a step needs another slot, resume from a save made in this profile. Record the Foundry source SHA, packed mod hash, and raw chat, log, and screenshot evidence under `evidence/kidnap-*`.
Covers the end-to-end kidnap, Social tab, rumour letter, spy, guarded outpost rescue, rescue mood buffs, save/reload and `/foundry guide captives` proof from `specs/KIDNAP.md` ("Final PC proof").

The scripted start in `tests/pc/kidnap-k11.ps1` raises a residence, prepares the raid pads, and recruits B near the live raiders after the raid begins. It captures the Social and Mood screens and saves the world for the remaining recipe. Check the carry-off message in the run log and inspect both screens before counting the first two steps as passed.

## Prepare the home pad on a fresh scratch world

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
the pad is done, on it, near 0 100 0. Do not repeat pad preparation when resuming or reloading a proof save. Where a recipe says "y=100", the
ground top is 99.

## Setup (2 min)
Usual day/advance_time/heal setup, `/difficulty normal` (NOT peaceful), `/gamemode creative`, and PAD above, then:

    /foundry found Kidnap
    /foundry recruit            (six times; hire no guards)
    /foundry roster

Throughout this recipe, substitute the actual roster names for A and B. Verify both are present and no colonist has a guard job. Then run:

    /foundry kin A B lover
    /foundry config captive_tend_percent 100

Provide at least six recognized home bed slots on the pad (so losing B stays under the 50% mercy rule), and a stockpile chest with emeralds for the spy check:

    /setblock 8 100 6 minecraft:chest
    /item replace block 8 100 6 container.0 with minecraft:emerald 64
    /foundry zone stockpile 8 100 6 8 100 6

## 1. Real kidnap (3 min)
Use the prepared raid site from the Windows driver. A flat home pad alone does not prepare the spawn area. Keep the raid approach and exit loaded, with walkable ground between the raid site and home. Confirm the raid started and reached the raiding phase before downing B.

    /foundry config rescue_downed
    /foundry config rescue_downed false
    /foundry raid barbarian 10
    /foundry debug raid state

Record the previous setting and restore it at the end of the capture attempt, including on failure. This setting applies to the scratch game's rules and prevents automatic bed rescue. Leave the home beds in place. Do not order any colonist to rescue B or pick B up as the player.

    /foundry move B <raider-side x> <walkable y> <raider-side z>

Wait for B to arrive before running `/foundry body down B`. Position B more than six blocks from every standing colonist and within 40 blocks of the approaching raiders, with an open route to their departure point. Keep other colonists away until the carrier exits. If the raid fails to spawn, B dies, or no kidnapper takes B, record the failure and retry from the prepared save. The raid rolls kidnapper roles, so a raid can start successfully without a carrier. A debug `/foundry captive take` run does not count as capture proof.

After the carry-off message, record the roster and the known facts, end the raid if it is still running, and restore the original `rescue_downed` setting.

    /foundry roster
    /foundry captives
    /foundry raid end

PASS: chat shows `B was carried off by raiders!` and B leaves `/foundry roster`. Before the letter is delivered, `/foundry captives` must withhold the camp coordinates and any unrevealed captive status.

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
Before approaching the outpost, keep the player outside its 128-block build radius and load the letter's `x z` columns. Capture the pre-build footprint using the Windows driver's `Save-K11OutpostFootprint before @(x,z) <name>` helper. Capture the same footprint with `built` after the camp and guards appear, before fighting or dismantling anything. Teleport to within 100 blocks of the letter coordinates:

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
- Exactly one B in `/foundry roster` and an empty `/foundry captive truth` response. After loading the old outpost area, there are no entities tagged `foundry_outpost`, and its blocks match the pre-build footprint.
- `/foundry captive truth` is empty (`No captives.`).
- `/foundry guide captives` displays all 6 lines cleanly (and in German when the client language is `de_de`).
- TPS stays at 20 throughout.

Report steps 1-6 PASS/FAIL, screenshots `kidnap-1-social.png` through `kidnap-5-home.png`, and any `foundry:` warning lines from the log.
