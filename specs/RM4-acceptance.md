# RM4-acceptance: decor by request, acceptance criteria only

Rows: FEATURES 71 (RM4, Todo), MINECOLONIES-PLAN RM4.
Sources: research A section 10. **RM4 is being implemented on the board by another thread** (lead): this file is *acceptance only*; it specifies no design, no files and no numbers for the RM4 implementation.
MineColonies has nothing for decor requests (research A section 10); the interaction bubble reference is `core/client/gui/WindowInteraction.java`.

## Header: stale rows, correct state (verified 2026-12-06)

- FEATURES 71 "Todo": still correct in the table, but its dependency moved: research A says it "needs RM2's impressiveness table (FEATURES 69, Todo)". Row 69 is now **Partial**
  (`room_mood.rs`, 7 unit tests: table per row boundary, bedroom/dining/rec thoughts, beauty need). So the threshold source exists.
- Research A: "left click only marks fulfilled; it moves nothing" is current for the `Click::Request` handler (`screens.rs:408` `board.fulfil(id, u32::MAX, now)`); H2-requests-resolvers.md changes that handler to move real items.
- Interfaces RM4 may rely on (from H2-requests-resolvers.md; stable): `RequestSystem::raise(Requester::Colonist(id), Payload::Stack|StackList, Reason::Wants(what), now)`, `cancel(id)`, `complete(id)`, `list(Scope)`,
  and the display kind `RequestKind::Decor`. If RM4 lands **before** H2-requests-resolvers.md it uses today's `RequestBoard::raise(...)`; the resolver spec re-exports the same names (`pub use`) so RM4 code compiles unchanged.

## Acceptance criteria (a PR is RM4-complete only if every item is true; each has the test that proves it)

1. **Trigger.** A colonist raises a Decor request when room impressiveness (RM1 stats, `rooms.rs`) for their bedroom/dining/rec room is below the RM2 threshold (`room_mood.rs`), or wants an upgrade
   (better bed, carpet, plant pot, sculpture). Test: below threshold raises exactly one request; at/above raises none. Per-colonist cooldown (reuse `RequestBoard::snoozed`, `SNOOZE = 2400` ticks) and a cap per colonist
   (value chosen by the implementer, stated in the PR). Test: no re-ask while snoozed; cap respected.
2. **Chat line** when raised ("Ada wants a sculpture in her bedroom"), translatable key. Test: the line is produced once per request.
3. **Fulfil by the player:** (a) handing the item in moves a real item from the player to the colonist or the requested place (H2-requests-resolvers.md hand-in), **or** (b) the player places it and the next room scan closes
   the request by seeing the block. Test for each path that does not depend on a click that only marks fulfilled.
4. **"Order it made":** a button creates a craft/sculpt job (RM5 `/foundry sculpt`, `Work::Art`, `chores.rs:270`) and a place job; the request closes when the item is placed. Test with the mock world.
5. **Mood bump:** fulfilling gives a "got what I wanted" thought (`mind.rs`/mood API): positive, small, decaying; the number is stated in the PR. Test: mood before/after, decay.
6. **Self-closing:** if the need is gone (colonist moved, room changed, someone else placed the item) the request cancels on the next rescan (as `sync_requests` does for hut asks). Test.
7. **Visibility:** the request shows on `Screen::Requests`; the town hall Overview (M1-townhall-overview.md) counts it ("open requests"); a Jade line for a colonist's open ask is allowed but optional (the lead decides). Floating icon:
   not required.
8. **Save/load:** a pending request and its snooze survive a save/load. Test.
9. **PC step (the PC test script):** colonist with a bare bedroom raises the request within 5 minutes (`/foundry menu requests` shows it), the player hands in a carpet or places one, the request closes and the colonist's mood
   thought appears in `/foundry info <colonist>`. Evidence: screenshots + info text.
10. FEATURES 71 changes to Done **only** with items 1-8 as unit tests and item 9 as the PC evidence; otherwise Partial with the missing item named.

## Data model / owned files / UI / assets / unit tests

Not specified here (owned by the RM4 implementer's thread). **This spec owns no files.**

## Dependencies

H2-requests-resolvers.md for items 3 (hand-in moves items) and the resolver chain (RM4 requests use only the player resolver, priority 0, so they never go to crafting/warehouse unless "order it made" is clicked).
