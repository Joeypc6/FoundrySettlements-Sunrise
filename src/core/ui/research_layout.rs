use std::collections::{HashMap, HashSet};

use crate::core::{building, research_tree as rt};

pub const MAX_UNLOCK_ICONS: usize = 5;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Card {
    pub branch: u8,
    pub column: u16,
    pub row: u16,
    pub icon: String,
    pub unlocks: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    pub from: u16,
    pub to: u16,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layout {
    pub cards: Vec<Card>,
    pub links: Vec<Link>,
}

pub fn era_key(column: u16) -> &'static str {
    match column {
        0 => "ui.foundry_settlements.research_era_settlement",
        1 => "ui.foundry_settlements.research_era_village",
        2 => "ui.foundry_settlements.research_era_town",
        _ => "ui.foundry_settlements.research_era_guilds",
    }
}

pub fn layout(tree: &rt::Tree) -> Layout {
    assert!(tree.nodes.len() < usize::from(u16::MAX));
    assert!(tree.branches.len() <= usize::from(u8::MAX));
    let indices: HashMap<&str, usize> = tree.nodes.iter().enumerate().map(|(i, n)| (n.id.as_str(), i)).collect();
    let mut cards: Vec<Card> = tree.nodes.iter().map(|node| {
        let mut unlocks: Vec<String> = node.effects.iter().filter_map(|effect| {
            let id = tree.effect(&effect.id)?.unlocks.as_deref()?;
            Some(format!("foundry_settlements:hut_{}", building::canonical(id)?))
        }).collect();
        if node.id == "foundry/sterile_tiles" { unlocks.push("foundry_settlements:sterile_tile".into()); }
        let mut seen = HashSet::new();
        unlocks.retain(|icon| seen.insert(icon.clone()));
        unlocks.truncate(MAX_UNLOCK_ICONS);
        let branch = tree.branches.iter().position(|b| b.id == node.branch).expect("research branch exists") as u8;
        Card { branch, column: u16::try_from(node.depth.saturating_sub(1)).expect("research tier fits"), row: 0, icon: node.icon.clone(), unlocks }
    }).collect();
    let mut order: Vec<usize> = (0..tree.nodes.len()).collect();
    order.sort_by_key(|&i| (cards[i].column, i));
    let mut occupied = HashSet::new();
    for i in order {
        let desired = tree.nodes[i].parent.as_deref().and_then(|id| indices.get(id)).map_or(0, |&p| cards[p].row);
        let row = (0..=tree.nodes.len() as u16).filter(|&row| !occupied.contains(&(cards[i].column, row)))
            .min_by_key(|&row| (row.abs_diff(desired), row)).expect("research rows fit");
        cards[i].row = row;
        occupied.insert((cards[i].column, row));
    }
    let mut links = Vec::new();
    let mut seen = HashSet::new();
    for (to, node) in tree.nodes.iter().enumerate() {
        for id in node.parent.iter().chain(&node.research_reqs) {
            let from = *indices.get(id.as_str()).expect("research dependency exists");
            assert!(cards[from].column < cards[to].column, "research dependency must point right");
            if seen.insert((from, to)) { links.push(Link { from: from as u16, to: to as u16 }); }
        }
    }
    Layout { cards, links }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn whole_tree_positions_and_links_are_deterministic_and_reachable() {
        let tree = rt::tree();
        let result = layout(tree);
        assert_eq!(result, layout(tree));
        assert_eq!(result.cards.len(), tree.nodes.len());
        let mut occupied = HashSet::new();
        for (card, node) in result.cards.iter().zip(&tree.nodes) {
            assert_eq!(tree.branches[usize::from(card.branch)].id, node.branch);
            assert_eq!(u32::from(card.column) + 1, node.depth);
            assert!(occupied.insert((card.column, card.row)), "overlap at {}", node.id);
            assert!(card.unlocks.len() <= MAX_UNLOCK_ICONS);
        }
        let mut links = HashSet::new();
        for link in &result.links {
            let (from, to) = (usize::from(link.from), usize::from(link.to));
            assert!(result.cards[from].column < result.cards[to].column);
            assert!(links.insert((from, to)));
        }
        for (i, node) in tree.nodes.iter().enumerate() {
            for id in node.parent.iter().chain(&node.research_reqs) {
                let from = tree.nodes.iter().position(|n| &n.id == id).expect("dependency exists");
                assert!(links.contains(&(from, i)), "missing {id} -> {}", node.id);
            }
        }
        let mut reachable: HashSet<usize> = (0..tree.nodes.len()).filter(|&i| tree.nodes[i].parent.is_none()).collect();
        for _ in 0..tree.nodes.len() {
            for link in &result.links {
                if reachable.contains(&usize::from(link.from)) { reachable.insert(usize::from(link.to)); }
            }
        }
        assert_eq!(reachable.len(), tree.nodes.len());
    }

    #[test]
    fn eras_and_unlock_icons_are_named_and_bounded() {
        let tree = rt::tree();
        let result = layout(tree);
        assert_eq!(era_key(0), "ui.foundry_settlements.research_era_settlement");
        assert_eq!(era_key(1), "ui.foundry_settlements.research_era_village");
        assert_eq!(era_key(2), "ui.foundry_settlements.research_era_town");
        assert_eq!(era_key(3), "ui.foundry_settlements.research_era_guilds");
        let sterile = tree.nodes.iter().position(|n| n.id == "foundry/sterile_tiles").unwrap();
        assert!(result.cards[sterile].unlocks.iter().any(|i| i == "foundry_settlements:sterile_tile"));
        assert!(result.cards.iter().any(|c| c.unlocks.iter().any(|i| i.starts_with("foundry_settlements:hut_"))));
        for (card, node) in result.cards.iter().zip(&tree.nodes) { assert_eq!(card.icon, node.icon); }
    }
}
