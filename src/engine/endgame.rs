//! ENDGAME (#863) adapter: right-clicking a Helm Console or a Victory Plaque, and `/foundry ark`.

use mod_api::*;

use super::commands::{Answer, player_of, with_view};
use super::state::{State, try_with_state};
use super::{camp_of, lang, screens};
use crate::core::{Pos, World};
use crate::core::claims::Claim;
use crate::core::endgame::{self, Ask, PLAQUE, Part, Survey};
use crate::core::ui::ark;
use crate::tr;

pub fn right_click_block(host: &mut dyn ServerHost, event: &mut RightClickBlockEvent<'_>) -> Flow {
    if event.click.dimension != LevelDimension::Overworld || event.click.hand != Hand::Main {
        return Flow::Continue;
    }
    let pos = event.click.pos;
    let Some(player) = host.player(event.click.player) else { return Flow::Continue };
    let Some(level) = player.level(&*host) else { return Flow::Continue };
    let block = level.block_state(&*host, pos).and_then(|s| s.block().id(&*host));
    let helm = block == Some(Part::Helm.block());
    if !helm && block != Some(PLAQUE) {
        return Flow::Continue;
    }
    let body = player.body(&*host).map(|b| b.entity());
    if event.click.stack.is_some() && body.and_then(|b| b.is_crouching(&*host)).unwrap_or(false) {
        return Flow::Continue;
    }
    let at = body.and_then(|b| b.position(&*host));
    let uuid = player.uuid();
    let pos = [pos[0], pos[1], pos[2]];
    let part_at = |p: Pos| level.block_state(&*host, p).map(|b| b.block().id(&*host).and_then(Part::of));
    let found = if helm { endgame::survey_by(part_at, pos) } else { None };
    let owner_profile_name = host.players().profile_by_uuid(uuid).map(|p| p.name.to_owned());
    let known = try_with_state(|s| {
        if let Some(ref name) = owner_profile_name
            && let Some(i) = camp_of(s, uuid, at)
            && s.camps[i].owner == uuid
            && s.camps[i].owner_name.is_empty()
        {
            s.camps[i].owner_name = name.clone();
            s.dirty = true;
        }
        touch(s, uuid, at, pos, helm, found, |old| part_at(old).is_none_or(|p| p == Some(Part::Helm)))
    })
    .flatten();
    let refusal = match (known, ark::screen()) {
        (None, _) => Some(tr!("message.foundry_settlements.no_camp", "You have no camp.")),
        (Some(Touch::Opens), Some(screen)) => screens::open(host, player, screen).err(),
        (Some(Touch::Busy), _) => Some(tr!("message.foundry_settlements.ark_running", "The Aether Reactor is already running.")),
        (Some(_), _) => Some(tr!("message.foundry_settlements.ark_silent", "It stays silent: your settlement does not know this craft.")),
    };
    if let Some(text) = refusal {
        let _ = player.tell(host, text);
    }
    *event.cancellation_result = InteractionResult::SuccessServer;
    Flow::Cancel
}

/// What comes of using a helm or a plaque.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Touch {
    Opens,
    /// The settlement does not know the craft.
    Silent,
    /// Another helm's reactor is starting up.
    Busy,
}

/// A player used the block at `pos`; a helm the settlement's people use becomes their ark's, with the parts `found`.
/// `stands` says whether a helm used before may still be there.
pub(super) fn touch(s: &mut State, player: u128, at: Option<[f64; 3]>, pos: Pos, helm: bool, found: Option<Survey>, stands: impl Fn(Pos) -> bool) -> Option<Touch> {
    let i = camp_of(s, player, at)?;
    let camp = &mut s.camps[i];
    if !Claim::of(camp).holds(pos) || !camp.admits(player) {
        return Some(Touch::Silent);
    }
    if helm && camp.is_manager(player) {
        if camp.endgame.startup.is_some() && camp.endgame.helm.is_some_and(|old| old != pos && stands(old)) {
            return Some(Touch::Busy);
        }
        camp.endgame.helm = Some(pos);
        camp.rt.endgame.survey = found;
        s.dirty = true;
    }
    Some(if endgame::discovered(&s.camps[i]) { Touch::Opens } else { Touch::Silent })
}

/// What `/foundry ark` is asked for.
pub(super) enum Order<'a> {
    Status,
    Do(Ask),
    Board(&'a str),
    Chronicle,
}

