use crate::core::mobs::seller::Seller;
use mod_api::*;

pub fn open(_host: &mut dyn ServerHost, _player: PlayerRef, _seller: Seller) -> bool {
    false
}
