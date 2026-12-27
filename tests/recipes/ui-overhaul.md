# UX1: the window overhaul in the game

**Passed in the game** (runs `uxt2-ui-r14`, `uxt2-lang-r14`, `uxt2-lang-r17`, `uxt2-rank-r14`). Sheet: `docs/evidence/ux1-ui-overhaul.jpg`.

Script: `tests/pc/ux1-tier2-851-856.ps1`, dot-sourced by the maintainer's game driver in a fresh superflat creative world, English, 1280x720 at GUI scale 2; `UXT2_PART` picks the part.
Parts `ui`, `lang` and `rank`. `UXT2_LANGS` lists the languages of `lang`.

| Step | Do | Expected |
|---|---|---|
| 1 | found a settlement of 8 with two huts and some stock; place and press a town hall | its window opens on Home |
| 2 | press every rail icon and every tab with the mouse, long pages once more from their end | each page opens; no text outside the page or on other text, no missing icon; empty lists say what to do |
| 3 | hover the six rail icons | the tooltip names the group and its tabs |
| 4 | open a colonist; press Summary, Health, Mind, Work and Gear and their tabs | the same; Allowed area and the combat device are on Gear |
| 5 | GUI scale 3: town hall, Work, Zones, Stock, Rooms, a colonist's Overview and Gear | every page fits the window |
| 6 | `lang`: German, Turkish and Arabic, every tab of both windows | no cut or overlapping text, no key names; Arabic reads right to left |
| 7 | `rank`: a LAN guest with rank friend opens the town hall, Work, Zones, Orders, Permissions, Stock, Herd and a Gear tab | controls beyond the rank are grey and say "Your rank may not do this." |
| 8 | the guest presses five cells of the Work tab | no priority changes |
