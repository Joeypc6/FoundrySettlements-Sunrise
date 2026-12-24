//! The 2x2 and 3x3 animal beds as one block structure: placed whole, broken whole, one item back.

use crate::core::Pos;
use crate::core::animals::big_beds::{self, LARGE_BED, LIE_HEIGHT, MEDIUM_BED};
use crate::core::bed_place::{self, BedState};
use mod_api::*;

/// A bed state's block id, `facing` (its front) and `index`.
type Cell = (String, String, String);

fn decode(host: &dyn Host, state: BlockState) -> Option<Cell> {
    let id = state.block().id(host)?;
    if !big_beds::is_big(id) {
        return None;
    }
    let states = host.block_states();
    let meta = states.metadata()?;
    let front = state.property(&*meta, "facing").ok()??.to_owned();
    let index = state.property(&*meta, "index").ok()??.to_owned();
    Some((id.to_owned(), front, index))
}

fn read(host: &dyn Host, level: LevelRef, pos: Pos) -> Option<Cell> {
    decode(host, level.block_state(host, pos)?)
}

fn decode_in(level: &dyn LevelHost, state: BlockState) -> Option<Cell> {
    let id = level.state_block(state)?;
    if !big_beds::is_big(id) {
        return None;
    }
    let meta = level.block_states().metadata()?;
    let front = state.property(&*meta, "facing").ok()??.to_owned();
    let index = state.property(&*meta, "index").ok()??.to_owned();
    Some((id.to_owned(), front, index))
}

/// Whether the cell at `pos` is cell `index` of the bed `block` facing `front`.
fn is_cell(level: &dyn LevelHost, pos: Pos, (block, front, _): &Cell, index: u8) -> bool {
    level
        .block_state(pos)
        .and_then(|state| decode_in(level, state))
        .is_some_and(|(b, f, i)| b == *block && f == *front && i == index.to_string())
}

fn footprint(pos: Pos, state: BedState) -> Option<Vec<bed_place::Cell>> {
    let origin = bed_place::origin(pos, state.size, state.facing, state.index())?;
    bed_place::footprint(origin, state.size, state.facing)
}

/// Every cell the bed state placed at `pos` covers, or nothing for another block.
pub fn cells_of_state(host: &dyn Host, state: BlockState, pos: Pos) -> Option<Vec<Pos>> {
    let (block, front, index) = decode(host, state)?;
    big_beds::cells(pos, big_beds::state_of(&block, &front, &index)?)
}

/// Where an animal lies on the big bed at `pos`: the middle of the whole bed.
pub fn lay_point(host: &dyn Host, level: LevelRef, pos: Pos) -> Option<[f64; 3]> {
    let cells = cells_of_state(host, level.block_state(host, pos)?, pos)?;
    Some(big_beds::middle(&cells, LIE_HEIGHT))
}

pub struct BigBedPart;

#[mod_api::sunrise_part]
impl BlockPart for BigBedPart {
    /// Refuses a placement unless every cell has free room on solid ground.
    fn can_survive(&self, level: LevelSide, event: &mut CanSurviveEvent) -> Option<bool> {
        let (LevelSide::Server(level) | LevelSide::Client(level)) = level;
        let cell = decode_in(level, event.state)?;
        let state = big_beds::state_of(&cell.0, &cell.1, &cell.2)?;
        let cells = footprint([event.pos.x, event.pos.y, event.pos.z], state)?;
        let states = level.block_states();
        let ground = |at: &bed_place::Cell| {
            let [x, y, z] = at.pos;
            big_beds::Ground {
                loaded: level.is_loaded(at.pos),
                own: is_cell(level, at.pos, &cell, at.index),
                replaceable: level
                    .block_state(at.pos)
                    .is_some_and(|s| states.replaceable(s) == Some(true)),
                sturdy: level.block_face_sturdy([x, y - 1, z], BlockFace::Up, SupportType::Full)
                    == Some(true),
            }
        };
        Some(big_beds::fits(&cells, ground))
    }

