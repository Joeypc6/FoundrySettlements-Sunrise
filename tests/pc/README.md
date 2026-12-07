# In-game proof

`carryon.ps1` is the scripted Carry On scenario (cases a-f); `carryon-run.ps1` runs it with Carry On, then a smoke
run without it. Both need the maintainer's game driver, passed as `-Harness`, which is not part of this repository.

    carryon-run.ps1 -Round <unique number> -Harness <driver.ps1> -Staging <dir> -CarryOn <carryon.smod>

The scenario writes screenshots to `tests/evidence/carryon/` (not committed).
