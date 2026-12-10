use super::state::with_state;
use super::{lang, preview::GhostTarget, world, DIMENSION};
use crate::core::build_contribution::{self, Decision, Target};
use crate::core::camp::Camp;
use crate::core::placement::CellState;
use crate::core::Pos;
use mod_api::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ContributionRequest {
    pub pos: Pos,
    pub order: u32,
    pub origin: Pos,
    pub repair: bool,
}

impl From<GhostTarget> for ContributionRequest {
    fn from(target: GhostTarget) -> Self {
        Self {
            pos: target.pos,
            order: target.order,
            origin: target.origin,
            repair: target.repair,
        }
    }
}

pub(crate) enum Validation {
    Refused,
    Needed(String),
    Ready {
        camp: (u128, String),
        target: Target,
    },
}

impl Validation {
    pub(crate) fn needed_message(item: &str) -> Text {
        let (namespace, path) = item.split_once(':').unwrap_or(("minecraft", item));
        let name = Text::translate_with_fallback(
            &format!("block.{namespace}.{path}"),
            crate::core::modules::item_name(item),
            Vec::new(),
        );
        lang::trt(
            "screen.foundry_settlements.wo_needs",
            "Needs %s %s",
            vec![Text::literal("1"), name],
        )
    }
}

fn aimed(pos: Pos, eye: [f64; 3], dir: [f64; 3], limit: f64) -> bool {
    if !limit.is_finite() || limit <= 0.0 || eye.iter().chain(dir.iter()).any(|v| !v.is_finite()) {
        return false;
    }
    let min = std::array::from_fn(|i| (f64::from(pos[i]) - eye[i]) as f32);
    let max = std::array::from_fn(|i| min[i] + 1.0);
    let dir = dir.map(|v| v as f32);
    crate::core::hitboxes::ray_aabb([0.0; 3], dir, min, max, limit as f32)
        .is_some_and(|t| t < limit as f32)
}

fn expected_item<'a>(camp: &'a Camp, ask: ContributionRequest) -> Option<&'a str> {
    if ask.repair {
        let ghost = camp.damage.get(ask.pos)?;
        (ask.order == 0 && ghost.building == ask.origin && !ghost.turned)
            .then_some(ghost.item.as_deref())
            .flatten()
    } else {
        let order = camp.orders.iter().find(|o| {
            o.id == ask.order
                && o.origin == ask.origin
                && !o.done
                && !o.ghosts
                && o.kind != crate::core::construction::Kind::Remove
        })?;
        order
            .blueprint
            .parts
            .iter()
            .enumerate()
            .find(|(i, _)| order.part_pos(*i) == ask.pos)
            .map(|(_, part)| part.item.as_str())
    }
}

fn decide(
    camp: &Camp,
    player: u128,
    ask: ContributionRequest,
    cell: &CellState,
    held: Option<&str>,
) -> Validation {
    let Some(item) = expected_item(camp, ask) else {
        return Validation::Refused;
    };
    let Decision::Place(target) =
        build_contribution::decide(camp, player, ask.pos, cell, Some(item))
    else {
        return Validation::Refused;
    };
    if target.repair != ask.repair || (!ask.repair && target.order != Some(ask.order)) {
        return Validation::Refused;
    }
    if held != Some(target.item.as_str()) {
        return Validation::Needed(target.item);
    }
    Validation::Ready {
        camp: (camp.owner, camp.name.clone()),
        target,
    }
}

