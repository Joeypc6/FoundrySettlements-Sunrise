//! What a colonist is up to as status badges: one for a list entry, the conditions for the colonist's own page.

use super::activity::{activity_phrase, is_active, stuck_secs};
use super::paper::{Pill, Tone};
use super::view::Txt;
use crate::core::camp::{Camp, Colonist, TaskKind};
use crate::line;

fn pill(key: &str, tone: Tone) -> Pill {
    Pill::new(Txt::key(&format!("ui.foundry_settlements.state_{key}")), tone)
}

/// What is out of the ordinary about the colonist now, the most pressing first.
pub fn conditions(camp: &Camp, c: &Colonist) -> Vec<Pill> {
    let now = camp.rt.last_tick.unwrap_or(0);
    let mut out = Vec::new();
    let mut say = |holds: bool, key: &str, tone: Tone| {
        if holds {
            out.push(pill(key, tone));
        }
    };
    let downed = camp.rt.downed.contains(&c.id);
    say(c.burning.is_some(), "burning", Tone::Bad);
    say(downed, "downed", Tone::Bad);
    say(c.mind.active.is_some(), "break", Tone::Bad);
    say(c.body.untended_wounds() > 0, "hurt", Tone::Bad);
    say(!downed && !crate::core::body_sheet::illnesses(camp, c).is_empty(), "sick", Tone::Bad);
    say(stuck_secs(camp, c).is_some(), "stuck", Tone::Bad);
    say(c.drafted, "drafted", Tone::Title);
    if let Some(what) = inspiration(c, now) {
        out.push(pill("inspired", Tone::Good).tip(what.label));
    }
    out
}

/// The conditions and what they are doing; never empty.
fn states(camp: &Camp, c: &Colonist) -> Vec<Pill> {
    let mut out = conditions(camp, c);
    let downed = camp.rt.downed.contains(&c.id);
    if c.asleep {
        out.push(pill("asleep", Tone::Muted));
    } else if !downed && !c.drafted {
        let resting = matches!(c.task.as_ref().map(|t| &t.kind), Some(TaskKind::Eat | TaskKind::Sleep | TaskKind::Loiter | TaskKind::Recreate { .. }));
        let doing = if resting { pill("resting", Tone::Muted) } else if is_active(camp, c) { pill("working", Tone::Ink) } else { pill("idle", Tone::Off) };
        out.push(doing.tip(activity_phrase(camp, c)));
    }
    out
}

/// What the colonist is inspired to, for how long, and what that does.
pub fn inspiration(c: &Colonist, now: u64) -> Option<Pill> {
    let x = c.inspiration.filter(|x| now < x.until)?;
    let text = line!("ui.foundry_settlements.body_inspired", "Inspired: %s (%s hours left)", x.kind.line(), x.hours_left(now));
    Some(Pill::new(Txt::from(text), Tone::Good).tip(Txt::from(x.kind.desc_line())))
}

/// The face texture of a mood.
pub fn face(mood: i32) -> &'static str {
    match mood {
        20.. => "happy_icon",
        -9..=19 => "satisfied_icon",
        -39..=-10 => "unsatisfied_icon",
        _ => "unhappy_icon",
    }
}

/// The badge a list shows beside the colonist's name; its tooltip says what they are doing.
pub fn state(camp: &Camp, c: &Colonist) -> Pill {
    let mut first = states(camp, c).swap_remove(0);
    first.tip = Some(activity_phrase(camp, c));
    first
}
