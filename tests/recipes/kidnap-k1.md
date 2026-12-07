# KIDNAP K1: captive record and clock

Not yet run on the PC. One game, 10 minutes at most. Evidence (raw chat lines, shots) as `evidence/kidnap-k1-*`.
K1 has no social tab, letter or camp yet (K2, K3, K5, K7); this recipe covers the record, the clock, the fate and the saved state.

## PAD: run this at the start of EVERY game, after the usual day/peaceful/advance_time/heal setup

The test world is not flat. Pale moss carpets keep colonists busy ("Pick up pale_moss_carpet"), and lava in a cave
lights world fires ("vine at -49 43 46, cause Lava"). Clear a 65x65 pad around 0 100 0:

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
Usual day/advance_time/heal setup, `/difficulty normal`, `/gamemode creative`, and PAD above, then:

    /foundry found Kidnap
    /foundry recruit            (six times: A, B, C, D, E, F)
    /foundry config captive_tend_percent 100

## A. Take and read (2 min)
    /foundry captive take B 6
    /foundry roster
    /foundry captives
    /foundry captive truth

PASS: B leaves `/foundry roster` and takes no population slot; `captives` lists B without the faction fate or body; `captive truth` (op) shows B's body and fate.

## B. Age is composable (2 min)
    /foundry captive age B 24
    /foundry captive truth
    /foundry captive age B 24
    /foundry captive truth

PASS: each `age` answers with the hours now on the captive clock; `truth` changes only through wounds and fate, and the two 24 h steps leave the same record as one 48 h step would.

## C. Escape home (2 min)
    /foundry captive take C 6
    /foundry captive fate C escape
    /foundry captive age C 24

PASS: C comes back to `/foundry roster` with the same name, level and look; `captive truth` no longer lists C.

## D. Death (1 min)
    /foundry captive take D 6
    /foundry captive fate D die
    /foundry captive age D 24

PASS: D is not on `/foundry roster`; `captive truth` shows D's fate as dead or no longer lists D; `captives` never shows how D died.

## E. Save and reload (2 min)
Take E (`/foundry captive take E 6`), run `/foundry captive truth`, save and quit, reload the world, run `captive truth` again.

PASS: the same lines; one E, no duplicate record.

Report A-E PASS/FAIL and any `foundry:` warning lines from the log.
