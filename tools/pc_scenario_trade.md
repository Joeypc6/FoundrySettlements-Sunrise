# PC scenario: traders (RC2) and events (RC3)

Run on the Windows PC (never the VM) with a fresh world, peaceful off for the refugee step. Op level 2.

Setup: `/foundry found Test`, build a stockpile zone with a chest in it (`/foundry zone stockpile ...`), put in
about 100 emeralds, 40 iron ingots, 16 bread. Hire two colonists. Optional: a finished Prison (slaver step) and a
Tavern and a hospital bed (visitor and crash steps).

## RC2 traders
1. `/foundry caravan bulk` - a trader and one or two guards walk in from the colony edge to the stockpile (or the
   Tavern). Chat: "A caravan came to Test ...", then "... is ready to trade".
2. Walk within 12 blocks, `/foundry trade`. Screen: treasury (emeralds), trader info (purse, who talks, buy/sell %),
   their goods on row 2, what the colony can sell on rows 4-5, Back/Close at the bottom.
3. Click a good: the stockpile loses the emeralds and gains the lot within a second. Click an iron ingot: it sells one
   lot (right click sells all); the trader's purse drops; nothing sells for less than an emerald; a trader without
   enough emeralds refuses.
4. `/foundry caravan combat`, `exotic`: different goods and purses. `/foundry caravan slaver` with a prison: the
   captives sit on row 3; buying one locks them in a free cell (`/foundry prisoners`, then
   `/foundry prisoner <name> recruit`). Without a free cell: "No free prison cell for a captive".
5. Wait a day (`/time add 24000`): the caravan walks to the edge and vanishes. Kill a trader: the caravan breaks up
   and goodwill drops (`/foundry guests`).
6. Hirelings: some caravans have one; `/foundry trade` shows "Hire <name>" on row 3 (fee in emeralds), or `/foundry hire`.

## RC3 events
1. `/foundry event wanderer` - walks in, joins on arrival ("joined the camp"), keeps their skill.
2. `/foundry event refugee` - 2-4 pillagers chase them in; the guards fight; once the area is clear and they reach the
   Tavern/stockpile they are "safe", then join after about a minute.
3. `/foundry event crash` - a survivor stands at the edge (chat gives the coordinates). A colonist (doctor first)
   carries them to a hospital bed (any free bed if there is no hospital), they rest, then join or leave.
   `/foundry survivor capture` before the pickup sends them to a prison cell as a captive instead.
4. `/foundry event visitor` (needs a Tavern) - walks to the Tavern; a day later "would join you free:
   `/foundry hire`". Before that, `/foundry hire` charges the fee.
5. Without commands: no event in the first 3 days, then one every 1-3 days of game time, each kind on a cooldown.

Known limit: right-clicking a trader or guest does nothing yet (the SDK's entity-interact hooks do not say which
player clicked); use `/foundry trade`, `/foundry hire`.
