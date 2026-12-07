//! I7: town hall Infestation page view and click handling (specs/INFESTATION.md 6, 8).

use super::InfestClick;
use crate::core::camp::Camp;
use crate::core::screens::{Live, Screen};
use crate::core::ui::build::Targets;
use crate::core::ui::view::View;

pub(crate) fn view(_camp: &Camp, _viewer: u128, _live: &Live, _scroll: u16) -> Option<(View, Targets)> {
    None
}

pub(crate) fn apply(_camp: &mut Camp, screen: Screen, _click: &InfestClick) -> Option<Screen> {
    Some(screen)
}
