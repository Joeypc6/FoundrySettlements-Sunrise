use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex, RwLock};

use mod_api::*;

use crate::core::weapon_profiles::{
    Bindings, FallbackLogOnce, MELEE_WEAPON_TAGS, Profile, Registry, fallback_profile,
    guess_weapon_type,
};

static PROFILES: LazyLock<RwLock<Arc<Registry>>> =
    LazyLock::new(|| RwLock::new(Arc::new(Registry::default())));
static BINDINGS: LazyLock<RwLock<Arc<Bindings>>> =
    LazyLock::new(|| RwLock::new(Arc::new(Bindings::default())));
/// Tag-guessed profiles of held weapons no data binds, by item id.
static GUESSES: LazyLock<RwLock<BTreeMap<String, Profile>>> =
    LazyLock::new(|| RwLock::new(BTreeMap::new()));
/// Melee blows typed so far, the roll between a weapon's two damage types.
static BLOWS: AtomicU64 = AtomicU64::new(0);
static FALLBACK_LOGGED: LazyLock<Mutex<FallbackLogOnce>> =
    LazyLock::new(|| Mutex::new(FallbackLogOnce::default()));

struct ProfileReload;
struct BindingReload;

impl ServerReloadListener for ProfileReload {
    fn prepare(
        &self,
        context: &ServerReloadContext,
    ) -> Result<Box<dyn FnOnce() + Send + 'static>, ReloadResourceError> {
        let mut profiles = Registry::default();
        for id in context.list() {
            let Some(bytes) = context.read(id) else {
                continue;
            };
            let result = std::str::from_utf8(bytes)
                .map_err(|e| e.to_string())
                .and_then(|json| profiles.insert_json(&id.to_string(), json, |_| true));
            if let Err(error) = result {
                log::warn!("foundry: weapon profile {id}: {error}");
            }
        }
        Ok(Box::new(move || {
            *PROFILES.write().unwrap_or_else(|e| e.into_inner()) = Arc::new(profiles);
            GUESSES.write().unwrap_or_else(|e| e.into_inner()).clear();
        }))
    }
}

impl ServerReloadListener for BindingReload {
    fn prepare(
        &self,
        context: &ServerReloadContext,
    ) -> Result<Box<dyn FnOnce() + Send + 'static>, ReloadResourceError> {
        let mut bindings = Bindings::default();
        for id in context.list() {
            let Some(bytes) = context.read(id) else {
                continue;
            };
            let result = std::str::from_utf8(bytes)
                .map_err(|e| e.to_string())
                .and_then(|json| bindings.insert_json(json));
            if let Err(error) = result {
                log::warn!("foundry: weapon bindings {id}: {error}");
            }
        }
        Ok(Box::new(move || {
            *BINDINGS.write().unwrap_or_else(|e| e.into_inner()) = Arc::new(bindings);
            GUESSES.write().unwrap_or_else(|e| e.into_inner()).clear();
        }))
    }
}

pub fn add_reload_listeners(listeners: &mut dyn ServerReloadListeners) {
    for (name, folder, listener) in [
        (
            "foundry_settlements:weapon_profiles",
            "foundry_weapons",
            Arc::new(ProfileReload) as Arc<dyn ServerReloadListener>,
        ),
        (
            "foundry_settlements:weapon_bindings",
            "foundry_weapon_bindings",
            Arc::new(BindingReload) as Arc<dyn ServerReloadListener>,
        ),
    ] {
        let added = Identifier::parse(name)
            .ok()
            .zip(FileToIdConverter::json(folder).ok())
            .is_some_and(|(id, files)| listeners.add_listener(id, files, listener).is_ok());
        if !added {
            log::error!("foundry: could not register {name} reload listener");
        }
    }
}

/// The items bound to a bow row, strongest first.
pub fn bows() -> Vec<String> {
    let profiles = Arc::clone(&PROFILES.read().unwrap_or_else(|e| e.into_inner()));
    let bindings = Arc::clone(&BINDINGS.read().unwrap_or_else(|e| e.into_inner()));
    crate::core::weapon_profiles::bows(&profiles, &bindings)
}

