//! The town hall Animals tab: Herd, Wild, Pens (spec 7.1). U1.

use super::AnimalClick;
use crate::core::camp::Camp;
use crate::core::screens::{Live, Screen};
use crate::core::ui::build::Targets;
use crate::core::ui::view::View;

/// The page `page` (0 Herd, 1 Wild, 2 Pens). Filled by U1.
pub(crate) fn view(_camp: &Camp, _page: u8, _player: u128, _live: &Live, _scroll: u16) -> Option<(View, Targets)> {
    None
}

/// Applies a click of the tab or the window and says what to show next. Filled by U1 (rights are checked by the caller).
pub(crate) fn apply(_camp: &mut Camp, screen: Screen, _click: &AnimalClick) -> Option<Screen> {
    Some(screen)
}
