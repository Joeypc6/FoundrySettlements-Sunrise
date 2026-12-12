use std::sync::{Arc, LazyLock, Mutex, RwLock};

use mod_api::*;

use crate::core::weapon_profiles::{
    Bindings, FallbackLogOnce, Profile, Registry, fallback_profile, guess_weapon_type,
};

static PROFILES: LazyLock<RwLock<Arc<Registry>>> =
    LazyLock::new(|| RwLock::new(Arc::new(Registry::default())));
static BINDINGS: LazyLock<RwLock<Arc<Bindings>>> =
    LazyLock::new(|| RwLock::new(Arc::new(Bindings::default())));
static FALLBACK_LOGGED: LazyLock<Mutex<FallbackLogOnce>> =
    LazyLock::new(|| Mutex::new(FallbackLogOnce::default()));

const WEAPON_TAGS: &[&str] = &[
    "minecraft:swords",
    "minecraft:axes",
    "minecraft:pickaxes",
    "minecraft:shovels",
    "minecraft:hoes",
    "minecraft:tridents",
    "minecraft:bows",
    "minecraft:crossbows",
    "minecraft:maces",
    "minecraft:spears",
    "c:tools/maces",
    "c:tools/spears",
    "forge:tools/maces",
    "forge:tools/spears",
];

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
    if profiles.raw_profile_for_item(item).is_some() || bindings.profile_for_item(item).is_some() {
        return resolve(item, &profiles, &bindings, &damage);
    }
    let tags: Vec<_> = WEAPON_TAGS
        .iter()
        .copied()
        .filter(|tag| {
            Identifier::parse(tag)
                .ok()
                .and_then(|id| host.tags().key(&id))
                .is_some_and(|key| {
                    host.tags().is_in_tag(stack.item(), key.typed::<ItemKey>()) == Some(true)
                })
        })
        .collect();
    let native_damage = native_item_attack_damage(host, stack);
    resolve_fallback_stats(item, &tags, native_damage, &profiles, &damage)
}

fn resolve_fallback_profile(
    tags: &[&str],
    native_damage: f64,
    profiles: &Registry,
) -> Option<Profile> {
    let kind = guess_weapon_type(tags)?;
    let item = kind.reference_item();
    let reference = profiles.get(item).or_else(|| profiles.for_item(item))?;
    fallback_profile(kind, native_damage, reference)
}

fn resolve_fallback_stats(
    item: &str,
    tags: &[&str],
    native_damage: Option<f64>,
    profiles: &Registry,
    damage: &crate::core::damage_types::Registry,
) -> Option<(Profile, crate::core::damage_types::Profile)> {
    let guessed = guess_weapon_type(tags);
    let fallback = native_damage
        .and_then(|native| resolve_fallback_profile(tags, native, profiles));
    let Some(fallback) = fallback else {
        log_fallback_once(item, guessed.map(|kind| kind.damage_type()));
        return None;
    };
    log_fallback_once(item, Some(fallback.damage_type.as_str()));
    Some((fallback.clone(), damage.get(&fallback.damage_type)?.clone()))
}

fn log_fallback_once(item: &str, damage_type: Option<&str>) {
    if !FALLBACK_LOGGED
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .should_log(item)
    {
        return;
    }
    match damage_type {
        Some(damage_type) => {
            log::info!("foundry: using inferred weapon profile for {item} ({damage_type})")
        }
        None => log::info!("foundry: no weapon profile or supported weapon tag for {item}"),
    }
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

pub fn native_attack_damage_type(entity: &str) -> Option<String> {
    let profiles = Arc::clone(&PROFILES.read().unwrap_or_else(|e| e.into_inner()));
    let bindings = Arc::clone(&BINDINGS.read().unwrap_or_else(|e| e.into_inner()));
    let damage = super::damage_types::snapshot();
    resolve_entity(entity, &profiles, &bindings, &damage)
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
            &["minecraft:swords"],
            Some(6.0),
            &profiles,
            &damage,
        )
        .unwrap();
        let (changed, _) = resolve_fallback_stats(
            item,
            &["minecraft:swords"],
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
        assert_eq!(changed.damage, 8.0 * crate::core::weapon_profiles::NATIVE_DAMAGE_SCALE);
        assert!(resolve_fallback_stats(
            "example:unknown_sword",
            &["example:unknown"],
            Some(6.0),
            &profiles,
            &damage,
        )
        .is_none());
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
            ("minecraft:creeper", "blunt"),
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
            kind(None, "minecraft:skeleton"),
            HitKind::Wound(Damage::Blunt)
        );
        assert_eq!(
            injury(sources.classify_native(
                "minecraft:fall",
                None,
                Some("minecraft:wolf"),
                &damage,
                &native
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
