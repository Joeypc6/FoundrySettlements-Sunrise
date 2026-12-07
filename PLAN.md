# Foundry Settlements: milestone plan

Historical milestone plan. MineColonies content is copied under GPL-3.0 (see NOTICE).
Engine calls stay in `src/engine/` (one place to migrate after a Sunrise API change). Each milestone ends with a PC
scripted run (own profile, offscreen, muted).

## M1 First playable camp (done 2026-12-05)
6-8 colonists, one site: direct orders, priority grid, zones, hunger/sleep, build/haul/farm/cook, a crew
finishes the workshop from carried materials. PC: camp-10 83/83 in 162 s, reload-11 PASS (d46153e, 4aac77f).

## M2 Memory (consistent NPCs)
- One saved record per colonist (server-authoritative, in the world save): name, home bed, workplace,
  profession and level, needs, current task *intent* (job key + carried cargo), relationships, and an event
  log (attacked by, gifts, deaths witnessed, level-ups; capped ring, oldest summarized).
- Rebinding by stable colonist id + entity UUID on join; chunk unload suspends the task with its intent and
  resumes it on load (claims revalidated, cargo kept). Dead colonists leave a memorial record.
- LAN guests see the same state: views go out as server payloads; nothing decided client-side.
- Tests: save/reload/unload round trips of every field; PC reload + unload/reload run.

## M3 Professions with real work loops
Each profession = workplace building + its tools + loop + output, run from the job board:
- Builder (blueprints), Hauler (couriers, stock targets), Farmer (till/plant/harvest/replant, seed reserve),
  Cook (smoker/furnace/campfire meals, ration reserve), Lumberjack (marked trees, replant from saplings),
  Miner (marked vein/shaft with depletion and timed digging, tool wear), Smith (smelting + tool repair/crafting
  through vanilla recipes), Guard (patrol/muster/defend), Researcher (Research Desk, unlocks), Rancher,
  Doctor, and Machine Operator (M5).
- A colonist is hired into a workplace; any eligible colonist can still take permitted jobs (priority grid).
- Tool needs give "No Tool (…)"; tools come from the stockpile and wear.

## M4 Leveling
- Profession XP on confirmed work; levels 1-10 change work speed, haul size, yield (within vanilla rules),
  unlock recipes/abilities (perk pick every few levels per the proposal).
- Buildings level 1-5 by building their next-tier blueprint: more workers, storage, recipes.
- Shown on the colonist's screen and the building's screen; Jade tooltip via an optional Jade integration.

## M5 Mod buildings and machine operators
- A blueprint set per pack mod and per processing machine, each in an optional module loaded only when that
  mod is installed (manifest optional dependency + runtime check), with a vanilla fallback building:
  Iron Furnaces smelter, Iron Chests / Storage Drawers warehouses, Powah power station, AE2 storage &
  crafting hall, GregTech steam-age workshop, Tinkers smeltery, Blood Magic altar room, Ender IO and Sunny
  Evolution facilities.
- Operators load/unload machines only through declared item/energy/fluid capabilities by face, after the
  player authorizes the station; a missing mod or interface shows a clear "unavailable" state.
- Order: Iron Chests + Iron Furnaces (simplest ITEMS), Storage Drawers, Powah, AE2 interfaces, GT steam,
  Tinkers, Blood Magic (needs an LP contract), Ender IO, Sunny Evolution (needs operating contracts).

## M6 Growing settlement, then network of sites
12-24 colonists and two districts (mood, traits, relationships, treatment, research, threats, visitors),
then 48 colonists over three sites with couriers moving real stock; profiling at 8/24/48 before raising caps.

## SDK gaps to watch (sent as UPLOAD REQUESTs once confirmed)
Known/filed: #1339 worker queue (off-thread paths), #4793 server-wide storage.
Candidates to confirm while building: level attachments only address the host's current dimension (camps
overworld-only now); no partner contracts for AE2 grid requests, Blood Magic LP, Sunny Evolution operation.