pub(super) fn is_bow(item: &str) -> bool {
    let profiles = Arc::clone(&PROFILES.read().unwrap_or_else(|e| e.into_inner()));
    let bindings = Arc::clone(&BINDINGS.read().unwrap_or_else(|e| e.into_inner()));
    crate::core::weapon_profiles::bow_profile(item, &profiles, &bindings).is_some()
}

/// The registered item behind a counted id: a bow row with no item of its own is a `minecraft:bow`.
pub fn native_id<'a>(host: &dyn Host, item: &'a str) -> &'a str {
    let registered = Identifier::parse(item).ok().and_then(|id| host.item_key(&id)).is_some();
    if !registered && is_bow(item) { "minecraft:bow" } else { item }
}

pub fn resolved_equipment_stats(
    item: &str,
) -> Option<(Profile, crate::core::damage_types::Profile)> {
    let profiles = Arc::clone(&PROFILES.read().unwrap_or_else(|e| e.into_inner()));
    let bindings = Arc::clone(&BINDINGS.read().unwrap_or_else(|e| e.into_inner()));
    let damage = super::damage_types::snapshot();
    resolve(item, &profiles, &bindings, &damage)
}

pub(super) fn resolved_equipment_stats_for_stack(
    host: &dyn Host,
    stack: &ItemStack,
) -> Option<(Profile, crate::core::damage_types::Profile)> {
    let item = stack.item().id(host)?;
    let profiles = Arc::clone(&PROFILES.read().unwrap_or_else(|e| e.into_inner()));
    let bindings = Arc::clone(&BINDINGS.read().unwrap_or_else(|e| e.into_inner()));
    let damage = super::damage_types::snapshot();
    resolve_stack_stats(
        host,
        stack,
        item,
        &profiles,
        &bindings,
        &damage,
        |host, stack| {
            MELEE_WEAPON_TAGS
                .iter()
                .map(|(tag, _)| *tag)
                .filter(|tag| {
                    Identifier::parse(tag)
                        .ok()
                        .and_then(|id| host.tags().key(&id))
                        .is_some_and(|key| {
                            host.tags().is_in_tag(stack.item(), key.typed::<ItemKey>())
                                == Some(true)
                        })
                })
                .collect()
        },
        native_item_attack_damage,
    )
}

fn resolve_stack_stats(
    host: &dyn Host,
    stack: &ItemStack,
    item: &str,
    profiles: &Registry,
    bindings: &Bindings,
    damage: &crate::core::damage_types::Registry,
    tags: impl FnOnce(&dyn Host, &ItemStack) -> Vec<&'static str>,
    native_damage: impl FnOnce(&dyn Host, &ItemStack) -> Option<f64>,
) -> Option<(Profile, crate::core::damage_types::Profile)> {
    let bound =
        profiles.raw_profile_for_item(item).is_some() || bindings.profile_for_item(item).is_some();
    if bound {
        return resolve(item, profiles, bindings, damage);
    }
    let tags = tags(host, stack);
    let Some(kind) = guess_weapon_type(&tags) else {
        return None;
    };
    resolve_fallback_stats(item, Some(kind), native_damage(host, stack), profiles, damage)
}

fn resolve_fallback_stats(
    item: &str,
    guessed: Option<crate::core::weapon_profiles::GuessedWeaponType>,
    native_damage: Option<f64>,
    profiles: &Registry,
    damage: &crate::core::damage_types::Registry,
) -> Option<(Profile, crate::core::damage_types::Profile)> {
    let kind = guessed?;
    let reference = profiles
        .get(kind.reference_item())
        .or_else(|| profiles.for_item(kind.reference_item()));
    let fallback = native_damage.and_then(|native| fallback_profile(kind, native, reference?))?;
    let injury = damage.get(&fallback.damage_type)?.clone();
    log_fallback_once(item, fallback.damage_type.as_str());
    Some((fallback, injury))
}

fn log_fallback_once(item: &str, damage_type: &str) {
    if !FALLBACK_LOGGED
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .should_log(item)
    {
        return;
    }
    log::info!("foundry: using inferred weapon profile for {item} ({damage_type})");
}

