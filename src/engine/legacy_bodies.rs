use mod_api::*;
use super::{part_item, state};
use crate::core::{legacy_bodies::{self, Decision}, part_items};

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
            let committed = state::try_with_state(|s| s.loaded && legacy_bodies::can_remove(&s.camps, &s.committed_body_tokens, &token, &body)).unwrap_or(false);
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
                let mut bytes = [0u8; 16];
                if getrandom::getrandom(&mut bytes).is_err() { "This body item is retained because a secure migration identifier is unavailable." }
                else {
                    let token: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
                    state::try_with_state(|s| {
                        if !s.loaded { return "This body item is retained while the colony loads."; }
                        if s.camps.iter().any(|c| c.migrated_bodies.iter().any(|m| m.token == token)) { return "This body item is retained because its migration identifier is already in use."; }
                        let targets: Vec<usize> = s.camps.iter().enumerate().filter(|(_, c)| {
                            let dx = i128::from(at[0]) - i128::from(c.center[0]);
                            let dz = i128::from(at[2]) - i128::from(c.center[2]);
                            dx * dx + dz * dz <= i128::from(c.radius).pow(2)
                        }).map(|(i, _)| i).collect();
                        if targets.len() != 1 { return "This body item is retained: stand inside exactly one colony to migrate it."; }
                        match legacy_bodies::can_create(&s.camps, targets[0], &body) {
                            Decision::Ambiguous => return "This body item is retained because a similar corpse or burial already exists.",
                            Decision::Full => return "This body item is retained because the colony's corpse list is full.",
                            Decision::Invalid => return "This body item is retained because its body data is invalid.",
                            Decision::Ready => {}
                        }
                        let Some(marked) = part_item::mark_body(&*host, stack, &body, &token) else { return "This body item could not be marked for migration."; };
                        if !host.living(player.entity()).is_some_and(|living| living.set_hand_item(host, event.click.hand, Some(marked)) == Ok(true)) { return "This body item could not be marked for migration."; }
                        let now = player.level(&*host).and_then(|l| l.game_time(&*host)).unwrap_or(0).max(0) as u64;
                        legacy_bodies::create(&mut s.camps[targets[0]], token, body, at, now, colonist);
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
