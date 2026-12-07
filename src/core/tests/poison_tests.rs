//! TS2-rot-ledger: the poisoning rolls and stages.

use super::*;

fn rate_of(n: u32, f: impl Fn(&mut Rng) -> bool) -> f32 {
    let mut rng = Rng::new(0xF00D);
    (0..n).filter(|_| f(&mut rng)).count() as f32 / n as f32
}

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() <= b * 0.15
}

#[test]
fn poison_roll_probabilities() {
    const N: u32 = 200_000;
    // A filthy kitchen: roll 1 is 5 % (the cook's skill 9+ adds 0.1 % of the rest; isolate roll 1).
    assert!(near(rate_of(N, |r| r.chance(p_kitchen(Some(-5.0)))), 0.05));
    assert_eq!(p_kitchen(Some(0.0)), 0.0);
    assert!(near(rate_of(N, |r| r.chance(p_kitchen(None))), 0.02));
    // Spotless: only roll 2 counts.
    assert!(near(rate_of(N, |r| roll_batch(r, Some(0.0), 1)), 0.05));
    assert!(near(rate_of(N, |r| roll_batch(r, Some(0.0), 10)), 0.001));
    assert_eq!(p_cook(1), 0.05);
    assert_eq!(p_cook(10), 0.001);
    // A filthy kitchen and a level 1 cook together: 1 - (0.95 x 0.95).
    assert!(near(rate_of(N, |r| roll_batch(r, Some(-5.0), 1)), 0.0975));
}

#[test]
fn poison_stages_and_multipliers() {
    let p = Poison { start: 1000 };
    let at = |t: u64| stage(&p, 1000 + t);
    assert_eq!(at(3999), Some(PStage::Initial));
    let m = mods(at(3999).unwrap());
    assert_eq!((m.consciousness, m.eating), (0.6, 0.5));
    assert_eq!(at(4000), Some(PStage::Major));
    let m = mods(at(4000).unwrap());
    assert_eq!((m.consciousness, m.eating, m.pain), (0.5, 0.3, 0.4));
    assert_eq!(at(20_000), Some(PStage::Recovering));
    assert_eq!(at(24_000), None);
    assert_eq!(stage(&p, 10), None, "before the onset: not sick");
}

#[test]
fn vomit_rates() {
    for (s, mean) in [(PStage::Initial, 7200.0), (PStage::Major, 4800.0), (PStage::Recovering, 9600.0)] {
        let mut rng = Rng::new(9);
        let n = 100_000;
        let vomits = (0..n).filter(|_| vomit_due(&mut rng, s, 120)).count() as f32;
        let est = n as f32 * 120.0 / vomits;
        assert!((est - mean).abs() < mean * 0.1, "{s:?}: {est} vs {mean}");
    }
}

#[test]
fn raw_eating_chances() {
    assert_eq!(p_raw("minecraft:beef"), 0.02);
    assert_eq!(p_raw("minecraft:carrot"), 0.0);
}
