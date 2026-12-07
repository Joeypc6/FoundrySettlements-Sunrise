//! The only calls into Frontier's marker and area API (optional, `specs/MAP.md`). Without the `frontier`
//! feature (Frontier not supplied at build time) `show` does nothing and the compass and locator bar remain.

use crate::core::map::View;
use mod_api::ClientHost;

/// Frontier's source for Foundry's areas and markers.
pub const SOURCE: &str = "foundry_settlements";

pub fn show(host: &dyn ClientHost, view: &View) {
    mod_api::if_installed!(host, frontier, {
        push(view);
    });
    #[cfg(not(feature = "frontier"))]
    let _ = view;
}

#[cfg(feature = "frontier")]
fn push(view: &View) {
    use frontier::api::{Area, Marker, MarkerIcon};
    let dim = super::DIMENSION;
    let areas: Vec<Area> = view
        .areas
        .iter()
        .map(|a| Area::chunks(a.id.clone(), dim, crate::core::map::expand(&a.runs)).color(a.color).label(a.label.clone()))
        .collect();
    let _ = frontier::api::replace_areas(SOURCE, areas);
    let marks: Vec<Marker> = view
        .marks
        .iter()
        .map(|m| Marker::new(m.id.clone(), m.pos, dim, "").color(m.color).icon(MarkerIcon::Letter(m.letter)))
        .collect();
    let _ = frontier::api::replace_all(SOURCE, marks);
}

#[cfg(test)]
mod tests {
    #[test]
    fn frontier_calls_are_guarded_by_if_installed() {
        let src = include_str!("frontier.rs");
        let show = &src[src.find("pub fn show(").unwrap()..src.find("fn push(").unwrap()];
        assert!(show.contains("mod_api::if_installed!(host, frontier,") && show.contains("push(view)"));
    }
}
