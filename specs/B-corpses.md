# B-corpses: nothing despawns, corpses rot, burial and cremation, corpse thoughts, stripping

**Part 2 (`B-corpses-2.md`): Graveyard hut and "The Fallen", corpse processing, rot stink, butchering humans (ON by default). Gore setting: section 4b below.** Rows: new proposals 94-101 and 112 (below; the integrator renumbers). Touches FEATURES 13 (memorial), 58/60 (tainted apparel, corpses stripped), 75 and 77 (rot, freezer), 38 (mood). Written 2026-12-06 against main 5d9cb0d. **Docs only.**
Research read: `FEATURES.md`, `MINECOLONIES-PLAN.md`, `specs/research/B-people.md` 3.4, `E-environment.md` section 5, `C-body.md` D6, `C-downed-colonists.md`, `B-1-thoughts.md`, `B-4-death-thoughts.md`, `TS1-temperature.md`, `TS2-rot-ledger.md`, `TS2-deterioration.md`. Code read: `camp.rs::died` (~L850), `garments.rs` (`on_death`, `strip_corpse`, `TAINTED_MOOD`), `beauty.rs` (`"foundry_settlements:corpse"` -25, `cleanliness_of("corpse")` -3), `modules.rs` (`RequestBoard::raise/cancel`, `RequestSource`), `jobs.rs` (`JobKey`, `Action`). `B-downed.md` does **not exist yet**: section 1 states the death event I consume; theme B must match it.

## Wiki facts (fetched 2026-12-06; every number below has one of these sources)