fn native_item_attack_damage(host: &dyn Host, stack: &ItemStack) -> Option<f64> {
    let component = ComponentId::new("minecraft:attribute_modifiers")?;
    let Some(value) = ItemResource::of(stack).value(host, &component) else {
        return Some(1.0);
    };
    let Tag::List(rows) = value else {
        return None;
    };
    let mut add = 0.0;
    let mut multiplied_base = 0.0;
    let mut multiplied_total = Vec::new();
    for row in rows {
        let Tag::Compound(row) = row else {
            return None;
        };
        let get = |key: &str| row.get(&JavaString::from(key));
        let text = |key: &str| match get(key) {
            Some(Tag::String(value)) => Some(value.to_string_lossy()),
            _ => None,
        };
        let attribute = text("type")?;
        if attribute != "attack_damage"
            && attribute.strip_prefix("minecraft:") != Some("attack_damage")
        {
            continue;
        }
        if !matches!(text("slot").as_deref(), None | Some("mainhand" | "hand" | "any")) {
            continue;
        }
        let amount = match get("amount")? {
            Tag::Double(value) => f64::from_bits(*value),
            Tag::Float(value) => f32::from_bits(*value) as f64,
            Tag::Int(value) => *value as f64,
            Tag::Long(value) => *value as f64,
            _ => return None,
        };
        if !amount.is_finite() {
            return None;
        }
        match text("operation").as_deref()? {
            "add_value" => add += amount,
            "add_multiplied_base" => multiplied_base += amount,
            "add_multiplied_total" => multiplied_total.push(amount),
            _ => return None,
        }
    }
    let base = 1.0 + add;
    let mut total = base + base * multiplied_base;
    for amount in multiplied_total {
        total *= 1.0 + amount;
    }
    (total.is_finite() && total > 0.0).then_some(total)
}

/// Keeps the tag-guessed profile of a weapon no data binds, so a hit that only names its id resolves it.
/// A weapon no tag describes keeps the type its name implies and no penetration.
pub fn note_weapon(host: &dyn Host, weapon: Option<ItemKey>) {
    let Some(stack) = weapon.and_then(|key| ItemStack::new(key, 1)) else { return };
    let Some(item) = stack.item().id(host) else { return };
    let profiles = Arc::clone(&PROFILES.read().unwrap_or_else(|e| e.into_inner()));
    let bindings = Arc::clone(&BINDINGS.read().unwrap_or_else(|e| e.into_inner()));
    if profiles.raw_profile_for_item(item).is_some() || bindings.profile_for_item(item).is_some() {
        return;
    }
    if let Some((profile, _)) = resolved_equipment_stats_for_stack(host, &stack) {
        GUESSES.write().unwrap_or_else(|e| e.into_inner()).insert(item.to_owned(), profile);
    }
}

/// Fixed penetration of the hit's weapon, or of a bare mob's bound attack; native values add none.
pub fn hit_penetration(hit: &crate::core::Hit) -> f32 {
    let profiles = Arc::clone(&PROFILES.read().unwrap_or_else(|e| e.into_inner()));
    let bindings = Arc::clone(&BINDINGS.read().unwrap_or_else(|e| e.into_inner()));
    let guesses = GUESSES.read().unwrap_or_else(|e| e.into_inner());
    penetration_of(hit, &profiles, &bindings, &guesses)
}

fn penetration_of(hit: &crate::core::Hit, profiles: &Registry, bindings: &Bindings, guesses: &BTreeMap<String, Profile>) -> f32 {
    use crate::core::weapon_profiles::NativeOrFixed;
    if !crate::core::body_armour::weapon_strikes(&hit.source) {
        return 0.0;
    }
    let force = hit.ray.map_or(1.0, |r| r.force);
    let id = match (&hit.weapon, &hit.attacker) {
        (Some(item), _) => match bindings.profile_for_item(item) {
            Some(id) => Some(id),
            None => return guesses.get(item).map_or(0.0, |p| p.penetration as f32 * force),
        },
        (None, Some(entity)) => bindings.profile_for_entity(entity),
        (None, None) => None,
    };
    match id.and_then(|id| profiles.raw_profile(id)).map(|raw| &raw.penetration) {
        Some(NativeOrFixed::Fixed(value)) => *value as f32 * force,
        _ => 0.0,
    }
}