pub(crate) fn validate(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    ask: ContributionRequest,
) -> Validation {
    let Some(level) = player
        .level(&*host)
        .filter(|&level| host.level(DIMENSION) == Some(level))
    else {
        return Validation::Refused;
    };
    let entity = player.entity();
    let Some(eye) = entity.eye_position(&*host) else {
        return Validation::Refused;
    };
    let Some([yaw, pitch]) = entity.rotation(&*host) else {
        return Validation::Refused;
    };
    let (yaw, pitch) = ((yaw as f64).to_radians(), (pitch as f64).to_radians());
    let dir = [
        -yaw.sin() * pitch.cos(),
        -pitch.sin(),
        yaw.cos() * pitch.cos(),
    ];
    let Some(mut limit) = host
        .living(entity)
        .and_then(|living| living.attribute_value(&*host, "minecraft:block_interaction_range"))
    else {
        return Validation::Refused;
    };
    if !limit.is_finite() || limit <= 0.0 {
        return Validation::Refused;
    }
    let end = std::array::from_fn(|i| eye[i] + dir[i] * limit);
    match level.clip(
        &*host,
        eye,
        end,
        ClipBlock::Outline,
        ClipFluid::None,
        CollisionContext::Entity(entity),
    ) {
        Ok(ClipOutcome::Hit(hit)) => {
            limit = limit.min(
                ((hit.location[0] - eye[0]).powi(2)
                    + (hit.location[1] - eye[1]).powi(2)
                    + (hit.location[2] - eye[2]).powi(2))
                .sqrt(),
            );
        }
        Ok(ClipOutcome::Miss) => {}
        _ => return Validation::Refused,
    }
    if !aimed(ask.pos, eye, dir, limit) {
        return Validation::Refused;
    }
    let held = host.living(entity).and_then(|living| {
        living
            .with_hand_item(&*host, Hand::Main, |v| v.project())
            .flatten()
    });
    let held_id = held
        .as_ref()
        .filter(|stack| stack.count() > 0)
        .and_then(|stack| stack.item().id(&*host))
        .map(str::to_owned);
    let cell = world::cell_state(host, level, ask.pos);
    with_state(|state| {
        state
            .camps
            .iter()
            .map(|camp| decide(camp, player.uuid(), ask, &cell, held_id.as_deref()))
            .find(|v| !matches!(v, Validation::Refused))
            .unwrap_or(Validation::Refused)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::blueprint::{Blueprint, Part};

    fn setup() -> (Camp, ContributionRequest) {
        let mut camp = Camp::new(1, "Test", [0, 64, 0]);
        let blueprint = Blueprint {
            name: "wall".into(),
            parts: vec![Part {
                at: [0, 0, 0],
                block: "minecraft:stone".into(),
                item: "minecraft:stone".into(),
                facing: None,
                props: Vec::new(),
            }],
            style: None,
            graves: Vec::new(),
            volume: None,
        };
        let pos = [2, 64, 0];
        let order = camp
            .place_order(blueprint, pos, 0, None, &[], None)
            .unwrap();
        (
            camp,
            ContributionRequest {
                pos,
                order,
                origin: pos,
                repair: false,
            },
        )
    }

    #[test]
    fn validates_live_identity_permission_item_and_cell() {
        let (mut camp, ask) = setup();
        assert!(matches!(
            decide(&camp, 1, ask, &CellState::Air, Some("minecraft:stone")),
            Validation::Ready { .. }
        ));
        assert!(
            matches!(decide(&camp, 1, ask, &CellState::Air, None), Validation::Needed(item) if item == "minecraft:stone")
        );
        assert!(matches!(
            decide(&camp, 2, ask, &CellState::Air, None),
            Validation::Refused
        ));
        assert!(matches!(
            decide(
                &camp,
                1,
                ContributionRequest {
                    origin: [0; 3],
                    ..ask
                },
                &CellState::Air,
                None
            ),
            Validation::Refused
        ));
        assert!(matches!(
            decide(
                &camp,
                1,
                ContributionRequest {
                    repair: true,
                    ..ask
                },
                &CellState::Air,
                None
            ),
            Validation::Refused
        ));
        assert!(matches!(
            decide(
                &camp,
                1,
                ask,
                &CellState::Solid {
                    id: "minecraft:stone".into(),
                    container: false
                },
                None
            ),
            Validation::Refused
        ));
        camp.orders[0].done = true;
        assert!(matches!(
            decide(&camp, 1, ask, &CellState::Air, None),
            Validation::Refused
        ));
    }

    #[test]
    fn ray_requires_reach_and_rejects_obstruction() {
        let pos = [2, 64, 0];
        let eye = [0.5, 64.5, 0.5];
        assert!(aimed(pos, eye, [1.0, 0.0, 0.0], 4.5));
        assert!(!aimed(pos, eye, [1.0, 0.0, 0.0], 1.0));
        assert!(!aimed(pos, eye, [0.0, 0.0, 1.0], 4.5));
    }

    #[test]
    fn repair_requires_current_damage_and_building_identity() {
        let (mut camp, order) = setup();
        camp.orders[0].done = true;
        camp.rt.damage.settings.cap = usize::MAX;
        let seen = crate::core::damage::Seen {
            pos: order.pos,
            block: "minecraft:stone".into(),
            props: Vec::new(),
            turned: false,
        };
        assert!(camp.record_removed(order.pos, vec![seen], 0));
        let ask = ContributionRequest {
            order: 0,
            repair: true,
            ..order
        };
        assert!(matches!(
            decide(&camp, 1, ask, &CellState::Air, Some("minecraft:stone")),
            Validation::Ready { .. }
        ));
        assert!(matches!(
            decide(
                &camp,
                1,
                ContributionRequest {
                    origin: [99; 3],
                    ..ask
                },
                &CellState::Air,
                None
            ),
            Validation::Refused
        ));
        camp.settle_ghost(ask.pos);
        assert!(matches!(
            decide(&camp, 1, ask, &CellState::Air, None),
            Validation::Refused
        ));
    }
}
