//! `/foundry debug wound ...` (op): wounds, infections, bandages and scars on demand, and what the nearest mob or raider shows.

use super::commands::{Answer, int, player_of, with_view, word};
use super::lang::lit;
use crate::core::wound_debug::{self, KINDS};
use crate::tr;
use mod_api::*;

/// Blocks to the mob a command means.
const REACH: f64 = 16.0;

/// The mob or raider nearest to the player whose wounds are drawn.
fn nearest(
    host: &dyn ServerHost,
    player: PlayerRef,
    mobs_only: bool,
) -> Option<(EntityRef, String)> {
    let at = player.body(host)?.entity().position(host)?;
    let level = player.level(host)?;
    let mut best: Option<(f64, EntityRef, String)> = None;
    let (min, max) = (at.map(|v| v - REACH), at.map(|v| v + REACH));
    let _ = level.visit_entities_in(host, min, max, &mut |e: EntityRef| {
        let kind = super::kind_of(host, e);
        let drawn =
            super::mob_wounds::draws(&kind) || (!mobs_only && super::raid_damage::is_raider(&kind));
        if let Some(p) = e.position(host).filter(|_| drawn && host.living(e).is_some()) {
            let far: f64 = (0..3).map(|i| (p[i] - at[i]).powi(2)).sum();
            if best.as_ref().is_none_or(|b| far < b.0) {
                best = Some((far, e, kind));
            }
        }
        std::ops::ControlFlow::Continue(())
    });
    best.map(|(_, e, kind)| (e, kind))
}

fn nobody() -> Box<Text> {
    Box::new(tr!(
        "message.foundry_settlements.wound_nobody",
        "No creature that shows wounds is within %s blocks.",
        REACH as i32
    ))
}

fn say(host: &mut dyn ServerHost, line: Text) {
    let _ = host.commands().feedback(line, false);
}

/// `wound mob <kind> <part>`: wounds a part of the nearest mob.
pub(super) fn mob(
    host: &mut dyn ServerHost,
    source: &CommandSource,
    cmd: &CommandInvocation,
) -> Answer {
    let player = player_of(source)?;
    let (kind, part) = (
        word(cmd, "kind").unwrap_or_default().to_owned(),
        word(cmd, "part").unwrap_or_default().to_owned(),
    );
    if !KINDS.contains(&kind.as_str()) {
        return Err(Box::new(tr!(
            "message.foundry_settlements.wound_kinds",
            "Unknown wound %s. Use one of: %s.",
            kind,
            KINDS.join(", ")
        )));
    }
    let (entity, name) = nearest(&*host, player, true).ok_or_else(nobody)?;
    let baby = host.living(entity).and_then(|l| l.baby(&*host)) == Some(true);
    let stage = if baby {
        crate::core::health::Stage::Baby
    } else {
        crate::core::health::Stage::Adult
    };
    let mut data = super::animals::read(host, entity).unwrap_or_default();
    if data.body.is_none() {
        data.body = super::health::creature_body(&*host, &name, stage);
    }
    let name = crate::core::short(&name).to_owned();
    if !data
        .body
        .as_mut()
        .is_some_and(|body| wound_debug::mark(body, &kind, &part))
    {
        return Err(Box::new(tr!(
            "message.foundry_settlements.wound_no_part",
            "%s has no %s to wound.",
            name,
            part
        )));
    }
    super::animals::write(host, entity, &data);
    say(
        host,
        tr!(
            "message.foundry_settlements.wound_marked",
            "%s: %s on %s.",
            name,
            kind,
            part
        ),
    );
    Ok(1)
}

/// What a body with a colonist's plan is drawn with, in words.
fn words(name: &str, shown: &super::raider_body::Shown) -> Text {
    let marks: Vec<String> = shown
        .wounds
        .iter()
        .filter_map(|&raw| super::wound_wire::WoundWire::decode(raw))
        .map(|w| {
            format!(
                "{:?} {:?}{}{}",
                w.part,
                w.kind,
                if w.severe { " severe" } else { "" },
                if w.tended { " tended" } else { "" }
            )
        })
        .collect();
    let hold = super::action_poses::clutch(&shown.wounds)
        .map_or_else(|| "-".to_owned(), |c| format!("{:?}", c.spot));
    line(name, &marks, shown.bleed, shown.limp, &hold)
}

