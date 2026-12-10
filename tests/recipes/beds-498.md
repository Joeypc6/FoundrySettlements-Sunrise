# Beds #498 first slice

Use survival mode and a colony with two colonists. Place a single bed and a sleeping spot with clear access, and let each colonist claim one at night. Confirm each lies at the head, stays asleep, wakes normally and retains the claim after save/reload. Compare their sleep thoughts in equivalent bedrooms: the sleeping spot is 3 raw mood points below the single bed, with the same room bonus counted once. Compare rest gained over the same sleep interval: the spot gains 75% of the single bed's rest, before traits.

Place a vanilla bed alongside them and confirm no unassigned ordinary colonist newly claims it. Load an old save with a valid existing vanilla claim and confirm it is retained; verify hospital and prison beds still serve their existing purposes.

For each mod bed type and each facing, break the head in survival and check both halves disappear and exactly one matching item drops. Replace it and repeat by breaking the foot. Repeat in creative and check neither half remains and no item drops. Record screenshots or logs and report any discrepancy.

Pinned SDK source trace (not a PC result): `native_living_flags.rs` validates the sleep shape then calls `villager::start_sleeping` at the supplied position; Foundry resolves a claim to the head. In `sunrise-world/src/level`, `hooks.rs` removes the selected half, `shapes.rs` invalidates the companion, and `update.rs` destroys it with drops enabled. Each bed's loot table drops only for the head, whether selected or removed as companion. Creative foot removal first clears the head with flags 35; the PC cases above remain pending.
