//! B-downed: the downed-or-dead roll, bleed-out, kidnap record, corpse queue (pure parts).

use crate::core::body::{Damage, Rng};
use crate::core::downed_fate::*;
use crate::core::prison::Kind;

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-3
}

fn ctx<'a>(pop: f32, difficulty: u8, hits: &'a [HitCtx]) -> RollCtx<'a> {
    RollCtx { pop, difficulty, hits }
}

fn hit(w: Option<&str>, amount: f32, kind: Damage) -> HitCtx {
    HitCtx::new(w, amount, kind)
}

#[test]
fn base_chance_table() {
    for (pop, p) in [(3.0, 0.2632), (5.0, 0.5), (7.0, 0.5657), (10.0, 0.8), (15.0, 0.8667)] {
        assert!(near(base_chance(pop), p), "pop {pop}");
    }
    // Between points: linear.
    assert!(near(base_chance(4.0), (0.2632 + 0.5) / 2.0));
    assert!(near(base_chance(12.5), (0.8 + 0.8667) / 2.0));
    // Flat outside.
    assert!(near(base_chance(0.0), 0.2632));
    assert!(near(base_chance(40.0), 0.8667));
    assert!(near(effective_pop(4, 2), 5.0));
}

#[test]
fn difficulty_factor_values() {
    let h = [hit(Some("minecraft:iron_sword"), 6.0, Damage::Cut)];
    assert!(near(p_die(&ctx(5.0, 2, &h)), 0.5));
    assert!(near(p_die(&ctx(5.0, 1, &h)), 0.45));
    assert!(near(p_die(&ctx(5.0, 3, &h)), 0.5));
    assert!(near(p_die(&ctx(5.0, 0, &h)), 0.25));
}

#[test]
fn weapon_tier_shifts_death() {
    let fists = [hit(None, 2.0, Damage::Blunt)];
    let iron = [hit(Some("minecraft:iron_sword"), 6.0, Damage::Cut)];
    let diamond = [hit(Some("minecraft:diamond_sword"), 7.0, Damage::Cut)];
    let (f, i, d) = (p_die(&ctx(5.0, 2, &fists)), p_die(&ctx(5.0, 2, &iron)), p_die(&ctx(5.0, 2, &diamond)));
    assert!(f < i && i < d);
    assert!(near(f, 0.125));
    assert!(near(i, 0.5));
    assert!(near(d, 0.75));
    // Diamond sword at ten colonists: 0.8 x 1.5 = 1.2, clamped to 1.
    assert!(near(p_die(&ctx(10.0, 2, &diamond)), 1.0));
    // Tiers by item.
    assert_eq!(weapon_tier(Some("minecraft:stone_axe"), false), K_LOW);
    assert_eq!(weapon_tier(Some("minecraft:iron_shovel"), false), K_LOW);
    assert_eq!(weapon_tier(Some("minecraft:bow"), false), K_MID);
    assert_eq!(weapon_tier(Some("minecraft:crossbow"), false), K_HIGH);
    assert_eq!(weapon_tier(Some("minecraft:stone_sword"), true), K_MID);
    assert_eq!(weapon_tier(Some("minecraft:netherite_sword"), true), K_HIGH);
}

#[test]
fn hits_averaged_by_damage_over_last_three() {
    // An old fist hit outside the window of 3 is ignored.
    let hits = [
        hit(None, 50.0, Damage::Cut),
        hit(Some("minecraft:iron_sword"), 1.0, Damage::Cut),
        hit(Some("minecraft:iron_sword"), 1.0, Damage::Cut),
        hit(Some("minecraft:iron_sword"), 1.0, Damage::Cut),
    ];
    assert!(near(hit_k(&hits), 1.0));
    // Damage-weighted: 3 of diamond and 1 of fists (Cut) -> 0.75 x 1.5 + 0.25 x 0.5.
    let mixed = [hit(Some("minecraft:diamond_sword"), 3.0, Damage::Cut), hit(None, 1.0, Damage::Cut)];
    assert!(near(hit_k(&mixed), 0.75 * 1.5 + 0.25 * 0.5));
}

#[test]
fn blunt_kills_less_than_sharp() {
    let blunt = [hit(Some("minecraft:iron_sword"), 5.0, Damage::Blunt)];
    let cut = [hit(Some("minecraft:iron_sword"), 5.0, Damage::Cut)];
    assert!(p_die(&ctx(5.0, 2, &blunt)) < p_die(&ctx(5.0, 2, &cut)));
    assert!(near(p_die(&ctx(5.0, 2, &blunt)), 0.25));
    assert!(damage_k(Damage::Burn) < damage_k(Damage::Cut) && damage_k(Damage::Burn) > damage_k(Damage::Blunt));
}

#[test]
fn clamp_extremes() {
    let big = [hit(Some("minecraft:netherite_sword"), 9.0, Damage::Stab)];
    let low = [hit(None, 1.0, Damage::Blunt)];
    for pop in [0.0, 3.0, 8.0, 100.0] {
        for diff in 0..4 {
            for h in [&big[..], &low[..], &[][..]] {
                let p = p_die(&ctx(pop, diff, h));
                assert!((0.0..=1.0).contains(&p));
            }
        }
    }
    assert!(near(hit_k(&low), MIN_K));
    assert!(near(hit_k(&big), MAX_K));
}

