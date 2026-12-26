//! `/foundry area`: the allowed areas, the panic switch and the home area (#854).

use super::commands::{Answer, player_of, with_view};
use crate::core::Pos;
use crate::core::areas::Target;
use crate::core::camp::Camp;
use crate::core::permissions::Action;
use crate::tr;
use mod_api::*;

pub(super) enum Order<'a> {
    List,
    Add { name: &'a str },
    Paint { area: &'a str, from: Pos, to: Pos, erase: bool },
    Invert { area: &'a str },
    Copy { area: &'a str },
    Rename { area: &'a str, name: &'a str },
    Delete { area: &'a str },
    Colonist { who: &'a str, area: &'a str },
    Animal { who: &'a str, area: &'a str },
    Safe { area: &'a str },
    Panic { on: &'a str },
    HomeAuto { on: &'a str },
}

pub(super) fn run(host: &mut dyn ServerHost, source: &CommandSource, order: Order) -> Answer {
    let who = player_of(source)?.uuid();
    with_view(host, source, |camp, _| lines(camp, who, order))
}

/// Commands take a name as one word, so an underscore stands for a space.
fn spaced(name: &str) -> String {
    name.replace('_', " ")
}

fn list(camp: &Camp, who: u128) -> Vec<Text> {
    if !camp.admits(who) {
        return vec![tr!("message.foundry_settlements.area_hidden", "You cannot see this settlement's areas.")];
    }
    let areas = &camp.areas;
    let mut out: Vec<Text> = areas
        .list
        .iter()
        .map(|a| {
            let users = camp.colonists.iter().filter(|c| c.area == Some(a.id)).count() + camp.herd.iter().filter(|r| r.area == Some(a.id)).count();
            if areas.safe == Some(a.id) {
                tr!("message.foundry_settlements.area_row_safe", "%s: %s blocks, kept to by %s (safe area)", a.name, a.cells.0.volume(), users)
            } else {
                tr!("message.foundry_settlements.area_row", "%s: %s blocks, kept to by %s", a.name, a.cells.0.volume(), users)
            }
        })
        .collect();
    if out.is_empty() {
        out.push(tr!("message.foundry_settlements.area_none", "There are no areas yet: /foundry area add <name>"));
    }
    if areas.panic {
        out.push(tr!("message.foundry_settlements.area_panic_on", "Panic: everyone but the guards goes to the safe area."));
    }
    out
}

fn switch(word: &str) -> Option<bool> {
    match word {
        "on" => Some(true),
        "off" => Some(false),
        _ => None,
    }
}

fn lines(camp: &mut Camp, who: u128, order: Order) -> Vec<Text> {
    if matches!(order, Order::List) {
        return list(camp, who);
    }
    if !camp.admits(who) || !camp.can(who, Action::ManageAreas) {
        return vec![tr!("message.foundry_settlements.area_denied", "You cannot change this settlement's areas.")];
    }
    vec![change(camp, order).unwrap_or_else(|why| why)]
}

fn change(camp: &mut Camp, order: Order) -> Result<Text, Text> {
    let told = |line: crate::core::Line| super::lang::text(&line);
    let find = |camp: &Camp, name: &str| {
        let spaced = spaced(name);
        camp.areas.by_name(name).or_else(|| camp.areas.by_name(&spaced)).map(|a| (a.id, a.name.clone())).ok_or_else(|| tr!("message.foundry_settlements.area_unknown", "There is no area called %s.", spaced))
    };
    let choice = |camp: &Camp, name: &str| if name.eq_ignore_ascii_case("unrestricted") { Ok(None) } else { find(camp, name).map(|(id, _)| Some(id)) };
    let changed = |name: &str| tr!("message.foundry_settlements.area_changed", "Area %s was changed.", name);
    let on_off = |word: &str| switch(word).ok_or_else(|| tr!("message.foundry_settlements.area_on_off", "Say on or off."));
    Ok(match order {
        Order::List => return Err(tr!("message.foundry_settlements.area_denied", "You cannot change this settlement's areas.")),
        Order::Add { name } => {
            let name = spaced(name);
            camp.area_add(Some(&name)).map_err(told)?;
            tr!("message.foundry_settlements.area_added", "Area %s was made; paint it next.", name)
        }
        Order::Paint { area, from, to, erase } => {
            let (target, name) = if area.eq_ignore_ascii_case("home") { (Target::Home, area.to_owned()) } else { find(camp, area).map(|(id, name)| (Target::Area(id), name))? };
            camp.area_paint(target, from, to, erase).map_err(told)?;
            changed(&name)
        }
        Order::Invert { area } => {
            let (id, name) = find(camp, area)?;
            camp.area_invert(id).map_err(told)?;
            changed(&name)
        }
        Order::Copy { area } => {
            let (id, _) = find(camp, area)?;
            let copy = camp.area_copy(id).map_err(told)?;
            tr!("message.foundry_settlements.area_copied", "The copy is called %s.", camp.areas.get(copy).map(|a| a.name.clone()).unwrap_or_default())
        }
        Order::Rename { area, name } => {
            let (id, _) = find(camp, area)?;
            camp.area_rename(id, &spaced(name)).map_err(told)?;
            changed(&spaced(name))
        }
        Order::Delete { area } => {
            let (id, name) = find(camp, area)?;
            camp.area_delete(id).map_err(told)?;
            tr!("message.foundry_settlements.area_deleted", "Area %s was deleted.", name)
        }
        Order::Colonist { who, area } => {
            let id = camp.by_name(who).ok_or_else(|| tr!("message.foundry_settlements.no_colonist_in", "No colonist named %s in %s.", who, camp.name))?;
            let area = choice(camp, area)?;
            camp.area_assign(id, area).map_err(told)?;
            assigned(camp, &spaced(who), area)
        }
        Order::Animal { who, area } => {
            let name = spaced(who);
            let uuid = camp.herd.iter().find(|r| r.name.eq_ignore_ascii_case(who) || r.name.eq_ignore_ascii_case(&name)).map(|r| r.uuid);
            let uuid = uuid.ok_or_else(|| tr!("message.foundry_settlements.area_animal_unknown", "There is no animal called %s here.", name))?;
            let area = choice(camp, area)?;
            camp.area_assign_animal(uuid, area).map_err(told)?;
            assigned(camp, &name, area)
        }
        Order::Safe { area } => {
            let (id, name) = find(camp, area)?;
            camp.area_safe(Some(id)).map_err(told)?;
            tr!("message.foundry_settlements.area_safe_set", "%s is the safe area now.", name)
        }
        Order::Panic { on } => {
            let on = on_off(on)?;
            camp.area_panic(on).map_err(told)?;
            if on {
                tr!("message.foundry_settlements.area_panic_on", "Panic: everyone but the guards goes to the safe area.")
            } else {
                tr!("message.foundry_settlements.area_panic_off", "The panic is over; everyone keeps to their own area again.")
            }
        }
        Order::HomeAuto { on } => {
            let on = on_off(on)?;
            camp.home_auto(on).map_err(told)?;
            if on {
                tr!("message.foundry_settlements.area_home_auto_on", "The home area grows with buildings and crops.")
            } else {
                tr!("message.foundry_settlements.area_home_auto_off", "The home area stays as it is now.")
            }
        }
    })
}

fn assigned(camp: &Camp, who: &str, area: Option<u32>) -> Text {
    match area.and_then(|id| camp.areas.get(id)) {
        Some(a) => tr!("message.foundry_settlements.area_assigned", "%s keeps to %s.", who, a.name),
        None => tr!("message.foundry_settlements.area_freed", "%s is unrestricted.", who),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::permissions::Rank;

    fn said(lines: Vec<Text>) -> String {
        format!("{lines:?}")
    }

    #[test]
    fn the_area_commands_ask_the_right_and_only_members_list() {
        let (mut camp, _, worker) = crate::core::ui::paper_tests::camp();
        camp.permissions.set_rank(8, Rank::Friend);
        camp.permissions.set_rank(6, Rank::Officer);
        let name = camp.colonists[camp.index(worker).unwrap()].name.replace(' ', "_");
        for who in [8, 9] {
            for order in [Order::Add { name: "Yard" }, Order::Panic { on: "on" }, Order::HomeAuto { on: "off" }, Order::Colonist { who: &name, area: "unrestricted" }] {
                assert!(said(lines(&mut camp, who, order)).contains("area_denied"));
            }
        }
        assert!(camp.areas.is_default());
        assert!(said(lines(&mut camp, 9, Order::List)).contains("area_hidden"));
        assert!(said(lines(&mut camp, 8, Order::List)).contains("area_none"));
        assert!(said(lines(&mut camp, 6, Order::Add { name: "Safe_Inside" })).contains("area_added"));
        assert_eq!(camp.areas.list[0].name, "Safe Inside");
        let c = camp.center;
        assert!(said(lines(&mut camp, 6, Order::Colonist { who: &name, area: "Safe_Inside" })).contains("area_empty"));
        assert!(said(lines(&mut camp, 6, Order::Paint { area: "Safe_Inside", from: c, to: [c[0] + 3, c[1] + 3, c[2] + 3], erase: false })).contains("area_changed"));
        assert!(said(lines(&mut camp, 6, Order::Panic { on: "on" })).contains("area_no_safe"));
        assert!(said(lines(&mut camp, 6, Order::Safe { area: "safe_inside" })).contains("area_safe_set"));
        assert!(said(lines(&mut camp, 6, Order::Panic { on: "maybe" })).contains("area_on_off"));
        assert!(said(lines(&mut camp, 6, Order::Panic { on: "on" })).contains("area_panic_on"));
        assert!(camp.areas.panic);
        assert!(said(lines(&mut camp, 7, Order::Colonist { who: &name, area: "Safe_Inside" })).contains("area_assigned"));
        assert_eq!(camp.colonists[camp.index(worker).unwrap()].area, Some(camp.areas.list[0].id));
        assert!(said(lines(&mut camp, 7, Order::Paint { area: "home", from: c, to: c, erase: true })).contains("area_changed"));
        assert!(!camp.home_area().contains(c));
        assert!(said(lines(&mut camp, 7, Order::Delete { area: "Safe_Inside" })).contains("area_deleted"));
        assert!(!camp.areas.panic && camp.colonists.iter().all(|c| c.area.is_none()));
    }
}
