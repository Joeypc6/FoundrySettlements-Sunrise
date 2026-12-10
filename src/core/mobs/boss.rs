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

pub fn counts_for_camp(camp: &Camp, _kind: BossKind, pos: Pos, killer: Option<u128>) -> bool {
    if killer.is_some_and(|id| id == camp.owner || camp.members.contains(&id) || camp.colonists.iter().any(|c| c.uuid == id)) {
        return true;
    }
    let claim = crate::core::claims::Claim::of(camp);
    let heart = crate::core::claims::chunk(claim.heart());
    let radius = i64::from(claim.radius.max(0));
    let distance = |value: i32, chunk: i32| {
        let lo = (i64::from(chunk) - radius) * 16;
        let hi = (i64::from(chunk) + radius + 1) * 16 - 1;
        (lo - i64::from(value)).max(0).max(i64::from(value) - hi)
    };
    let dx = distance(pos[0], heart[0]);
    let dz = distance(pos[2], heart[1]);
    dx * dx + dz * dz <= 128 * 128
}

pub fn remains_pos(camp: &Camp, kind: BossKind, death_pos: Pos) -> Pos {
    if kind == BossKind::Dragon { camp.hall.unwrap_or(camp.center) } else { death_pos }
}