#[test]
fn roll_is_percentage_not_flat() {
    let count = |p: f32, seed: u64| {
        let mut rng = Rng::new(seed);
        (0..10_000).filter(|_| rng.chance(p)).count() as f32 / 10_000.0
    };
    assert!((count(0.5, 7) - 0.5).abs() < 0.02);
    assert!((count(0.1, 9) - 0.1).abs() < 0.02);
    // roll_death follows p_die: neither always nor never.
    let h = [hit(Some("minecraft:iron_sword"), 6.0, Damage::Cut)];
    let c = ctx(5.0, 2, &h);
    let mut rng = Rng::new(3);
    let dies = (0..10_000).filter(|_| roll_death(&c, &mut rng) == Fate::Dies).count() as f32 / 10_000.0;
    assert!((dies - 0.5).abs() < 0.02);
}

#[test]
fn blood_loss_and_ailment_never_roll() {
    assert!(DownCause::Hit.rolls());
    assert!(!DownCause::BloodLoss.rolls());
    assert!(!DownCause::Ailment.rolls());
}

#[test]
fn neutral_guest_and_prisoner_roll_too() {
    let h = [hit(Some("minecraft:iron_sword"), 6.0, Damage::Cut)];
    let p = p_die(&ctx(5.0, 2, &h));
    for k in [Kind::Raider, Kind::Pillager, Kind::Barbarian, Kind::Innocent] {
        assert!(rolls_for(k));
        // Same chance for everyone: `p_die` takes no kind.
        assert!(near(p, 0.5));
    }
}

#[test]
fn downed_roll_signature_matches_c() {
    let mut rng = Rng::new(11);
    let _: bool = downed_roll(1.0, Damage::Cut, 1.0, &mut rng);
    let kills = |amount: f32, kind: Damage, frac: f32| {
        let mut rng = Rng::new(21);
        (0..10_000).filter(|_| downed_roll(amount, kind, frac, &mut rng)).count()
    };
    // A scratch on a healthy colonist: p = 1 x 0.05 x 0.25 = 1.25%.
    assert!(kills(1.0, Damage::Cut, 1.0) < 250);
    // A big hit at low health kills often; sharp more than blunt.
    let (sharp, blunt) = (kills(15.0, Damage::Cut, 0.2), kills(15.0, Damage::Blunt, 0.2));
    assert!(sharp > blunt && blunt > 2000);
    assert!(near(downed_roll_p(40.0, Damage::Cut, 0.0), 1.0));
}

#[test]
fn bleed_out_after_8000_ticks() {
    let mut d = DownedHostiles::default();
    assert!(d.first_sight(7));
    assert!(!d.first_sight(7), "one roll per handle");
    d.add(7, 1000);
    d.add(7, 1000);
    assert_eq!(d.list.len(), 1);
    assert_eq!(d.bleeding_in(7, 1000), Some(BLEED_OUT));
    assert!(d.bled_out(1000 + BLEED_OUT - 1).is_empty());
    assert_eq!(d.bled_out(1000 + BLEED_OUT), vec![7]);
    assert!(d.list.is_empty());
}

#[test]
fn capture_stops_timer() {
    let mut d = DownedHostiles::default();
    d.add(7, 0);
    d.capture(7);
    assert!(d.bled_out(BLEED_OUT * 2).is_empty());
}

fn event(id: u64, cause: DeathCause) -> CorpseEvent {
    CorpseEvent { id, kind: CorpseKind::Hostile, name: "Pillager".into(), ty: "minecraft:pillager".into(), human: true, uuid: None, pos: [0, 64, 0], at: id, faction: Some(1), cause, wearing: vec![], killer: None }
}

#[test]
fn corpse_queue_capped_at_64() {
    let mut q = CorpseQueue::default();
    for i in 0..70 {
        q.push(event(i, DeathCause::DownedRoll));
    }
    assert_eq!(q.events.len(), CORPSE_QUEUE_CAP);
    assert_eq!(q.events.front().map(|e| e.id), Some(6), "the oldest were dropped");
    assert_eq!(q.drain().len(), 64);
    assert!(q.events.is_empty());
}

#[test]
fn kidnap_window_and_ransom() {
    assert_eq!(ransom_cost(0), 600);
    assert_eq!(ransom_cost(3), 900);
    let mut k = Kidnapped { record_id: 4, name: "Ada".into(), faction: 1, by_kind: "pillager".into(), since: 100, ransom: ransom_cost(2), demanded: false };
    assert!(!k.demand_due(100 + KIDNAP_DEMAND_AFTER - 1));
    assert!(k.demand_due(100 + KIDNAP_DEMAND_AFTER));
    k.demanded = true;
    assert!(!k.demand_due(100 + KIDNAP_DEMAND_AFTER));
    assert!(!k.expired(100 + KIDNAP_WINDOW - 1));
    assert!(k.expired(100 + KIDNAP_WINDOW));
}

#[test]
fn old_save_loads() {
    // `demanded` was added with `serde(default)`: a record without it loads.
    let k: Kidnapped = serde_json::from_str(r#"{"record_id":1,"name":"A","faction":2,"by_kind":"pillager","since":5,"ransom":70}"#).unwrap();
    assert!(!k.demanded);
}
