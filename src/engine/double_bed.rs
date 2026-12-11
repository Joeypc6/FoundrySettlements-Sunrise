use crate::core::Pos;
use crate::core::beds::geometry::{self, Cell, Facing};
use crate::core::beds::preflight::Preflight;
use mod_api::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ExactCell {
    pub pos: Pos,
    pub block: &'static str,
    pub facing: &'static str,
    pub part: &'static str,
}

use crate::core::beds::double::{self, Kind, KINDS};

fn facing_of(name: &str) -> Option<Facing> {
    Some(match name { "north" => Facing::North, "east" => Facing::East, "south" => Facing::South, "west" => Facing::West, _ => return None })
}

fn read_cell(host: &dyn Host, level: LevelRef, pos: Pos) -> Option<(String, String, String)> {
    let state = level.block_state(host, pos)?;
    let id = state.block().id(host)?.to_owned();
    let states = host.block_states();
    let meta = states.metadata()?;
    let part = state.property(&*meta, "part").ok()??.to_owned();
    let facing = state.property(&*meta, "facing").ok()??.to_owned();
    Some((id, part, facing))
}

/// The item's Part: the game places the left pair, this adds the right pair or takes the placement back.
pub struct DoubleBedItem;

#[mod_api::sunrise_part]
impl ItemPart for DoubleBedItem {
    fn on_block_placed_by(&self, host: &mut dyn ServerHost, event: &mut OnBlockPlacedByEvent<'_>) {
        let Some((id, part, facing)) = read_cell(&*host, event.level, event.pos) else { return };
        let Some((kind, true)) = double::kind_of(&id) else { return };
        let Some(facing) = facing_of(&facing).filter(|_| part == "foot") else { return };
        if !complete(host, event, kind, facing) {
            take_back(host, event, kind, facing);
        }
    }
}

fn complete(host: &mut dyn ServerHost, event: &OnBlockPlacedByEvent<'_>, kind: &Kind, facing: Facing) -> bool {
    let Some(player) = event.placer.filter(|p| p.is_fake(&*host) == Some(false)) else { return false };
    let level = event.level;
    let cells = exact_cells(kind, event.pos, facing);
    let mut checks = super::bed_preflight::Checks { host, level, player };
    for cell in [cells[1], cells[3]] {
        if !(checks.allowed(cell.pos) && checks.replaceable(cell.pos) && checks.supported(cell.pos) && checks.unoccupied(cell.pos)) { return false; }
    }
    for cell in [cells[1], cells[3]] {
        let Some(state) = state_of(&*host, cell) else { return false };
        if level.set_block(host, cell.pos, state, BlockUpdateFlags::CLIENTS | BlockUpdateFlags::KNOWN_SHAPE).is_err() { return false; }
    }
    true
}

fn state_of(host: &dyn Host, cell: ExactCell) -> Option<BlockState> {
    let states = host.block_states();
    let meta = states.metadata()?;
    let state = meta.default_state(meta.key(cell.block)?).ok()?;
    let state = meta.with(state, "facing", cell.facing).ok()?;
    meta.with(state, "part", cell.part).ok()
}

fn take_back(host: &mut dyn ServerHost, event: &OnBlockPlacedByEvent<'_>, kind: &Kind, facing: Facing) {
    let cells = exact_cells(kind, event.pos, facing);
    for cell in [cells[0], cells[2], cells[1], cells[3]] {
        if read_cell(&*host, event.level, cell.pos).is_some_and(|(id, _, _)| id == cell.block) {
            let _ = event.level.remove_block(host, cell.pos, false);
        }
    }
    let Some(player) = event.placer else { return };
    if player.game_mode(&*host) != Some(GameMode::Creative) {
        if let Some(stack) = item_stack(&*host, kind) { let _ = player.give_stack(host, stack); }
    }
    let _ = player.action_bar(host, super::lang::text(&crate::line!("message.foundry_settlements.double_bed_blocked", "The double bed needs a clear 2x2 floor.")));
}

fn item_stack(host: &dyn Host, kind: &Kind) -> Option<ItemStack> {
    ItemStack::new(host.item_key(&Identifier::parse(kind.item).ok()?)?, 1)
}

/// A player breaks one piece: the rest of an intact bed goes with it and one item drops, none in creative.
pub fn broken(host: &mut dyn ServerHost, event: &BreakBlockEvent<'_>) {
    let Some(level) = host.players().acting_player().and_then(|p| p.level(&*host)).or_else(|| host.level(super::DIMENSION)) else { return };
    let (cells, kind) = {
        let host: &dyn Host = &*host;
        let kind = read_cell(host, level, event.pos).and_then(|(id, _, _)| double::kind_of(&id).map(|(k, _)| k));
        (double::resolve(event.pos, |p| read_cell(host, level, p)), kind)
    };
    let (Some(cells), Some(kind)) = (cells, kind) else { return };
    for p in cells.into_iter().filter(|p| *p != event.pos) {
        let _ = level.remove_block(host, p, false);
    }
    if host.players().acting_player().is_some_and(|p| p.game_mode(&*host) == Some(GameMode::Creative)) { return; }
    if let Some(stack) = item_stack(&*host, kind) {
        let _ = level.spawn_item(host, f64::from(event.pos[0]) + 0.5, f64::from(event.pos[1]) + 0.3, f64::from(event.pos[2]) + 0.5, stack, 10);
    }
}

