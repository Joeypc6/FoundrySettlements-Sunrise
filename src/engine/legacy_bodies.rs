use mod_api::*;
use super::{part_item, state};
use crate::core::{legacy_bodies::{self, Decision}, part_items};

pub(super) fn safe_placement(host: &dyn Host, level: LevelRef, at: [i32; 3]) -> bool {
    let Some(y_below) = at[1].checked_sub(1) else { return false };
    let Some(y_above) = at[1].checked_add(1) else { return false };
    let floor = [at[0], y_below, at[2]];
    let clear = |pos| level.block_state(host, pos).and_then(|state| host.block_states().is_air(state));
    let safe_floor = level.block_state(host, floor).and_then(|state| state.block().id(host)).map(|id| !crate::core::hazard(id) && !crate::core::beauty::is_filth_block(id) && id != crate::core::corpses::BLOCK);
    legacy_bodies::placement_allowed(clear(at), clear([at[0], y_above, at[2]]), safe_floor, level.block_face_sturdy(host, floor, BlockFace::Up, SupportType::Full))
}

pub fn right_click(host: &mut dyn ServerHost, event: &mut RightClickItemEvent<'_>) -> Flow {
    let stack = &event.click.stack;
    let Some(id) = stack.item().id(&*host) else { return Flow::Continue };
    let colonist = id == part_items::COLONIST_BODY;
    if !colonist && id != part_items::STRANGER_BODY { return Flow::Continue; }
    let Some(player) = host.player(event.click.player) else { return Flow::Continue };
    let message = if stack.count() != 1 {
        "This body item is retained because its stack contains more than one body."
    } else if let Some(body) = part_item::resource_body(&ItemResource::of(stack)) {
        let token = part_item::migration_token(&ItemResource::of(stack));
        if let Some(token) = token {
            let committed = state::try_with_state(|s| {
                if !s.loaded || !legacy_bodies::can_remove(&s.camps, &s.committed_body_tokens, &token, &body) { return false; }
                let corpse = s.camps.iter().find_map(|c| c.migrated_bodies.iter().find(|m| m.token == token).and_then(|m| c.corpses.iter().find(|b| b.id == m.corpse)));
                corpse.is_some_and(|c| host.level(super::DIMENSION).and_then(|level| level.block_state(&*host, c.pos)).and_then(|block| block.block().id(&*host)).is_some_and(|id| id == crate::core::corpses::BLOCK))
            }).unwrap_or(false);
            if committed {
                if host.living(player.entity()).is_some_and(|living| living.set_hand_item(host, event.click.hand, None) == Ok(true)) {
                    "The saved corpse is ready; the old body item was removed."
                } else { "The old body item could not be removed; try again." }
            } else { "This body item is retained until its matching corpse is safely saved and the world is restarted, or because its identity is uncertain." }
        } else {
            let location = player.entity().position(&*host);
            let overworld = player.level(&*host).is_some_and(|level| Some(level) == host.level(super::DIMENSION));
            if let Some(p) = location.filter(|_| overworld) {
                let at = [p[0].floor() as i32, p[1].floor() as i32, p[2].floor() as i32];
                if !player.level(&*host).is_some_and(|level| safe_placement(&*host, level, at)) {
                    let _ = player.tell(host, Text::literal("This body item is retained: stand on a loaded, safe, solid floor with clear space above."));
                    *event.cancellation_result = InteractionResult::SuccessServer;
                    return Flow::Cancel;
                }
                let mut bytes = [0u8; 16];
                if getrandom::getrandom(&mut bytes).is_err() { "This body item is retained because a secure migration identifier is unavailable." }
                else {
                    let token: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
                    state::try_with_state(|s| {
                        if !s.loaded { return "This body item is retained while the colony loads."; }
                        if s.camps.iter().any(|c| c.migrated_bodies.iter().any(|m| m.token == token)) { return "This body item is retained because its migration identifier is already in use."; }
                        let Some(target) = legacy_bodies::managed_claim(&s.camps, event.click.player, at) else { return "This body item is retained: stand in a colony claim you manage."; };
                        match legacy_bodies::can_create(&s.camps, target, &body) {
                            Decision::Ambiguous => return "This body item is retained because a similar corpse or burial already exists.",
                            Decision::Full => return "This body item is retained because the colony's corpse list is full.",
                            Decision::Invalid => return "This body item is retained because its body data is invalid.",
                            Decision::Ready => {}
                        }
                        let Some(marked) = part_item::mark_body(&*host, stack, &body, &token) else { return "This body item could not be marked for migration."; };
                        if !host.living(player.entity()).is_some_and(|living| living.set_hand_item(host, event.click.hand, Some(marked)) == Ok(true)) { return "This body item could not be marked for migration."; }
                        let now = player.level(&*host).and_then(|l| l.game_time(&*host)).unwrap_or(0).max(0) as u64;
                        legacy_bodies::create(&mut s.camps[target], token, body, at, now, colonist);
                        s.dirty = true;
                        "The corpse is being saved. Restart the world, then use this item again to remove it."
                    }).unwrap_or("This body item is retained while the colony is busy.")
                }
            } else { "This body item is retained: use it inside an overworld colony." }
        }
    } else { "This body item is retained because its body data is missing or invalid." };
    let _ = player.tell(host, Text::literal(message));
    *event.cancellation_result = InteractionResult::SuccessServer;
    Flow::Cancel
}
