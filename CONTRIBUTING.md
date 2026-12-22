# Contributing

Work happens through pull requests against `main`. Each open piece of work ("slice") is a
[GitHub issue](https://github.com/Joeypc6/FoundrySettlements-Sunrise/issues).

## Claim before you start

Comment `/claim` on an open issue before starting work so two contributors do not duplicate the same slice.

- The bot assigns the issue to you, swaps `help needed` for `active`, and reacts with 👍.
- Comment `/unclaim` if you stop working on it; maintainers and collaborators can release another user's claim with `/unclaim @login`.
- Issues labeled `tracker`, `proposal`, or `not claimable`, closed or locked issues, and pull requests cannot be claimed.
- Contributors can hold up to 10 active (claimed) open issues without a linked open pull request.
- Claims older than 5 days with no linked open pull request are released automatically each day.

## Setup

The mod pins Sunrise main `206002f75491e35945f17d62335632c81f4a8c73` (`sunrise-mod.toml`). **No SDK is published for
that commit yet**, so you need a local Sunrise developer build:

1. Check out [sunrise-org/sunrise](https://github.com/sunrise-org/sunrise) at that commit.
2. Build `cargo-sunrise-mod`, then build and sign a local SDK from the checkout (Sunrise's `tools/prebuilt_game.py`
   build, pack and index steps).
3. Point the tool at it with `SUNRISE_SDK_BASE` (the local SDK folder) and `SUNRISE_SDK_TRUSTED_KEY` (your signing
   public key). `SUNRISE_MOD_CACHE` can keep its cache apart from your normal one.

`cargo sunrise-mod` puts the SDK in `.sunrise/sdk/`, which `Cargo.toml` reads. Never commit `.sunrise/`.

## The three checks

Run all three before you open a pull request, and paste the results into it:

```sh
cargo sunrise-mod check          # fetches the SDK on first run, then checks the mod
cargo test --lib                 # core logic tests
cargo test --test villages_data  # data tests for the village rules
```

## In-game proof

Unit tests prove pure logic only. A [FEATURES.md](FEATURES.md) row becomes **Done** after an in-game run.

- Step-by-step recipes are in [tests/recipes/](tests/recipes/) and in the "Tests" sections of [specs/](specs/).
  Some name a PC test script or commit hashes from before this repository; the commands and expected results still apply.
- Use a scratch world: day, `advance_time` off, heal yourself, and peaceful unless the recipe needs mobs.
- Attach the chat lines, log excerpts or screenshots to the pull request.

## Pull requests

- One slice per PR. Link its issue (`Closes #N`).
- Follow the slice's spec in `specs/`. If it is wrong or silent, say so in the issue before building.
- Update the slice's FEATURES.md rows with the evidence (test names, in-game run). Without an in-game run a row stays Partial.
- Engine calls (`mod_api`) stay in `src/engine/`; `src/core/` sees the game only through `core::World`.
- `with_state` is a non-reentrant lock: use `try_with_state`, defer side effects, and add a `reentry_tests` case for
  every new hook.
- Player-facing text goes in both `en_us.json` and `de_de.json`. Menus are drawn windows, not chest grids.
  New tabs and sections: [docs/UI-TABS.md](docs/UI-TABS.md).
- No names or art taken from other games in anything a player sees.
- If Sunrise lacks a hook you need, note it in the issue with the evidence.

## Optional integrations

Carry On, Traveler's Titles, Frontier and Jade support is optional. Carry On, Traveler's Titles and Frontier need local
forks with new APIs that aren't public yet, so ask in the issue before starting on those.