pub fn native_attack_damage_type(entity: &str) -> Option<String> {
    let profiles = Arc::clone(&PROFILES.read().unwrap_or_else(|e| e.into_inner()));
    let bindings = Arc::clone(&BINDINGS.read().unwrap_or_else(|e| e.into_inner()));
    let damage = super::damage_types::snapshot();
    resolve_entity(entity, &profiles, &bindings, &damage)
}

/// The damage type of a bound weapon's melee blow; a ranged weapon swung by hand has none.
pub fn melee_item_damage_type(item: &str) -> Option<String> {
    let profiles = Arc::clone(&PROFILES.read().unwrap_or_else(|e| e.into_inner()));
    let bindings = Arc::clone(&BINDINGS.read().unwrap_or_else(|e| e.into_inner()));
    let guesses = GUESSES.read().unwrap_or_else(|e| e.into_inner());
    let roll = BLOWS.fetch_add(1, Ordering::Relaxed).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 32;
    item_damage_type(item, roll, &profiles, &bindings, &guesses)
}

pub(crate) fn item_damage_type(item: &str, roll: u64, profiles: &Registry, bindings: &Bindings, guesses: &BTreeMap<String, Profile>) -> Option<String> {
    melee_damage_type(item, roll, profiles, bindings).or_else(|| guesses.get(item).map(|p| p.damage_type.clone()))
}

fn melee_damage_type(item: &str, roll: u64, profiles: &Registry, bindings: &Bindings) -> Option<String> {
    let raw = match bindings.profile_for_item(item) {
        Some(id) => profiles.raw_profile(id),
        None => profiles.raw_profile_for_item(item),
    }?;
    (raw.damage_type != "foundry_settlements:bullet").then(|| raw.blow_type(roll).to_owned())
}

fn resolve_entity(
    entity: &str,
    profiles: &Registry,
    bindings: &Bindings,
    damage: &crate::core::damage_types::Registry,
) -> Option<String> {
    let raw = profiles.raw_profile(bindings.profile_for_entity(entity)?)?;
    damage.get(&raw.damage_type)?;
    Some(raw.damage_type.clone())
}

