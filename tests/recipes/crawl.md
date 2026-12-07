# Row 101 crawling PC recipe

Setup: flat ground, `/time set day`, `/gamerule advance_time false`, `/difficulty peaceful`, cheats on.
`/foundry found Crawl` ; `/foundry recruit` ONCE (one colonist = nobody can rescue). Call it A (`/foundry roster`).
If the camp already has several colonists (a town hall start), set every other one to doctor 0 and haul 0
(`/foundry priority <name> doctor 0`, `... haul 0`): a doctor or hauler would carry A and no crawl happens.
Bed 8 blocks east of the camp centre (x y z = the centre):
`/setblock ~8 ~ ~ minecraft:red_bed[facing=east,part=foot]` ; `/setblock ~9 ~ ~ minecraft:red_bed[facing=east,part=head]`
`/foundry move A <centre>` ; wait until A stands there ; `/foundry release A` (so A is free).

(a) legless = downed
1. `/foundry body set A left_leg missing` ; `/foundry body set A right_leg missing`
2. At once: chat "A is down."; `/foundry roster` status "Downed"; `/foundry menu A body` says "Downed: cannot walk".
   Wait 11 s for chat to fade; screenshot from the side: A lies on its back, no legs. `evidence/crawl-downed.png`

(b) crawls to bed when nobody comes
1. About 20 s after (a): status "Crawling"; A is face down, head first, arms reaching in turn, moving toward the bed.
   Screenshot side and front: `evidence/crawl-side.png`, `evidence/crawl-front.png`. F3+B: server box 0.6 high
   (the client outline may stay tall, see gap below).
2. Pace: read A's position twice 10 s apart: about 5-6 blocks (0.6 blocks/s x manipulation).
3. At the bed: chat "A crawled to a bed.", A lies in it. `evidence/crawl-bed.png`

(c) no climbing (optional): repeat (a)+(b) with a one-block wall across the whole way: A does not get over it,
gives up after ~15 s ("Downed"), tries again after ~60 s.

(d) danger (optional): while A waits, `/setblock` fire 1 block west of A: A crawls away at once.

(e) peg leg: walks again
1. `/foundry body set A left_leg peg`
2. At once: status no longer "Downed"; A gets up (out of bed within a few seconds) and walks with the peg,
   slower than before (Moving 30 %) but faster than the crawl. `/foundry move A <centre>`: A walks there.
   Wait 11 s; screenshot `evidence/crawl-peg-walk.png`.
3. Cleanup: `/foundry body heal A` (normal pace again).

(f) reload check: repeat (a), quit and reload mid-crawl, then `/foundry body set A left_leg peg`: A still walks.

Report each step PASS/FAIL with the raw roster/chat line.
Known gap: the SDK cannot put a mob in Pose::Swimming; the prone look is drawn by the citizen model and the low
box comes from `entity_size` (the client only re-asks it when the entity is re-added or its pose changes).
