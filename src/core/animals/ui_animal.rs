//! The animal window and the hut Animals page (spec 7.2, 7.3). U2.

use crate::core::camp::Camp;
use crate::core::screens::Live;
use crate::core::ui::build::Targets;
use crate::core::ui::view::View;

/// One animal's window. Filled by U2.
pub(crate) fn view(_camp: &Camp, _uuid: u128, _player: u128, _live: &Live, _scroll: u16) -> Option<(View, Targets)> {
    None
}

/// The herder hut's Animals page. Filled by U2.
pub(crate) fn hut_view(_camp: &Camp, _wp: u32, _player: u128, _live: &Live, _scroll: u16) -> Option<(View, Targets)> {
    None
}
