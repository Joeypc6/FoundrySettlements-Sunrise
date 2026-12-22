//! RES3: the research window's search: what matches and where Enter goes next.

use super::research::{effects, subtitle, title};
use super::research_layout::{Graph, GraphNode};

pub const MAX_QUERY: usize = 32;

/// The client's search box, as a frame draws it.
#[derive(Clone, Copy, Debug, Default)]
pub struct Search<'a> {
    pub query: &'a str,
    pub focused: bool,
    /// The topic Enter last went to.
    pub current: Option<&'a str>,
}

fn hit(node: &GraphNode, needle: &str, tr: &dyn Fn(&str) -> Option<String>) -> bool {
    let has = |text: String| text.to_lowercase().contains(needle);
    has(title(&node.id).render(tr))
        || has(subtitle(&node.id).render(tr))
        || effects(&node.id)
            .into_iter()
            .any(|(text, _)| has(text.render(tr)))
        || node.card.unlocks.iter().any(|icon| {
            let (namespace, path) = icon.split_once(':').unwrap_or(("minecraft", icon));
            ["block", "item"]
                .iter()
                .any(|kind| tr(&format!("{kind}.{namespace}.{path}")).is_some_and(has))
                || has(path.replace('_', " "))
        })
}

/// The matching graph nodes, by branch and then left to right; none for an empty query.
pub fn matches(graph: &Graph, query: &str, tr: &dyn Fn(&str) -> Option<String>) -> Vec<usize> {
    let needle = query.trim().to_lowercase();
    if needle.is_empty() {
        return Vec::new();
    }
    let mut found: Vec<usize> = (0..graph.nodes.len())
        .filter(|&i| hit(&graph.nodes[i], &needle, tr))
        .collect();
    found.sort_by_key(|&i| {
        let card = &graph.nodes[i].card;
        (card.branch, card.column, card.row)
    });
    found
}

/// The match after `current`, or the first.
pub fn next(graph: &Graph, found: &[usize], current: Option<&str>) -> Option<usize> {
    let after = current
        .and_then(|id| found.iter().position(|&i| graph.nodes[i].id == id))
        .map_or(0, |at| at + 1);
    found.get(after).or_else(|| found.first()).copied()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::research_tree as rt;

    fn graph() -> Graph {
        Graph::from_tree(rt::tree(), &crate::core::ui::lane_c_tests::camp().0)
    }

    #[test]
    fn a_topic_is_found_by_name_and_by_what_it_unlocks() {
        let graph = graph();
        let ids = |query: &str| {
            matches(&graph, query, &|_| None)
                .iter()
                .map(|&i| graph.nodes[i].id.as_str())
                .collect::<Vec<_>>()
        };
        assert!(ids("MASONRY").contains(&"foundry/masonry"));
        assert!(ids("sterile tile").contains(&"foundry/sterile_tiles"));
        assert!(ids("  ").is_empty() && ids("zzzz").is_empty());
    }

    #[test]
    fn enter_walks_the_matches_and_wraps() {
        let graph = graph();
        let found = matches(&graph, "bionic", &|_| None);
        assert!(found.len() > 1);
        let mut current = None;
        for expected in found.iter().chain(found.first()) {
            let at = next(&graph, &found, current).unwrap();
            assert_eq!(at, *expected);
            current = Some(graph.nodes[at].id.as_str());
        }
        assert_eq!(next(&graph, &[], None), None);
    }
}
