use crate::core::camp::Camp;
use crate::core::Pos;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BossKind {
    Dragon,
    Wither,
    Warden,
}

impl BossKind {
    pub fn parse(kind: &str) -> Option<BossKind> {
        match kind {
            "minecraft:ender_dragon" => Some(BossKind::Dragon),
            "minecraft:wither" => Some(BossKind::Wither),
            "minecraft:warden" => Some(BossKind::Warden),
            _ => None,
        }
    }

    pub const fn state_value(self) -> &'static str {
        match self {
            BossKind::Dragon => "dragon",
            BossKind::Wither => "wither",
            BossKind::Warden => "warden",
        }
    }
}

pub fn counts_for_camp(_camp: &Camp, _kind: BossKind, _pos: Pos, _killer: Option<u128>) -> bool {
    false
}

pub fn remains_pos(_camp: &Camp, _kind: BossKind, _death_pos: Pos) -> Pos {
    _death_pos
}
