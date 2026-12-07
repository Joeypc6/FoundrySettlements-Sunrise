# Jade plugin for Foundry Settlements

Spec only. Read at Foundry `12c75f8a` (local main) and Joeypc6/Jade-Sunrise `main` = `d6b1964` (v26.3.18).

## 0. Starting state: the plugin already exists

`src/engine/jade.rs` registers a server entity provider and a server block provider. This work **extends it**; do not add a second plugin.

| Wanted | Today | Left to do |
|---|---|---|
| Colonist name | Jade's title shows the entity's custom name (`citizens.rs:1318-1328` keeps it) | nothing |
| Job | "Level N <role> of <camp>" (`jade.rs:48`) | nothing |
| Mood | `people::mood_line` (`jade.rs:53`) | nothing |
| Health / Downed | Jade's own hearts (`entities.rs:181-195` in Jade) plus "Downed (consciousness N%)" (`jade.rs:39-46`) | body-wound line (3.1) |
| Current task | `c.status` (`jade.rs:50`) | nothing |
| Vanilla "Nitwit" line | shows on colonists (FEATURES.md row 32) | remove (3.4) |
| Hut block: name, level, workers | **Missing on the hut block.** `Camp::block_lines` matches `w.station == pos` (`camp.rs:3951`), the workstation. The hut block is `w.origin` (`huts.rs:242`, `core/hall.rs` `HutView.at`) | 3.2 |
| Room type, cleanliness, impressiveness | `room_info::room_lines` (`room_info.rs:155`), via `block_lines` (`camp.rs:3967`) | nothing but a toggle |
| Config toggles | none | 3.3 |

Also: the station line names the work ("Smith hut"), not the building, so baker, crusher and the other H1 buildings read wrong there.

`jade.rs` code sits behind `cfg(feature = "jade")`, so a plain `cargo sunrise-mod check` and `cargo test --lib` never compile it. The last in-game evidence is on SDK 814d486; Foundry now pins 846e8b1944. I found no evidence that the later additions (downed, part, filth lines) were ever compiled with the feature on. **Step 1 for the implementer is `check --with <jade>` on the current tree.**

## 1. Jade's plugin API (`Jade-Sunrise/src/api.rs` unless named)

- **Optional dependency** (`api.rs:3-6`): `[dependencies] jade = { version = ..., optional = true }`. The build sets `cfg(feature = "jade")` only when Jade is installed; call through `mod_api::if_installed!(host, jade, { .. })` (macro: `sunrise-mod-api-macros/src/lib.rs:479-496`). Without Jade the code is compiled out, so Foundry loads alone. Foundry already does this (`sunrise-mod.toml:15-17`, `engine/mod.rs:209-212`).
- **Providers:** `register_client` / `register_server` / `register_server_entity` (`:564-576`), and `*_at(uid, priority, fn)` (`:591-604`) with `position::{HEAD,BODY,TAIL}` (`:581`). Registration is idempotent per function pointer.
- **Server data sync:** no NBT append and no custom packet. A server provider writes the finished `Line`s on the server; Jade sends them on `jade:data` (`lib.rs:50-61`, optional payloads). The loops are `server.rs:279` (block) and `:525` (entity). `Request` (`:456`) has player, dimension, pos, block, entity id, details. Jade enforces reach, request rate (`server.rs:58`) and a 28 000-byte cap.
- **Translation:** the server writes `tr(key, fallback, args)` markers (`:389`), which nest; the client resolves them (`overlay.rs:140`).
- **Toggles:** `register_option(key, label, default)` (`:881`), key `plugin_<modid>.<name>`; `plugin_on(host, key)` (`:896`) in a server provider answers for the asking player. The Plugin Settings screen uses `label` as a translation key (`config_ui.rs:1334-1338`), so pass a lang key. The **client** must register the option, or it is neither listed nor sent to the server (`opts.rs` `values_for_server`).
- **Client callback:** `add_tooltip_collected_callback(priority, fn(&dyn ClientHost, &Target, &mut Vec<Line>))` (`:688`), run after all lines are resolved and sorted (`overlay.rs:2222-2228`).
- **Example:** `<workspace>/jade-api-demo` is a **stale Horizon demo** (`horizon-mod.toml`, `horizon-mod-api`). Use it only for the shape. `<workspace>/jade-fork` is the old 26.3.8 port inside the workspace repo, and `publish\jade-sunrise` is a clone 60 commits behind with uncommitted edits. Neither matches `main`; clone fresh.
- **Optional-mod precedent:** the "frontier" grep finds nothing in Foundry. Jade itself is the only optional dependency in the manifest.

