//! #333: `/foundry wood`, the saved answers about cutting wild trees (the question is a colonist request).

use crate::core::camp::Camp;
use crate::core::wood_permission::{Answer, Scope};
use crate::tr;
use mod_api::*;

/// `/foundry wood [inside|outside] [allow|later|never|ask]`: shows or changes the saved answers.
pub(super) fn run(host: &mut dyn ServerHost, camp: &mut Camp, scope: Option<&str>, answer: Option<&str>, now: u64) -> Result<(), Text> {
    if let (Some(s), Some(a)) = (scope, answer) {
        let (Some(s), Some(a)) = (Scope::parse(s), Answer::parse(a)) else {
            return Err(tr!("message.foundry_settlements.wood_usage", "Use /foundry wood <inside|outside> <allow|later|never|ask>."));
        };
        camp.wood.set(s, a, now);
    }
    for s in [Scope::Inside, Scope::Outside] {
        let line = tr!("message.foundry_settlements.wood_state", "Wild trees %s: %s", s.key(), camp.wood.answer(s).key());
        let _ = host.commands().feedback(line, false);
    }
    Ok(())
}
