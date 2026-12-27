# Colony against colony (#85)

Not run yet. Write the result and screenshots on the issue. Two players: A owns "Ashford", B owns "Brook", both online.

One player can check the refused declarations and the defender's side: `tests/pc/pvp-85.ps1`, `$env:PVP_PART` 1 and 2 (it uses `/foundry debug colony <name>`
and `/foundry debug pvpraid <name> <guards>`, both op only).

1. Op: `/foundry config pvp_raids_enabled true`. Both: `/foundry pvpraid optin`.
2. A: `/foundry pvpraid pick <guard>` for three guards, then `/foundry pvpraid launch Brook`.
   Expect on B: warning message and horn.
3. Wait for arrival. Expect: camp fire outside Brook's claim, red boss bar "Raiders of Ashford - <direction>", attackers with the name plate
   flag "Ashford" in one colour, visible without aiming at them. No fighting march yet.
4. After the wait. Expect: a second horn, "The raiders of Ashford are attacking!", attackers walk to a stockpile, Brook's guards fight them,
   civilians show "Sheltering at home". `/foundry rally` (B, op) calls the guards.
5. Door in the way (difficulty Normal or Hard). Expect: it breaks and leaves a repair ghost.
6. Let the attackers hold a stockpile for 30 s. Expect on A: "sacked their stores", then loot arrives at home; camp fire and boss bar gone on B.
7. Repeat and kill or down all attackers. Expect: "beaten back" on A, "leaving with nothing" on B, stores unchanged.
8. Repeat with `/foundry config pvp_allow_arson true` and a wooden wall in the way. Expect: fires start. With `false`: none.