| Tag | Page | Fact |
|---|---|---|
| [Th] | colony-sim wiki "Thoughts" | Observed corpse -4, 0.5 d, stack 3, mult 0.5; nullified by Psychopath, Bloodlust, Cannibal. Observed rotting corpse -6, 0.5 d, stack 5, mult 0.5; nullified by Bloodlust. Buried in sarcophagus +4, 8 d, stack 4, mult 0.5. Colonist died -3, 6 d, stack 5, mult 0.75 (B-4 owns it). Kin died table (below). Colonist left unburied -10, no expiry, stack 1, trigger "a colonist corpse in the open for more than 80000 ticks (4 game days)"; nullified by Psychopath. Funeral (Ideology): disgraceful -3, lackluster -1, good +5, heartwarming +8, all 6 d, stack 3, mult 0.75. Observed corpse: "visible within 4 tiles and not buried or incinerated; blind pawns don't get it". |
| [Co] | colony-sim wiki "Corpse" | Rots after 2.5 days above 0 C, desiccates 2.5 days after that (skeleton). Rotting corpse 2 damage/day, desiccated 70% chance of 1 damage/day. Refrigeration 1..9 C slows rot, freezing stops rot gas and deterioration. Corpse Beauty -50 (verified: the wiki value, lead decision 2026-12-06: use -50). Eaten corpse 5% poisoning. Apparel can be stripped, cannot be re-equipped; most apparel is tainted if worn at death; utility items are not. Pawns with Sight > 0 within 5 tiles of a human corpse get observed-corpse thoughts. The page says only pawns such as nociospheres/metalhorrors leave **no** corpse: raiders, visitors and animals do leave one. Graves 800 ticks, cremation 180 ticks. |
| [Gr] | colony-sim wiki "Grave" | No material cost, 800 ticks (Construction), diggable terrain only (not constructed or stone floors), stores one corpse, accepts human corpses by default (setting can add strangers, animals), v1.0.0: digging 20% longer, burying corpses 2x longer. Beauty: no number (hides the corpse's -50). No burial mood. |
| [Sa] | colony-sim wiki "Sarcophagus" | Cost 60 Stuff (wood/metal/stone), 2400 ticks, Construction 5, HP 250, research Complex furniture, beauty 0 base (the material gives it: marble, jade...), may sit on constructed floors. The page says its burial mood was removed in an early beta, code remains (the Thoughts page still lists +4). |
| [Cr] | colony-sim wiki "Crematorium" | 150 stone + 20 steel + 2 components, 4500 ticks, Construction 4, research **Electricity**, 250 W, corpse 180 ticks (3 s, "with its equipped gear"), apparel/weapons 60 ticks, output nothing, beauty -10, cleanliness -20, animal corpses filtered out by default. |
| [Fu] | `/wiki/Funeral` is 404 | Funeral is Ideology DLC only (a ritual); values only from [Th]. |

Kin rows [Th] (all 30 d, stack 10, mult 0.75, nullified by nothing but the Inhumanized hediff): son/daughter -20, husband/wife -20, fiance(e) -18, lover -16, brother/sister -14, grandchild -12, father/mother -8, niece/nephew -5, half-sibling -5, aunt/uncle -4, grandparent -4, cousin -4, other kin -4. Friend -10 20 d (stack 5, 0.75), Rival +10 10 d. Witnessed ally death -5 2 d (stack 5, 0.75), witnessed outsider's death -3 1 d (stack 1), witnessed family member's death -6 6 d (stack 1). Bonded animal died -8, 20 d.
**Scale:** raw wiki numbers are stored raw and doubled by `thoughts::SCALE` (B-1 O1). Days stay days (D9: 1 the colony sim day = 24000 ticks); a the colony sim tick count becomes `ticks x 0.4` Foundry ticks (B-1), i.e. 60 ticks = 1 s -> 20 ticks = 1 s: a the colony sim job of N ticks lasts N/3 Foundry ticks.

## What the wiki does NOT give (honest list)
* **No grave or cremation mood thought exists on the wiki.** Only the sarcophagus (+4) and the funeral (Ideology). Cremating and burying "work" in the colony sim by *removing* the corpse: it ends observed-corpse, rot and "left unburied". The user asked for grave/cremation thoughts: they stay as **owner decision OD1** (default: none beyond the colony sim).
* Grave beauty/decor: no number. Foundry choice below.
* Who receives "Buried in sarcophagus": not stated. Foundry choice: every colonist that got "Colonist died" for that death.
* Corpse life after desiccation, corpse HP: not on the pages. Foundry choice below.
* The 4 vs 5 tile observation radius (two pages disagree) flagged as OD2. The wiki says "80000 ticks (4 game days)" for "left unburied"; **lead decision: use the tick count** (80000 the colony sim ticks = 1.33 the colony sim days of 60000), scaled to the Foundry day (see section 4). OD3 is resolved.

## 1. Interface from B-downed (what I consume)

> **REVIEW FIX 2026-12-06:** `B-downed.md` now exists and is authoritative. The producer is `Camp::push_corpse_event(CorpseEvent)` into `Camp.rt.corpse_events` (B-downed section 6: `CorpseEvent { id, kind: CorpseKind { Colonist, Hostile, Guest, Prisoner, Animal }, name, ty, human, uuid, pos, at, faction, cause: DeathCause, wearing, killer }`, cap 64, drained each tick by `Camp::corpse_pass`). Read `DeathEvent`/`Dead`/`drain_deaths` below as that type: `Dead::Colonist/Prisoner/Guest/Raider/Animal` = `CorpseKind::Colonist/Prisoner/Guest/Hostile/Animal`, `cause: String` = `DeathCause`, `tick` = `at`; `human` and `ty` come straight from the event. `Camp::on_death(ev, ..)` is called from `corpse_pass` for each drained event, not from `died` directly (so C's `kill_colonist`, B-downed's roll deaths, B-3 execution and B-8 guest deaths all reach it through one queue; `died` only pushes the event).

Original text (kept for the type shapes):
```rust
// theme B (not mine); I only read it
pub struct DeathEvent { pub who: Dead, pub at: Pos, pub cause: String, pub tick: u64 }
pub enum Dead {
    Colonist(ColonistId),            // roster member (already removed by Camp::died; name/garments in the memorial)
    Prisoner(ColonistId),
    Guest(u128),                     // visitor / wanderer / refugee / survivor, entity uuid
    Raider { uuid: u128, ty: String, human: bool },   // event attackers, hostile mobs killed near the camp
    Animal { uuid: u128, ty: String },                // pasture livestock, tamed animals, wild game killed by the camp
}
impl Camp { pub fn drain_deaths(&mut self) -> Vec<DeathEvent>; }   // theme B
```
If B-downed is built later, `Camp::died` (existing) is the only producer and I wrap it: `Camp::on_death(ev, w, now)` (below) is called by `died` and by the guest/raider/animal death handlers. Anything other than a camp-known entity (a wild mob the player killed 200 blocks away) keeps the vanilla drops and leaves no corpse (**scope rule**: corpses exist for entities within `camp.radius + 32` of the camp centre or from an event/guest/pasture list; cost control).

## 2. Corpses: a block plus a camp record (decision)

**Item vs entity vs block: a placed block `foundry_settlements:corpse` plus a saved camp record `Corpse`.**
* Entity: the vanilla death animation removes the entity ~1 s after death and an armour-stand-style stand-in costs entity ticks, breaks on chunk unload, and cannot be walked into a freezer room by a block scan. **Rejected.**
* Dropped item: vanilla despawns dropped items after 5 minutes (TS2-deterioration gap G5). **Rejected** (it is exactly the despawning the user forbids).
* Block: persists with the chunk, is counted by the existing beauty/cleanliness scan (`beauty.rs` already has `"foundry_settlements:corpse"` -25 and `cleanliness_of("corpse")` -3), shows in Jade, can lie in a room and be frozen with the room, is visible to every client, costs no ticks. A colonist **picks it up** (block removed, record `state = Carried(by)`) and **places it** somewhere else. Death position is the nearest free floor cell (up to 3 blocks away; if none, the record is kept `Pending` and drops as soon as a cell is free, never lost).
* The block model has 3 variants by block state `stage = fresh|rotting|skeleton` and `size = human|small|large` (animal bodies; 6 models, cuboids, no gore: a person lying wrapped/covered in the colonist's skin colour, a plain white skeleton for `skeleton`). Textures by script (`tools/make_corpse.py`, colonist skin from the camp's look when known, else a neutral cloak); `art direction: no gore` as BN2.

```rust
// src/core/corpses.rs (new, pure, no World)
pub enum Origin { Colonist, Prisoner, Guest, Raider, Animal }
pub enum State { Lying, Carried(ColonistId), Buried(Pos), Cremated, Pending }
pub struct Corpse {
    pub id: u32, pub name: String, pub ty: String /*entity type or "player"*/, pub origin: Origin,
    pub human: bool,                 // humanlike: observed-corpse and left-unburied apply only to these [Co]
    pub colonist: Option<u32>,       // roster id (for kin/friend bookkeeping and the memorial)
    pub died: u64, pub pos: Pos, pub state: State,
    pub rot: f32,                    // 0..1 fresh -> rotting; 1..2 rotting -> desiccated (see below)
    pub worn: Vec<Garment>,          // tainted on death (garments::on_death); empty after stripping
    pub faction: Option<u8>,         // raiders: for B-2 goodwill, irrelevant here
}
pub enum Stage { Fresh, Rotting, Skeleton }
pub const ROT_START_DAYS: f32 = 2.5;      // [Co]
pub const DESICCATE_DAYS: f32 = 2.5;      // [Co] after rotting starts
pub const SKELETON_LIFE_DAYS: f32 = 10.0; // [unsourced Foundry choice] cap on server clutter
pub fn stage(c: &Corpse) -> Stage;                       // rot < 1 Fresh, < 2 Rotting, else Skeleton
pub fn advance(c: &mut Corpse, rate: f32, dt: u64);      // rot += rate * dt / (days*24000) per phase
pub fn rate(temp_c: f32) -> f32;                         // = perish::rate (TS2): 0 at <= 0 C, T/10 up to 10, 1 above
pub fn observed_kind(c: &Corpse) -> Option<Observed>;    // Fresh -> ObservedCorpse, Rotting -> ObservedRotting, Skeleton None, !human None
```
**Rot (user 1, TS lane).** Rot uses the **TS2 ledger curve** (`perish::rate`: 0 at or below 0 C, linear 0..1 across 0..10 C, 1 above; shape unverified on the wiki, which only says "refrigeration 1..9 C slows rot, freezing stops it" [Co]). `Corpse.rot` goes 0 -> 1 over 2.5 days (Fresh -> Rotting) and 1 -> 2 over the next 2.5 days (Rotting -> Skeleton) [Co]. Temperature comes from the same lookup TS2's ledger uses for a container at a position (`Camp::temp_at(w, pos)`: room `t_c` else outdoor; an ice box's inner temperature when the corpse lies inside one, TS3), via one thin wrapper `Camp::rot_temp(w, pos)` that TS2 section 3 already defines for containers; **I take the interface from TS2/TS1 and add nothing**. Corpses are advanced in TS2's 120-tick pass beside the container lots (`Ledger.corpses` section 5 of TS2 is **replaced by `Camp.corpses`**: TS2 gets the thin `needs_freezer(corpse)` predicate only; see Integrator hooks). A corpse in a below-0 C room (freezer) or an ice box does not rot; at 5 C it rots at half speed (rate 0.5).
* **Skeleton**: no observed-corpse thought, no filth; beauty -50 -> -5 [lead decision: fresh/rotting corpse -50 as on the wiki; skeleton -5 stays a Foundry choice, [Co] says only that desiccated corpses stop mood/filth]. After `SKELETON_LIFE_DAYS` (10) the block is broken and the record removed ([Co] gives 70% x 1 damage/day; HP unknown; **unsourced** constant). Rotting corpses also take damage in the colony sim ([Co] 2/day); folded into this life.
* **Cap**: `MAX_CORPSES = 96` per camp; past it the oldest Skeleton, then the oldest non-colonist Rotting corpse is removed first (never a colonist's; `Pending` colonist corpses kept).
* **Non-humans** (animals, zombie/skeleton mobs): `human = false`: they rot and lie as blocks, are never hated (no observed thought: [Th]'s wording says "human corpse" on the Corpse page), count in beauty. A dead pasture animal can be butchered later (outside this spec).
* **Persistence**: `Camp.corpses: Vec<Corpse>` saved (`#[serde(default)]`); the block is rebuilt from the record when its chunk loads and the block is missing (`corpses::reconcile`, 1 query/corpse/pass, 8 per pass).
* **Beauty/cleanliness**: **corpse beauty = -50 (lead decision, the wiki value; REVIEW FIX: `beauty.rs` line `("foundry_settlements:corpse", -25.0)` must become `-50.0`, a one-line code change for the implementer; `cleanliness_of("corpse")` -3 stays).** Grave +0.5/+1.0 still hides it. Bile and gas are not built (TS2 already drops them).

**Death routine** (`Camp::on_death`, new, called from `camp.rs::died` after the memorial and from the guest/raider/animal handlers):
1. Make the record, place the block at the nearest free floor cell, leave the entity's vanilla drops (weapons, vanilla items) where they are.
2. For a colonist: `worn` = the tainted garments `died()` returns today (they were dropped as items at the body; now they stay **on the corpse** until stripped, so a stripped piece is an item only when someone strips). The memorial still stores the underwear-only apparel (unchanged).
3. Call B-4's `on_colonist_died / on_guest_died` (thoughts at death) unchanged.
4. Raise the burial request (section 4) if no grave/crematorium accepts it.

## 3. Burial and cremation

### Blocks (owned: `tools/make_burial.py`, blockstates, models, recipes, lang)
| Block | Place | Cost | Beauty | Notes |
|---|---|---|---|---|
| `foundry_settlements:grave_plot` | marker for a grave to dig (what the player places or the cemetery zone designates) | hand recipe 1 `dirt` [Gr: no material cost; the dirt is the minimum for an item] | 0 | on diggable terrain only (dirt, grass, podzol, coarse dirt, sand, gravel, clay, mud, snow: **not** stone, planks or other constructed floors) [Gr] |
| `foundry_settlements:grave` | dug grave: an earth mound with a small wooden cross; empty, then `occupied=true` shows the mound with a plank | made only by the dig job from the plot | **+0.5** empty, **+1.0** occupied (Foundry beauty scale; [Gr] gives no number: **Foundry choice**, a grave is slightly pleasant, it "hides" the -25 corpse) | holds one corpse |
| `foundry_settlements:sarcophagus_{stone,wood,iron}` | stone-brick / log / iron-block coffin lid on a base, state `occupied` | **8** stone bricks / planks / iron ingots [Foundry choice for [Sa] "60 stuff"], plus a hand recipe; **colonists use it only after research Complex furniture** (gate on the job, like BN1: the block can always be crafted) | stone **+3**, wood **+1.5**, iron **+2** per unit (**Foundry choice**: [Sa] base beauty 0 with material bonus; marble/jade analogues) | holds one corpse; may stand on any floor [Sa] |
| `foundry_settlements:crematorium` | 2x1 stone furnace with chimney; the bottom-left cell dirty | 8 stone bricks + 2 iron ingots + 1 redstone [Foundry choice for [Cr]'s 150 stone + 20 steel + 2 components] | **-10** (the Foundry scale for the block is -10 [Cr], same as its the colony sim number: Foundry's `beauty_of` uses the colony sim magnitudes) | cleanliness **-20 -> -3 per piece on the Foundry scale** (existing `cleanliness_of` convention maps the colony sim -20 to a custom entry: **OD4**) |
Beauty entries go into `beauty.rs` `PRESETS`/`cleanliness_of` (one hunk each) so room scoring picks them up.

### Research gates (H2 `TOPICS`)
* **Complex furniture** (new `TOPICS` row, [Sa]): unlocks colonists burying into sarcophagi.
* **Electricity** ([Cr]): a **later** topic: unlocks the crematorium job. Foundry has no power grid yet (M5 mod-energy contracts), so until M5 the crematorium burns **1 coal or charcoal per 3 corpses** (one burn = 72 ticks = 180 the colony sim ticks [Cr] x 0.4, item `coal`/`charcoal`, hauler-fed through the request board like the TS1 fireplace) **[Foundry choice replacing 250 W]**; once M5 lands it draws 250 W instead (a hook `energy::draw(250.0)`, outside this spec). Both gates use `research.has("Complex furniture")` / `has("Electricity")` in the camp.rs job-gate match (the same line BN1 extends).

### Jobs (`jobs.rs`, owned lines only; planner in `src/core/burial.rs`)
All use claims (`claims.rs`) so one colonist takes one corpse / one grave.
* `JobKey::DigGrave { plot: Pos }` (`Work::Haul`; **Foundry choice**: the colony sim uses Construction, but no separate Construction work column exists for a free trivial job; sarcophagi are built through normal blueprint orders): walk to the plot, `Stage::timed(plot, Action::DigGrave { plot }, 16 s = 320 ticks)`. **16 s = 800 the colony sim ticks (13.33 s) x 1.2** [Gr: "v1.0.0 made digging graves take 20% longer"]; ticks scale by speed of the digger (`work_speed_for(General)`). Result: `grave_plot` -> `grave`.
* `JobKey::Bury { corpse: u32, target: Pos }` (`Work::Haul`): stages (a) walk to the corpse, `Action::PickUpCorpse` (block removed, record `Carried(self)`, **20 ticks**, Foundry choice), (b) carry at **0.8** the carrier's move speed [same value as C-downed's carry; speccer choice], (c) walk to `target` (grave or sarcophagus), (d) `Action::Inter { target }` timed **2 x 40 ticks = 80 ticks** (Foundry's 2 s as the base; [Gr] says burying takes 2x longer since 1.0, the base is not on the wiki: **unsourced**), result: block `occupied=true`, record `Buried(target)`, corpse block gone. A carrier that is interrupted or dies drops the corpse where they stand (record `Lying`, block placed).
* `JobKey::Cremate { corpse: u32, crem: Pos }` (`Work::Haul`): same pick up/carry, then `Action::Burn { crem }` timed **72 ticks** (180 the colony sim ticks [Cr] x 0.4) with a fuel item consumed before; the corpse and its remaining `worn` garments are destroyed together [Cr "cremated with its equipped gear"]; state `Cremated`, record removed after the thoughts.
* **Choice of target** (`burial::pick(camp, corpse) -> Option<Target>`), [Gr]/[Cr] rules:
  1. Colonist corpses: a free sarcophagus (if researched) beats a free grave beats a free dug plot; nearest first within a tie class. Never the crematorium unless the player flags "cremate colonists" (hall settings; default **off**).
  2. Other human corpses (guest, prisoner, raider): graves/sarcophagi accept them **only if the camp setting `bury_strangers` is on** [Gr: the setting accepts strangers]; default **off**; crematorium accepts them by default [Cr "animals filtered out by default"]. Without a crematorium they lie and rot (request below).
  3. Animals: no grave; crematorium only if `crem_animals` is on (default off [Cr]); else lie and rot until skeleton. Small animals under 0.5 blocks hitbox skip the request.
  4. Plots: when there is a corpse and no free `grave` but a **Cemetery zone** (new `ZoneKind::Cemetery`, painted like a farm) with a free diggable cell (checkerboard: every second cell so graves are walkable-apart), a colonist `DigGrave`s one on demand (creates a plot then digs it). Without a Cemetery zone, `grave_plot` blocks the player placed are used.
* **Priority**: Burying is `Work::Haul` at the colonist's Haul priority; a corpse older than **1 day** is raised one step (so they do not rot in a queue) **[Foundry choice]**; everyone with Haul 0 ignores it. Corpses inside a **freezer room** (below 0 C) or an ice box are not carried unless the player marks them "bury" (so freezing is a choice, TS3 rule).
* A corpse the colonist is **assigned to ignore** (`ignore` flag on the record, set from the Jade/corpse screen, e.g. to keep a body for organ harvest by BP2): skipped by `pick`.

### Request board (user 2b)
`RequestSource::Corpse(u32)` (new variant in `modules.rs`), kind `Item`, item `"foundry_settlements:grave"` qty 1, `Reason::Note("%s needs a grave: paint a cemetery zone, place a grave or build a crematorium")` (key `message.foundry_settlements.burial_request`). Raised once per corpse by `burial::raise_requests` (each social pass) **iff** `pick(...)` is None for a human corpse older than **0.25 day** [Foundry choice, avoids a flash during a battle] and the corpse is not ignored. Cancelled automatically (`RequestBoard::cancel`) when a target becomes available or the corpse is buried/cremated/destroyed. The player may fulfil by delivering a `grave_plot` item (the board's existing deliver path: hauled to the plot position the player picks in the request screen or placed by a colonist at the cemetery) **or simply place one**: both cancel it.
H2's complaint counters (7/14 days) apply: **a colonist corpse unburied after 7 days raises the "complain" level** exactly as MineColonies complaint days do.

## 4. Mood thoughts (all on the B-1 `ThoughtBook`, raw values, doubled by `SCALE`)

Defs in `src/core/corpse_thoughts.rs` (new). **B-4 stays the owner of "Colonist died / friend / rival / traveler / witnessed" at the moment of death; I add what B-4 left out: the corpse-presence thoughts, "left unburied", "buried in a sarcophagus", the kin rows, and the funeral defs.**

| Def key | Raw | Days | Stack (mult) | Nullified by | Source |
|---|---|---|---|---|---|
| `observed_corpse` | -4 | 0.5 | 3 (0.5) | Psychopath, Bloodlust | [Th] (the wiki also nullifies by Cannibal; Foundry has no cannibal trait, **skipped**) |
| `observed_rotting_corpse` | -6 | 0.5 | 5 (0.5) | Bloodlust | [Th] |
| `left_unburied` | -10 | until the corpse is gone | 1 | Psychopath | [Th] |
| `buried_sarcophagus` | +4 | 8 | 4 (0.5) | none | [Th] |
| `kin_*` (13 defs, table below) | see [Th] | 30 | 10 (0.75) | none | [Th] |
| `funeral_disgraceful / lackluster / good / heartwarming` | -3 / -1 / +5 / +8 | 6 | 3 (0.75) | none | [Th] (Ideology; **dormant**, OD6) |
Mood stored in Foundry points: -4 -> -8, -6 -> -12, -10 -> -20, +4 -> +8, kin -20 -> -40 (one spouse), funeral +8 -> +16. Three observed stacks = 2 x (4 + 2 + 1) = -14.

### Rules
* **Observed corpse**: each colonist with `Body::capacities().sight > 0` ([Th] "blind pawns don't get it"), running in the existing social pass (every `SOCIAL_EVERY = 200` ticks), scans `camp.corpses` for human corpses in state `Lying` (not buried, not cremated, not carried) within **4 blocks** [Th: "radius of 4 tiles, but not if they are being carried by someone else", verified 2026-12-06; the Corpse page says 5: **OD2**, constant `OBSERVE_RADIUS`]. A `Fresh` corpse gives `observed_corpse`, a `Rotting` one gives `observed_rotting_corpse` (the fresh thought is replaced, not both); `Skeleton` and non-humans give nothing. Distance is block distance, no line of sight (same cheapness as B-4's witness rule; a dividing wall is a known gap). **One stack per colonist per corpse per half day** (`seen: HashMap<(ColonistId, corpse), u64>`, unsaved `rt`), so standing next to one corpse for a day yields at most 2 stacks, not 3 immediately (the colony sim refreshes by memory). Stack caps stop at 3 and 5.
* **Left unburied**: `left_unburied` is active while a colonist's (`origin == Colonist`) corpse is `Lying` in the open for more than **80000 the colony sim ticks = 1.33 the colony sim days** [Th] (**lead decision**: the wiki's tick count, not its "4 game days" gloss), scaled to Foundry's 24000-tick day: `UNBURIED_AFTER = 80000 / 60000 x 24000 = 32000` Foundry ticks (= 1.33 Foundry days; the B-1 rule "the colony sim ticks x 0.4" gives the same 32000)). "In the open" = not in a room that is a freezer (below 0 C) or an ice box and not buried/cremated. Colony-wide, one thought per colonist (stack 1) removed as soon as the corpse leaves `Lying` or is destroyed (also by any other means [Gr]).
* **Colonist died, friends, family, everyone** (B-4 + kin): B-4 gives -3 / 6 d (everyone), -10 friend, +10 rival, witnessed -5 / 2 d. I add **kin** for the dead's relatives through `corpse_thoughts::kin_of(camp, dead) -> Vec<(ColonistId, Kin)>`. **Foundry has no family system (B-4 O11 deferred; MC has none).** So `kin_of` returns empty today, the defs and the apply function exist and are tested with a stub, and a future relationships lane (B-11) or a debug command (`/foundry kin`) fills it. Witnessed family -6 / 6 d (stack 1) and witnessed outsider's death -3 / 1 d (stack 1) are added to B-4's witness code as two more defs there (**flag for B-4**, listed in Integrator hooks; not mine).
  `Kin` = the 13 rows of the table above with their numbers, plus `BondedAnimal` -8 / 20 d (needs an animal bond system, **not built**).
* **Buried in a sarcophagus**: when `Action::Inter` completes into a sarcophagus and the corpse is a **Colonist**, every colonist that received "Colonist died" for this death (not psychopaths: B-4's nullifier list) gets `buried_sarcophagus` once. [Th] does not say who; **Foundry choice**. **Grave and cremation: no thought** (OD1, the colony sim has none). Their benefit is that the corpse leaves `Lying`: observed-corpse stops, `left_unburied` stops, rot stops, beauty returns.
* **Funeral**: the Ideology ritual, not in vanilla; defs present but **dormant**. If the owner wants a funeral (OD6): a burial of a colonist counts as a funeral; quality score from the grave/sarcophagus beauty and the number of attendees within 6 blocks during the 80-tick burial: 0 attendees disgraceful, 1-2 lackluster, 3+ with beauty >= 2 good, 3+ with a sarcophagus and beauty >= 3 heartwarming (**all gating values Foundry choices**; [Th] gives only the four thought values). Cost: ~60 lines in `burial.rs`; off by default.
* **Eating/butchering corpses** ([Co] -12 ate corpse, -6 butchered humanlike) and Corpse obsession (B-people research O5): out of scope (no cannibalism or butcher-of-humans); corpse obsession may use `Camp.corpses` + graves later.

## 4b. Gore setting (client-side, visual only, default ON)

User addition 2026-12-06. A **client-side** option `gore` (bool, **default ON**) in the mod's settings screen (the player's own screen, never the server's; `/foundry gore on|off` as a client command fallback). **Gameplay is identical in both modes**: the setting is read only by the client renderer; the core never sees it (`src/core/gore.rs` is a pure table `visual(kind, gore) -> Visual` used by the client layer, no `Camp` access), so blood decals, rot, stink, beauty, cleanliness, thoughts and every number stay the same. `blood` and the corpse block keep their gameplay values (beauty: corpse -50, blood -30 [RM3-wiring/wiki Beauty]; cleanliness -3 and -1.5) in both modes.

| Visual (source) | Gore ON | Gore OFF | Notes |
|---|---|---|---|
| Hit on a colonist, raider or animal (hurt events, `BP1-wiring`) | dark-red particle burst (`minecraft:dust` 0.6/0.05/0.05, 6 particles, scaled by damage, `block` crack particles of `red_wool` for big hits) | vanilla hurt flash only, no particles | decided by the client when it receives the hit event |
| Bleeding downed Sim (C-downed, RC4: bleeding > 0) | a `blood` decal pool every 40 ticks under the Sim (max 6 per Sim, 1 per cell), a **trail** of single drops while carried | the same decal **blocks** are placed (they carry the unchanged cleanliness/beauty) but **drawn as a neutral grey-brown "stain"** (`grime` texture, no red pixel); Jade says "Stain" | the block id stays `foundry_settlements:blood` on the server; the client picks the model |
| Corpse block, fresh (part 1) | a figure lying in its clothes, a small dark pool decal under it | the figure **covered by a plain cloth sheet** (white/grey, no features); no pool | model chosen by the client from block state `stage` |
| Corpse block, rotting | green-grey skin tint, flies (`minecraft:ash` particle, few) | the sheet stays, a faint darker edge only; **no tint, no flies** | rot is still shown in Jade ("Rotting") |
| Corpse block, skeleton | a clean white skeleton lying down | a **bone-coloured covered mound** (same footprint) | |
| Undead corpse (part 2) | as rotting | as rotting-OFF | |
| Stink (part 2) | green smell particles | **same green smell particles** (they are gas, not gore; user: "show it with green smell particles") | not gore |
| Butchering / processing (part 2) | chunk particles from the table (item particles of the product: rotten flesh, bone, beef), a red splash on the table, `blood` decal on the table cell | **no flesh visuals**: a `minecraft:poof` puff and the product item popping out; the table cell shows nothing | the products and times are the same |
| Cremation | smoke, ember particles | smoke, ember particles | not gore |
| Grave, sarcophagus, crematorium, fireplace | unchanged | unchanged | not gore |
| **Body-part item icons** (BN2/ART-part-icons) | the clean flat medical-case style | **the same icons** | **never** gory in either mode (`ART-part-icons` test `no_gore_colours`) |
| Wounds on the citizen model (BN2) | clean bandaged stumps, no blood | same | already no-gore by BN2 |
| Brain / human meat / human leather items (part 2) | the neutral sample jar / wrapped package icons | same | no gore in either mode |

**How the client decides** (engine side): every visual is driven by a small server event (`VisualEvent { pos, kind: Hit|Bleed|Corpse|Butcher, amount }`) that the client turns into particles/models by `gore::visual(kind, gore)`. Block looks that depend on the setting (corpse, blood decal) are two models of the same block state; the client picks one at render time. **Gaps (MISSING-APIS candidates; the consuming session confirms before any upload):** **S7** a server-to-client visual event (or a client hook that sees hits/butchering) so particles can follow each player's own setting; **S8** a client-side per-block model override (so one blockstate has a gore and a no-gore model); **S9** a client-side mod settings screen (the mod has none: CFG-rules is server rules, not a per-player screen). **Fallbacks until they exist**: the server emits only the **neutral** visuals (the OFF column, so nobody gets gore they did not ask for); the corpse and blood blocks use the covered/stain models by default; ON-only visuals (red particles, pools in red, flesh chunks) switch on when S7/S8 land; the toggle is the `/foundry gore` client command.

## 5. Stripping and tainted apparel (user 4)

* Corpse `worn` holds the garments that came off at death; they were tainted by `garments::on_death` (existing; tainted = true, **utility pieces excluded** [Co]: `GarmentKind` has no utility kind yet, so nothing to exclude; documented).
* `JobKey::Strip { corpse: u32 }` (`Work::Haul`): walk to the corpse, `Action::Strip { corpse }` timed **60 ticks** [Foundry choice; the colony sim uses a generic hauler time], calls `garments::strip_corpse(&mut corpse.worn)` (existing: everything but the underwear, which stays on the body, AP0 rule), and puts the resulting garments into the hauler's carry then into the stockpile **as items named "tainted ..."** (the existing `Garment::label`). Stripped garments **cannot be re-equipped as items** [Co]: the existing rule is kept: tainted pieces are only worn when `Policy.allow_tainted` and then give `TAINTED_MOOD` -4 each (floor -8) and are the last choice (`garments::rank` -1000). The colony sim's tainted apparel mood is -5 raw for one piece, -8 for two, -11 for three, -14 for four or more ([Th] "Wearing tainted apparel", verified in review 2026-12-06); existing code (`TAINTED_MOOD = -4` each, floor -8) disagrees with the wiki and with the x2 scale: **REVIEW FINDING, owner of AP2/`garments.rs` to change to a table [-10,-16,-22,-28] (raw x2)**, `garments_tests` to be updated.
* Order: raiders and guests' apparel is stripped by default **before** burial/cremation (the colony sim hauls corpses and strips on a bill; Foundry: a camp setting `strip_before_bury`, default **on**), colonists' **off** (the memorial and grave keep dignity; the player can order it from the corpse's Jade card). A cremated corpse burns its gear [Cr].
* Stripped garments of someone who died by the raid go into the same `bury_garments` pipeline; no change to that function except that it no longer drops at the body.

## 6. Data model and saves

```rust
// Camp (camp.rs, #[serde(default)])
pub corpses: Vec<Corpse>,       // saved
pub next_corpse: u32,
pub corpse_policy: CorpsePolicy, // { bury_strangers: bool, crem_animals: bool, cremate_colonists: bool, strip_before_bury: bool(true) }
// Camp.rt (serde skip): corpse_seen: HashMap<(ColonistId,u32), u64>, graves: Vec<GraveCell>, crematoria: Vec<Pos>
```
Grave and sarcophagus occupancy is both a block state (`occupied`) and a camp record `Buried(target)` (so the dead keep a name on a Jade card: "Hic Ada, died day 12, Husk"). `Memorial` (existing) gets `grave: Option<Pos>` filled when buried (`#[serde(default)]`).

## 7. Owned files (exclusive)
* New: `src/core/corpses.rs`, `src/core/burial.rs` (picker, planner, requests, funeral logic), `src/core/corpse_thoughts.rs`, `src/core/tests/corpses_tests.rs`, `src/core/tests/burial_tests.rs`, `src/core/tests/corpse_thought_tests.rs`, `src/engine/corpses.rs` (block placing/removal, reconcile, pickup/inter/burn actions), `tools/make_burial.py` (grave, sarcophagi, crematorium, corpse models/textures/blockstates/recipes/lang), data `data/foundry_settlements/recipe/*` for the new blocks.
* Integrator hooks (lane order after B-1, B-4, B-downed, TS2, TS3, RM3-wiring): 
  * `mod.rs`: `pub mod corpses; pub mod burial; pub mod corpse_thoughts;`. `tests.rs`: the three test modules.
  * `camp.rs`: **(a)** fields above; **(b)** in `died` (~L850-880) replace `let dropped = self.bury_garments(i);` flow: keep the taint and strip, but pass `dropped` to `self.on_death(DeathEvent{...}, ...)` which stores it in the corpse record and returns nothing to drop (the one existing caller in the engine stops dropping at the body: `engine/world.rs` death handler, ~6 lines); **(c)** `Camp::on_death`, `Camp::corpse_pass(now)` (rot advance in the TS2 120-tick pass, observed-corpse in the social pass, skeleton removal, `reconcile`); **(d)** the research gate lines for `JobKey::Bury` into a sarcophagus (`has("Complex furniture")`) and `JobKey::Cremate` (`has("Electricity")`) at the existing gate match (~L2359); **(e)** the three new `JobKey` arms in `plan_job`/`do_action`; **(f)** `ZoneKind::Cemetery` (+ `parse`, `name`); **(g)** `TOPICS` rows "Complex furniture" and "Electricity" (append; BN1/RC4 also append).
  * `jobs.rs`: `JobKey::{DigGrave, Bury, Cremate, Strip}`, `Detail::{...}`, `Action::{DigGrave, PickUpCorpse, Inter, Burn, Strip}`.
  * `modules.rs`: `RequestSource::Corpse(u32)` (**TS3 also adds `Station(Pos)` in the same enum: the integrator merges both**; `Ord` derive already present).
  * `beauty.rs`: `PRESETS` rows for grave 0.5, occupied grave 1.0, sarcophagi (+3/+1.5/+2), crematorium -10; `cleanliness_of` crematorium; `skeleton` -5.
  * `garments.rs`: no change (`strip_corpse`, `on_death` reused).
  * `B-4`: two extra defs `witnessed_outsider_death` (-3 / 1 d, stack 1) and `witnessed_family_death` (-6 / 6 d, stack 1) in `death_thoughts.rs`; `Camp::on_colonist_died` also calls `corpse_thoughts::apply_kin`.
  * `screens.rs`: corpse Jade/card page (name, cause, "rotting in 1.4 days", Strip / Bury / Cremate / Ignore buttons) and hall settings (4 toggles of `CorpsePolicy`): integrator, 80 lines. `engine/jade.rs`: corpse and grave lines. `engine/commands.rs`: `/foundry corpse spawn <human|animal> [rot_days]`, `/foundry corpse list`, `/foundry kin <a> <b> <relation>`.
  * Lang keys `block.foundry_settlements.*`, `thought.foundry_settlements.observed_corpse` etc., `message.foundry_settlements.burial_request`; German by the generator.

## 8. Dependencies
B-1 (thought engine), B-4 (death thoughts at the moment, witness hooks), **B-downed** (the `DeathEvent`: interface in section 1), TS1-temperature (`Camp::temp_at`), TS2-rot-ledger (`perish::rate`, the 120-tick pass; section 5 of TS2 is superseded by `Camp.corpses`), TS3-icebox (ice box temperature; `needs_freezer` predicate), H2 (request board, research gate), RM3-wiring (cleanliness/beauty scan of the new blocks), AP2 tainted rule (exists).

## 9. Proposed FEATURES rows (numbers continue the C-downed proposal; the integrator renumbers)

| # | Area | Feature | Status | Evidence |
|---|---|---|---|---|
| 94 | Death | Nothing despawns: dead colonists, guests, prisoners, raiders and animals leave a corpse block with a camp record; rot clock by temperature, skeleton after 5 days, removed after 15 (B-corpses) | Todo | |
| 95 | Death | Corpses rot like the colony sim (2.5 days to rotting, 2.5 more to skeleton) and are held by cold: at 5 C half speed, at or below 0 C none (fridge/freezer/ice box) | Todo | |
| 96 | Death | Grave and sarcophagus blocks with beauty; colonists dig the grave (16 s) and carry and bury the corpse; cemetery zone; settings for strangers/animals | Todo | |
| 97 | Death | Burial request on the request board when no grave/crematorium can take a body; cancelled when one exists | Todo | |
| 98 | Death | Crematorium gated behind Electricity (fuel-fed until M5); burns the corpse with its gear | Todo | |
| 99 | Mood | Observed corpse -4 / observed rotting corpse -6 (0.5 d, stacked); left unburied -10; buried in a sarcophagus +4 (8 d); kin-died table (dormant until a family system) | Todo | |
| 100 | Death | Strip corpses: garments come off tainted, underwear stays, burning takes the gear | Todo | |
| 101 | Mood | Funeral thoughts (Ideology numbers) behind a switch, off by default | Todo | |
| 112 | Visuals | Gore setting (client-side, visual only, default ON): blood particles on hits, blood pools and trails, rot visuals, flesh effects ON; covered corpses, grey stains and no flesh visuals OFF; part icons clean in both; gameplay identical | Todo | |

## 10. Unit tests (VM, `cargo test --lib`)

`corpses_tests.rs`
1. `rot_warm_vs_fridge`: two identical corpses for 3 days: at 20 C `stage == Rotting` at 60000 ticks and `Skeleton` at 120000; at 5 C (rate 0.5) still `Fresh` at 96000 ticks and `Rotting` only at 120000; at -5 C rot 0 for 1000 days; at 12 C same as 20 C.
2. `rate_curve_matches_ts2`: `corpses::rate` equals `perish::rate` at -5, 0, 5, 10, 30.
3. `observed_kind_by_stage`: Fresh human -> ObservedCorpse, Rotting -> ObservedRotting, Skeleton and any non-human -> None.
4. `skeleton_life_and_cap`: a skeleton older than 10 days is removed; with 100 corpses `MAX_CORPSES` removes skeletons, then non-colonist rotters, never a colonist.
5. `save_round_trip_and_old_save`: serde round trip with garments; a camp JSON without `corpses` loads empty.
6. `death_makes_record`: `on_death` for a colonist, guest, raider (human and mob), animal creates one record each with the right `origin`/`human`; a dead colonist's corpse keeps the tainted garments, underwear not in `worn`; nothing is dropped as an item.

`burial_tests.rs`
7. `pick_prefers_sarcophagus_then_grave` and respects the research gate (no Complex furniture -> grave).
8. `strangers_and_animals_rules`: guest/raider corpses are refused by graves unless `bury_strangers`; animals refused by the crematorium unless `crem_animals`; the crematorium takes human strangers by default.
9. `dig_grave_16_seconds_on_diggable_only`: 320 ticks at speed 1.0, refused on stone bricks/planks, allowed on dirt/grass/sand.
10. `bury_job_stages_and_claims`: two colonists, one corpse: one takes it (claim), carry speed 0.8, the grave becomes `occupied`, the corpse record `Buried`, the block is gone; an interrupted carrier drops the corpse as `Lying`.
11. `cremation_takes_gear_and_fuel`: `Burn` takes 72 ticks and 1 fuel per 3 corpses, record removed, `worn` destroyed, `Electricity` gate blocks it.
12. `burial_request_raised_and_cancelled`: no grave -> one `RequestSource::Corpse` request after 0.25 day, only once; placing a plot cancels it; colonist-complaint level rises after 7 days.
13. `strip_job`: `garments::strip_corpse` leaves underwear, the items are tainted by label, wearing tainted garments gives the wiki table raw -5/-8/-11/-14 (x2: -10/-16/-22/-28) once `garments.rs` is fixed (REVIEW finding 5; until then the existing -4 tests stand), `strip_before_bury` default on for raiders, off for colonists.

`corpse_thought_tests.rs`
14. `observed_corpse_values`: one Fresh human corpse at 3 blocks gives -8 Foundry mood; three half-day apart gives 2 x (4 + 2 + 1) = -14; at 5 blocks nothing (`OBSERVE_RADIUS` 4); a blind colonist (sight 0) nothing; psychopath and bloodlust nothing.
15. `rotting_corpse_replaces_fresh`: Rotting gives -12 and stacks to 5 (2 x 6 x (1 + .5 + .25 + .125 + .0625) = -22.9, rounded the same way B-1 rounds); Bloodlust none, psychopath still gets it.
16. `left_unburied`: not before 32000 ticks (80000 the colony sim ticks x 0.4), -20 after, gone the moment the corpse is buried, cremated or destroyed; a freezer corpse never triggers; psychopath none.
17. `buried_sarcophagus`: every colonist that got "Colonist died" gets +8 for 8 days (stack 4, 0.5: 2 x (4 + 2 + 1 + .5) = +15 at four); grave burial gives nothing; guest burial gives nothing.
18. `kin_table_values`: with a stub `kin_of` the thirteen rows give raw -20, -20, -18, -16, -14, -12, -8, -5, -5, -4, -4, -4, -4 for 30 days; stack 10 mult 0.75; spouse death = -40 Foundry.
19. `friend_family_everyone`: death of A with friend B, spouse C (stub) and stranger D: D gets -6 (B-4), B -26 total (-6 + -20), C -46 (-6 + -40).
20a. `gore_table_complete`: `gore::visual(kind, gore)` returns a spec for every kind (Hit, Bleed, CorpseFresh, CorpseRotting, CorpseSkeleton, Butcher) in both modes; every OFF spec has no red particle colour (no dust with r > 0.4 and g < 0.2), no blood texture name and no flesh item particle; part-icon visuals are the same in both modes.
20b. `gore_has_no_gameplay_effect`: the same event stream (a hit, bleeding, a death, rot for 3 days, a butchering) run twice yields byte-identical `Camp` JSON; `gore.rs` imports nothing from `camp`/`World` (compile-time guarantee, checked by a grep test); the cleanliness/beauty of a covered corpse equal an exposed one (-50 / -3).
20. `funeral_dormant`: the four defs exist with +/-; with the switch off no thought is added.

## 11. PC test (the PC test script, mode `people`, step P5)

(Gore step P5g, after P5: `/foundry gore on` then hit and bleed a colonist: red particles and blood pools, trail while carried, corpse figure, rotting tint, screenshots; `/foundry gore off`: the same run shows no particles, grey stains, a covered corpse; `/foundry thoughts` and `/foundry clean` numbers identical in both runs; the body-part item icons screenshot is identical.)

Camp with 3 colonists, a cemetery zone and a stockpile; `/foundry corpse spawn human` next to a colonist (or kill a wanderer with `/kill`): the corpse block appears with name card; the nearby colonist's `/foundry thoughts` shows "Observed corpse" -8 and the mood bar drops by 8 (screenshot `people-p5a.png`). Wait for a Haul-priority colonist to dig a grave (16 s), carry the corpse and bury it (screenshots of the dig, the carry and the occupied grave `people-p5b-d.png`); the corpse block is gone, "Observed corpse" expires after 0.5 day (fast-forward as in P1), the mood returns. Second run: a colonist dies (`/foundry body hit` until dead): "Colonist died" -6 on others (B-4), the body lies; no cemetery: the request "needs a grave" shows on the request board; place a `sarcophagus_stone` (after `/foundry research give Complex furniture`) and a colonist buries it: `Buried in sarcophagus` +8 appears on survivors. Rot: place `/foundry corpse spawn human 2.4` outdoors (the rot_days argument sets the age), watch it turn "rotting" and "Observed rotting corpse" -12; a copy lying in an ice-box/freezer room stays Fresh (compare). Strip: `Strip` the raider corpse: tainted garments in the stockpile, underwear stays. Closes with `evidence/people-p5.log`.

## 12. SDK/engine gaps
* **S1** (no `block_prop`): `occupied` and the stage are our own block states set by `set_block` with states; reading them back needs `BlockView` properties (TS1 gap S1); fallback: the camp record is the truth and the block is re-set on `reconcile`.
* **S2** placing a block on a death position: `World::place` exists; "nearest free floor" is a new 20-line scan in `engine/corpses.rs`.
* **S3** entity death callback: from B-downed (`DeathEvent`). Mob and animal deaths outside our `died` path need a death hook; if B-downed does not provide it for non-colonists, the **fallback** is the existing guest/pasture/raider death handlers in `events.rs` only (no corpse for a wild mob; documented).

## 13. Owner decisions (defaults chosen, tell me to change)
* **OD1 RESOLVED (lead): no grave or cremation thought unless the wiki has one (it has none).** The wiki has no grave or cremation thought and no grave mood. Decision: **none** (only the sarcophagus +4 and the Ideology funeral). If wanted: grave +2 raw 8 d stack 2, cremation +1 raw 4 d (Foundry choices).
* **OD2** Observation radius: 4 blocks ([Th]) or 5 ([Co]). Default 4.
* **OD3 RESOLVED (lead): "left unburied" uses the wiki tick count**, 80000 the colony sim ticks = 1.33 the colony sim days, scaled to the Foundry day = **32000 Foundry ticks**.
* **OD4 RESOLVED (lead): corpse beauty -50** (wiki). Crematorium cleanliness -20: still the existing `cleanliness_of` convention.
* **OD5** Crematorium fuel until M5 (coal/charcoal, 1 per 3 corpses): default as written.
* **OD6** Funeral (Ideology): default **off**; if on, the burial counts as a funeral.
* **OD7** Colonist burying uses the Haul column (no Construction column). Default as written.
* **OD17** Gore: default ON as the user asked; the **fallback** until S7-S9 exist is neutral visuals for everyone (the OFF column). Say if you prefer ON-only visuals even before the client APIs (they would then be server-side and shown to all players).
* **OD8** Corpses of raiders/animals are not buried by default (graves refuse strangers/animals as in the colony sim); the crematorium takes human strangers. Default as written.