fn resolve(
    item: &str,
    profiles: &Registry,
    bindings: &Bindings,
    damage: &crate::core::damage_types::Registry,
) -> Option<(Profile, crate::core::damage_types::Profile)> {
    let profile = profiles.get(bindings.profile_for_item(item)?)?;
    Some((profile.clone(), damage.get(&profile.damage_type)?.clone()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::prelude::ItemsHost;
    use mod_api::testing::FakeHost;

    fn swung(weapon: &str) -> crate::core::Hit {
        crate::core::Hit { raw: 6.0, fin: 6.0, source: "minecraft:player_attack".into(), weapon: Some(weapon.into()), attacker: Some("minecraft:player".into()), part: None, ray: None, height: None, aim: None, from: None }
    }

    #[test]
    fn a_tag_guessed_weapon_wounds_and_pierces_as_its_class_on_a_colonist() {
        let mut profiles = Registry::default();
        profiles
            .insert_json("foundry_settlements:longsword", include_str!("../../data/foundry_settlements/foundry_weapons/longsword.json"), |_| true)
            .unwrap();
        let damage = crate::core::damage_types::Registry::shipped();
        let item = "example:halberd";
        let (guess, _) = resolve_fallback_stats(item, guess_weapon_type(&["minecraft:axes"]), Some(8.0), &profiles, &damage).unwrap();
        let guesses = BTreeMap::from([(item.to_owned(), guess)]);
        let bindings = Bindings::default();
        let kind = |guesses: &BTreeMap<String, Profile>| {
            crate::core::damage_types::SourceRegistry::shipped().classify_native("minecraft:player_attack", Some(item), Some("minecraft:player"), &damage, &|_| None, &|i| item_damage_type(i, 0, &profiles, &bindings, guesses))
        };
        assert_eq!(kind(&guesses), damage.get("foundry_settlements:cut").unwrap().hit_kind());
        assert!((penetration_of(&swung(item), &profiles, &bindings, &guesses) - 0.286 * 8.0 / 6.0).abs() < 1e-6);
        // An arrow from a half-drawn bow pierces less; a full draw and a crossbow bolt pierce in full.
        use crate::core::body::{Kind, Side};
        use crate::core::hitboxes::{arrow_force, HitPart, HitRay, Pose};
        let shot = |speed: f64| {
            let mut hit = swung(item);
            hit.ray = Some(HitRay { force: arrow_force(Some(speed)), ..HitRay::surface(HitPart::new(Kind::Torso, Side::Center), Pose::Standing) });
            penetration_of(&hit, &profiles, &bindings, &guesses)
        };
        let full = penetration_of(&swung(item), &profiles, &bindings, &guesses);
        assert_eq!((shot(3.0), shot(3.15)), (full, full));
        assert!((shot(1.0) - full / 2.0).abs() < 1e-6 && shot(0.4) < shot(1.0));
        assert_eq!(arrow_force(None), 1.0);
        // No tag describes it: the name decides, and it pierces nothing.
        let none = BTreeMap::new();
        assert_eq!(kind(&none), crate::core::body::damage_kind("minecraft:player_attack", Some(item), Some("minecraft:player")));
        assert_eq!(penetration_of(&swung(item), &profiles, &bindings, &none), 0.0);

        let mut body = crate::core::body::Body::new();
        let landed = crate::core::body_armour::apply_hit_kind(&mut body, &mut crate::core::body::Rng::new(1), &swung(item), None, 1.0, kind(&guesses), 0.286);
        assert!(!landed.blows.is_empty() && body.bleed_rate() > 0.0, "an axe cuts");
    }

    #[test]
    fn held_weapon_damage_comes_from_the_stacks_attributes() {
        let mut host = FakeHost::new();
        let id = Identifier::parse("example:greatsword").unwrap();
        host.registries.resolve_items(vec![id.clone()]).unwrap();
        let row = Tag::Compound(Compound::from([
            (JavaString::from("type"), Tag::String(JavaString::from("minecraft:attack_damage"))),
            (JavaString::from("id"), Tag::String(JavaString::from("example:damage"))),
            (JavaString::from("amount"), Tag::Double(7.0_f64.to_bits())),
            (JavaString::from("operation"), Tag::String(JavaString::from("add_value"))),
            (JavaString::from("slot"), Tag::String(JavaString::from("mainhand"))),
        ]));
        host.registries.item_component("example:greatsword", "minecraft:attribute_modifiers", Tag::List(vec![row]));
        let stack = ItemStack::of(host.item_key(&id).unwrap());
        assert_eq!(native_item_attack_damage(&host, &stack), Some(8.0));
    }

    #[test]
    fn first_fallback_resolution_uses_current_damage_without_prior_ranking() {
        let mut profiles = Registry::default();
        profiles
            .insert_json(
                "foundry_settlements:longsword",
                include_str!("../../data/foundry_settlements/foundry_weapons/longsword.json"),
                |_| true,
            )
            .unwrap();
        let damage = crate::core::damage_types::Registry::shipped();
        let item = "example:modded_sword";
        assert!(profiles.raw_profile_for_item(item).is_none());
        let (first, _) = resolve_fallback_stats(
            item,
            Some(crate::core::weapon_profiles::GuessedWeaponType::Cut),
            Some(6.0),
            &profiles,
            &damage,
        )
        .unwrap();
        let (changed, _) = resolve_fallback_stats(
            item,
            Some(crate::core::weapon_profiles::GuessedWeaponType::Cut),
            Some(8.0),
            &profiles,
            &damage,
        )
        .unwrap();
        assert_eq!(first.damage, 23.0);
        assert_eq!(first.damage_type, "foundry_settlements:cut");
        assert_eq!(
            first.penetration,
            profiles.get("foundry_settlements:longsword").unwrap().penetration
        );
        assert!(first.damage > 0.0 && first.penetration > 0.0 && first.accuracy.is_empty());
        assert!(changed.penetration > first.penetration);
        assert_eq!(changed.damage, 8.0 * crate::core::weapon_profiles::NATIVE_DAMAGE_SCALE);
        assert!(resolve_fallback_stats(
            "example:unknown_sword",
            None,
            Some(6.0),
            &profiles,
            &damage,
        )
        .is_none());
    }

    #[test]
    fn stack_resolution_honors_fixed_and_native_binding_precedence() {
        let mut host = FakeHost::new();
        let fixed_id = Identifier::parse("example:bound_sword").unwrap();
        let native_id = Identifier::parse("example:native_sword").unwrap();
        host.registries
            .resolve_items(vec![fixed_id.clone(), native_id.clone()])
            .unwrap();
        let fixed_stack = ItemStack::of(host.item_key(&fixed_id).unwrap());
        let native_stack = ItemStack::of(host.item_key(&native_id).unwrap());
        let mut profiles = Registry::default();
        profiles
            .insert_json(
                "example:fixed",
                r#"{"damage":18,"damage_type":"foundry_settlements:cut","penetration":0.2,"cooldown_ticks":24,"range":2,"accuracy":[]}"#,
                |_| true,
            )
            .unwrap();
        profiles
            .insert_json(
                "example:native",
                r#"{"damage":"native","damage_type":"foundry_settlements:cut","penetration":"native","cooldown_ticks":"native","range":"native","accuracy":"native"}"#,
                |_| true,
            )
            .unwrap();
        profiles
            .insert_json(
                "foundry_settlements:longsword",
                include_str!("../../data/foundry_settlements/foundry_weapons/longsword.json"),
                |_| true,
            )
            .unwrap();
        let mut bindings = Bindings::default();
        bindings
            .insert_json(
                r#"[{"item":"example:bound_sword","profile":"example:fixed"},{"item":"example:native_sword","profile":"example:native"}]"#,
            )
            .unwrap();
        let damage = crate::core::damage_types::Registry::shipped();

        let (resolved, _) = resolve_stack_stats(
            &host,
            &fixed_stack,
            "example:bound_sword",
            &profiles,
            &bindings,
            &damage,
            |_, _| vec![],
            |_, _| Some(7.0),
        )
        .unwrap();
        assert_eq!(resolved.damage, 18.0);
        assert!(resolve_stack_stats(
            &host,
            &native_stack,
            "example:native_sword",
            &profiles,
            &bindings,
            &damage,
            |_, _| vec!["minecraft:swords"],
            |_, _| Some(6.0),
        )
        .is_none());
        let (inferred, _) = resolve_stack_stats(
            &host,
            &native_stack,
            "example:native_sword",
            &profiles,
            &Bindings::default(),
            &damage,
            |_, _| vec!["minecraft:swords"],
            |_, _| Some(6.0),
        )
        .unwrap();
        assert_eq!(inferred.damage, 23.0);
    }

    #[test]
    fn native_attack_damage_reads_the_current_stack_host() {
        let mut host = FakeHost::new();
        let id = Identifier::parse("example:tagged_sword").unwrap();
        host.registries.resolve_items(vec![id.clone()]).unwrap();
        let row = |amount: f64| {
            Tag::Compound(Compound::from([
                (
                    JavaString::from("type"),
                    Tag::String("minecraft:attack_damage".into()),
                ),
                (
                    JavaString::from("id"),
                    Tag::String("example:damage".into()),
                ),
                (
                    JavaString::from("amount"),
                    Tag::Double(amount.to_bits()),
                ),
                (
                    JavaString::from("operation"),
                    Tag::String("add_value".into()),
                ),
                (
                    JavaString::from("slot"),
                    Tag::String("mainhand".into()),
                ),
            ]))
        };
        host.registries.item_component(
            "example:tagged_sword",
            "minecraft:attribute_modifiers",
            Tag::List(vec![row(6.0)]),
        );
        let stack = ItemStack::of(host.item_key(&id).unwrap());
        assert_eq!(native_item_attack_damage(&host, &stack), Some(7.0));
        host.registries.item_component(
            "example:tagged_sword",
            "minecraft:attribute_modifiers",
            Tag::List(vec![row(8.0)]),
        );
        assert_eq!(native_item_attack_damage(&host, &stack), Some(9.0));
    }

    #[test]
    fn shipped_native_bindings_preserve_vanilla_melee_ranking() {
        let damage = crate::core::damage_types::Registry::shipped();
        let mut profiles = Registry::default();
        for (name, json) in [
            (
                "vanilla_melee_cut",
                include_str!(
                    "../../data/foundry_settlements/foundry_weapons/vanilla_melee_cut.json"
                ),
            ),
            (
                "vanilla_melee_stab",
                include_str!(
                    "../../data/foundry_settlements/foundry_weapons/vanilla_melee_stab.json"
                ),
            ),
            (
                "vanilla_melee_blunt",
                include_str!(
                    "../../data/foundry_settlements/foundry_weapons/vanilla_melee_blunt.json"
                ),
            ),
            (
                "vanilla_ranged_stab",
                include_str!(
                    "../../data/foundry_settlements/foundry_weapons/vanilla_ranged_stab.json"
                ),
            ),
        ] {
            profiles
                .insert_json(&format!("foundry_settlements:{name}"), json, |id| {
                    damage.get(id).is_some()
                })
                .unwrap();
        }
        let json =
            include_str!("../../data/foundry_settlements/foundry_weapon_bindings/vanilla.json");
        let rows: Vec<serde_json::Value> = serde_json::from_str(json).unwrap();
        assert_eq!(rows.len(), 46);
        let mut bindings = Bindings::default();
        for row in &rows {
            let item = row["item"].as_str().unwrap();
            assert!(
                resolve(item, &profiles, &bindings, &damage).is_none(),
                "{item}"
            );
        }
        bindings.insert_json(json).unwrap();
        for row in &rows {
            let item = row["item"].as_str().unwrap();
            let profile = row["profile"].as_str().unwrap();
            assert_eq!(bindings.profile_for_item(item), Some(profile));
            assert!(profiles.raw_profile(profile).is_some(), "{item}");
            assert!(profiles.get(profile).is_none(), "{item}");
            assert!(
                resolve(item, &profiles, &bindings, &damage).is_none(),
                "{item}"
            );
        }
    }

    #[test]
    fn shipped_mob_bindings_name_native_attack_injury_types() {
        let damage = crate::core::damage_types::Registry::shipped();
        let mut profiles = Registry::default();
        for (name, json) in [
            (
                "natural_melee_bite",
                include_str!(
                    "../../data/foundry_settlements/foundry_weapons/natural_melee_bite.json"
                ),
            ),
            (
                "natural_melee_blunt",
                include_str!(
                    "../../data/foundry_settlements/foundry_weapons/natural_melee_blunt.json"
                ),
            ),
            (
                "natural_blast",
                include_str!("../../data/foundry_settlements/foundry_weapons/natural_blast.json"),
            ),
        ] {
            profiles
                .insert_json(&format!("foundry_settlements:{name}"), json, |id| {
                    damage.get(id).is_some()
                })
                .unwrap();
            assert!(
                profiles
                    .get(&format!("foundry_settlements:{name}"))
                    .is_none(),
                "{name} invents no numbers"
            );
        }
        let mut bindings = Bindings::default();
        bindings
            .insert_json(include_str!(
                "../../data/foundry_settlements/foundry_weapon_bindings/mobs.json"
            ))
            .unwrap();
        for (entity, injury) in [
            ("minecraft:wolf", "bite"),
            ("minecraft:bee", "bite"),
            ("minecraft:zombie", "blunt"),
            ("minecraft:iron_golem", "blunt"),
            ("minecraft:creeper", "bomb"),
            ("minecraft:hoglin", "blunt"),
            ("minecraft:zoglin", "blunt"),
            ("minecraft:phantom", "bite"),
            ("minecraft:slime", "blunt"),
            ("minecraft:magma_cube", "blunt"),
            ("minecraft:endermite", "bite"),
            ("minecraft:warden", "blunt"),
            ("minecraft:goat", "blunt"),
            ("minecraft:panda", "blunt"),
            ("minecraft:dolphin", "blunt"),
            ("minecraft:creaking", "blunt"),
        ] {
            assert_eq!(
                resolve_entity(entity, &profiles, &bindings, &damage).as_deref(),
                Some(&*format!("foundry_settlements:{injury}")),
                "{entity}"
            );
        }
        assert!(resolve_entity("minecraft:skeleton", &profiles, &bindings, &damage).is_none());
        assert!(
            resolve_entity("minecraft:zombie", &Registry::default(), &bindings, &damage).is_none()
        );
        assert!(bindings.profile_for_item("minecraft:zombie").is_none());
    }

    #[test]
    fn bare_mob_hits_take_the_bound_injury_type() {
        use crate::core::body::{Damage, HitKind};
        let damage = crate::core::damage_types::Registry::shipped();
        let sources = crate::core::damage_types::SourceRegistry::shipped();
        let mut profiles = Registry::default();
        for (name, json) in [
            (
                "natural_melee_bite",
                include_str!(
                    "../../data/foundry_settlements/foundry_weapons/natural_melee_bite.json"
                ),
            ),
            (
                "natural_melee_blunt",
                include_str!(
                    "../../data/foundry_settlements/foundry_weapons/natural_melee_blunt.json"
                ),
            ),
            (
                "natural_blast",
                include_str!("../../data/foundry_settlements/foundry_weapons/natural_blast.json"),
            ),
        ] {
            profiles
                .insert_json(&format!("foundry_settlements:{name}"), json, |id| {
                    damage.get(id).is_some()
                })
                .unwrap();
        }
        let mut bindings = Bindings::default();
        bindings
            .insert_json(include_str!(
                "../../data/foundry_settlements/foundry_weapon_bindings/mobs.json"
            ))
            .unwrap();
        let native = |entity: &str| resolve_entity(entity, &profiles, &bindings, &damage);
        let injury = |hit: HitKind| match hit {
            HitKind::Profiled(p) => HitKind::Wound(p.injury),
            other => other,
        };
        let kind = |weapon: Option<&str>, attacker: &str| {
            injury(sources.classify_native(
                "minecraft:mob_attack",
                weapon,
                Some(attacker),
                &damage,
                &native,
                &|item| melee_damage_type(item, 0, &profiles, &bindings),
            ))
        };
        assert_eq!(
            kind(None, "minecraft:zombie"),
            HitKind::Wound(Damage::Blunt)
        );
        assert_eq!(kind(None, "minecraft:wolf"), HitKind::Wound(Damage::Bite));
        assert_eq!(kind(None, "minecraft:spider"), HitKind::Wound(Damage::Bite));
        assert_eq!(
            kind(Some("minecraft:iron_sword"), "minecraft:zombie"),
            HitKind::Wound(Damage::Cut)
        );
        assert_eq!(
            kind(Some("foundry_settlements:steel_mace"), "minecraft:player"),
            HitKind::Wound(Damage::Blunt)
        );
        assert_eq!(
            kind(Some("foundry_settlements:steel_spear"), "minecraft:player"),
            HitKind::Wound(Damage::Stab)
        );
        assert_eq!(melee_damage_type("minecraft:bow", 0, &profiles, &bindings), None);
        assert_eq!(
            kind(None, "minecraft:skeleton"),
            HitKind::Wound(Damage::Blunt)
        );
        assert_eq!(
            injury(sources.classify_native(
                "minecraft:fall",
                None,
                Some("minecraft:wolf"),
                &damage,
                &native,
                &|_| None
            )),
            HitKind::Wound(Damage::Blunt)
        );
    }

    #[test]
    fn exact_bindings_resolve_only_with_current_profile_and_damage_type() {
        let mut profiles = Registry::default();
        let mut bindings = Bindings::default();
        bindings
            .insert_json(r#"[{"item":"other:item","profile":"other:weapon"}]"#)
            .unwrap();
        let damage = crate::core::damage_types::Registry::shipped();
        assert!(resolve("other:item", &profiles, &bindings, &damage).is_none());
        profiles.insert_json("other:weapon", r#"{"damage":4,"damage_type":"other:damage","penetration":0,"cooldown_ticks":2,"range":1,"accuracy":[]}"#, |_| true).unwrap();
        assert!(resolve("other:item", &profiles, &bindings, &damage).is_none());
        let mut damage = crate::core::damage_types::Registry::shipped();
        damage
            .insert_json("other:damage", r#"{"armour":"sharp","injury":"cut"}"#)
            .unwrap();
        assert_eq!(
            resolve("other:item", &profiles, &bindings, &damage)
                .unwrap()
                .0
                .damage,
            4.0
        );
        assert!(resolve("other:item_extra", &profiles, &bindings, &damage).is_none());
        assert!(resolve("other:item", &Registry::default(), &bindings, &damage).is_none());
        assert!(resolve("other:item", &profiles, &Bindings::default(), &damage).is_none());
    }
}
