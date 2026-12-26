//! `/foundry tonic`: the tonic policies (#901) and orders to take a dose.

use super::commands::{Answer, player_of, with_view};
use super::lang::text;
use crate::core::World;
use crate::core::camp::Camp;
use crate::core::permissions::Action;
use crate::core::tonics::Tonic;
use crate::tr;
use mod_api::*;

pub(super) enum Order<'a> {
    List,
    /// Gives a colonist a policy (`default`: the settlement's).
    Policy { colonist: &'a str, policy: &'a str },
    Default { policy: &'a str },
    Add { name: &'a str },
    Remove { name: &'a str },
    Take { colonist: &'a str, item: &'a str },
}

pub(super) fn run(host: &mut dyn ServerHost, source: &CommandSource, order: Order) -> Answer {
    let who = player_of(source)?.uuid();
    with_view(host, source, |camp, w| lines(camp, who, order, w.time()))
}

fn list(camp: &Camp) -> Vec<Text> {
    let names = camp.tonic_policies.list.iter().map(|p| p.word().to_owned()).collect::<Vec<_>>().join(", ");
    let mut out = vec![tr!("message.foundry_settlements.tonic_policies", "Tonic policies: %s", names)];
    out.extend(camp.colonists.iter().filter(|c| c.prisoner.is_none()).map(|c| crate::trx!("message.foundry_settlements.tonic_row", "%s: %s", Text::literal(c.name.clone()), text(&camp.tonic_policy_of(c).line()))));
    out
}

fn lines(camp: &mut Camp, who: u128, order: Order, now: u64) -> Vec<Text> {
    let listed = matches!(order, Order::List);
    if !camp.admits(who) || !listed && !camp.can(who, Action::ManageDrugs) {
        return vec![tr!("message.foundry_settlements.tonic_denied", "You cannot manage this settlement's tonics.")];
    }
    let no_policy = || vec![tr!("message.foundry_settlements.tonic_no_policy", "There is no such tonic policy.")];
    let find = |camp: &Camp, name: &str| camp.by_name(name).and_then(|id| camp.index(id)).map(|i| (camp.colonists[i].id, camp.colonists[i].name.clone()));
    let nobody = |name: &str| vec![tr!("message.foundry_settlements.tonic_nobody", "There is no colonist called %s.", name)];
    let done = || vec![tr!("message.foundry_settlements.tonic_done", "The tonic policies were changed.")];
    match order {
        Order::List => list(camp),
        Order::Policy { colonist, policy } => {
            let Some((id, _)) = find(camp, colonist) else { return nobody(colonist) };
            let chosen = camp.tonic_policies.find(policy).map(|p| p.id);
            if chosen.is_none() && !policy.eq_ignore_ascii_case("default") {
                return no_policy();
            }
            camp.set_tonic_policy(id, chosen);
            done()
        }
        Order::Default { policy } => match camp.tonic_policies.find(policy).map(|p| p.id) {
            Some(id) => {
                camp.set_default_tonic_policy(id);
                done()
            }
            None => no_policy(),
        },
        Order::Add { name } => match camp.tonic_policies.add(name) {
            Some(_) => done(),
            None => vec![tr!("message.foundry_settlements.tonic_bad_name", "That name is taken or cannot be used, or there are too many policies.")],
        },
        Order::Remove { name } => match camp.tonic_policies.find(name).map(|p| p.id) {
            Some(id) if camp.delete_tonic_policy(id) => done(),
            Some(_) => vec![tr!("message.foundry_settlements.tonic_preset", "The built-in policies cannot be deleted.")],
            None => no_policy(),
        },
        Order::Take { colonist, item } => {
            let Some((id, name)) = find(camp, colonist) else { return nobody(colonist) };
            let Some(kind) = Tonic::parse(item) else {
                return vec![tr!("message.foundry_settlements.tonic_unknown", "%s is not a tonic.", item)];
            };
            vec![match camp.order_tonic(id, kind, now) {
                Ok(()) => crate::trx!("message.foundry_settlements.tonic_ordered", "%s will take %s.", Text::literal(name), text(&kind.line())),
                Err(why) => text(&why.line()),
            }]
        }
    }
}

#[cfg(test)]
mod tonic_command_tests {
    use super::*;
    use crate::core::permissions::Rank;

    #[test]
    fn a_member_reads_the_tonic_policies_and_an_officer_changes_them() {
        let (mut camp, ..) = crate::core::ui::paper_tests::camp();
        camp.permissions.set_rank(8, Rank::Member);
        camp.permissions.set_rank(6, Rank::Officer);
        let name = camp.colonists[0].name.clone();
        let mut say = |who, order| format!("{:?}", lines(&mut camp, who, order, 5));
        assert!(say(9, Order::List).contains("tonic_denied"), "a stranger");
        assert!(say(8, Order::List).contains("social_only"));
        for order in [Order::Default { policy: "no_tonics" }, Order::Add { name: "night_shift" }, Order::Take { colonist: &name, item: "hearth_ale" }, Order::Policy { colonist: &name, policy: "scheduled" }] {
            assert!(say(8, order).contains("tonic_denied"), "a member only looks");
        }
        assert!(say(6, Order::Default { policy: "no_tonics" }).contains("tonic_done"));
        assert!(say(6, Order::Add { name: "night_shift" }).contains("tonic_done"));
        assert!(say(6, Order::Policy { colonist: &name, policy: "night_shift" }).contains("tonic_done"));
        assert!(say(6, Order::Policy { colonist: &name, policy: "nonsense" }).contains("tonic_no_policy"));
        assert!(say(6, Order::Take { colonist: &name, item: "bread" }).contains("tonic_unknown"));
        assert!(say(6, Order::Remove { name: "scheduled" }).contains("tonic_preset"));
        assert!(say(6, Order::Remove { name: "night_shift" }).contains("tonic_done"));
        assert_eq!(camp.colonists[0].tonics.policy, None, "a deleted policy lets its people follow the default");
    }
}