pub(super) fn run(host: &mut dyn ServerHost, source: &CommandSource, order: Order) -> Answer {
    let who = player_of(source)?.uuid();
    let owner_profile_name = host.players().profile_by_uuid(who).map(|p| p.name.to_owned());
    with_view(host, source, |camp, w| {
        if camp.owner == who
            && camp.owner_name.is_empty()
            && let Some(ref name) = owner_profile_name
        {
            camp.owner_name = name.clone();
            w.persist_soon();
        }
        if !camp.admits(who) {
            return vec![tr!("message.foundry_settlements.ark_hidden", "You cannot see this settlement's ark.")];
        }
        let now = crate::core::World::time(w);
        match order {
            Order::Do(ask) => {
                let (Ok(answer) | Err(answer)) = endgame::act(camp, w, who, ask, now);
                vec![lang::text(&answer)]
            }
            Order::Board(name) => {
                let Some(id) = camp.by_name(name) else {
                    return vec![tr!("message.foundry_settlements.expedition_no_colonist", "No colonist named %s.", name)];
                };
                match endgame::toggle_passenger(camp, who, id) {
                    Err(why) => vec![lang::text(&why)],
                    Ok(()) if camp.endgame.passengers.contains(&id) => vec![tr!("message.foundry_settlements.ark_will_board", "%s will board the ark.", name)],
                    Ok(()) => vec![tr!("message.foundry_settlements.ark_will_stay", "%s stays.", name)],
                }
            }
            Order::Status => match (camp.endgame.startup, camp.endgame.helm.and_then(|helm| endgame::survey(w, helm))) {
                (Some(s), _) if s.stable(now) => vec![tr!("ui.foundry_settlements.ark_ready", "The reactor is stable: the ark can leave.")],
                (Some(s), _) => vec![lang::text(&crate::line!(
                    "ui.foundry_settlements.ark_running",
                    "Hours until stable: %s; waves so far: %s",
                    (s.ready - now).div_ceil(crate::core::timing::MC_HOUR),
                    s.wave
                ))],
                (None, None) => vec![tr!("message.foundry_settlements.ark_no_helm", "Use a Helm Console of the ark first.")],
                (None, Some(found)) => {
                    let problems = endgame::problems(camp, &found);
                    if problems.is_empty() { vec![tr!("ui.foundry_settlements.ark_complete", "The ark is complete.")] } else { problems.iter().map(lang::text).collect() }
                }
            },
            Order::Chronicle if camp.endgame.victories.is_empty() => vec![tr!("message.foundry_settlements.chronicle_empty", "Nobody has left this settlement for the sky yet.")],
            Order::Chronicle => camp.endgame.victories.iter().flat_map(ark::lines).map(|l| lang::text(&l)).collect(),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::camp::Camp;
    use crate::core::screens::{Click, Live};
    use crate::core::ui::paper::placed;
    use crate::core::ui::paper_tests::control_at;
    use crate::core::ui::view::Body;
    use std::collections::HashMap;

    const OWNER: u128 = 0xA2C;
    const HELM: Pos = [6, 81, 0];

    fn parts() -> HashMap<Pos, Part> {
        let mut parts: HashMap<Pos, Part> = (0..12).map(|x| ([x, 80, 0], Part::Keel)).collect();
        parts.extend((0..4).map(|x| ([x, 79, 0], Part::Thruster)));
        parts.extend([(HELM, Part::Helm), ([5, 81, 0], Part::Reactor), ([7, 81, 0], Part::Berth)]);
        parts
    }

    fn found(helm: Pos) -> Option<Survey> {
        let parts = parts();
        endgame::survey_by(|p| Some(parts.get(&p).copied()), helm)
    }

    fn state() -> State {
        let mut camp = Camp::new(OWNER, "Test", [0, 64, 0]);
        camp.research.done.extend(Part::ALL.map(|p| p.research().to_owned()));
        let mut s = State::default();
        s.camps.push(camp);
        s
    }

    #[test]
    fn the_first_use_of_a_helm_opens_a_page_that_knows_the_ark() {
        let mut s = state();
        assert_eq!(touch(&mut s, OWNER, None, HELM, true, found(HELM), |_| true), Some(Touch::Opens));
        let (view, targets) = crate::core::ui::build::view(&s.camps[0], ark::screen().unwrap(), OWNER, &Live::default(), 0).unwrap();
        let Body::Zones(page) = view.body else { panic!() };
        let (row, cell, _) = placed(&targets.rows).find(|(_, _, c)| matches!(c, Click::Custom { code: 1, .. })).expect("a start button");
        assert!(control_at(&page.rows, row, cell).on, "{:?}", page.rows[row]);
    }

    #[test]
    fn a_running_startup_keeps_its_helm() {
        let mut s = state();
        touch(&mut s, OWNER, None, HELM, true, found(HELM), |_| true);
        s.camps[0].endgame.startup = Some(Default::default());
        let survey = s.camps[0].rt.endgame.survey.clone();
        assert_eq!(touch(&mut s, OWNER, None, [30, 81, 0], true, None, |_| true), Some(Touch::Busy));
        assert_eq!((s.camps[0].endgame.helm, &s.camps[0].rt.endgame.survey), (Some(HELM), &survey));
        assert_eq!(touch(&mut s, OWNER, None, HELM, true, found(HELM), |_| true), Some(Touch::Opens), "its own helm still opens");
        assert_eq!(touch(&mut s, OWNER, None, [7, 82, 0], true, None, |_| false), Some(Touch::Opens), "a destroyed helm is replaced");
        assert_eq!(s.camps[0].endgame.helm, Some([7, 82, 0]));
    }

    #[test]
    fn the_ark_window_is_redrawn_only_after_the_camp_answered_the_press() {
        let mut s = state();
        let again = (OWNER, (OWNER, "Test".to_owned()), ark::screen().unwrap(), 0);
        s.redraw = vec![again.clone()];
        s.camps[0].rt.endgame.asks.push((OWNER, Ask::Start));
        assert!(screens::take_redraws(&mut s).is_empty());
        s.camps[0].rt.endgame.asks.clear();
        assert_eq!(screens::take_redraws(&mut s), [again]);
    }
}
