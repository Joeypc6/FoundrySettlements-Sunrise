# #495 Windows colonist bow proof

Run one case at a time against an exact reviewed native 846e8b1 Windows build. The proof script starts and owns its offscreen client. It requires hashes for the coordinator-approved colocated client and ctl pair and the prepared fixture's level.dat. It uses a fresh private socket, checks its listener PID before sending commands, and records PASS only after an acknowledged quit and verified clean process exit. Keep the phase, including startup and cleanup, within the supervised 600-second slot.

## Prepare each private profile

- Copy the fixture into a fresh isolated profile as `saves/Proof495`. To exercise save compatibility, use a pre-#698 colony copy and record whether its original state loads before staging the arena. Never give the runner an owner or shared profile. Hash the staged level.dat after closing the setup game.
- Use English, cheats, default draft key R and one colonist commanded by the local player. Set peaceful, day, weather clear, no mob spawning or daylight advance, and heal the player. Use creative with the selected hand empty. Mute all 11 sound categories in the private options.txt.
- On a flat floor with no obstructions, stage the archer at (0.5, 100, 0.5), cow at (10.5, 100, 0.5), and player at (0.5, 100, 3.5). These are relative layout coordinates if the colony is elsewhere. The proof moves the player three blocks south of the cow after drafting, so each crosshair check is independently within use reach. Put a broad solid backstop east of the cow at x=15, outside both use lines.
- Tag the sole healthy, undrafted colonist `fs495_archer` and the sole stationary invulnerable cow `fs495_target`. Keep other colonists and cows more than 16 blocks from either player position, and pre-existing arrows out of the loaded area. Equip the colonist with the selected recipe's native bow and exact components in their main hand, and one ordinary arrow in their offhand. Leave no reserve arrows in cargo or accessible stock. The runner checks the offhand count directly and confirms its removal.

## Run

Use a fresh copy for each bow. Substitute the approved paths and hashes.

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File tools/prove_colonist_bow.ps1 -Client E:/build/sunrise-client.exe -Ctl E:/build/sunrise-ctl.exe -Resources E:/resources/26.3 -Profile E:/proof/profile -Evidence E:/proof/short -ClientSha256 <client-hash> -CtlSha256 <ctl-hash> -FixtureSha256 <staged-level-hash> -Colonist Ada -Bow short_bow
```

A passing transcript contains a verified draw against the clicked target UUID, the configured draw duration, an empty pre-click projectile snapshot, one fresh authoritative arrow tracked across its owner query, a fired result, the offhand count changing from one to zero, and clean shutdown. Preserve the transcript, screenshot and game logs. Failures retain the exception and attempt to capture the final body sheet and a screenshot after fixture validation.

Run the offline harness regression with `powershell -NoProfile -ExecutionPolicy Bypass -File tests/bow_proof_mock.ps1 -OutputRoot E:/proof/mock-evidence`. It does not start a game.

For live balance, use a separate fixture with spare arrows and a stationary durable target. Capture server ticks for successive releases and report range and cooldown separately from movement, aim and warm-up. Compare controlled hits against the same target with and without armor. Capture the three rendered player pull stages and idle sprites alongside vanilla for visual comparison.

The bow sprites are drawn by `tools/draw_colony_bows.py`. The 50 existing melee textures are still imported from the approved Tinkers' Construct 1.20.1-3.12.1.231 JAR by `tools/import_tinkers_weapons.py`.
