# Biome titles off with Foundry (#335): in-game proof

Profile: Foundry and Traveler's Titles 0.7.0, both built for the same Sunrise pin. A normal world (it needs a desert).

## Script

`tests/pc/titles-335.ps1`, run by the maintainer's game driver with `-World normal -ExtraSmods <travelerstitles.smod>`,
10 minutes at most. Every `TITLES335 ... PASS` line is needed: the desert is entered, `/biometitle minecraft:desert`
answers "Biome titles hidden by Foundry Settlements" (also after Save and Quit), the claim is left and entered again, the
Nether is reached and the log has no error.

Titles are only drawn, so judge the shots in `tests/evidence/titles-335/` by eye:

- `desert-with-foundry-*` and `desert-after-rejoin-*`: no biome title.
- `entering-test-*`: "Entering Test".
- `nether-*`: the dimension title.

## Without Foundry

The control: the biome title must come back. With a driver that can build Traveler's Titles alone, set
`$env:FOUNDRY_TITLES = 'without'` and run the same script; `desert-without-foundry-*` must show "Desert". A driver that
always builds Foundry cannot run it, so then by hand, Traveler's Titles only, new creative world with cheats:

1. `/locate biome minecraft:plains`, teleport there, wait 5 s, `/tt_reload`.
2. `/locate biome minecraft:desert`, teleport there. Expected: the desert title is shown.
3. `/biometitle minecraft:desert`. Expected: a preview of the title, no "hidden by" line.

## Sound (separate, a person listening)

The driver plays no sound, and no command lists played sounds. With sound on and the volume up:

1. Without Foundry, do steps 1 and 2 above and listen as the desert title appears.
2. With Foundry, do the same steps. Expected: no title and none of the sound heard in 1.

If step 1 is silent too, the title has no sound in this setup and step 2 proves nothing about sound.