    /// The game places the origin; this adds the other cells.
    fn set_placed_by(&self, host: &mut dyn ServerHost, event: &mut SetPlacedByEvent<'_>) {
        let Some((block, front, index)) = read(&*host, event.level, event.pos) else {
            return;
        };
        if index != "0" {
            return;
        }
        let Some(cells) =
            big_beds::state_of(&block, &front, &index).and_then(|s| footprint(event.pos, s))
        else {
            return;
        };
        let mut written = vec![event.pos];
        for cell in cells.iter().skip(1) {
            if read(&*host, event.level, cell.pos)
                .is_some_and(|(b, f, i)| b == block && f == front && i == cell.index.to_string())
            {
                continue;
            }
            if !write_cell(host, event.level, cell, event.state) {
                for pos in written {
                    let _ = event.level.remove_block(host, pos, false);
                }
                refund(host, event, &block);
                return;
            }
            written.push(cell.pos);
        }
    }

    /// A bed that lost a cell goes whole; only the origin's loot drops the item.
    fn update_shape(
        &self,
        level: &mut dyn LevelTicksHost,
        event: &mut UpdateShapeEvent,
    ) -> Option<BlockState> {
        let cell = decode_in(&*level, event.state)?;
        let state = big_beds::state_of(&cell.0, &cell.1, &cell.2)?;
        let cells = footprint([event.pos.x, event.pos.y, event.pos.z], state)?;
        let stands = |at: &bed_place::Cell| {
            level
                .is_loaded(at.pos)
                .then(|| is_cell(&*level, at.pos, &cell, at.index))
        };
        if !big_beds::torn(&cells, stands) {
            return None;
        }
        let meta = level.block_states().metadata()?;
        meta.default_state(meta.key("minecraft:air")?).ok()
    }
}

fn write_cell(
    host: &mut dyn ServerHost,
    level: LevelRef,
    cell: &bed_place::Cell,
    origin: BlockState,
) -> bool {
    let free = level
        .block_state(&*host, cell.pos)
        .is_some_and(|s| host.block_states().replaceable(s) == Some(true));
    if !free {
        return false;
    }
    let states = host.block_states();
    let Some(meta) = states.metadata() else {
        return false;
    };
    let Ok(state) = meta.with(origin, "index", &cell.index.to_string()) else {
        return false;
    };
    level
        .set_block(
            host,
            cell.pos,
            state,
            BlockUpdateFlags::CLIENTS | BlockUpdateFlags::KNOWN_SHAPE,
        )
        .is_ok()
}

fn refund(host: &mut dyn ServerHost, event: &SetPlacedByEvent<'_>, block: &str) {
    let player = event
        .placer
        .and_then(|p| host.living(p))
        .and_then(|l| l.player(&*host));
    if player.is_some_and(|p| p.game_mode(&*host) == Some(GameMode::Creative)) {
        return;
    }
    let Some(key) = Identifier::parse(block)
        .ok()
        .and_then(|id| host.item_key(&id))
    else {
        return;
    };
    let Some(stack) = ItemStack::new(key, 1) else {
        return;
    };
    let [x, y, z] = event.pos.map(f64::from);
    let _ = event
        .level
        .spawn_item(host, x + 0.5, y + 0.3, z + 0.5, stack, 10);
}

/// A creative player breaks another cell than the origin: the origin goes first, so nothing drops.
pub fn broken(host: &mut dyn ServerHost, event: &BreakBlockEvent<'_>) {
    let Some(player) = host.players().acting_player() else {
        return;
    };
    if player.game_mode(&*host) != Some(GameMode::Creative) {
        return;
    }
    let Some(level) = player.level(&*host) else {
        return;
    };
    let Some((block, front, index)) = read(&*host, level, event.pos) else {
        return;
    };
    let origin = big_beds::state_of(&block, &front, &index)
        .and_then(|s| bed_place::origin(event.pos, s.size, s.facing, s.index()));
    if let Some(origin) = origin.filter(|o| *o != event.pos) {
        let _ = level.remove_block(host, origin, false);
    }
}

pub fn register(r: &mut dyn Registrar) {
    for id in [MEDIUM_BED, LARGE_BED] {
        let key = r.block_key(id);
        r.block_part(key, BigBedPart);
    }
}