## 2. Data sources (all server-side, in `Camp` under `state::with_state`)

| Data | Where |
|---|---|
| Colonist record, matched by entity UUID | `core/camp.rs:292-345` (`uuid`, `name`, `hired`, `workplace`, `status`, `mood`, `health`, `bed`) |
| Level, job title | `Colonist::level` `camp.rs:427`; `Work::title_line` `core/mod.rs:275` |
| Downed | `Camp::colonist_downed` `camp.rs:1704` |
| Body health | `c.body.is_unhurt()` / `health_fraction()` as used at `camp.rs:3204-3208` |
| Mood text | `core/people.rs:412` |
| Hut title, level, max, workers, capacity, state | `core/hall.rs:188` `huts(camp)` -> `HutView`; title `hall.rs:175` (returns `Txt`, handles every building id). Also covers residence and town hall **orders** |
| Workplace | `camp.rs:501-538` (`tier`, `origin`, `station`, `building_id()`) |
| Room under the block | `camp.rt.rooms`; `room_info.rs:155` (role, impressiveness label and value, beauty, space, cleanliness label, temperature) |

The entity provider has the UUID; the block provider has `req.pos` and `req.dimension`. Nothing needs syncing beyond Jade's own channel. `status`, `mood` and `health` are `serde(skip)`, so they are empty for a moment after load; empty lines are already dropped.

## 3. Plan

### Seam (land first)
`core/jade_view.rs` (new, pure, no `jade` feature, so unit tests cover it):

```rust
pub struct BlockShow { pub building: bool, pub room: bool }
/// Lines for the hut block at `pos` (HutView.at), or empty.
pub fn hut_card(camp: &Camp, pos: Pos) -> Vec<Txt>;
/// Everything Camp::block_lines says, filtered, with the hut card first.
pub fn block_card(camp: &Camp, pos: Pos, show: BlockShow) -> Vec<Txt>;
```

It returns `core::hall::Txt` because `hall::hut_title` builds its key at run time and `Line.key` is `&'static str`. Convert existing `Line`s with `Txt::from`.

### 3.1 Colonist
Keep `colonist_lines`. Add, only when not downed and `!c.body.is_unhurt()`: "Health %s%%" from `c.body.health_fraction()` (Jade's hearts show the entity's health, which can differ). New key `message.foundry_settlements.jade_health`. Register with `register_server_entity_at("foundry_settlements:colonist", jade::position::BODY, ..)`.

### 3.2 Hut block
`hut_card` takes the `HutView` whose `at == pos`:
1. "%s, level %s" (title, level); for level 0 show the title and `state` ("Waiting for a builder", "Being built") instead.
2. When `room > 0`: existing `jade_staff` "%s of %s workers %s" with the worker names.
3. When upgrading: `state`.

- Several done orders can share a residence's origin and `huts()` keeps the first (`hall.rs`, the `out.iter().any(|h| h.at == o.origin)` skip). Take the highest done level in `hut_card`. If the Huts screen turns out to show the stale level too, report it; don't fix it here.
- If the card is shown, skip the "Being built: ..." order line for that block (the hut block is a blueprint part).
- In the station line (`camp.rs:3953`), use `hall::hut_title(wp.building_id())` in place of `wp.work.title_line()`. This changes the expected text in `core/tests.rs:1990-1992`.
- Don't build `candidates` just for Jade if it shows up in cost; split a `hut_at` helper out of `huts()`.

### 3.3 Toggles
`plugin_foundry_settlements.colonist`, `.building`, `.room`, all default on, labels `config.jade.plugin_foundry_settlements.{colonist,building,room}`. `.building` covers the hut card, station and order lines; `.room` covers `room_lines`. Grave, icebox, bench, rot, part and filth lines stay always on.

Register them from both sides: the existing server path, and a new client path (`engine::jade::client_tick`, called from `lib.rs:193`, behind `if_installed!` and a one-shot `AtomicBool`). Without the client path, a player on a dedicated server gets no toggles, because today `register()` only runs in the server's level tick.

### 3.4 Hide "Nitwit"
In the client path, `add_tooltip_collected_callback(0, hide_profession)`: when the target is `Target::Entity` of kind `foundry_settlements:colonist`, drop the line whose elements are exactly `[El::Text("§f" + translate("entity.minecraft.villager.nitwit"))]` (Jade writes it at `entities.rs:508-527`; colonists are always nitwits, `engine/mod.rs:130`).