fn line(name: &str, marks: &[String], bleed: u8, limp: u8, hold: &str) -> Text {
    let marks = if marks.is_empty() {
        "-".to_owned()
    } else {
        marks.join(", ")
    };
    lit(format!(
        "{name}: marks {marks}; bleed {bleed}; limp {limp}; holds {hold}"
    ))
}

/// `wound show`: the marks, the bleeding and the limp the nearest mob or raider is drawn with.
pub(super) fn show(host: &mut dyn ServerHost, source: &CommandSource) -> Answer {
    let player = player_of(source)?;
    let (entity, kind) = nearest(&*host, player, false).ok_or_else(nobody)?;
    let name = crate::core::short(&kind).to_owned();
    let text = if super::raid_damage::is_raider(&kind) {
        words(&name, &super::raider_body::shown(entity.id().get()))
    } else {
        let body = super::animals::read(host, entity).and_then(|data| data.body);
        body.map_or_else(
            || line(&name, &[], 0, 0, "-"),
            |body| {
                let marks = super::mob_wounds::described(&body);
                let bleed = super::mob_wounds::bleeding(&body);
                line(&name, &marks, bleed, super::limp::quad_code(&body), "-")
            },
        )
    };
    say(host, text);
    Ok(1)
}

/// `wound show <colonist>`: the same for a colonist.
pub(super) fn show_colonist(
    host: &mut dyn ServerHost,
    source: &CommandSource,
    cmd: &CommandInvocation,
) -> Answer {
    let name = word(cmd, "colonist").unwrap_or_default().to_owned();
    with_view(host, source, move |camp, _| {
        let Some(i) = camp.by_name(&name).and_then(|id| camp.index(id)) else {
            return vec![tr!(
                "message.foundry_settlements.no_colonist_in",
                "No colonist named %s in %s.",
                name,
                camp.name
            )];
        };
        let shown = super::raider_body::shown_of(&camp.colonists[i].body);
        vec![words(&name, &shown)]
    })
}

/// `illness <colonist> <kind>`.
pub(super) fn illness(
    host: &mut dyn ServerHost,
    source: &CommandSource,
    cmd: &CommandInvocation,
) -> Answer {
    let name = word(cmd, "colonist").unwrap_or_default().to_owned();
    let kind = word(cmd, "kind").unwrap_or_default().to_owned();
    with_view(host, source, move |camp, w| {
        use crate::core::World;
        let Some(i) = camp.by_name(&name).and_then(|id| camp.index(id)) else {
            return vec![tr!(
                "message.foundry_settlements.no_colonist_in",
                "No colonist named %s in %s.",
                name,
                camp.name
            )];
        };
        let now = w.time();
        let done = camp.debug_wounds(i, w, now, |body| wound_debug::sicken(body, &kind));
        vec![if done {
            tr!("message.foundry_settlements.illness_set", "%s: illness set to %s.", name, kind)
        } else {
            tr!("message.foundry_settlements.illness_unknown", "%s cannot get the illness %s.", name, kind)
        }]
    })
}

/// `wound infect|tend|scar <colonist>`.
pub(super) fn colonist(
    host: &mut dyn ServerHost,
    source: &CommandSource,
    cmd: &CommandInvocation,
    what: &'static str,
) -> Answer {
    let name = word(cmd, "colonist").unwrap_or_default().to_owned();
    let percent = int(cmd, "percent").unwrap_or(0);
    with_view(host, source, move |camp, w| {
        use crate::core::World;
        let Some(i) = camp.by_name(&name).and_then(|id| camp.index(id)) else {
            return vec![tr!(
                "message.foundry_settlements.no_colonist_in",
                "No colonist named %s in %s.",
                name,
                camp.name
            )];
        };
        let now = w.time();
        let changed = camp.debug_wounds(i, w, now, |body| match what {
            "infect" => usize::from(wound_debug::infect(body, percent as f32 / 100.0)),
            "tend" => wound_debug::tend(body),
            _ => wound_debug::scar(body),
        });
        vec![match (changed, what) {
            (0, _) => tr!(
                "message.foundry_settlements.wound_none",
                "%s has no open wound for that.",
                name
            ),
            (_, "infect") => tr!(
                "message.foundry_settlements.wound_infected",
                "%s: infection at %s%%.",
                name,
                percent
            ),
            (n, "tend") => tr!(
                "message.foundry_settlements.wound_tended",
                "%s: wounds bandaged: %s.",
                name,
                n
            ),
            (n, _) => tr!(
                "message.foundry_settlements.wound_scarred",
                "%s: wounds healed to scars: %s.",
                name,
                n
            ),
        }]
    })
}