pub fn register(r: &mut dyn Registrar) {
    for kind in &KINDS {
        let key = r.item_key(kind.item);
        r.item_part(key, DoubleBedItem);
    }
}

pub(crate) fn exact_cells(kind: &Kind, anchor: Pos, facing: Facing) -> [ExactCell; 4] {
    let direction = match facing {
        Facing::North => "north",
        Facing::East => "east",
        Facing::South => "south",
        Facing::West => "west",
    };
    Cell::ALL.map(|cell| ExactCell {
        pos: geometry::cell_pos(anchor, facing, cell),
        block: match cell {
            Cell::LeftFoot | Cell::LeftHead => kind.left,
            Cell::RightFoot | Cell::RightHead => kind.right,
        },
        facing: direction,
        part: match cell {
            Cell::LeftFoot | Cell::RightFoot => "foot",
            Cell::LeftHead | Cell::RightHead => "head",
        },
    })
}
pub(crate) fn resolve_cells<S>(
    kind: &Kind,
    anchor: Pos,
    facing: Facing,
    mut resolve: impl FnMut(ExactCell) -> Option<S>,
) -> Option<[(Pos, S); 4]> {
    let [a, b, c, d] = exact_cells(kind, anchor, facing);
    Some([
        (a.pos, resolve(a)?),
        (b.pos, resolve(b)?),
        (c.pos, resolve(c)?),
        (d.pos, resolve(d)?),
    ])
}
pub(crate) fn journal_matches<A: PartialEq, S: PartialEq>(
    actor: A,
    actual_actor: Option<A>,
    expected: &[(Pos, S); 4],
    writes: &[(Pos, S)],
) -> bool {
    actual_actor == Some(actor)
        && writes.len() == 4
        && expected.iter().enumerate().all(|(i, (pos, state))| {
            expected[..i].iter().all(|(other, _)| other != pos)
                && writes
                    .iter()
                    .filter(|(at, value)| at == pos && value == state)
                    .count()
                    == 1
        })
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_cells_follow_geometry_and_states_for_every_facing() {
        for (facing, kind) in [Facing::North, Facing::East, Facing::South, Facing::West].into_iter().flat_map(|f| KINDS.iter().map(move |k| (f, k))) {
            let cells = exact_cells(kind, [4, 64, 5], facing);
            for (i, cell) in Cell::ALL.into_iter().enumerate() {
                assert_eq!(cells[i].pos, geometry::cell_pos([4, 64, 5], facing, cell));
                assert_eq!(
                    cells[i].block,
                    if i % 2 == 0 { kind.left } else { kind.right }
                );
                assert_eq!(cells[i].part, if i < 2 { "foot" } else { "head" });
                assert_eq!(
                    cells[i].facing,
                    match facing {
                        Facing::North => "north",
                        Facing::East => "east",
                        Facing::South => "south",
                        Facing::West => "west",
                    }
                );
            }
        }
    }
    #[test]
    fn journal_requires_exact_actor_and_four_unique_exact_writes() {
        let expected = [
            ([0, 0, 0], 1),
            ([1, 0, 0], 2),
            ([0, 0, 1], 3),
            ([1, 0, 1], 4),
        ];
        assert!(journal_matches(7, Some(7), &expected, &expected));
        assert!(!journal_matches(7, None, &expected, &expected));
        assert!(!journal_matches(7, Some(8), &expected, &expected));
        assert!(!journal_matches(7, Some(7), &expected, &expected[..3]));
        let mut wrong = expected;
        wrong[3] = wrong[0];
        assert!(!journal_matches(7, Some(7), &expected, &wrong));
        wrong = expected;
        wrong[3].1 = 9;
        assert!(!journal_matches(7, Some(7), &expected, &wrong));
        let mut extra = expected.to_vec();
        extra.push(([2, 0, 0], 5));
        assert!(!journal_matches(7, Some(7), &expected, &extra));
    }
    #[test]
    fn state_resolution_refuses_a_missing_cell_state() {
        let mut calls = 0;
        let result = resolve_cells(&KINDS[1], [0, 64, 0], Facing::North, |cell| {
            calls += 1;
            (calls != 3).then_some((cell.block, cell.facing, cell.part))
        });
        assert!(result.is_none());
    }
}