### 3.5 Manifest
Raise the floor to `jade = { version = "^26.3.17", optional = true }`. `v26.3.17-alpha.2` does not have all of `register_option`, `register_server_entity_at` and `add_tooltip_collected_callback`.

### Lanes and ownership (disjoint, parallel after the seam)

| Lane | Owns | Needs |
|---|---|---|
| A core | `core/jade_view.rs`, `core/mod.rs` (module line), `core/camp.rs:3947-3969`, `core/tests.rs` Jade block | seam signatures |
| B engine | `engine/jade.rs`, `lib.rs` (client tick), `sunrise-mod.toml` | seam signatures |
| C lang | `assets/.../lang/{en_us,de_de}.json` (4 new message keys at most, 3 config keys) | key names above |
| D harness | `<build>/tmp/foundry814.ps1` and the local Jade 846 build (outside the repo) | none |

`lib.rs`, `camp.rs` and the lang files are shared hot spots; the integrator should merge these lanes promptly.

### Tests
Unit (`cargo test --lib`, lane A):
- `hut_block_card_names_building_level_and_workers`: pos = `origin`, a non-default building (baker) shows its own title.
- `hut_block_card_while_building`: state line, no duplicate order line.
- `residence_card_has_no_staff_line_and_takes_the_highest_level`.
- `block_card_toggles`: each flag removes only its lines.
- Updated station assertion; existing lang-coverage tests pass.

Compile: `check --with <jade>` **and** plain `check` (compiled out).

PC (one Jade profile, 10 min max, day/peaceful/advance_time false/healed): screenshots of (1) a colonist: no "Nitwit"; (2) a downed colonist; (3) a hut block; (4) a bedroom floor; (5) Plugin Settings showing three Foundry toggles, then one off and the lines gone. Plus a no-Jade smoke load. The existing `mods` mode only asserts that the crosshair is on a colonist, so the screenshots must be read.

## 4. Gaps in Jade's API

**None.** Every item is covered by the public calls above, so no Jade-Sunrise code change is needed. The only Jade-side change is a **local, unpublished pin branch** for testing (section 5).

## 5. Bases and build

| Mod | `[native] sunrise` pin |
|---|---|
| Foundry | `846e8b1944d5bfce2578a65685952165eb133aee` (local developer base, no published SDK) |
| Jade `main` 26.3.18 | `814d486a73389a36d02a4e5b1e04e43edd13a439` (Dev 2026-12-02) |

Both use mixins rev `e59da909...`. Foundry uses APIs newer than 814d486, so Jade must be built on 846e8b1944. `foundry814.ps1:35` currently refuses `-WithMods -Base main`.

Not verified: that Jade compiles unchanged on 846e8b1944, and that `--with` accepts a library pinned elsewhere (repinning first avoids the question).

Jade (Git Bash, PC build slot; commands not run):

```bash
cd <build>/tmp
git clone https://github.com/Joeypc6/Jade-Sunrise.git jade846 && cd jade846
git checkout -b foundry/pin-846e d6b1964
# sunrise-mod.toml [native] sunrise = "846e8b1944d5bfce2578a65685952165eb133aee"
bash <build>/devtool-846.sh build      # -> target/sunrise-mod/jade.smod
```

Foundry (in the lane's worktree):

```bash
bash <build>/devtool-846.sh check
bash <build>/devtool-846.sh check --with <build>/tmp/jade846
bash <build>/devtool-846.sh build
cargo test --lib
```

Take a build slot the usual way (`tmp/pc-slot.sh`, `take_pc_slot`). The `.smod` ships source and the launcher compiles it per profile, so one Foundry package works with and without Jade.

Harness (lane D): for `-Base main`, allow `-WithMods` with only `jade.smod` from `tmp/jade846` (no Iron Furnaces or Iron Chests, still 814d486), and add a `jade` mode with the five shots. Then:

```powershell
<build>/tmp/foundry814.ps1 -Mode stage -Base main -WithMods
<build>/tmp/foundry814.ps1 -Mode jade  -Base main -WithMods
```

## 6. Open decision (recommended first)

Jade's block and colonist lines are shown to **every** player, including strangers to the camp, while hut screens require `Camp::admits`. (a) Keep it public: name tags and buildings are visible anyway (recommended). (b) Gate the hut card and colonist details on `admits(req.player)`.
