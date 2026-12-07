use crate::core::traders::Offer;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SellerKind {
    Caravan(u32),
    Witch(u128),
    Piglin(u128),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Payer {
    ColonyStock(u32),
    Player(u128),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Seller {
    pub kind: SellerKind,
    pub stock: Vec<Offer>,
    pub purse: u32,
    pub currency: String,
    pub payer: Payer,
}
