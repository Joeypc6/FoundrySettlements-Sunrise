#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WoundKind { Frostbite, Cut, Burn, Infection, Bleeding }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WoundVisual {
    pub kind: WoundKind,
    pub severe: bool,
    pub tended: bool,
}

pub fn sprite(wound: WoundVisual, gore: bool) -> Option<&'static str> {
    let name = match (wound.kind, wound.severe, wound.tended, gore) {
        (WoundKind::Bleeding, _, true, _) | (WoundKind::Bleeding, _, _, false) => "bandage",
        (WoundKind::Bleeding, _, false, true) => "bleeding",
        (WoundKind::Cut, _, _, false) => return None,
        (WoundKind::Cut, _, _, true) => "cut",
        (WoundKind::Frostbite, false, _, _) => "frost_mild",
        (WoundKind::Frostbite, true, _, _) => "frost_severe",
        (WoundKind::Burn, false, _, _) => "burn_mild",
        (WoundKind::Burn, true, _, _) => "burn_severe",
        (WoundKind::Infection, false, _, _) => "infection_mild",
        (WoundKind::Infection, true, _, _) => "infection_severe",
    };
    Some(match name {
        "bandage" => "foundry_settlements:entity/citizen/wounds/bandage",
        "bleeding" => "foundry_settlements:entity/citizen/wounds/bleeding",
        "cut" => "foundry_settlements:entity/citizen/wounds/cut",
        "frost_mild" => "foundry_settlements:entity/citizen/wounds/frost_mild",
        "frost_severe" => "foundry_settlements:entity/citizen/wounds/frost_severe",
        "burn_mild" => "foundry_settlements:entity/citizen/wounds/burn_mild",
        "burn_severe" => "foundry_settlements:entity/citizen/wounds/burn_severe",
        "infection_mild" => "foundry_settlements:entity/citizen/wounds/infection_mild",
        "infection_severe" => "foundry_settlements:entity/citizen/wounds/infection_severe",
        _ => unreachable!(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gore_and_tending_control_blood() {
        let mut w = WoundVisual { kind: WoundKind::Bleeding, severe: false, tended: false };
        assert!(sprite(w, true).unwrap().ends_with("bleeding"));
        assert!(sprite(w, false).unwrap().ends_with("bandage"));
        w.tended = true;
        assert!(sprite(w, false).unwrap().ends_with("bandage"));
    }

    #[test]
    fn severity_changes_frost_burn_and_infection() {
        for kind in [WoundKind::Frostbite, WoundKind::Burn, WoundKind::Infection] {
            let mut w = WoundVisual { kind, severe: false, tended: false };
            let mild = sprite(w, false);
            w.severe = true;
            assert_ne!(mild, sprite(w, false));
        }
    }
}
