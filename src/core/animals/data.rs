//! The per-kind data map values (spec 1.2). S0.

use serde::{Deserialize, Serialize};

/// One `foundry_settlements:animal` value; absent fields take their default when read, never when written.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AnimalDef {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wildness: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_handling: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub foods: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trainability: Option<Trainability>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub body_size: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub revenge_tame: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub revenge_harm: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "flag_field")]
    pub pen: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub herd: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nuzzle_hours: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "flag_field")]
    pub tame_only_when_downed: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "flag_field")]
    pub guards: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hunger: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "flag_field")]
    pub grazes: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub products: Option<Vec<Product>>,
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "flag_field")]
    pub tameable: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "flag_field")]
    pub downable: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "flag_field")]
    pub corpse: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub breeds: Option<Vec<Breed>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pack_slots: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "flag_field")]
    pub kin_revenge: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub predator: Option<PredatorDef>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thief: Option<ThiefKind>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ward: Option<WardKind>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mood: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "flag_field")]
    pub hauls: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "flag_field")]
    pub huntable: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "flag_field")]
    pub hostile: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub own_taming: Option<OwnTaming>,
}

/// Where a mod that tames this animal itself keeps the owner: its saved attachment and the UUID key in it (#157).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct OwnTaming {
    pub attachment: String,
    pub key: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Breed {
    pub key: String,
    pub pack_slots: u8,
    pub train_bonus: i8,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PredatorDef {
    pub max_prey_size: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThiefKind {
    Food,
    Items,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WardKind {
    Phantom,
    Raid,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Trainability {
    #[default]
    None,
    Simple,
    Intermediate,
    Advanced,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProductType {
    Interact,
    Shear,
    Lays,
    Timed,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Product {
    #[serde(rename = "type")]
    pub kind: ProductType,
    #[serde(default, rename = "use", skip_serializing_if = "Option::is_none")]
    pub tool: Option<String>,
    #[serde(default)]
    pub result: String,
    #[serde(default = "one")]
    pub count: u32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extra: Vec<Stack>,
    #[serde(default)]
    pub interval: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stack {
    pub item: String,
    #[serde(default = "one")]
    pub count: u32,
}

fn one() -> u32 {
    1
}

/// A bool that may come back from NBT as a number.
#[derive(Deserialize)]
#[serde(untagged)]
enum Flag {
    Bool(bool),
    Number(i64),
}

impl From<Flag> for bool {
    fn from(flag: Flag) -> bool {
        match flag {
            Flag::Bool(b) => b,
            Flag::Number(n) => n != 0,
        }
    }
}

fn flag_field<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<bool>, D::Error> {
    Flag::deserialize(d).map(|f| Some(f.into()))
}

/// [`flag_field`] for a map of switches.
pub fn flags<'de, D: serde::Deserializer<'de>, K: Deserialize<'de> + Ord>(d: D) -> Result<std::collections::BTreeMap<K, bool>, D::Error> {
    let map = std::collections::BTreeMap::<K, Flag>::deserialize(d)?;
    Ok(map.into_iter().map(|(k, v)| (k, v.into())).collect())
}

pub const DEFAULT_FOOD: &str = "minecraft:wheat";

impl AnimalDef {
    /// The pack merge: what `over` sets replaces this value's field (spec 1.1).
    pub fn overlay(&mut self, over: AnimalDef) {
        macro_rules! take {
            ($($f:ident),*) => { $( if over.$f.is_some() { self.$f = over.$f; } )* };
        }
        take!(
            wildness, min_handling, foods, trainability, body_size, revenge_tame, revenge_harm,
            pen, herd, nuzzle_hours, tame_only_when_downed, guards, hunger, grazes, products,
            tameable, downable, corpse, breeds, pack_slots, kin_revenge, predator, thief, ward, mood, hauls,
            huntable, hostile
        );
    }

    pub fn wildness(&self) -> f32 {
        self.wildness.unwrap_or(0.5).clamp(0.0, 1.0)
    }

    /// The colony sim's 0..20 scale.
    pub fn min_handling(&self) -> u8 {
        self.min_handling.unwrap_or_else(|| (10.0 * self.wildness()).round() as u8)
    }

    pub fn foods(&self) -> Vec<String> {
        self.foods.clone().unwrap_or_else(|| vec![DEFAULT_FOOD.to_owned()])
    }

    pub fn trainability(&self) -> Trainability {
        self.trainability.unwrap_or_default()
    }

    pub fn body_size(&self) -> f32 {
        self.body_size.unwrap_or(1.0)
    }

    pub fn revenge_tame(&self) -> f32 {
        self.revenge_tame.unwrap_or_else(|| (self.wildness() - 0.5).max(0.0) * 0.2)
    }

    pub fn revenge_harm(&self) -> f32 {
        self.revenge_harm.unwrap_or_else(|| (self.wildness() - 0.5).max(0.0) * 0.2)
    }

    pub fn pen(&self) -> bool {
        self.pen.unwrap_or(false)
    }

    pub fn nuzzle_hours(&self) -> u32 {
        self.nuzzle_hours.unwrap_or(0)
    }

    pub fn tame_only_when_downed(&self) -> bool {
        self.tame_only_when_downed.unwrap_or(false)
    }

    pub fn guards(&self) -> bool {
        self.guards.unwrap_or(false)
    }

    /// Nutrition eaten per day (5A).
    pub fn hunger(&self) -> f32 {
        self.hunger.unwrap_or_else(|| 0.36 * self.body_size())
    }

    pub fn grazes(&self) -> bool {
        self.grazes.unwrap_or(false)
    }

    pub fn products(&self) -> &[Product] {
        self.products.as_deref().unwrap_or(&[])
    }

    pub fn tameable(&self) -> bool {
        self.tameable.unwrap_or(true)
    }

    pub fn downable(&self) -> bool {
        self.downable.unwrap_or(true)
    }

    pub fn corpse(&self) -> bool {
        self.corpse.unwrap_or(true)
    }

    pub fn breeds(&self) -> &[Breed] {
        self.breeds.as_deref().unwrap_or(&[])
    }

    pub fn pack_slots(&self) -> u8 {
        self.pack_slots.unwrap_or(0).min(9)
    }

    pub fn kin_revenge(&self) -> bool {
        self.kin_revenge.unwrap_or(false)
    }

    pub fn predator(&self) -> Option<PredatorDef> {
        self.predator
    }

    pub fn thief(&self) -> Option<ThiefKind> {
        self.thief
    }

    pub fn ward(&self) -> Option<WardKind> {
        self.ward
    }

    pub fn mood(&self) -> Option<&str> {
        self.mood.as_deref()
    }

    pub fn hauls(&self) -> bool {
        self.hauls.unwrap_or(false)
    }

    pub fn huntable(&self) -> Option<bool> {
        self.huntable
    }

    pub fn hostile(&self) -> Option<bool> {
        self.hostile
    }

    /// #157: a creature its own mod befriends and that leaves no body (the fairy) is never slaughtered.
    pub fn never_butcher(&self) -> bool {
        self.own_taming.is_some() && !self.corpse()
    }
}

/// Decodes one `foundry_settlements:animal` JSON value, calling `on_err` when refused whole.
pub fn decode_with_log(value: &serde_json::Value, mut on_err: impl FnMut(&str)) -> Option<AnimalDef> {
    match serde_json::from_value::<AnimalDef>(value.clone()) {
        Ok(def) => Some(def),
        Err(e) => {
            on_err(&e.to_string());
            None
        }
    }
}

/// Decodes one `foundry_settlements:animal` value, refusing and logging bad types whole (spec 1).
pub fn decode(value: &serde_json::Value) -> Option<AnimalDef> {
    decode_with_log(value, |e| log::error!("foundry_settlements:animal: a value is refused: {e}"))
}

/// Players, colonists and Foundry raiders are never tameable animals (spec 1.3).
pub fn is_refused_kind(kind: &str) -> bool {
    kind == "minecraft:player" || kind == "foundry_settlements:colonist" || crate::core::raiders::unit_id(kind).is_some()
}

/// A kind some other mod added: neither vanilla nor Foundry's own.
pub fn is_mod_kind(kind: &str) -> bool {
    kind.split_once(':').is_some_and(|(namespace, _)| !matches!(namespace, "minecraft" | "foundry_settlements" | "foundry"))
}

/// Entity type tags whose mobs are never cared for as animals, whatever their spawn group.
pub const NOT_ANIMAL_TAGS: [&str; 2] = ["foundry:not_animals", "c:bosses"];

/// An unlisted monster with this much health is taken for a boss its mod forgot to tag, never downed or tamed.
pub const BOSS_HEALTH: f64 = 100.0;

/// What a mod's mob that no data map or tag lists is taken for: a monster like the zombie, an animal with the
/// defaults. Vanilla kinds stay as listed. No hunger: another mod's pets are fed by its own rules, never starved by ours.
pub fn unlisted(kind: &str, monster: bool, animal: bool, excluded: bool) -> Option<AnimalDef> {
    if !is_mod_kind(kind) || excluded {
        return None;
    }
    if monster {
        let foods = vec!["minecraft:rotten_flesh".to_owned()];
        return Some(AnimalDef { wildness: Some(0.95), tame_only_when_downed: Some(true), foods: Some(foods), hunger: Some(0.0), ..Default::default() });
    }
    animal.then(|| AnimalDef { hunger: Some(0.0), ..Default::default() })
}

/// Whether `World::creatures` keeps an entity: Monster, Creature, or any kind with a data-map row (spec 0.3).
pub fn is_tracked_creature(is_monster: bool, is_creature: bool, def: Option<&AnimalDef>) -> bool {
    is_monster || is_creature || def.is_some()
}

/// Woolly from a `shear` product row in the data map, falling back to vanilla sheep when unlisted (spec 0.3).
pub fn is_woolly(kind: &str, def: Option<&AnimalDef>) -> bool {
    match def {
        Some(d) => d.products().iter().any(|p| p.kind == ProductType::Shear),
        None => kind == "minecraft:sheep",
    }
}

/// First concrete food from the data map, falling back to the vanilla breed table for tags or unlisted kinds (spec 0.3).
pub fn breed_food(kind: &str, def: Option<&AnimalDef>) -> Option<String> {
    if let Some(d) = def {
        let foods = d.foods();
        if let Some(item) = foods.iter().find(|f| !f.starts_with('#')) {
            return Some(item.clone());
        }
    }
    crate::core::work::breed_food(kind).map(str::to_owned)
}

/// Whether hunters may take `kind` when wild: data-map `huntable`, falling back to `chores::GAME`.
pub fn is_huntable(kind: &str, def: Option<&AnimalDef>) -> bool {
    match def.and_then(AnimalDef::huntable) {
        Some(b) => b,
        None => crate::core::chores::GAME.contains(&kind),
    }
}

/// Whether `kind` counts as hostile while wild: data-map `hostile`, falling back to `MobCategory::Monster`.
pub fn is_hostile(is_monster: bool, def: Option<&AnimalDef>) -> bool {
    def.and_then(AnimalDef::hostile).unwrap_or(is_monster)
}

/// Whether a random event may tame or madden a wild animal of this kind.
pub fn event_may_turn(is_monster: bool, def: &AnimalDef) -> bool {
    def.tameable() && def.wildness() < 1.0 && !is_hostile(is_monster, Some(def))
}

/// One-line resolved summary for `/foundry animal info`.
pub fn info_summary(kind: &str, def: &AnimalDef) -> String {
    let mut parts = vec![
        format!("kind {kind}"),
        format!("wildness {:.2}", def.wildness()),
        format!("tameable {}", def.tameable()),
        format!("huntable {}", is_huntable(kind, Some(def))),
        format!("hostile {}", is_hostile(false, Some(def))),
        format!("pen {}", def.pen()),
    ];
    if let Some(herd) = def.herd.as_deref() {
        parts.push(format!("herd {herd}"));
    }
    if def.tame_only_when_downed() {
        parts.push("tame_only_when_downed true".to_owned());
    }
    if def.guards() {
        parts.push("guards true".to_owned());
    }
    if let Some(own) = &def.own_taming {
        parts.push(format!("own_taming {}", own.attachment));
    }
    parts.push(format!("foods [{}]", def.foods().join(", ")));
    parts.join(", ")
}
