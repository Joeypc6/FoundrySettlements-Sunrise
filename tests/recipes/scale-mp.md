# Many settlements on one server (#867)

Proof for the pace of a day and nights slept away (#864), settlements that stand still while their people are offline
(#864, #865), staggered ticks (#865), and ranks and events of one settlement (#866).

`tests/pc/scale-867.ps1` does all of it on one PC in four runs of at most ten minutes. `SCALE867_PART` picks the run;
each needs a fresh creative superflat world. Parts 1 and 2 start a second client that joins over LAN as `Guest` and is
no operator. The script writes PASS and FAIL lines.

| part | shows |
|---|---|
| 1 | what a guest may do as neutral, visitor, ally, member and officer; an owner's own switches; a cold snap that stops at the neighbour's land |
| 2 | the guest leaves during a raid: food, rest, a body, the raid, the next event and a cow of its settlement stand still, damage does nothing, the host's settlement goes on; the guest returns and all goes on |
| 3 | 1200 ticks a minute; a night slept away in a bed: nobody starves or breaks down, the next event comes nearer but not at once, an absent owner's settlement stands still through it |
| 4 | ticks per second and `/foundry perf` with 10, 20 and 40 running settlements of three colonists and a farm each, then with two raids and a cold snap; a raider cap for one settlement |

## By hand on a dedicated server

1. A and B join and found "Ashford" and "Brook", at least 128 blocks apart. An operator runs `/foundry perf`: both are
   listed, none stands still.
2. Start a raid on Brook (`/foundry raid barbarian 4` as an operator standing there as B), then B disconnects.
   Within a second `/foundry perf` says "1 settlements stand still". Brook's colonists and raiders stop where they are
   and A cannot hurt the colonists. Ashford goes on.
3. B joins again: raid, needs and work go on where they stopped.
4. A: `/foundry rank B member`. B may set schedules and smith orders and use chests in Ashford, but not change ranks
   (`/foundry perm member manage_bills off` is refused). After `/foundry rank B visitor` all of that is refused.
5. Both sleep through a night. Food goes down, nobody wakes up starving, and no event starts within the first minute.

`/foundry config offline_pause false` keeps every settlement running, for a server that wants that.
