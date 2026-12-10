#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Modifier {
    pub operation: Operation,
    pub amount: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operation {
    AddValue,
    AddMultipliedBase,
    AddMultipliedTotal,
}

pub fn pace(modifiers: &[Modifier]) -> u64 {
    let mut base = 4.0;
    for modifier in modifiers.iter().filter(|m| m.operation == Operation::AddValue) {
        base += modifier.amount;
    }
    let mut speed = base;
    for modifier in modifiers.iter().filter(|m| m.operation == Operation::AddMultipliedBase) {
        speed += base * modifier.amount;
    }
    for modifier in modifiers.iter().filter(|m| m.operation == Operation::AddMultipliedTotal) {
        speed *= 1.0 + modifier.amount;
    }
    if !speed.is_finite() || speed <= 0.0 {
        return 100;
    }
    let delay = 20.0 / speed;
    // Item data may encode decimal speeds as f32 values widened to f64.
    let nearest = delay.round();
    let delay = if (delay - nearest).abs() <= 0.00001 { nearest } else { delay };
    delay.ceil().clamp(1.0, 100.0) as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    fn add(amount: f64) -> Modifier {
        Modifier { operation: Operation::AddValue, amount }
    }

    #[test]
    fn vanilla_item_speed_modifiers() {
        assert_eq!(pace(&[]), 5);
        for (amount, expected) in [
            (-2.4000000953674316, 13),
            (-3.200000047683716, 25),
            (-3.200000047683716, 25),
            (-3.0999999046325684, 23),
            (-3.0, 20),
        ] {
            assert_eq!(pace(&[add(amount)]), expected);
        }
        assert_eq!(pace(&[add(-3.2)]), 25);
    }

    #[test]
    fn modifiers_use_vanilla_order_and_removal() {
        let modifiers = [
            Modifier { operation: Operation::AddMultipliedTotal, amount: 0.5 },
            Modifier { operation: Operation::AddMultipliedBase, amount: 0.5 },
            add(-2.0),
            Modifier { operation: Operation::AddMultipliedTotal, amount: 1.0 },
        ];
        assert_eq!(pace(&modifiers), 3);
        assert_eq!(pace(&modifiers[1..3]), 7);
        assert_eq!(pace(&[]), 5);
    }

    #[test]
    fn invalid_and_extreme_speeds_are_bounded() {
        for amount in [-4.0, -5.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(pace(&[add(amount)]), 100);
        }
        assert_eq!(pace(&[add(100.0)]), 1);
        assert_eq!(pace(&[add(-3.9)]), 100);
        assert_eq!(pace(&[add(-3.19999)]), 25);
        assert_eq!(pace(&[add(-3.20001)]), 26);
    }
}
