# Tool speed, stack data packs, cuts, threats, rescue trips (#522, #230, #221, #157, #86)

Not run yet. Write the result and screenshots on the issue.

1. #522: give a colonist's stockpile a modded pickaxe and order a stone or obsidian break; it digs at the tool's speed, not by hand speed.
2. #230: add a data pack with `data/x/foundry_stacks/a.json` lowering cobblestone to 8 and one bad row; `/reload`; the log names the bad row and a hauler carries 8 per slot. No stack in any chest changes.
3. #221: screenshots of a cow with three cuts on one part, a zombie and an armoured zombie with a cut, gore off.
4. #157: the issue's steps with Sunrise Creatures; for the scorpion, leave one colonist walled off next to it and check a guard still gets the fight job. Down a scorpion, mark it and tame it.
   Scripted: `tests/pc/creatures-157.ps1` (also the elephant pasture, the vulture's owner before and after adoption, the Wild and hunting lists). By hand: the creatures' sounds, and what its `look-*` shots show.
5. #86: `/foundry debug` a kidnapping and reveal the camp (`/foundry captive reveal <name>`); `/foundry menu caravans` at 427x240 lists "Held colonists"; send one lone and one led party; check the captive arrives, the camp's blocks and guards are gone, and save/reload mid-trip.
