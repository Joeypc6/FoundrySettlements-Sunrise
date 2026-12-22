# Crafting: mod recipe support (#713)

Checked offline or read from the code; nothing here is verified in the game yet.

| Recipe type | Batch in a machine | Needs |
| --- | --- | --- |
| Vanilla smelting, blasting, smoking | Yes | |
| `ae2:inscriber` | Yes, presses swap between steps (`craft_pack_tests`) | Live check of the inscriber's slots; time and energy are set in AE2 code, so a dead inscriber is not reported as "No power" |
| `ae2:charger` | No | Slot machine adapter (not in `SLOT_MACHINES`) |
| `powah:energizing` | No for server recipes | Data adapter: ingredient amounts are unknown |
| `advanced_ae:reaction` | No | Fluid handling and a slot machine adapter |
| `ae2:transform`, `ae2:entropy` | No | In-world actions, not a machine |
