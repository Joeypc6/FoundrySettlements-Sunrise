//! `core::World` on Sunrise's mod API: block reads, container transfers, cargo and the colonist's
//! player-style actions through a scoped fake player.

use super::seen::Seen;
use super::state::Cargo;
use super::stack_quality;
use crate::core::garments::Quality;
use crate::core::permissions::Action as PermissionAction;
use crate::core::recreation::Weather;
use crate::core::{BlockView, ColonistId, Counts, CraftingRecipe, Creature, Face, Hit, Line, Loose, Pos, LoomLayer, LoomRecipe, Reason, Recipe, RecipeExecution, Slot, StonecutterRecipe, Vec3, World};
use mod_api::*;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Mutex;

fn can_store_part_after_consumed(host: &dyn Host, cargo: &Cargo, consumed: &[(&str, u32)], stack: &ItemStack) -> bool {
    let mut staged = Cargo { stacks: cargo.stacks.clone(), ..Default::default() };
    for &(item, count) in consumed {
        for _ in 0..count {
            if staged.take_one(host, item).is_none() {
                return false;
            }
        }
    }
    staged.inv_free(host, &ItemResource::of(stack)) >= stack.count()
}

/// Drops a body's garments and kept stacks through `drop` (true: it landed); the rest stays. Whether all landed.
fn spill_body(
    apparel: &mut Vec<crate::core::garments::Garment>,
    cargo: &mut HashMap<u128, Cargo>,
    key: u128,
    mut make: impl FnMut(&crate::core::garments::Garment) -> Option<ItemStack>,
    mut drop: impl FnMut(ItemStack) -> bool,
) -> bool {
    apparel.retain(|g| !make(g).is_some_and(&mut drop));
    if let Some(kept) = cargo.get_mut(&key) {
        kept.stacks.retain(|stack| !drop(stack.clone()));
        if kept.stacks.is_empty() {
            cargo.remove(&key);
        }
    }
    apparel.is_empty() && !cargo.contains_key(&key)
}

fn retain_stack(host: &dyn Host, cargo: &mut Cargo, stack: ItemStack, drop: impl FnOnce(&ItemStack) -> bool) {
    let accepted = cargo.inv_add(host, &stack);
    if accepted < stack.count() {
        let mut rest = stack;
        rest.set_count(rest.count() - accepted).expect("nonempty stack");
        if !drop(&rest) {
            cargo.stacks.push(rest);
        }
    }
}

pub(super) fn overflow_identity(host: &dyn Host, stack: &ItemStack) -> Option<Vec<u8>> {
    stack.to_nbt(host).and_then(|nbt| Vec::<u8>::try_from(&Tag::Compound(nbt)).ok())
}

fn projectile_damage(nbt: &mut Compound, profile: Option<&crate::core::weapon_profiles::Profile>, velocity: Vec3) -> Result<(), Reason> {
    let Some(profile) = profile else { return Ok(()) };
    let speed = velocity.into_iter().map(|v| v * v).sum::<f64>().sqrt();
    if !speed.is_finite() || speed <= 0.0 { return Err(Reason::Refused("invalid projectile velocity".into())); }
    // Match the steel longsword's 23 reference damage to the iron sword's 6 HP.
    let damage = profile.damage * (6.0 / 23.0) / speed;
    if !damage.is_finite() { return Err(Reason::Refused("invalid projectile damage".into())); }
    nbt.insert(JavaString::from("damage"), Tag::Double(damage.to_bits()));
    Ok(())
}

fn transfer_overflow(cargo: &mut Cargo, index: usize, insert: impl FnOnce(&ItemResource, u32) -> u32) -> u32 {
    let Some(slot) = Cargo::SLOTS.checked_add(index) else { return 0 };
    let Some(stack) = cargo.stacks.get_mut(slot) else { return 0 };
    let moved = insert(&ItemResource::of(stack), stack.count()).min(stack.count());
    if moved == stack.count() { cargo.stacks.remove(slot); }
    else if moved > 0 { stack.set_count(stack.count() - moved).expect("nonempty stack"); }
    moved
}

fn take_block_tool(host: &dyn Host, cargo: &mut Cargo, item: &str, held: Option<&ItemStack>, withdraw: impl FnOnce() -> bool) -> Option<(ItemStack, bool)> {
    if let Some(stack) = held.filter(|stack| stack.item().id(host) == Some(item)) {
        return withdraw().then(|| (stack.clone(), true));
    }
    cargo.take_one(host, item).map(|stack| (stack, false))
}

fn block_work_preflight(eye: Option<Vec3>, point: Vec3, permitted: bool) -> Result<Vec3, Reason> {
    if !permitted { return Err(Reason::Protected); }
    let eye = eye.ok_or(Reason::Unloaded)?;
    if !(0..3).all(|k| eye[k].is_finite() && point[k].is_finite()) { return Err(Reason::NoPath); }
    if (0..3).map(|k| (point[k] - eye[k]).powi(2)).sum::<f64>() > 4.5 * 4.5 { return Err(Reason::NoPath); }
    Ok(eye)
}

/// Where a block is broken from. Builders work their site from up to `BUILD_RANGE` away: past a player's
/// reach, but within that range, the block is broken from just above it.
fn break_eye(eye: Vec3, pos: Pos) -> Vec3 {
    let point = [pos[0] as f64 + 0.5, pos[1] as f64 + 0.5, pos[2] as f64 + 0.5];
    let far = (0..3).map(|k| (point[k] - eye[k]).powi(2)).sum::<f64>() > 4.5 * 4.5;
    if far && crate::core::camp::within_build_range([eye[0], eye[1] - 1.62, eye[2]], pos) { [point[0], point[1] + 1.5, point[2]] } else { eye }
}

fn find_material_sculpture(host: &dyn Host, cargo: &Cargo, item: &str, material_id: &str) -> Option<ItemResource> {
    if crate::core::sculpture_materials::resolve(material_id)?.id != material_id { return None; }
    cargo.stacks.iter().find_map(|stack| {
        let resource = ItemResource::of(stack);
        (stack.item().id(host) == Some(item)
            && super::sculpture_stack::resource_material(host, &resource).ok().flatten().as_deref() == Some(material_id))
            .then_some(resource)
    })
}

fn take_material_sculpture(host: &dyn Host, cargo: &mut Cargo, item: &str, material_id: &str) -> Option<ItemStack> {
    let resource = find_material_sculpture(host, cargo, item, material_id)?;
    let stack = resource.to_stack(1)?;
    (cargo.inv_take(&resource, 1) == 1).then_some(stack)
}

fn table_recipe_execution(
    id: &str,
    kind: &str,
    pattern: Option<&serde_json::Value>,
    ingredient_count: usize,
    picked: &[String],
) -> Option<CraftingRecipe> {
    if picked.len() != ingredient_count {
        return None;
    }
    let (width, height, slot_ingredients) = match kind {
        "minecraft:crafting_shaped" => {
            let rows = pattern?.as_array()?;
            let width = rows.first()?.as_str()?.chars().count();
            let height = rows.len();
            if width == 0 || width > 3 || height == 0 || height > 3 {
                return None;
            }
            let mut index = 0usize;
            let mut slots = Vec::with_capacity(width * height);
            for row in rows {
                let row = row.as_str()?;
                if row.chars().count() != width {
                    return None;
                }
                for cell in row.chars() {
                    if cell == ' ' {
                        slots.push(None);
                    } else {
                        slots.push(Some(index));
                        index += 1;
                    }
                }
            }
            if index != ingredient_count {
                return None;
            }
            (width as u32, height as u32, slots)
        }
        "minecraft:crafting_shapeless" if ingredient_count <= 9 => {
            let mut slots: Vec<Option<usize>> = (0..ingredient_count).map(Some).collect();
            slots.resize(9, None);
            (3, 3, slots)
        }
        _ => return None,
    };
    Some(CraftingRecipe {
        id: id.to_owned(),
        width,
        height,
        slots: slot_ingredients.iter().map(|slot| slot.as_ref().map(|i| picked[*i].clone())).collect(),
    })
}

/// Says once a session that a machine row lists a slot its block does not have; that row never loads.
fn tell_bad_slots(block: &str, listed: &[u32], size: usize) {
    static TOLD: std::sync::LazyLock<std::sync::Mutex<std::collections::HashSet<(String, u32)>>> =
        std::sync::LazyLock::new(Default::default);
    let mut told = TOLD.lock().unwrap_or_else(|e| e.into_inner());
    for slot in super::item_slots::new_bad_slots(&mut told, block, listed, size) {
        log::warn!("foundry: machine row {block} lists slot {slot}, but the block has {size} slots");
    }
}

fn table_input_slots(host: &dyn Host, execution: &CraftingRecipe) -> Option<Vec<Option<ItemStack>>> {
    execution.slots.iter().map(|item| match item {
        Some(item) => {
            let id = Identifier::parse(item).ok()?;
            Some(Some(ItemStack::new(host.item_key(&id)?, 1)?))
        }
        None => Some(None),
    }).collect()
}

fn table_layout_is_valid(recipe: &Recipe, execution: &CraftingRecipe) -> bool {
    let input_counts: BTreeMap<String, u32> = execution.slots.iter().flatten().fold(BTreeMap::new(), |mut counts, item| {
        *counts.entry(item.clone()).or_default() += 1;
        counts
    });
    execution.width > 0
        && execution.height > 0
        && execution.slots.len() == (execution.width as usize).saturating_mul(execution.height as usize)
        && input_counts.into_iter().collect::<Vec<_>>() == recipe.inputs
}

fn table_match_is_valid(host: &dyn Host, recipe: &Recipe, execution: &CraftingRecipe, found: &RecipeMatch) -> bool {
    table_layout_is_valid(recipe, execution)
        && Identifier::parse(&execution.id).ok().as_ref() == Some(&found.recipe)
        && super::state::logical_item_id(host, &ItemResource::of(&found.output)).as_deref() == Some(recipe.output.as_str())
        && found.output.count() == recipe.count
        && found.remainders.len() == execution.slots.len()
}

fn is_stonecutter_block(block: &BlockView) -> bool {
    block.id().map(crate::core::blueprint::acts_as) == Some("minecraft:stonecutter")
}

fn stonecutter_recipe_execution(id: &str, input: &str) -> StonecutterRecipe {
    StonecutterRecipe { id: id.to_owned(), input: input.to_owned(), station: None }
}

fn stonecutter_input_stack(host: &dyn Host, execution: &StonecutterRecipe) -> Option<ItemStack> {
    let id = Identifier::parse(&execution.input).ok()?;
    ItemStack::new(host.item_key(&id)?, 1)
}

fn stonecutter_layout_is_valid(recipe: &Recipe, execution: &StonecutterRecipe) -> bool {
    !execution.id.is_empty()
        && !execution.input.is_empty()
        && recipe.count > 0
        && recipe.inputs.len() == 1
        && recipe.inputs[0].0 == execution.input
        && recipe.inputs[0].1 == 1
}

fn find_stonecutter_recipe<'a>(recipes: &'a [mod_api::Recipe], execution: &StonecutterRecipe) -> Option<(&'a Ingredient, &'a ItemStack)> {
    recipes.iter().find_map(|recipe| {
        if recipe.id != execution.id {
            return None;
        }
        match &recipe.rule {
            Some(RecipeRule::Stonecutting { input, result }) => Some((input, result)),
            _ => None,
        }
    })
}

fn stonecutter_match_is_valid(host: &dyn Host, recipe: &Recipe, execution: &StonecutterRecipe, result: &ItemStack, found: &RecipeMatch) -> bool {
    let Ok(expected_id) = Identifier::parse(&execution.id) else {
        return false;
    };
    let exact_match_ok = found.recipe != expected_id
        || (found.output.item().id(host) == Some(recipe.output.as_str()) && found.output.count() == recipe.count);
    stonecutter_layout_is_valid(recipe, execution)
        && result.item().id(host) == Some(recipe.output.as_str())
        && result.count() == recipe.count
        && found.remainders.len() == 1
        && exact_match_ok
}

fn apply_stonecutter_outputs(
    host: &dyn Host,
    staged: &mut Cargo,
    recipe: &Recipe,
    execution: &StonecutterRecipe,
    result: &ItemStack,
    found: RecipeMatch,
) -> Result<(), Reason> {
    if !stonecutter_match_is_valid(host, recipe, execution, result, &found) {
        return Err(Reason::Refused("stonecutting recipe changed".into()));
    }
    let expected_id = Identifier::parse(&execution.id).map_err(|_| Reason::Refused("invalid recipe id".into()))?;
    let output = if found.recipe == expected_id { found.output } else { result.clone() };
    for stack in std::iter::once(output).chain(found.remainders.into_iter().flatten()) {
        if staged.inv_add(host, &stack) != stack.count() {
            return Err(Reason::NoStorageSpace);
        }
    }
    Ok(())
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum RecipeExecutionKey<'a> {
    Crafting(&'a str, u32, u32, &'a [Option<String>]),
    Stonecutting(&'a str, &'a str, Option<Pos>),
    Looming(&'a str, &'a str, &'a [LoomLayer], Option<Pos>),
    Brewing(&'a str, bool, Option<Pos>),
    Enchanting(u8, Option<Pos>),
    Smithing(bool, Option<Pos>),
}

fn recipe_execution_key(recipe: &Recipe) -> Option<RecipeExecutionKey<'_>> {
    recipe.execution.as_ref().map(|execution| match execution {
        RecipeExecution::Crafting(c) => RecipeExecutionKey::Crafting(c.id.as_str(), c.width, c.height, c.slots.as_slice()),
        RecipeExecution::Stonecutting(s) => RecipeExecutionKey::Stonecutting(s.id.as_str(), s.input.as_str(), s.station),
        RecipeExecution::Looming(l) => RecipeExecutionKey::Looming(l.pattern.as_str(), l.color.as_str(), &l.more, l.station),
        RecipeExecution::Brewing(b) => RecipeExecutionKey::Brewing(b.potion.as_str(), b.fuel, b.station),
        RecipeExecution::Enchanting(e) => RecipeExecutionKey::Enchanting(e.tier, e.station),
        RecipeExecution::Smithing(s) => RecipeExecutionKey::Smithing(s.upgrade, s.station),
    })
}

enum EquipmentChoice<'a> {
    Item(&'a str),
    Exact(&'a ItemResource, &'a str),
}

fn stage_equipment(host: &dyn Host, cargo: &mut Cargo, choice: Option<EquipmentChoice<'_>>, old: Option<&ItemStack>) -> Result<(Option<ItemStack>, Vec<ItemStack>), Reason> {
    let previous = cargo.stacks.clone();
    let new = match choice {
        Some(EquipmentChoice::Item(item)) => Some(cargo.take_one(host, item).ok_or_else(|| Reason::WaitingFor(item.to_owned()))?),
        Some(EquipmentChoice::Exact(resource, item)) => {
            if cargo.inv_take(resource, 1) != 1 { return Err(Reason::WaitingFor(item.to_owned())); }
            Some(resource.to_stack(1).expect("nonempty stack"))
        }
        None => None,
    };
    if old.is_some_and(|stack| cargo.inv_free(host, &ItemResource::of(stack)) < stack.count()) {
        cargo.stacks = previous;
        return Err(Reason::Refused("inventory full".into()));
    }
    Ok((new, previous))
}

fn replace_cargo_stack(host: &dyn Host, cargo: &mut Cargo, input: &str, output: &str) -> Result<(), Reason> {
    let mut staged = Cargo { stacks: cargo.stacks.clone(), ..Default::default() };
    staged.take_one(host, input).ok_or_else(|| Reason::WaitingFor(input.to_owned()))?;
    let key = Identifier::parse(output).ok().and_then(|id| host.item_key(&id)).ok_or_else(|| Reason::Refused("unknown output".into()))?;
    let stack = ItemStack::new(key, 1).ok_or_else(|| Reason::Refused("unknown output".into()))?;
    if staged.inv_add(host, &stack) != 1 {
        return Err(Reason::NoStorageSpace);
    }
    cargo.stacks = staged.stacks;
    Ok(())
}

fn replace_cargo_garment_quality(host: &dyn Host, cargo: &mut Cargo, item: &str, quality: Quality) -> Result<(), Reason> {
    let name = ComponentId::new("minecraft:custom_name").expect("valid component id");
    let quality_id = ComponentId::new(crate::core::quality_stack::COMPONENT).expect("valid component id");
    let mut staged = Cargo { stacks: cargo.stacks.clone(), ..Default::default() };
    let index = staged.stacks.iter().take(Cargo::SLOTS).position(|stack| {
        let resource = ItemResource::of(stack);
        stack.item().id(host) == Some(item) && resource.component(&name).is_none() && resource.component(&quality_id).is_none()
    }).ok_or_else(|| Reason::WaitingFor(item.to_owned()))?;
    let resource = ItemResource::of(&staged.stacks[index]);
    let original = resource.to_stack(1).ok_or_else(|| Reason::Refused("invalid garment".into()))?;
    let replacement = stack_quality::with_quality(host, original, quality);
    if stack_quality::resource_quality(&ItemResource::of(&replacement)) != quality {
        return Err(Reason::Refused("cannot set garment quality".into()));
    }
    let remaining = staged.stacks[index].count() - 1;
    if remaining == 0 { staged.stacks.remove(index); }
    else { staged.stacks[index].set_count(remaining).expect("nonempty stack"); }
    if staged.inv_add(host, &replacement) != 1 { return Err(Reason::NoStorageSpace); }
    cargo.stacks = staged.stacks;
    Ok(())
}

#[cfg(test)]
mod replacement_tests {
    use super::*;
    use mod_api::prelude::ItemsHost;
    use mod_api::testing::FakeHost;

    #[test]
    fn a_spill_keeps_exactly_what_did_not_land() {
        use crate::core::garments::{Garment, GarmentKind, Material, Quality};
        let mut host = FakeHost::new();
        let id = Identifier::parse("minecraft:stone").unwrap();
        host.registries.resolve_items(vec![id.clone()]).unwrap();
        let key = host.item_key(&id).unwrap();
        // The count tells the stacks apart.
        let stack = |n: u32| {
            let mut s = ItemStack::of(key);
            s.set_count(n).unwrap();
            s
        };
        let garment = |id: u32| Garment::new(id, GarmentKind::Shirt, Material::Cloth, Quality::Normal);
        let mut apparel = vec![garment(1), garment(2), garment(3)];
        let mut cargo = HashMap::from([(7, Cargo { stacks: vec![stack(1), stack(10), stack(3)], ..Default::default() })]);
        let mut landed = Vec::new();
        // Garment 2 cannot be made; the spawn of garment 3 and of the ten-stack fails or a mod refuses it.
        let make = |g: &Garment| (g.id != 2).then(|| stack(20 + g.id));
        assert!(!spill_body(&mut apparel, &mut cargo, 7, make, |s| {
            let ok = s.count() != 23 && s.count() != 10;
            if ok {
                landed.push(s.count());
            }
            ok
        }));
        assert_eq!(apparel.iter().map(|g| g.id).collect::<Vec<_>>(), [2, 3]);
        assert_eq!(cargo[&7].stacks.iter().map(ItemStack::count).collect::<Vec<_>>(), [10]);
        assert!(!spill_body(&mut apparel, &mut cargo, 7, make, |s| {
            landed.push(s.count());
            true
        }));
        assert_eq!((apparel.len(), cargo.contains_key(&7)), (1, false), "only the garment that cannot be made is left");
        assert!(spill_body(&mut apparel, &mut cargo, 7, |g| Some(stack(20 + g.id)), |s| {
            landed.push(s.count());
            true
        }));
        landed.sort_unstable();
        assert_eq!(landed, [1, 3, 10, 21, 22, 23], "every stack landed once");
    }

    #[test]
    fn undelivered_things_survive_a_reload_with_their_cargo() {
        use crate::core::corpses::PendingDrop;
        use crate::core::garments::{Garment, GarmentKind, Material, Quality};
        use crate::engine::state::{CODEC, QUEUE_TEST_LOCK, State, load_from, save_to};
        let _guard = QUEUE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let save_key = mod_api::testing::install_attachment_fixture("foundry_settlements",
            AttachmentDescriptor::new("foundry_settlements:camps", Compound::new).serialize(CODEC));
        let mut host = FakeHost::new();
        let id = Identifier::parse("minecraft:stone").unwrap();
        host.registries.resolve_items(vec![id.clone()]).unwrap();
        let stone = ItemResource::of(&ItemStack::of(host.item_key(&id).unwrap()));
        let (mut camp, ..) = crate::core::ui::paper_tests::camp();
        // One body whose drop failed, and one destroyed just before the save.
        let shirt = Garment::new(1, GarmentKind::Shirt, Material::Cloth, Quality::Normal);
        camp.pending_drops.push(PendingDrop { key: 7, at: [1, 64, 1], apparel: vec![shirt], gear: Vec::new(), next_try: 0 });
        camp.raider_died("Ada", None, [0, 64, 0], 0);
        let mut body = camp.corpses.pop().unwrap();
        body.gear_key = 8;
        camp.rt.removals.push(body);
        let mut state = State::default();
        state.loaded = true;
        state.camps.push(camp);
        for (key, n) in [(7, 4), (8, 9)] {
            state.cargo.insert(key, Cargo { stacks: vec![stone.to_stack(n).unwrap()], ..Default::default() });
        }
        assert!(save_to(&save_key, &mut host, &mut state));
        let mut back = State::default();
        load_from(&save_key, &mut host, &mut back);
        assert_eq!(back.camps[0].pending_drops.iter().map(|d| (d.key, d.apparel.len())).collect::<Vec<_>>(), [(7, 1), (8, 0)]);
        assert_eq!([back.cargo[&7].stacks[0].count(), back.cargo[&8].stacks[0].count()], [4, 9]);
    }

    #[test]
    fn profiled_bow_projectile_damage_uses_reference_calibration() {
        let mut profiles = crate::core::weapon_profiles::Registry::default();
        for (name, row, damage) in [
            ("short_bow", include_str!("../../data/foundry_settlements/foundry_weapons/short_bow.json"), 11.0),
            ("recurve_bow", include_str!("../../data/foundry_settlements/foundry_weapons/recurve_bow.json"), 14.0),
            ("greatbow", include_str!("../../data/foundry_settlements/foundry_weapons/greatbow.json"), 17.0),
        ] {
            let id = format!("foundry_settlements:{name}");
            profiles.insert_json(&id, row, |_| true).unwrap();
            let mut nbt = Compound::new();
            projectile_damage(&mut nbt, profiles.get(&id), [2.5, 0.0, 0.0]).unwrap();
            let Some(Tag::Double(bits)) = nbt.get(&JavaString::from("damage")) else { panic!("missing double damage") };
            assert!((f64::from_bits(*bits) * 2.5 - damage * 6.0 / 23.0).abs() < 1e-12);
        }
        let mut nbt = Compound::new();
        projectile_damage(&mut nbt, None, [2.5, 0.0, 0.0]).unwrap();
        assert!(nbt.get(&JavaString::from("damage")).is_none());
        assert!(projectile_damage(&mut nbt, profiles.get("foundry_settlements:short_bow"), [0.0; 3]).is_err());
    }

    #[test]
    fn table_layouts_keep_shaped_cells_and_place_shapeless_ingredients() {
        let picked = vec!["minecraft:stone".into(), "minecraft:stick".into(), "minecraft:oak_log".into()];
        let pattern = serde_json::json!(["AB ", " C "]);
        let shaped = table_recipe_execution("test:shaped", "minecraft:crafting_shaped", Some(&pattern), 3, &picked).unwrap();
        assert_eq!((shaped.width, shaped.height), (3, 2));
        assert_eq!(shaped.slots, vec![Some(picked[0].clone()), Some(picked[1].clone()), None, None, Some(picked[2].clone()), None]);

        let shapeless = table_recipe_execution("test:shapeless", "minecraft:crafting_shapeless", None, 3, &picked).unwrap();
        assert_eq!((shapeless.width, shapeless.height), (3, 3));
        assert_eq!(&shapeless.slots[..3], &[Some(picked[0].clone()), Some(picked[1].clone()), Some(picked[2].clone())]);
        assert!(shapeless.slots[3..].iter().all(Option::is_none));
        let malformed = serde_json::json!(["AB", "C"]);
        assert!(table_recipe_execution("test:shaped", "minecraft:crafting_shaped", Some(&malformed), 3, &picked).is_none());
    }

    #[test]
    fn a_chest_of_a_planks_tag_has_a_layout_for_every_wood() {
        let planks: Vec<String> = ["acacia", "bamboo", "birch", "cherry", "crimson", "dark_oak", "jungle", "mangrove", "oak", "pale_oak", "spruce", "warped"].map(|w| format!("minecraft:{w}_planks")).to_vec();
        let pattern = serde_json::json!(["###", "# #", "###"]);
        let layouts: Vec<_> = crate::core::craft_permission::variants(&vec![planks.clone(); 8]).iter()
            .map(|picked| table_recipe_execution("minecraft:chest", "minecraft:crafting_shaped", Some(&pattern), 8, picked).unwrap())
            .collect();
        assert_eq!(layouts.len(), 12);
        for (layout, wood) in layouts.iter().zip(&planks) {
            let recipe = Recipe { inputs: vec![(wood.clone(), 8)], output: "minecraft:chest".into(), count: 1, execution: None };
            assert!(table_layout_is_valid(&recipe, layout) && layout.slots[4].is_none());
        }
    }

    #[test]
    fn table_match_validation_accepts_sparse_remainders_and_rejects_ambiguous_results() {
        let mut host = FakeHost::new();
        let output_id = Identifier::parse("minecraft:diamond").unwrap();
        let remainder_id = Identifier::parse("minecraft:bucket").unwrap();
        let wrong_output_id = Identifier::parse("minecraft:gold_ingot").unwrap();
        host.registries.resolve_items(vec![output_id.clone(), remainder_id.clone(), wrong_output_id.clone()]).unwrap();
        let execution = CraftingRecipe {
            id: "test:bucket_recipe".into(),
            width: 3,
            height: 1,
            slots: vec![Some("minecraft:stone".into()), None, Some("minecraft:stick".into())],
        };
        let recipe = Recipe {
            inputs: vec![("minecraft:stick".into(), 1), ("minecraft:stone".into(), 1)],
            output: "minecraft:diamond".into(),
            count: 2,
            execution: Some(RecipeExecution::Crafting(execution.clone())),
        };
        let found = RecipeMatch::new(
            Identifier::parse("test:bucket_recipe").unwrap(),
            ItemStack::new(host.item_key(&output_id).unwrap(), 2).unwrap(),
            vec![Some(ItemStack::of(host.item_key(&remainder_id).unwrap())), None, None],
            0.0,
            0,
        );
        assert!(table_match_is_valid(&host, &recipe, &execution, &found));

        let mut other_recipe = found.clone();
        other_recipe.recipe = Identifier::parse("test:other_recipe").unwrap();
        assert!(!table_match_is_valid(&host, &recipe, &execution, &other_recipe));
        let mut other_output = found.clone();
        other_output.output = ItemStack::of(host.item_key(&wrong_output_id).unwrap());
        assert!(!table_match_is_valid(&host, &recipe, &execution, &other_output));
        let mut wrong_count = found.clone();
        wrong_count.output = ItemStack::new(host.item_key(&output_id).unwrap(), 1).unwrap();
        assert!(!table_match_is_valid(&host, &recipe, &execution, &wrong_count));
        let mut short_remainders = found;
        short_remainders.remainders.pop();
        assert!(!table_match_is_valid(&host, &recipe, &execution, &short_remainders));

        let mut wrong_layout = execution;
        wrong_layout.slots.pop();
        assert!(!table_layout_is_valid(&recipe, &wrong_layout));
    }

    #[test]
    fn a_table_recipe_matches_a_profiled_bow_by_its_counted_id() {
        let mut host = FakeHost::new();
        let id = Identifier::parse("minecraft:bow").unwrap();
        host.registries.resolve_items(vec![id.clone()]).unwrap();
        let data = Tag::Compound(Compound::from([(JavaString::from("foundry_settlements"), Tag::Compound(Compound::from([
            (JavaString::from("weapon_profile"), Tag::String("foundry_settlements:short_bow".into())),
        ])))]));
        let bow = ItemResource::of(&ItemStack::of(host.item_key(&id).unwrap()))
            .with_component(&host, &ComponentId::new("minecraft:custom_data").unwrap(), data)
            .unwrap()
            .to_stack(1)
            .unwrap();
        let execution = CraftingRecipe { id: "foundry_settlements:short_bow".into(), width: 1, height: 1, slots: vec![Some("minecraft:string".into())] };
        let recipe = Recipe { inputs: vec![("minecraft:string".into(), 1)], output: "foundry_settlements:short_bow".into(), count: 1, execution: None };
        let found = RecipeMatch::new(Identifier::parse("foundry_settlements:short_bow").unwrap(), bow, vec![None], 0.0, 0);
        assert!(table_match_is_valid(&host, &recipe, &execution, &found));
        let plain = Recipe { output: "minecraft:bow".into(), ..recipe };
        assert!(!table_match_is_valid(&host, &plain, &execution, &found));
    }

    #[test]
    fn stonecutter_transaction_preserves_metadata_remainders_and_rolls_back() {
        let mut host = FakeHost::new();
        let input_id = Identifier::parse("minecraft:stone").unwrap();
        let output_id = Identifier::parse("minecraft:stone_bricks").unwrap();
        let remainder_id = Identifier::parse("minecraft:bucket").unwrap();
        host.registries.resolve_items(vec![input_id.clone(), output_id.clone(), remainder_id.clone()]).unwrap();
        assert!(is_stonecutter_block(&BlockView::Block { id: "minecraft:stonecutter".into(), mature: false }));
        assert!(!is_stonecutter_block(&BlockView::Block { id: "minecraft:crafting_table".into(), mature: false }));
        assert!(!is_stonecutter_block(&BlockView::Air));

        let execution = StonecutterRecipe { id: "test:stone_bricks".into(), input: "minecraft:stone".into(), station: Some([4, 64, 4]) };
        let recipe = Recipe {
            inputs: vec![("minecraft:stone".into(), 1)],
            output: "minecraft:stone_bricks".into(),
            count: 2,
            execution: Some(RecipeExecution::Stonecutting(execution.clone())),
        };
        let named_output = ItemResource::of(&ItemStack::of(host.item_key(&output_id).unwrap()))
            .with_component(&host, &ComponentId::new("minecraft:custom_name").unwrap(), Tag::String("cut".into()))
            .unwrap()
            .to_stack(2)
            .unwrap();
        let remainder = ItemStack::of(host.item_key(&remainder_id).unwrap());
        let other_match = RecipeMatch::new(
            Identifier::parse("test:other_stone_recipe").unwrap(),
            ItemStack::of(host.item_key(&input_id).unwrap()),
            vec![Some(remainder.clone())],
            0.0,
            0,
        );
        assert!(stonecutter_match_is_valid(&host, &recipe, &execution, &named_output, &other_match));

        let mut cargo = Cargo { stacks: vec![ItemStack::of(host.item_key(&input_id).unwrap())], ..Default::default() };
        let mut staged = Cargo { stacks: cargo.stacks.clone(), ..Default::default() };
        let _taken = staged.take_one(&host, "minecraft:stone").unwrap();
        apply_stonecutter_outputs(&host, &mut staged, &recipe, &execution, &named_output, other_match.clone()).unwrap();
        cargo.stacks = staged.stacks;
        assert_eq!(cargo.inv_count(&ItemResource::of(&named_output)), 2);
        assert_eq!(cargo.inv_count(&ItemResource::of(&remainder)), 1);

        let mut full = Cargo { stacks: vec![ItemStack::of(host.item_key(&input_id).unwrap()); 27], ..Default::default() };
        let mut staged_full = Cargo { stacks: full.stacks.clone(), ..Default::default() };
        let _taken = staged_full.take_one(&host, "minecraft:stone").unwrap();
        let err = apply_stonecutter_outputs(&host, &mut staged_full, &recipe, &execution, &named_output, other_match);
        assert!(matches!(err, Err(Reason::NoStorageSpace)));
        assert_eq!(full.stacks.len(), 27, "original cargo stays untouched on rollback");
    }

    #[test]
    fn material_sculpture_selection_preserves_exact_components() {
        let mut host = FakeHost::new();
        let id = Identifier::parse("foundry_settlements:sculpture_small").unwrap();
        host.registries.resolve_items(vec![id.clone()]).unwrap();
        let plain = ItemResource::of(&ItemStack::of(host.item_key(&id).unwrap()));
        let granite = super::super::sculpture_stack::with_material(&host, &plain, "granite").unwrap();
        let diorite = super::super::sculpture_stack::with_material(&host, &plain, "diorite").unwrap();
        let named = granite.with_component(&host, &ComponentId::new("minecraft:custom_name").unwrap(), Tag::String("keepsake".into())).unwrap();
        let mut cargo = Cargo { stacks: vec![plain.to_stack(1).unwrap(), diorite.to_stack(1).unwrap(), named.to_stack(2).unwrap()], ..Default::default() };
        assert!(take_material_sculpture(&host, &mut cargo, id.as_str(), "stone").is_none());
        assert!(take_material_sculpture(&host, &mut cargo, id.as_str(), "wood").is_none());
        let stack = take_material_sculpture(&host, &mut cargo, id.as_str(), "granite").unwrap();
        assert!(named.matches(&stack));
        assert_eq!(cargo.inv_count(&named), 1);
        assert_eq!(cargo.inv_count(&plain), 1);
        assert_eq!(cargo.inv_count(&diorite), 1);
        retain_stack(&host, &mut cargo, stack, |_| false);
        assert_eq!(cargo.inv_count(&named), 2);
    }

    #[test]
    fn block_work_preflight_rejects_denied_missing_and_distant_eyes() {
        let point = [0.0, 0.0, 0.0];
        assert!(matches!(block_work_preflight(Some(point), point, false), Err(Reason::Protected)));
        assert!(matches!(block_work_preflight(None, point, true), Err(Reason::Unloaded)));
        assert!(matches!(block_work_preflight(Some([4.51, 0.0, 0.0]), point, true), Err(Reason::NoPath)));
        assert!(matches!(block_work_preflight(Some([f64::NAN, 0.0, 0.0]), point, true), Err(Reason::NoPath)));
        assert!(block_work_preflight(Some([4.5, 0.0, 0.0]), point, true).is_ok());
    }

    #[test]
    fn blocks_the_planner_calls_in_range_can_be_broken() {
        let feet = [0.5, 64.0, 0.5];
        let eye = [0.5, 65.62, 0.5];
        for pos in [[7, 66, 0], [0, 72, 3], [5, 60, 5]] {
            assert!(crate::core::camp::within_build_range(feet, pos));
            let point = [pos[0] as f64 + 0.5, pos[1] as f64 + 0.5, pos[2] as f64 + 0.5];
            assert!(block_work_preflight(Some(break_eye(eye, pos)), point, true).is_ok(), "{pos:?}");
            assert!(matches!(block_work_preflight(Some(break_eye(eye, pos)), point, false), Err(Reason::Protected)));
        }
        assert_eq!(break_eye(eye, [2, 65, 0]), eye, "near blocks are broken from the eyes");
        assert_eq!(break_eye(eye, [9, 65, 0]), eye, "out of range stays out of reach");
    }

    #[test]
    fn block_tool_prefers_the_exact_held_stack_and_refuses_failed_withdrawal() {
        let mut host = FakeHost::new();
        let id = Identifier::parse("minecraft:iron_pickaxe").unwrap();
        host.registries.resolve_items(vec![id.clone()]).unwrap();
        let plain = ItemResource::of(&ItemStack::of(host.item_key(&id).unwrap()));
        let named = plain.with_component(&host, &ComponentId::new("minecraft:custom_name").unwrap(), Tag::String("held".into())).unwrap();
        let held = named.to_stack(1).unwrap();
        let mut cargo = Cargo { stacks: vec![plain.to_stack(1).unwrap()], ..Default::default() };
        assert!(take_block_tool(&host, &mut cargo, "minecraft:iron_pickaxe", Some(&held), || false).is_none());
        assert_eq!(cargo.inv_count(&plain), 1);
        let (chosen, from_hand) = take_block_tool(&host, &mut cargo, "minecraft:iron_pickaxe", Some(&held), || true).unwrap();
        assert!(from_hand);
        assert!(named.matches(&chosen));
        assert_eq!(cargo.inv_count(&plain), 1);
        let (chosen, from_hand) = take_block_tool(&host, &mut cargo, "minecraft:iron_pickaxe", None, || panic!("no held tool")).unwrap();
        assert!(!from_hand);
        assert!(plain.matches(&chosen));
    }

    #[test]
    fn profiled_bows_keep_logical_and_exact_identity_in_cargo_and_equipment() {
        let mut host = FakeHost::new();
        let id = Identifier::parse("minecraft:bow").unwrap();
        host.registries.resolve_items(vec![id.clone()]).unwrap();
        let plain = ItemResource::of(&ItemStack::of(host.item_key(&id).unwrap()));
        let variant = |profile: &str| {
            let data = Tag::Compound(Compound::from([
                (JavaString::from("foundry_settlements"), Tag::Compound(Compound::from([
                    (JavaString::from("weapon_profile"), Tag::String(profile.into())),
                    (JavaString::from("other"), Tag::Int(17)),
                ]))),
            ]));
            plain.with_component(&host, &ComponentId::new("minecraft:custom_data").unwrap(), data).unwrap()
        };
        let short = variant("foundry_settlements:short_bow");
        let long = variant("foundry_settlements:long_bow");
        let mut cargo = Cargo { stacks: vec![short.to_stack(1).unwrap(), plain.to_stack(1).unwrap(), long.to_stack(1).unwrap()], ..Default::default() };
        let counts = cargo.counts(&host);
        assert_eq!(counts.get("minecraft:bow"), Some(&1));
        assert_eq!(counts.get("foundry_settlements:short_bow"), Some(&1));
        assert_eq!(counts.get("foundry_settlements:long_bow"), Some(&1));
        let (chosen, _) = stage_equipment(&host, &mut cargo, Some(EquipmentChoice::Item("minecraft:bow")), None).unwrap();
        assert!(plain.matches(chosen.as_ref().unwrap()));
        assert!(cargo.take_one(&host, "minecraft:bow").is_none());
        let (chosen, _) = stage_equipment(&host, &mut cargo, Some(EquipmentChoice::Item("foundry_settlements:long_bow")), None).unwrap();
        assert!(long.matches(chosen.as_ref().unwrap()));
        let (chosen, _) = stage_equipment(&host, &mut cargo, Some(EquipmentChoice::Exact(&short, "foundry_settlements:short_bow")), None).unwrap();
        assert!(short.matches(chosen.as_ref().unwrap()));
        assert!(cargo.stacks.is_empty());
    }

    #[test]
    fn exact_equipment_selection_keeps_other_components_and_refuses_without_space() {
        let mut host = FakeHost::new();
        let id = Identifier::parse("minecraft:bow").unwrap();
        let filler_id = Identifier::parse("minecraft:stone").unwrap();
        host.registries.resolve_items(vec![id.clone(), filler_id.clone()]).unwrap();
        let bow = ItemResource::of(&ItemStack::of(host.item_key(&id).unwrap()));
        let named = bow.with_component(&host, &ComponentId::new("minecraft:custom_name").unwrap(), Tag::String("keepsake".into())).unwrap();
        let filler = ItemResource::of(&ItemStack::of(host.item_key(&filler_id).unwrap()));
        let mut cargo = Cargo { stacks: vec![bow.to_stack(1).unwrap(), named.to_stack(2).unwrap()], ..Default::default() };
        let (chosen, _) = stage_equipment(&host, &mut cargo, Some(EquipmentChoice::Exact(&named, "minecraft:bow")), None).unwrap();
        assert!(named.matches(chosen.as_ref().unwrap()));
        assert_eq!(cargo.inv_count(&bow), 1);
        assert_eq!(cargo.inv_count(&named), 1);
        cargo.stacks = vec![named.to_stack(2).unwrap()];
        assert_eq!(cargo.inv_add(&host, &filler.to_stack(896).unwrap()), 896);
        assert!(matches!(stage_equipment(&host, &mut cargo, Some(EquipmentChoice::Exact(&named, "minecraft:bow")), Some(&bow.to_stack(1).unwrap())), Err(Reason::Refused(_))));
        assert_eq!(cargo.inv_count(&named), 2);
        assert_eq!(cargo.inv_count(&filler), 896);
        assert!(matches!(stage_equipment(&host, &mut cargo, Some(EquipmentChoice::Exact(&bow, "minecraft:bow")), None), Err(Reason::WaitingFor(_))));
    }

    #[test]
    fn produced_remainder_drops_or_survives_refusal_with_components() {
        let mut host = FakeHost::new();
        let id = Identifier::parse("minecraft:stone").unwrap();
        host.registries.resolve_items(vec![id.clone()]).unwrap();
        let plain = ItemResource::of(&ItemStack::of(host.item_key(&id).unwrap()));
        let resource = plain.with_component(&host, &ComponentId::new("minecraft:custom_name").unwrap(), Tag::String("keepsake".into())).unwrap();
        let stack = resource.to_stack(3).unwrap();
        let mut cargo = Cargo::default();
        assert_eq!(cargo.inv_add(&host, &resource.to_stack(959).unwrap()), 959);
        let mut dropped = None;
        retain_stack(&host, &mut cargo, stack.clone(), |rest| { dropped = Some(rest.clone()); true });
        assert_eq!(cargo.inv_count(&resource), 960);
        assert_eq!(dropped.as_ref().unwrap().count(), 2);
        assert!(resource.matches(dropped.as_ref().unwrap()));
        retain_stack(&host, &mut cargo, stack, |_| false);
        assert_eq!(cargo.inv_overflow().len(), 1);
        assert_eq!(cargo.inv_overflow()[0].count(), 3);
        assert!(resource.matches(&cargo.inv_overflow()[0]));
        assert!(cargo.stacks.iter().take(Cargo::SLOTS).all(|s| s.count() <= 64));
    }

    #[test]
    fn overflow_transfer_preserves_components_and_remainders() {
        let mut host = FakeHost::new();
        let id = Identifier::parse("minecraft:stone").unwrap();
        host.registries.resolve_items(vec![id.clone()]).unwrap();
        let plain = ItemResource::of(&ItemStack::of(host.item_key(&id).unwrap()));
        let named = plain.with_component(&host, &ComponentId::new("minecraft:custom_name").unwrap(), Tag::String("keepsake".into())).unwrap();
        let mut cargo = Cargo::default();
        assert_eq!(cargo.inv_add(&host, &plain.to_stack(960).unwrap()), 960);
        cargo.stacks.push(named.to_stack(3).unwrap());
        assert_eq!(transfer_overflow(&mut cargo, 0, |resource, count| { assert!(named.matches(&resource.to_stack(count).unwrap())); 0 }), 0);
        assert_eq!(cargo.inv_overflow()[0].count(), 3);
        assert_eq!(transfer_overflow(&mut cargo, 0, |resource, _| { assert!(named.matches(&resource.to_stack(1).unwrap())); 2 }), 2);
        assert_eq!(cargo.inv_overflow()[0].count(), 1);
        assert_eq!(cargo.inv_count(&plain), 960);
        assert_eq!(transfer_overflow(&mut cargo, 0, |_, count| count), 1);
        assert!(cargo.inv_overflow().is_empty());
        assert_eq!(cargo.inv_count(&plain), 960);
    }

    #[test]
    fn stale_selection_does_not_match_a_shifted_stack_with_other_components() {
        let mut host = FakeHost::new();
        let id = Identifier::parse("minecraft:stone").unwrap();
        host.registries.resolve_items(vec![id.clone()]).unwrap();
        let plain = ItemResource::of(&ItemStack::of(host.item_key(&id).unwrap()));
        let named = plain.with_component(&host, &ComponentId::new("minecraft:custom_name").unwrap(), Tag::String("keepsake".into())).unwrap();
        let mut cargo = Cargo::default();
        assert_eq!(cargo.inv_add(&host, &plain.to_stack(960).unwrap()), 960);
        cargo.stacks.push(plain.to_stack(3).unwrap());
        cargo.stacks.push(named.to_stack(3).unwrap());
        assert_eq!(transfer_overflow(&mut cargo, 1, |resource, _| { assert!(named.matches(&resource.to_stack(1).unwrap())); 1 }), 1);
        assert_eq!(cargo.inv_overflow()[0].count(), 3);
        assert_eq!(cargo.inv_overflow()[1].count(), 2);
        let selected = overflow_identity(&host, &cargo.inv_overflow()[0]).unwrap();
        cargo.stacks.remove(Cargo::SLOTS);
        cargo.stacks[Cargo::SLOTS].set_count(3).unwrap();
        assert_ne!(overflow_identity(&host, &cargo.inv_overflow()[0]).as_deref(), Some(selected.as_slice()));
        assert!(named.matches(&cargo.inv_overflow()[0]));
    }

    #[test]
    fn garment_quality_replaces_one_plain_stack_and_preserves_components() {
        let mut host = FakeHost::new();
        let id = Identifier::parse("minecraft:stone").unwrap();
        host.registries.resolve_items(vec![id.clone()]).unwrap();
        let plain = ItemResource::of(&ItemStack::of(host.item_key(&id).unwrap()));
        let extra_id = ComponentId::new("minecraft:custom_data").unwrap();
        let extra = plain.with_component(&host, &extra_id, Tag::Int(7)).unwrap();
        let named = plain.with_component(&host, &ComponentId::new("minecraft:custom_name").unwrap(), Tag::String("keepsake".into())).unwrap();
        let marked = ItemResource::of(&stack_quality::with_quality(&host, plain.to_stack(1).unwrap(), Quality::Poor));
        let mut cargo = Cargo { stacks: vec![named.to_stack(2).unwrap(), marked.to_stack(2).unwrap(), extra.to_stack(2).unwrap()], hand: Some(named.to_stack(1).unwrap()), last_swing: 42, ..Default::default() };
        assert!(replace_cargo_garment_quality(&host, &mut cargo, "minecraft:stone", Quality::Good).is_ok());
        let upgraded = ItemResource::of(&stack_quality::with_quality(&host, extra.to_stack(1).unwrap(), Quality::Good));
        assert_eq!(cargo.inv_count(&named), 2);
        assert_eq!(cargo.inv_count(&marked), 2);
        assert_eq!(cargo.inv_count(&extra), 1);
        assert_eq!(cargo.inv_count(&upgraded), 1);
        assert!(named.matches(cargo.hand.as_ref().unwrap()));
        assert_eq!(cargo.last_swing, 42);
    }

    #[test]
    fn garment_quality_refusal_preserves_full_cargo_and_overflow() {
        let mut host = FakeHost::new();
        let id = Identifier::parse("minecraft:stone").unwrap();
        host.registries.resolve_items(vec![id.clone()]).unwrap();
        let plain = ItemResource::of(&ItemStack::of(host.item_key(&id).unwrap()));
        let named = plain.with_component(&host, &ComponentId::new("minecraft:custom_name").unwrap(), Tag::String("keepsake".into())).unwrap();
        let mut cargo = Cargo { hand: Some(named.to_stack(1).unwrap()), last_swing: 17, ..Default::default() };
        assert_eq!(cargo.inv_add(&host, &plain.to_stack(960).unwrap()), 960);
        cargo.stacks.push(named.to_stack(3).unwrap());
        assert!(matches!(replace_cargo_garment_quality(&host, &mut cargo, "minecraft:stone", Quality::Good), Err(Reason::NoStorageSpace)));
        assert_eq!(cargo.inv_count(&plain), 960);
        assert_eq!(cargo.inv_overflow().len(), 1);
        assert_eq!(cargo.inv_count(&named), 3);
        assert!(named.matches(cargo.hand.as_ref().unwrap()));
        assert_eq!(cargo.last_swing, 17);
        cargo.stacks = vec![named.to_stack(3).unwrap()];
        assert!(matches!(replace_cargo_garment_quality(&host, &mut cargo, "minecraft:stone", Quality::Good), Err(Reason::WaitingFor(_))));
        assert_eq!(cargo.inv_count(&named), 3);
    }

    #[test]
    fn replacement_respects_capacity_and_reuses_a_freed_slot() {
        let mut host = FakeHost::new();
        let stone_id = Identifier::parse("minecraft:stone").unwrap();
        let sword_id = Identifier::parse("minecraft:diamond_sword").unwrap();
        host.registries.resolve_items(vec![stone_id.clone(), sword_id.clone()]).unwrap();
        host.registries.item_component("minecraft:diamond_sword", "minecraft:max_stack_size", Tag::Int(1));
        let stone = ItemResource::of(&ItemStack::of(host.item_key(&stone_id).unwrap()));
        let sword = ItemResource::of(&ItemStack::of(host.item_key(&sword_id).unwrap()));
        let mut cargo = Cargo { hand: Some(sword.to_stack(1).unwrap()), last_swing: 42, ..Default::default() };
        assert_eq!(cargo.inv_add(&host, &stone.to_stack(960).unwrap()), 960);
        assert!(matches!(replace_cargo_stack(&host, &mut cargo, "minecraft:stone", "minecraft:diamond_sword"), Err(Reason::NoStorageSpace)));
        assert_eq!(cargo.inv_count(&stone), 960);
        assert_eq!(cargo.inv_count(&sword), 0);
        assert_eq!(cargo.inv_take(&stone, 63), 63);
        assert!(replace_cargo_stack(&host, &mut cargo, "minecraft:stone", "minecraft:diamond_sword").is_ok());
        assert_eq!(cargo.inv_count(&stone), 896);
        assert_eq!(cargo.inv_count(&sword), 1);
        assert_eq!(cargo.stacks.len(), Cargo::SLOTS);
        assert!(sword.matches(cargo.hand.as_ref().unwrap()));
        assert_eq!(cargo.last_swing, 42);
        assert!(matches!(replace_cargo_stack(&host, &mut cargo, "minecraft:missing", "minecraft:stone"), Err(Reason::WaitingFor(_))));
        assert_eq!(cargo.inv_count(&stone), 896);
        assert_eq!(cargo.inv_count(&sword), 1);
    }

    #[test]
    fn surgery_part_preflight_accounts_for_consumed_inputs() {
        let mut host = FakeHost::new();
        let stone_id = Identifier::parse("minecraft:stone").unwrap();
        let med_id = Identifier::parse("minecraft:glistering_melon_slice").unwrap();
        let sword_id = Identifier::parse("minecraft:diamond_sword").unwrap();
        host.registries.resolve_items(vec![stone_id.clone(), med_id.clone(), sword_id.clone()]).unwrap();
        host.registries.item_component("minecraft:diamond_sword", "minecraft:max_stack_size", Tag::Int(1));
        let stone = ItemResource::of(&ItemStack::of(host.item_key(&stone_id).unwrap()));
        let med = ItemResource::of(&ItemStack::of(host.item_key(&med_id).unwrap()));
        let out = ItemStack::of(host.item_key(&sword_id).unwrap());
        let mut cargo = Cargo::default();
        assert_eq!(cargo.inv_add(&host, &stone.to_stack(14 * 64).unwrap()), 14 * 64);
        assert_eq!(cargo.inv_add(&host, &med.to_stack(2).unwrap()), 2);
        assert!(!can_store_part_after_consumed(&host, &cargo, &[("minecraft:glistering_melon_slice", 1)], &out));
        assert!(can_store_part_after_consumed(&host, &cargo, &[("minecraft:glistering_melon_slice", 2)], &out));
        assert!(!can_store_part_after_consumed(&host, &cargo, &[("minecraft:glistering_melon_slice", 3)], &out));
    }
}

/// One camp's view of its level for one tick.
pub struct SunriseWorld<'h, 'c> {
    pub traversal: HashMap<ColonistId, crate::core::pathing::Traversal>,
    pub host: RefCell<&'h mut dyn ServerHost>,
    pub level: LevelRef,
    /// The camp's colonist entities resolved this tick.
    pub entities: HashMap<ColonistId, EntityRef>,
    pub cargo: &'c mut HashMap<u128, Cargo>,
    /// Creature handles to entity UUIDs (kept across ticks).
    pub known: RefCell<&'c mut HashMap<u64, u128>>,
    pub uuids: HashMap<ColonistId, u128>,
    /// The camp's fake player (its crew's hands).
    pub hands: Option<PlayerRef>,
    pub time: u64,
    pub night: bool,
    pub power: Option<(&'c mut crate::core::power::PowerGrid, &'c mut bool)>,
}

/// BP1 fallback for the missing hurt hook: each colonist entity's health at the last poll (tick, health).
static LAST_HEALTH: Mutex<Option<HashMap<u128, (u64, f32)>>> = Mutex::new(None);
/// Typed hits (e.g. fire/lava/campfire burns) queued from `living_damage_post` per colonist UUID.
static COLONIST_TYPED_HITS: Mutex<Option<HashMap<u128, Vec<Hit>>>> = Mutex::new(None);

pub fn note_colonist_hit(uuid: u128, hit: Hit) {
    if let Ok(mut guard) = COLONIST_TYPED_HITS.lock() {
        let entry = guard.get_or_insert_with(HashMap::new).entry(uuid).or_default();
        if entry.len() < 32 {
            entry.push(hit);
        }
    }
}

pub fn reset_colonist_hits() {
    if let Ok(mut guard) = COLONIST_TYPED_HITS.lock() {
        guard.take();
    }
}
/// The HEALTH_BOOST bonus last written to each colonist entity.
static HEALTH_BONUS: Mutex<Option<HashMap<u128, f32>>> = Mutex::new(None);
/// Last movement speed base written per colonist entity (modded entities lack a catalog live-attribute supplier).
static LAST_MOVE_SPEED: Mutex<Option<HashMap<u128, f64>>> = Mutex::new(None);
/// Last jump strength base written per colonist entity (modded entities lack a catalog live-attribute supplier).
static LAST_JUMP_STRENGTH: Mutex<Option<HashMap<u128, f64>>> = Mutex::new(None);
/// How often the entity's health is polled for blows (ticks).
const POLL_EVERY: u64 = 20;
const MOVE_SPEED: &str = "minecraft:movement_speed";
const JUMP_STRENGTH: &str = "minecraft:jump_strength";
/// An unhurt mob's jump strength, and what its paths cost through water.
const JUMP: f64 = 0.42;
const WATER_MALUS: f32 = 8.0;
const MAX_HEALTH: &str = "minecraft:max_health";
/// The id of the HEALTH_BOOST research modifier on a colonist's `max_health`.
pub(crate) const HEALTH_BOOST_ID: &str = "foundry_settlements:research_health_boost";

fn creature_handle(uuid: u128) -> u64 {
    (uuid as u64) ^ ((uuid >> 64) as u64)
}

fn direction(face: Face) -> Option<Direction> {
    Some(match face {
        Face::Up => Direction::Up,
        Face::Down => Direction::Down,
        Face::Side => Direction::North,
    })
}

/// The item id of a resource.
fn item_id(host: &dyn Host, res: &ItemResource) -> Option<String> {
    res.item().id(host).map(str::to_owned)
}

pub(crate) fn cell_state(host: &mut dyn ServerHost, level: LevelRef, pos: Pos) -> crate::core::placement::CellState {
    use crate::core::placement::CellState;
    let Some(state) = level.block_state(&*host, pos) else {
        return CellState::Unloaded;
    };
    let Some(id) = state.block().id(&*host).map(str::to_owned) else {
        return CellState::Unloaded;
    };
    if crate::core::placement::is_fluid(&id) {
        return CellState::Fluid;
    }
    let states = host.block_states();
    if crate::core::reads_as_air(&id, states.is_air(state) == Some(true), states.replaceable(state) == Some(true)) {
        return CellState::Air;
    }
    let container = level.capability(host, &ITEMS, pos, None).is_some();
    CellState::Solid { id, container }
}

pub(crate) fn stockpile_counts(host: &mut dyn ServerHost, level: LevelRef, stockpiles: &[Pos]) -> Counts {
    let mut counts = Counts::new();
    for &p in stockpiles {
        let Some(cap) = level.capability(host, &ITEMS, p, None) else { continue };
        for i in 0..cap.size(host) {
            let n = cap.amount(host, i);
            if n == 0 {
                continue;
            }
            if let Some(res) = cap.resource(host, i) {
                if let Some(id) = super::state::logical_item_id(host, &res) {
                    *counts.entry(id).or_default() += n;
                }
            }
        }
    }
    counts
}

impl<'h, 'c> SunriseWorld<'h, 'c> {
    /// The mod state goes into the same save as the entities just removed or added.
    fn save_soon(&mut self) {
        if let Some((_, dirty)) = &mut self.power {
            **dirty = true;
        }
        let level = self.level;
        level.request_save(&mut **self.host.get_mut());
    }

    fn attack_equipped(&mut self, c: ColonistId, target: u64, body: Option<(&crate::core::body::Body, f32)>) -> Result<bool, Reason> {
        let e = self.creature(target).ok_or(Reason::Refused("gone".into()))?;
        let living = self.living(c).ok_or(Reason::Unloaded)?;
        let (point, stack) = {
            let host = self.host.borrow();
            let host: &dyn Host = &**host;
            let p = e.position(host).ok_or(Reason::Refused("gone".into()))?;
            let stack = match body {
                Some((body, min_efficiency)) => super::weapon_stats::equipped_melee_stack(host, living, body, min_efficiency)
                    .map_err(|_| Reason::Refused("no working hand or equipment unavailable".into()))?,
                None => super::weapon_stats::read_main_hand(host, living)
                    .map_err(|_| Reason::Refused("equipment unavailable".into()))?,
            };
            ([p[0], p[1] + 0.8, p[2]], stack)
        };
        let fist = match body {
            Some((body, _)) if super::weapon_stats::is_unarmed(&**self.host.borrow(), stack.as_ref()) => {
                let fists = crate::core::unarmed::live();
                Some(fists.best(body).ok_or(Reason::Refused("no fist".into()))?.clone())
            }
            _ => None,
        };
        let pace = match (&fist, body) {
            (Some(fist), Some((body, _))) => fist.pace(body.capacities().manipulation),
            _ => self.melee_attack_pace(c),
        };
        let now = self.time;
        if !self.cargo_mut(c).is_some_and(|k| now >= k.last_swing + pace || now < k.last_swing) {
            return Ok(false);
        }
        // A miss still costs the swing.
        let seed = now ^ (u64::from(c.0) << 32) ^ target;
        if body.is_some_and(|(body, _)| !crate::core::unarmed::melee_lands(body.capacities().manipulation, seed)) {
            if let Some(k) = self.cargo_mut(c) {
                k.last_swing = now;
            }
            return Ok(false);
        }
        // A punch is an empty-handed attack: what the colonist holds stays in its hand.
        let stack = if fist.is_some() { None } else { stack };
        // The game's attack path cannot reach the host player, so a player is hit as a mob hits one.
        if super::kind_of(&**self.host.borrow(), e) == "minecraft:player" {
            let damage = match &fist {
                Some(fist) => fist.native_damage(),
                None => super::weapon_stats::attack_damage(&**self.host.borrow(), stack.as_ref()),
            };
            let uuid = *self.known.borrow().get(&target).ok_or(Reason::Refused("gone".into()))?;
            if let Some(k) = self.cargo_mut(c) {
                k.last_swing = now;
            }
            return self.hit_player(c, uuid, damage);
        }
        if stack.is_some() && !self.set_hand(c, living, None) {
            return Err(Reason::Refused("can't remove equipped weapon".into()));
        }
        if let Some(k) = self.cargo_mut(c) {
            k.last_swing = now;
        }
        let motion = self.motion(c);
        let health_before = self.creature_health(e);
        let punch = fist.map(|f| super::unarmed::Punch {
            target: e.id().get() as i32,
            damage: f.native_damage(),
            penetration: f.penetration as f32,
            damage_type: f.damage_type,
            spent: false,
        });
        let result = super::unarmed::with_punch(punch, || self.act(c, PlayerAction::Attack { target: e }, stack.clone(), point, false));
        if let (Some(m), Some(before)) = (motion, health_before) {
            self.crit_bonus(c, e, before, m);
        }
        let returned = super::weapon_stats::returned_melee_stack(stack, result.as_ref().map(|r| r.held.clone()).map_err(|_| ()));
        if let Some(returned) = returned {
            let empty = {
                let host = self.host.borrow();
                matches!(super::weapon_stats::read_main_hand(&**host, living), Ok(None))
            };
            if !empty || !self.set_hand(c, living, Some(returned.clone())) {
                let _ = self.retain_output(c, returned, true);
            }
        }
        result.map(|r| r.outcome == ActionOutcome::Consumed)
    }

    fn creature_health(&self, e: EntityRef) -> Option<f32> {
        let host = self.host.borrow();
        host.living(e)?.health(&**host)
    }

    /// #529: the vanilla 1.5x for a strike made while truly falling, done here because the scoped fake attack carries no motion.
    fn crit_bonus(&mut self, c: ColonistId, target: EntityRef, before: f32, motion: crate::core::Motion) {
        let Some(after) = self.creature_health(target) else { return };
        let extra = crate::core::shield::crit_bonus(before - after, motion.fall_distance, motion.on_ground, motion.climbing, motion.in_water);
        if extra <= 0.0 || after <= 0.0 {
            return;
        }
        let Some(a) = self.entities.get(&c).copied() else { return };
        let host = &mut **self.host.get_mut();
        let Some(living) = host.living(target) else { return };
        if after > extra {
            living.set_health(host, after - extra);
        } else {
            let _ = target.hurt(host, "minecraft:mob_attack", 1000.0, Some(a), Some(a));
        }
    }

    fn cargo_mut(&mut self, c: ColonistId) -> Option<&mut Cargo> {
        let uuid = *self.uuids.get(&c)?;
        Some(self.cargo.entry(uuid).or_default())
    }

    /// Sets the main hand and remembers it (see [`Cargo::hand`]).
    pub(super) fn set_hand(&mut self, c: ColonistId, living: LivingRef, stack: Option<ItemStack>) -> bool {
        let host = &mut **self.host.get_mut();
        let ok = matches!(living.set_equipment(host, EquipmentSlot::MainHand, stack.clone()), Ok(true));
        if ok {
            if let Some(cargo) = self.cargo_mut(c) {
                cargo.hand = stack;
            }
        }
        ok
    }

    /// Each tick: learn what each colonist holds, and give back a tool the villager brain took away.
    pub fn keep_hands(&mut self) {
        let crew: Vec<(ColonistId, u128)> = self.uuids.iter().map(|(c, u)| (*c, *u)).collect();
        for (c, uuid) in crew {
            let Some(living) = self.living(c) else { continue };
            let held = {
                let host = self.host.borrow();
                living.with_equipment(&**host, EquipmentSlot::MainHand, |v| v.project()).flatten()
            };
            let cargo = self.cargo.entry(uuid).or_default();
            match held {
                Some(h) => cargo.hand = Some(h),
                None => {
                    if let Some(lost) = cargo.hand.clone() {
                        // The villager brain's trade display (ShowTradesToPlayer, a core behavior)
                        // clears the hand while a player stands near; it's put back in the same tick,
                        // so clients never see it empty. Noted once a minute per colonist.
                        if self.time % 1200 == 0 {
                            super::state::trace(format!("t={} c{} hand emptied by the game: restoring", self.time, c.0));
                        }
                        let host = &mut **self.host.get_mut();
                        if !matches!(living.set_equipment(host, EquipmentSlot::MainHand, Some(lost.clone())), Ok(true)) {
                            // Can't hold it: carry it instead, never lose it.
                            let cargo = self.cargo.entry(uuid).or_default();
                            if cargo.inv_free(host, &ItemResource::of(&lost)) >= lost.count() {
                                cargo.inv_add(host, &lost);
                                cargo.hand = None;
                            }
                        }
                    }
                }
            }
        }
    }

    fn eye(&self, c: ColonistId) -> Option<Vec3> {
        let p = self.colonist_pos(c)?;
        Some([p[0], p[1] + 1.62, p[2]])
    }

    /// Runs a player-style action with `stack` in hand from the colonist's eyes, looking at `point`.
    /// `sneak` is the secondary use: a placement goes against the clicked block instead of using it
    /// (a door, chest or table would otherwise open).
    fn act(&mut self, c: ColonistId, action: PlayerAction, stack: Option<ItemStack>, point: Vec3, sneak: bool) -> Result<ScopedActionResult, Reason> {
        self.act_facing(c, action, stack, point, sneak, None)
    }

    /// [`Self::act`], with the body turned to `facing` (degrees) when given: an oriented block (a door,
    /// stairs, a furnace) takes its facing from the placer's yaw.
    fn act_facing(&mut self, c: ColonistId, action: PlayerAction, stack: Option<ItemStack>, point: Vec3, sneak: bool, facing: Option<f32>) -> Result<ScopedActionResult, Reason> {
        let eye = self.eye(c).ok_or(Reason::Unloaded)?;
        let acting = self.uuids.get(&c).copied();
        super::with_acting_colonist(acting, || self.act_from(eye, action, stack, point, sneak, facing, true))
    }

    /// [`Self::act_facing`] with the eyes at `eye`; `log_refusal` is off for a caller that logs refusals itself.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn act_from(&mut self, eye: Vec3, action: PlayerAction, stack: Option<ItemStack>, point: Vec3, sneak: bool, facing: Option<f32>, log_refusal: bool) -> Result<ScopedActionResult, Reason> {
        let hands = self.hands.ok_or(Reason::Refused("no crew hands".into()))?;
        let (dx, dy, dz) = (point[0] - eye[0], point[1] - eye[1], point[2] - eye[2]);
        let yaw = facing.unwrap_or_else(|| (-dx).atan2(dz).to_degrees() as f32);
        let pitch = (-dy).atan2((dx * dx + dz * dz).sqrt()).to_degrees() as f32;
        let mut setup = PlayerActionSetup::new(stack, eye, yaw, pitch, sneak);
        // A swing hits as a player's fully charged one; `attack` keeps the weapon's pace.
        setup.full_attack_charge = matches!(action, PlayerAction::Attack { .. });
        let host = &mut **self.host.get_mut();
        hands.perform_action_scoped(host, action, setup).map_err(|e| {
            if log_refusal {
                log::warn!("foundry: crew action refused: {e:?}");
            }
            e
        }).map_err(|e| match e {
            ActionRefused::OutOfReach => Reason::NoPath,
            ActionRefused::Protected => Reason::Protected,
            other => Reason::Refused(format!("{other:?}")),
        })
    }

    pub(super) fn living(&self, c: ColonistId) -> Option<LivingRef> {
        let e = *self.entities.get(&c)?;
        self.host.borrow().living(e)
    }

    /// The live entity behind a creature handle.
    fn creature(&self, handle: u64) -> Option<EntityRef> {
        let uuid = *self.known.borrow().get(&handle)?;
        let host = self.host.borrow();
        self.level.entity_by_uuid(&**host, EntityUuid(uuid))
    }

    fn animal(&self, handle: u64) -> Result<EntityRef, Reason> {
        self.creature(handle).ok_or(Reason::Unloaded)
    }

    /// A tool out of cargo, or out of the main hand (`true`: put what's left back in the hand).
    fn equip_inner(&mut self, c: ColonistId, slot: Slot, item: Option<&str>) -> Result<(), Reason> {
        self.equip_choice(c, slot, item.map(EquipmentChoice::Item))
    }

    fn equip_choice(&mut self, c: ColonistId, slot: Slot, choice: Option<EquipmentChoice<'_>>) -> Result<(), Reason> {
        let living = self.living(c).ok_or(Reason::Unloaded)?;
        let uuid = *self.uuids.get(&c).ok_or(Reason::Unloaded)?;
        let old = {
            let host = self.host.borrow();
            living.with_equipment(&**host, slot_of(slot), |v| v.project()).flatten()
        };
        let (new, previous) = {
            let host = self.host.borrow();
            let cargo = self.cargo.entry(uuid).or_default();
            stage_equipment(&**host, cargo, choice, old.as_ref())?
        };
        let host = &mut **self.host.get_mut();
        if !matches!(living.set_equipment(host, slot_of(slot), new.clone()), Ok(true)) {
            self.cargo.entry(uuid).or_default().stacks = previous;
            return Err(Reason::Refused("can't wear that".into()));
        }
        let host = &**self.host.borrow();
        let cargo = self.cargo.entry(uuid).or_default();
        if slot == Slot::MainHand {
            cargo.hand = new;
        }
        if let Some(old) = old {
            cargo.inv_add(host, &old);
        }
        Ok(())
    }


    fn take_tool(&mut self, c: ColonistId, item: &str) -> Option<(ItemStack, bool)> {
        let got = self.take_tool_inner(c, item);
        super::state::trace(format!("t={} c{} take_tool {item} -> {:?}", self.time, c.0, got.as_ref().map(|g| g.1)));
        got
    }

    /// Both halves of the bed at `bed`, the head first; only `bed` itself where no bed stands.
    fn bed_halves(&self, bed: Pos) -> [Pos; 2] {
        let (part, facing) = (self.property(bed, "part"), self.property(bed, "facing"));
        part.zip(facing).and_then(|(part, facing)| crate::core::beds::halves(bed, &part, &facing)).unwrap_or([bed, bed])
    }

    /// The villager's own evening may move a sleeper to another vanilla bed, and the bed it left stays
    /// `occupied`. Wakes it there, and frees `bed` when no colonist sleeps in it.
    fn back_to_own_bed(&mut self, c: ColonistId, bed: Pos) {
        let level = self.level;
        let sleepers: Vec<(ColonistId, Pos)> = {
            let host = self.host.borrow();
            let host: &dyn Host = &**host;
            self.entities.iter().filter_map(|(id, e)| Some((*id, host.living(*e)?.sleeping_pos(host)?))).collect()
        };
        let double = self.block(bed).id().and_then(crate::core::beds::definition).is_some_and(|d| d.size == 2);
        let halves = self.bed_halves(bed);
        let in_it = |p: Pos| if double { p == bed } else { halves.contains(&p) };
        if sleepers.iter().any(|(id, p)| *id == c && in_it(*p)) {
            return;
        }
        if sleepers.iter().any(|(id, _)| *id == c) {
            if let Some(living) = self.living(c) {
                living.stop_sleeping(&mut **self.host.get_mut());
            }
        }
        if sleepers.iter().any(|(_, p)| in_it(*p)) || self.property(bed, "occupied").as_deref() != Some("true") {
            return;
        }
        let (Some(part), Some(facing)) = (self.property(bed, "part"), self.property(bed, "facing")) else { return };
        let Some(step) = crate::core::beds::head_pos([0, 0, 0], "foot", &facing) else { return };
        let sign = if part == "foot" { 1 } else { -1 };
        for p in [bed, [bed[0] + sign * step[0], bed[1], bed[2] + sign * step[2]]] {
            if self.property(p, "occupied").is_none() {
                continue;
            }
            let host = &mut **self.host.get_mut();
            let free = level.block_state(&*host, p).and_then(|state| host.block_states().metadata()?.with(state, "occupied", "false").ok());
            if let Some(free) = free {
                let _ = level.set_block(host, p, free, BlockUpdateFlags::CLIENTS | BlockUpdateFlags::KNOWN_SHAPE);
            }
        }
    }

    fn take_block_action_tool(&mut self, c: ColonistId, item: &str) -> Option<(ItemStack, bool)> {
        let uuid = *self.uuids.get(&c)?;
        let living = self.living(c)?;
        let held = {
            let host = self.host.borrow();
            living.with_equipment(&**host, EquipmentSlot::MainHand, |v| v.project()).flatten()
        };
        let matches = held.as_ref().is_some_and(|stack| stack.item().id(&**self.host.borrow()) == Some(item));
        let withdrawn = !matches || self.set_hand(c, living, None);
        let host = self.host.borrow();
        let cargo = self.cargo.entry(uuid).or_default();
        take_block_tool(&**host, cargo, item, held.as_ref(), || withdrawn)
    }

    fn take_tool_inner(&mut self, c: ColonistId, item: &str) -> Option<(ItemStack, bool)> {
        {
            let host = self.host.borrow();
            let host: &dyn Host = &**host;
            let uuid = *self.uuids.get(&c)?;
            if let Some(s) = self.cargo.get_mut(&uuid).and_then(|cargo| cargo.take_one(host, item)) {
                return Some((s, false));
            }
        }
        let living = self.living(c)?;
        let held = {
            let host = self.host.borrow();
            let held = living.with_equipment(&**host, EquipmentSlot::MainHand, |v| v.project()).flatten()?;
            if held.item().id(&**host) != Some(item) {
                return None;
            }
            held
        };
        if !self.set_hand(c, living, None) {
            // Couldn't empty the hand: using a copy would duplicate the tool.
            return None;
        }
        Some((held, true))
    }

    /// A copy of the `item` tool the colonist carries or holds, left where it is (a loot roll's TOOL).
    fn peek_tool(&self, c: ColonistId, item: &str) -> Option<ItemStack> {
        let living = self.living(c);
        let host = self.host.borrow();
        let host: &dyn Host = &**host;
        let is = |s: &ItemStack| s.item().id(host) == Some(item);
        let carried = self.uuids.get(&c).and_then(|u| self.cargo.get(u)).and_then(|cargo| cargo.stacks.iter().find(|s| is(s)).cloned());
        carried.or_else(|| living?.with_equipment(host, EquipmentSlot::MainHand, |v| v.project()).flatten().filter(|s| is(s)))
    }

    pub(super) fn retain_output(&mut self, c: ColonistId, stack: ItemStack, drop_at_colonist: bool) -> Result<(), Reason> {
        let uuid = *self.uuids.get(&c).ok_or(Reason::Unloaded)?;
        let pos = drop_at_colonist.then(|| self.colonist_pos(c)).flatten();
        let level = self.level;
        let host = &mut **self.host.get_mut();
        let cargo = self.cargo.entry(uuid).or_default();
        let mut remainder = None;
        retain_stack(&*host, cargo, stack, |rest| { remainder = Some(rest.clone()); true });
        if let Some(rest) = remainder {
            let dropped = pos.is_some_and(|p| matches!(level.spawn_item(host, p[0], p[1], p[2], rest.clone(), 10), Ok(Some(_))));
            if !dropped {
                cargo.stacks.push(rest);
            }
        }
        Ok(())
    }

    /// Puts a used tool back where it came from (a broken one is gone).
    pub(super) fn return_tool(&mut self, c: ColonistId, tool: Option<ItemStack>, to_hand: bool) {
        let id = tool.as_ref().and_then(|t| t.item().id(&**self.host.borrow()).map(str::to_owned));
        super::state::trace(format!("t={} c{} return_tool {id:?} to_hand={to_hand}", self.time, c.0));
        let Some(tool) = tool.filter(|t| t.count() > 0) else { return };
        if to_hand {
            if let Some(living) = self.living(c) {
                if self.set_hand(c, living, Some(tool.clone())) {
                    return;
                }
            }
        }
        let _ = self.retain_output(c, tool, true);
    }

    fn stack_of(&self, id: &str, n: u32) -> Option<ItemStack> {
        let host = self.host.borrow();
        let key = host.item_key(&Identifier::parse(id).ok()?)?;
        ItemStack::new(key, n)
    }

    fn gear_stack(&self, item: &str, quality: Quality, used: u32) -> Result<ItemStack, Reason> {
        let unknown = || Reason::Refused("unknown item".into());
        let stack = self.stack_of(item, 1).ok_or_else(unknown)?;
        super::gear::dress(&**self.host.borrow(), stack, quality, used).ok_or_else(unknown)
    }

    fn craft_with_output(&mut self, c: ColonistId, recipe: &Recipe, output: ItemStack) -> Result<(), Reason> {
        let host = self.host.borrow();
        let host: &dyn Host = &**host;
        let uuid = *self.uuids.get(&c).ok_or(Reason::Unloaded)?;
        let cargo = self.cargo.get_mut(&uuid).ok_or(Reason::Unloaded)?;
        let mut staged = Cargo { stacks: cargo.stacks.clone(), ..Default::default() };
        for (item, n) in &recipe.inputs {
            for _ in 0..*n {
                staged.take_one(host, item).ok_or_else(|| Reason::WaitingFor(item.clone()))?;
            }
        }
        if staged.inv_free(host, &ItemResource::of(&output)) < output.count() {
            return Err(Reason::NoStorageSpace);
        }
        staged.inv_add(host, &output);
        cargo.stacks = staged.stacks;
        Ok(())
    }

    fn craft_table_recipe(&mut self, c: ColonistId, recipe: &Recipe, execution: &CraftingRecipe) -> Result<(), Reason> {
        let host = self.host.borrow();
        let host: &dyn Host = &**host;
        let uuid = *self.uuids.get(&c).ok_or(Reason::Unloaded)?;
        let cargo = self.cargo.get_mut(&uuid).ok_or(Reason::Unloaded)?;
        let mut staged = Cargo { stacks: cargo.stacks.clone(), ..Default::default() };
        let expected_id = Identifier::parse(&execution.id).map_err(|_| Reason::Refused("invalid recipe id".into()))?;
        let crafting = Identifier::parse("minecraft:crafting").expect("valid recipe type");
        if !table_layout_is_valid(recipe, execution) {
            return Err(Reason::Refused("invalid crafting recipe layout".into()));
        }
        let mut slots = Vec::with_capacity(execution.slots.len());
        for item in &execution.slots {
            slots.push(match item {
                Some(item) => Some(staged.take_one(host, item).ok_or_else(|| Reason::WaitingFor(item.clone()))?),
                None => None,
            });
        }
        let input = RecipeInput::Crafting { width: execution.width, height: execution.height, slots };
        let found = self.level.recipe_for(host, &crafting, &input).map_err(|_| Reason::Refused("crafting recipe lookup failed".into()))?
            .ok_or_else(|| Reason::Refused("crafting recipe no longer matches".into()))?;
        if !table_match_is_valid(host, recipe, execution, &found) || found.recipe != expected_id {
            return Err(Reason::Refused("crafting recipe changed".into()));
        }
        let outputs = std::iter::once(found.output).chain(found.remainders.into_iter().flatten());
        for stack in outputs {
            if staged.inv_add(host, &stack) != stack.count() {
                return Err(Reason::NoStorageSpace);
            }
        }
        cargo.stacks = staged.stacks;
        Ok(())
    }

    fn craft_loom_recipe(&mut self, c: ColonistId, recipe: &Recipe, execution: &LoomRecipe) -> Result<(), Reason> {
        let station = execution.station.ok_or_else(|| Reason::Refused("missing loom station".into()))?;
        if self.block(station).id().map(crate::core::blueprint::acts_as) != Some("minecraft:loom") {
            return Err(Reason::Refused("loom station missing".into()));
        }
        let point = [station[0] as f64 + 0.5, station[1] as f64 + 0.5, station[2] as f64 + 0.5];
        block_work_preflight(self.eye(c), point, true)?;
        let host = self.host.borrow();
        let host: &dyn Host = &**host;
        let uuid = *self.uuids.get(&c).ok_or(Reason::Unloaded)?;
        let cargo = self.cargo.get_mut(&uuid).ok_or(Reason::Unloaded)?;
        let mut staged = Cargo { stacks: cargo.stacks.clone(), ..Default::default() };
        let banner = recipe.inputs.first().map(|(item, _)| item.as_str()).filter(|item| *item == recipe.output).ok_or_else(|| Reason::Refused("invalid loom recipe".into()))?;
        super::loom::apply(host, &mut staged, banner, &execution.layers().collect::<Vec<_>>())?;
        cargo.stacks = staged.stacks;
        Ok(())
    }

    fn craft_at_arcana_station(&mut self, c: ColonistId, station: Option<Pos>, block: &str, apply: impl FnOnce(&dyn Host, &mut Cargo) -> Result<(), Reason>) -> Result<(), Reason> {
        let station = station.ok_or_else(|| Reason::Refused("missing station".into()))?;
        if self.block(station).id().map(crate::core::blueprint::acts_as) != Some(block) {
            return Err(Reason::Refused("station missing".into()));
        }
        let point = [station[0] as f64 + 0.5, station[1] as f64 + 0.5, station[2] as f64 + 0.5];
        block_work_preflight(self.eye(c), point, true)?;
        let host = self.host.borrow();
        let uuid = *self.uuids.get(&c).ok_or(Reason::Unloaded)?;
        let cargo = self.cargo.get_mut(&uuid).ok_or(Reason::Unloaded)?;
        let mut staged = Cargo { stacks: cargo.stacks.clone(), ..Default::default() };
        apply(&**host, &mut staged)?;
        cargo.stacks = staged.stacks;
        Ok(())
    }

    fn craft_stonecutter_recipe(&mut self, c: ColonistId, recipe: &Recipe, execution: &StonecutterRecipe) -> Result<(), Reason> {
        let station = execution.station.ok_or_else(|| Reason::Refused("missing stonecutter station".into()))?;
        if !is_stonecutter_block(&self.block(station)) {
            return Err(Reason::Refused("stonecutter station missing".into()));
        }
        let point = [station[0] as f64 + 0.5, station[1] as f64 + 0.5, station[2] as f64 + 0.5];
        block_work_preflight(self.eye(c), point, true)?;
        let host = self.host.borrow();
        let host: &dyn Host = &**host;
        let uuid = *self.uuids.get(&c).ok_or(Reason::Unloaded)?;
        let cargo = self.cargo.get_mut(&uuid).ok_or(Reason::Unloaded)?;
        let mut staged = Cargo { stacks: cargo.stacks.clone(), ..Default::default() };
        let stonecutting = Identifier::parse("minecraft:stonecutting").expect("valid recipe type");
        if !stonecutter_layout_is_valid(recipe, execution) {
            return Err(Reason::Refused("invalid stonecutting recipe layout".into()));
        }
        let taken = staged.take_one(host, &execution.input).ok_or_else(|| Reason::WaitingFor(execution.input.clone()))?;
        let recipes = host.recipes_of_type("minecraft:stonecutting");
        let (ingredient, result) = find_stonecutter_recipe(&recipes, execution)
            .ok_or_else(|| Reason::Refused("stonecutting recipe no longer exists".into()))?;
        if !ingredient.test(host, &taken) {
            return Err(Reason::Refused("stonecutting input no longer matches".into()));
        }
        let found = self.level.recipe_for(host, &stonecutting, &RecipeInput::Single(taken))
            .map_err(|_| Reason::Refused("stonecutting recipe lookup failed".into()))?
            .ok_or_else(|| Reason::Refused("stonecutting recipe no longer matches".into()))?;
        apply_stonecutter_outputs(host, &mut staged, recipe, execution, result, found)?;
        cargo.stacks = staged.stacks;
        Ok(())
    }

    /// The item entities within gathering reach of `pos`.
    fn items_near(&self, pos: Pos) -> Vec<(EntityRef, ItemStack)> {
        let level = self.level;
        let mut found = Vec::new();
        let host = self.host.borrow();
        let host: &dyn Host = &**host;
        let min = [pos[0] as f64 - 1.5, pos[1] as f64 - 1.5, pos[2] as f64 - 1.5];
        let max = [pos[0] as f64 + 2.5, pos[1] as f64 + 2.5, pos[2] as f64 + 2.5];
        let _ = level.visit_entities_in(host, min, max, &mut |e| {
            if let Some(Some(stack)) = host.item_entity(e).and_then(|item| item.with_stack(host, |v| v.project())) {
                found.push((e, stack));
            }
            std::ops::ControlFlow::Continue(())
        });
        found
    }

    /// Gathers what an action at `pos` dropped into the colonist's cargo; `before` is what lay there already.
    fn gather(&mut self, c: ColonistId, pos: Pos, before: &[(EntityRef, ItemStack)]) {
        let found = dropped_since(before, self.items_near(pos));
        let Some(uuid) = self.uuids.get(&c).copied() else { return };
        // The camp step runs in a host transaction: the removal and the smaller stack commit with it.
        let host = &mut **self.host.get_mut();
        let cargo = self.cargo.entry(uuid).or_default();
        for (e, mut stack) in found {
            let accepted = stack.count().min(cargo.inv_free(&*host, &ItemResource::of(&stack)));
            if accepted == 0 { continue; }
            let remaining = stack.count() - accepted;
            let removed = if remaining == 0 {
                e.discard(host)
            } else if let Some(item) = host.item_entity(e) {
                let mut rest = stack.clone();
                rest.set_count(remaining).is_ok() && matches!(item.set_stack(host, Some(rest)), Ok(true))
            } else {
                false
            };
            if removed {
                stack.set_count(accepted).expect("nonempty stack");
                cargo.inv_add(&*host, &stack);
            }
        }
    }

    /// Puts what an action handed back into the colonist's cargo.
    fn keep(&mut self, c: ColonistId, result: &ScopedActionResult) {
        let returned: Vec<ItemStack> = result.held.iter().chain(result.other.iter()).cloned().collect();
        for s in returned {
            let _ = self.retain_output(c, s, true);
        }
    }

    /// The face to click to place at `pos`: the block below's top, else a side neighbour's face
    /// toward `pos` (low on it, so slabs go to the bottom half), else the block above's bottom. A slab never
    /// clicks another slab: on its top, bottom or the wrong half of a side the game merges the two into a double slab there instead of placing
    /// one at `pos` (PC buildings-64/66).
    fn support(&self, pos: Pos, slab: bool) -> Option<(Pos, BlockHit)> {
        // Never against a decal: it is replaceable, so the block would land in its cell instead of `pos`.
        let solid = |p: Pos| matches!(self.block(p), BlockView::Block { ref id, .. } if !crate::core::beauty::is_filth_block(id));
        let stacks = |p: Pos| solid(p) && !(slab && self.block(p).id().is_some_and(|id| id.ends_with("_slab")));
        let [x, y, z] = pos;
        if stacks([x, y - 1, z]) {
            return Some(([x, y - 1, z], BlockHit::new([x as f64 + 0.5, y as f64, z as f64 + 0.5], [0, 1, 0], false)));
        }
        for d in [[1, 0], [-1, 0], [0, 1], [0, -1]] {
            let n = [x + d[0], y, z + d[1]];
            if stacks(n) {
                let point = [
                    n[0] as f64 + 0.5 - d[0] as f64 * 0.5,
                    y as f64 + 0.25,
                    n[2] as f64 + 0.5 - d[1] as f64 * 0.5,
                ];
                return Some((n, BlockHit::new(point, [-d[0], 0, -d[1]], false)));
            }
        }
        if stacks([x, y + 1, z]) {
            return Some(([x, y + 1, z], BlockHit::new([x as f64 + 0.5, y as f64 + 1.0, z as f64 + 0.5], [0, -1, 0], false)));
        }
        None
    }
}

/// Uses a stack has left; `None` for one that does not wear out.
pub(super) fn uses_left(host: &dyn Host, res: &ItemResource) -> Option<u32> {
    let max = match res.value(host, &ComponentId::new("minecraft:max_damage")?) {
        Some(Tag::Int(n)) => u32::try_from(n).ok()?,
        _ => return None,
    };
    Some(max.saturating_sub(res.to_stack(1)?.damage()))
}

impl SunriseWorld<'_, '_> {
    /// Moves up to `n` of `item` from cargo into the container; `apart`: one to each empty slot.
    fn put_stacks(&mut self, c: ColonistId, to: Pos, face: Face, item: &str, n: u32, apart: bool, listed: Option<&[u32]>) -> Result<u32, Reason> {
        // TS4: no container takes a body part.
        if crate::core::part_spoil::is_loose_part(item) {
            return Err(Reason::Refused("no container takes a body part".into()));
        }
        let level = self.level;
        let Some(uuid) = self.uuids.get(&c).copied() else { return Err(Reason::Unloaded) };
        let host = &mut **self.host.get_mut();
        // A machine's listed slots are reached sideless: a side may hide them.
        let side = if listed.is_some() { None } else { direction(face) };
        let cap = level.capability(host, &ITEMS, to, side).ok_or(Reason::NoStation)?;
        let cargo = self.cargo.entry(uuid).or_default();
        let moved = match listed {
            Some(listed) => super::item_slots::put_into(host, &super::item_slots::Listed { inner: &*cap, listed }, cargo, item, n, apart),
            None => super::item_slots::put_into(host, &cap, cargo, item, n, apart),
        };
        if moved > 0 {
            super::lids::used(host, level, to, self.time);
        }
        Ok(moved)
    }

    fn contents(&self, p: Pos, plain: bool, worn: bool) -> Option<Counts> {
        super::still::contents((p, plain, worn), || self.read_contents(p, plain, worn))
    }

    fn read_colony_storage(&self, p: Pos) -> bool {
        let host = self.host.borrow();
        let host: &dyn Host = &**host;
        let Some(state) = self.level.block_state(host, p) else { return false };
        let Some(id) = state.block().id(host) else { return false };
        matches!(id, "minecraft:chest" | "minecraft:trapped_chest" | "minecraft:barrel" | "minecraft:shulker_box")
            || (id.starts_with("minecraft:") && id.ends_with("_shulker_box"))
            || super::fire::block_in_tag(host, self.level, p, "foundry_settlements:colony_storage")
    }

    fn read_storage_members(&self, p: Pos) -> Vec<Pos> {
        let mut host = self.host.borrow_mut();
        let host: &mut dyn ServerHost = &mut **host;
        let Some(cap) = self.level.capability(host, &ITEMS, p, None) else { return Vec::new() };
        let mut members = vec![p];
        for slot in 0..cap.size(host) {
            if let Some(backing) = cap.backing(host, slot) {
                if !members.contains(&backing.pos) { members.push(backing.pos); }
            }
        }
        members
    }

    fn read_contents(&self, p: Pos, plain: bool, worn: bool) -> Option<Counts> {
        let mut host = self.host.borrow_mut();
        let host: &mut dyn ServerHost = &mut **host;
        let cap = self.level.capability(host, &ITEMS, p, None)?;
        let shared = super::fire::block_in_tag(&*host, self.level, p, "foundry_settlements:shared_stock");
        let mut counts = Counts::new();
        for i in super::item_slots::counted_slots(host, &cap, shared) {
            let n = cap.amount(host, i);
            if n == 0 {
                continue;
            }
            if let Some(res) = cap.resource(host, i) {
                if plain && !res.to_stack(1).is_some_and(|s| super::loom::is_plain(&s)) {
                    continue;
                }
                if worn && !res.to_stack(1).is_some_and(|s| s.is_damaged()) {
                    continue;
                }
                if let Some(id) = super::state::logical_item_id(host, &res) {
                    learn_armour(host, &id, &res);
                    *counts.entry(id).or_default() += n;
                }
            }
        }
        Some(counts)
    }

    #[allow(clippy::too_many_arguments)]
    fn take_matching(&mut self, c: ColonistId, from: Pos, face: Face, item: &str, n: u32, plain: bool, worn: bool, sturdy: bool) -> Result<u32, Reason> {
        let level = self.level;
        let uuid = *self.uuids.get(&c).ok_or(Reason::Unloaded)?;
        let cargo = self.cargo.entry(uuid).or_default();
        let host = &mut **self.host.get_mut();
        let cap = level.capability(host, &ITEMS, from, direction(face)).ok_or(Reason::NoStation)?;
        let moved = super::item_slots::take_from(host, &cap, cargo, item, n, plain, worn, sturdy);
        if moved > 0 {
            super::lids::used(host, level, from, self.time);
        }
        Ok(moved)
    }

    /// The whole shot; only valid outside any host transaction.
    pub(super) fn fire(&mut self, c: ColonistId, from: Vec3, velocity: Vec3, arrow: &str, weapon: &str, wear: i32) -> Result<(), Reason> {
        let mut damage_nbt = Compound::new();
        let profile = self.ranged_profile(weapon);
        let crossbow = crate::core::ranged::is_crossbow(&*self, weapon);
        projectile_damage(&mut damage_nbt, profile.as_ref(), velocity)?;
        let uuid = *self.uuids.get(&c).ok_or(Reason::Unloaded)?;
        let living = self.living(c).ok_or(Reason::Unloaded)?;
        let (held, original_offhand, plan) = {
            let host = self.host.borrow();
            let host: &dyn Host = &**host;
            let held = living.with_equipment(host, EquipmentSlot::MainHand, |v| v.project()).flatten().ok_or_else(|| Reason::NoTool(weapon.to_owned()))?;
            if held.count() != 1 || super::state::logical_item_id(host, &ItemResource::of(&held)).as_deref() != Some(weapon) { return Err(Reason::NoTool(weapon.to_owned())); }
            let offhand = super::bow_ammo::off_hand(host, living);
            let empty = Cargo::default();
            let plan = super::bow_ammo::AmmoPlan::new(host, self.cargo.get(&uuid).unwrap_or(&empty), offhand.as_ref(), &held)
                .ok_or_else(|| Reason::WaitingFor(arrow.to_owned()))?;
            if plan.item_id(host) != Some(arrow) { return Err(Reason::WaitingFor(arrow.to_owned())); }
            (held, offhand, plan)
        };
        let from_offhand = plan.is_offhand();
        let (item_nbt, weapon_nbt) = {
            let host = self.host.borrow();
            (plan.stack().to_nbt(&**host).ok_or_else(|| Reason::Refused("cannot encode arrow".into()))?,
             held.to_nbt(&**host).ok_or_else(|| Reason::Refused("cannot encode weapon".into()))?)
        };
        let mut offhand = original_offhand.clone();
        let cargo = self.cargo.entry(uuid).or_default();
        let saved_stacks = cargo.stacks.clone();
        let taken = plan.take(cargo, &mut offhand, &held).ok_or_else(|| Reason::WaitingFor(arrow.to_owned()))?;
        if from_offhand && !matches!(living.set_equipment(&mut **self.host.get_mut(), EquipmentSlot::OffHand, offhand.clone()), Ok(true)) {
            return Err(Reason::Refused("cannot update offhand".into()));
        }
        let owner = [96, 64, 32, 0].map(|shift| (uuid >> shift) as u32 as i32);
        let mut nbt = Compound::from([
            (JavaString::from("Motion"), Tag::List(velocity.map(|v| Tag::Double(v.to_bits())).to_vec())),
            (JavaString::from("Owner"), Tag::IntArray(owner.to_vec())),
            (JavaString::from("pickup"), Tag::Byte(1)),
        ]);
        if let Some(damage) = damage_nbt.remove(&JavaString::from("damage")) { nbt.insert(JavaString::from("damage"), damage); }
        nbt.insert(JavaString::from("item"), Tag::Compound(item_nbt));
        if crossbow {
            nbt.insert(JavaString::from("crit"), Tag::Byte(1));
        }
        if profile.is_some() || crossbow {
            nbt.insert(JavaString::from("weapon"), Tag::Compound(weapon_nbt));
        } else if super::taint::percent(&held, "damage") > 0 {
            nbt.insert(JavaString::from("weapon"), Tag::Compound(super::taint::bare_weapon(weapon_nbt)));
        }
        let entity_kind = crate::core::ranged::arrow_entity_kind(arrow);
        let sound = crate::core::ranged::shot_sound(crossbow);
        let level = self.level;
        let host = &mut **self.host.get_mut();
        let spawned = level.summon(host, entity_kind, from, nbt);
        if !matches!(spawned, Ok(Some(_))) {
            if from_offhand {
                let offhand_after_spawn = super::bow_ammo::off_hand(&**self.host.borrow(), living);
                if offhand_after_spawn != offhand
                    || !matches!(living.set_equipment(&mut **self.host.get_mut(), EquipmentSlot::OffHand, original_offhand), Ok(true))
                {
                    let _ = self.retain_output(c, taken, false);
                }
            } else if let Some(cargo) = self.cargo.get_mut(&uuid) {
                cargo.stacks = saved_stacks;
            }
            let why = if profile.is_some() { match spawned { Ok(None) => "projectile summon returned no entity".to_owned(), Err(error) => format!("projectile summon failed: {error:?}"), Ok(Some(_)) => unreachable!() } } else { "no arrow".to_owned() };
            return Err(Reason::Refused(why));
        }
        let still_held = living.with_equipment(&**self.host.borrow(), EquipmentSlot::MainHand, |v| v.project()).flatten();
        if still_held.as_ref().is_some_and(|stack| stack.count() == held.count() && ItemResource::of(&held).matches(stack)) {
            living.hurt_and_break(&mut **self.host.get_mut(), EquipmentSlot::MainHand, wear);
        }
        let current = living.with_equipment(&**self.host.borrow(), EquipmentSlot::MainHand, |v| v.project()).flatten();
        if let Some(cargo) = self.cargo.get_mut(&uuid) { cargo.hand = current; }
        level.play_sound(&mut **self.host.get_mut(), sound, from, SoundSource::Neutral, 1.0, 1.0, None);
        Ok(())
    }
}

/// The saved cargo list holding what a filled supply crate had no room for.
fn crate_rest_key(at: Pos) -> u128 {
    0xF0C4_A7E5_u128 << 96 | u128::from(at[0] as u32) << 64 | u128::from(at[1] as u32) << 32 | u128::from(at[2] as u32)
}

/// One tick's walk straight at `at`, past the mob's own navigation.
fn push(host: &mut dyn ServerHost, e: EntityRef, at: Vec3) {
    const STEP: f64 = 0.12;
    if let Some(mob) = host.mob(e) {
        mob.stop(host);
    }
    let Some(pos) = e.position(&*host) else { return };
    let fall = e.delta_movement(&*host).map_or(0.0, |v| v[1]);
    let (x, z) = (at[0] - pos[0], at[2] - pos[2]);
    let k = STEP / x.hypot(z).max(STEP);
    if let Err(err) = e.set_delta_movement(host, [x * k, fall, z * k]) {
        log::debug!("foundry: stepping velocity refused: {err:?}");
    }
}

impl World for SunriseWorld<'_, '_> {
    fn material_data(&self) -> std::sync::Arc<crate::core::materials::MaterialData> { super::materials::data() }
    fn set_traversal(&mut self, c: ColonistId, traversal: crate::core::pathing::Traversal) {
        self.traversal.insert(c, traversal);
    }
    fn set_careful(&mut self, c: ColonistId, careful: bool) {
        if let Some(&e) = self.entities.get(&c) {
            super::pathing::set_careful(e, careful);
        }
    }
    fn set_bounds(&mut self, c: ColonistId, cells: Option<std::sync::Arc<crate::core::areas::Cells>>) {
        if let Some(&e) = self.entities.get(&c) {
            super::pathing::set_bounds(e, cells);
        }
    }
    fn battery_swap_candidates(&self, center: Pos, radius: i32) -> Vec<crate::core::jobs::BatterySwap> {
        self.power.as_ref().map_or_else(Vec::new, |(grid, _)| grid.battery_swap_candidates(center, radius))
    }

    fn battery_swap_pickup(&mut self, courier: u128, swap: &crate::core::jobs::BatterySwap) -> Result<(), Reason> {
        let (grid, dirty) = self.power.as_mut().ok_or_else(|| Reason::Refused("battery swap unavailable".into()))?;
        grid.battery_swap_pickup(courier, swap)?;
        **dirty = true;
        Ok(())
    }

    fn battery_swap(&mut self, courier: u128, swap: &crate::core::jobs::BatterySwap) -> Result<(), Reason> {
        let (grid, dirty) = self.power.as_mut().ok_or_else(|| Reason::Refused("battery swap unavailable".into()))?;
        grid.battery_swap(courier, swap)?;
        **dirty = true;
        Ok(())
    }

    fn battery_swap_return(&mut self, courier: u128, swap: &crate::core::jobs::BatterySwap) -> Result<(), Reason> {
        let (grid, dirty) = self.power.as_mut().ok_or_else(|| Reason::Refused("battery swap unavailable".into()))?;
        grid.battery_swap_return(courier, swap)?;
        **dirty = true;
        Ok(())
    }

    fn service_converter(&mut self, pos: Pos) -> Result<(), Reason> {
        let (grid, dirty) = self.power.as_mut().ok_or_else(|| Reason::Refused("converter repair unavailable".into()))?;
        grid.service_converter(pos)?;
        **dirty = true;
        Ok(())
    }

    fn raid_generators(&self, heart: Pos, radius: i32) -> Vec<Pos> {
        let Some((power, _)) = &self.power else { return Vec::new() };
        let home = crate::core::claims::chunk(heart);
        power.loaded_generators().into_iter().map(|(pos, _, _)| pos).filter(|&pos| {
            let at = crate::core::claims::chunk(pos);
            (at[0] - home[0]).abs() <= radius && (at[1] - home[1]).abs() <= radius
        }).collect()
    }

    fn event_set_weather(&mut self, clear_ticks: i32, weather_ticks: i32, raining: bool, thundering: bool) -> bool {
        self.level.set_weather(&mut **self.host.borrow_mut(), clear_ticks, weather_ticks, raining, thundering)
    }

    fn time(&self) -> u64 {
        self.time
    }

    fn is_night(&self) -> bool {
        self.night
    }

    fn climate_at(&self, p: Pos) -> Option<crate::core::temperature::Climate> {
        let host = self.host.borrow();
        super::climate::read(&**host, self.level, p)
    }

    fn biome_is(&self, p: Pos, selector: &str) -> Option<bool> {
        let host = self.host.borrow();
        let host: &dyn Host = &**host;
        let here = self.level.biome_at(host, p)?;
        let Some(tag) = selector.strip_prefix('#') else { return Some(here == selector) };
        let (registry, tag) = (Identifier::parse("minecraft:worldgen/biome").ok()?, Identifier::parse(tag).ok()?);
        Some(matches!(host.tags().registry_tag(&registry, &tag), TagMembers::Members(m) if m.iter().any(|id| id.as_str() == here)))
    }

    fn sky_over(&self, p: Pos) -> Option<bool> {
        let host = self.host.borrow();
        self.level.can_see_sky(&**host, [p[0], p[1] + 1, p[2]])
    }

    fn light_level(&self, p: Pos) -> Option<u8> {
        let host = self.host.borrow();
        let host = &**host;
        let block = self.level.brightness(host, LightLayer::Block, p)?;
        let sky = self.level.brightness(host, LightLayer::Sky, p)?;
        let darken = self.level.get_sky_darken(host).unwrap_or(0);
        Some(crate::core::events::daylight_level(block, sky, darken, super::crops::light_offset_near(p)))
    }

    fn colonist_pos(&self, c: ColonistId) -> Option<Vec3> {
        let e = *self.entities.get(&c)?;
        e.position(&**self.host.borrow())
    }

    fn colonist_is_passenger(&self, c: ColonistId) -> bool {
        self.entities.get(&c).is_some_and(|e| e.is_passenger(&**self.host.borrow()) == Some(true))
    }

    fn progressing_horse_approach(&self, c: ColonistId, goal: Pos) -> bool {
        let (Some(&rider), Some(&uuid)) = (self.entities.get(&c), self.uuids.get(&c)) else { return false; };
        super::horse_nav::progressing_horse_approach(&**self.host.borrow(), self.level, rider, uuid, goal, self.time)
    }

    // Navigation goes to whole blocks only; a point between two is walked at by velocity.
    fn step_to(&mut self, c: ColonistId, at: Vec3) {
        let Some(&e) = self.entities.get(&c) else { return };
        super::pathing::stop(&mut **self.host.get_mut(), self.level, e);
        push(&mut **self.host.get_mut(), e, at);
    }

    fn step_animal(&mut self, handle: u64, at: Vec3) {
        if let Some(e) = self.creature(handle) {
            push(&mut **self.host.get_mut(), e, at);
        }
    }

    fn walk_to(&mut self, c: ColonistId, target: Pos, speed: f64) {
        if let Some(&e) = self.entities.get(&c) {
            if let Some(&uuid) = self.uuids.get(&c) { super::horse_nav::request_route(uuid, target); }
            if super::horse_nav::block_walk(&mut **self.host.get_mut(), self.level, e, target) {
                super::pathing::stop(&mut **self.host.get_mut(), self.level, e);
                return;
            }
            let traversal = self.traversal.get(&c).copied().unwrap_or(crate::core::pathing::Traversal { swim: false, climb: false });
            let target = self.uuids.get(&c).and_then(|&uuid| super::horse_nav::approach_target(self.level, uuid, target, self.time)).unwrap_or(target);
            super::pathing::walk_with_caution(&mut **self.host.get_mut(), self.level, e, target, speed, self.time, Some(false), super::pathing::careful(e), traversal);
        }
    }

    fn sprint_to(&mut self, c: ColonistId, target: Pos, speed: f64) {
        if let Some(&e) = self.entities.get(&c) {
            if let Some(&uuid) = self.uuids.get(&c) { super::horse_nav::request_route(uuid, target); }
            if super::horse_nav::block_walk(&mut **self.host.get_mut(), self.level, e, target) {
                super::pathing::stop(&mut **self.host.get_mut(), self.level, e);
                return;
            }
            let traversal = self.traversal.get(&c).copied().unwrap_or(crate::core::pathing::Traversal { swim: false, climb: false });
            let target = self.uuids.get(&c).and_then(|&uuid| super::horse_nav::approach_target(self.level, uuid, target, self.time)).unwrap_or(target);
            super::pathing::walk_with_traversal(&mut **self.host.get_mut(), self.level, e, target, speed, self.time, Some(true), traversal);
        }
    }

    fn take_stuck_recovery_request(&mut self, c: ColonistId) -> bool {
        self.entities.get(&c).is_some_and(|&e| super::horse_nav::take_recovery(&mut **self.host.get_mut(), self.level, e))
    }

    fn stop(&mut self, c: ColonistId) {
        if let Some(&e) = self.entities.get(&c) {
            let _ = e.set_sprinting(&mut **self.host.get_mut(), false);
            super::pathing::stop(&mut **self.host.get_mut(), self.level, e);
        }
    }

    fn traversal(&self, c: ColonistId) -> crate::core::pathing::Traversal {
        self.traversal.get(&c).copied().unwrap_or(crate::core::pathing::Traversal { swim: false, climb: false })
    }

    fn walk_progress(&self, c: ColonistId) -> Option<u64> {
        super::pathing::progressed(*self.entities.get(&c)?)
    }

    fn repath(&mut self, c: ColonistId) {
        if let Some(&e) = self.entities.get(&c) {
            super::pathing::repath(e);
        }
    }

    fn path_end(&self, c: ColonistId) -> Option<Vec3> {
        super::pathing::end(*self.entities.get(&c)?)
    }

    fn block_changes(&self, read: &mut u64) -> Vec<Pos> {
        super::rooms::since(read)
    }

    fn walk_cell(&self, p: Pos) -> Option<crate::core::pathing::Cell> {
        let host = self.host.borrow();
        let host: &dyn Host = &**host;
        Some(super::pathing::cell(host, self.level, p))
    }

    fn block(&self, p: Pos) -> BlockView {
        let host = self.host.borrow();
        let host: &dyn Host = &**host;
        self.level.block_state(host, p).and_then(|state| Seen::with(host, state, |seen| seen.view.clone())).unwrap_or(BlockView::Unloaded)
    }

    fn find_blocks(&self, lo: Pos, hi: Pos, wanted: &dyn Fn(&str) -> bool) -> Vec<Pos> {
        let host = self.host.borrow();
        let host: &dyn Host = &**host;
        let (from, to) = ([lo[0] >> 4, lo[2] >> 4], [hi[0] >> 4, hi[2] >> 4]);
        let width = to[0] - from[0] + 1;
        // The chunks as they are now: many reads of one cost far less than as many of the level.
        let chunks: Vec<Option<ChunkSnapshot>> = (from[1]..=to[1])
            .flat_map(|z| (from[0]..=to[0]).map(move |x| [x, z]))
            .map(|at| self.level.chunk_ref(host, at).and_then(|chunk| chunk.snapshot(host)))
            .collect();
        let mut found = Vec::new();
        // Neighbours are mostly alike: the last answer usually serves again.
        let mut last: Option<(BlockState, bool)> = None;
        for y in lo[1]..=hi[1] {
            for x in lo[0]..=hi[0] {
                for z in lo[2]..=hi[2] {
                    let chunk = &chunks[(((z >> 4) - from[1]) * width + (x >> 4) - from[0]) as usize];
                    let Some(state) = chunk.as_ref().and_then(|c| c.block_state((x & 15) as u8, y, (z & 15) as u8)).or_else(|| self.level.block_state(host, [x, y, z])) else { continue };
                    let is = match last {
                        Some((known, is)) if known == state => is,
                        _ => Seen::with(host, state, |seen| seen.id.as_deref().is_some_and(wanted)).unwrap_or(false),
                    };
                    last = Some((state, is));
                    if is {
                        found.push([x, y, z]);
                    }
                }
            }
        }
        found
    }

    fn stand_still(&self, on: bool) {
        super::still::set(on);
    }

    fn block_state(&self, p: Pos) -> Option<String> {
        let host = self.host.borrow();
        let host: &dyn Host = &**host;
        let state = self.level.block_state(host, p)?;
        host.block_state_string(state)
    }

    fn block_tagged(&self, block: &str, tag: &str) -> bool {
        let host = self.host.borrow();
        let host: &dyn Host = &**host;
        let Some(key) = host.block_states().metadata().and_then(|meta| meta.key(block)) else { return false };
        let Some(tag) = Identifier::parse(tag).ok().and_then(|id| host.tags().key(&id)) else { return false };
        key.is_in_tag(host.tags(), tag.typed()) == Some(true)
    }

    fn requires_correct_tool(&self, block: &str) -> bool {
        let host = self.host.borrow();
        let host: &dyn Host = &**host;
        let state = host.block_states().metadata().and_then(|meta| meta.default_state(meta.key(block)?).ok());
        state.and_then(|state| host.block_states().requires_correct_tool(state)) == Some(true)
    }

    fn tool_harvests(&self, item: &str, block: &str) -> Option<bool> {
        let host = self.host.borrow();
        let host: &dyn Host = &**host;
        let stack = ItemStack::new(host.item_key(&Identifier::parse(item).ok()?)?, 1)?;
        let meta = host.block_states().metadata()?;
        let state = meta.default_state(meta.key(block)?).ok()?;
        host.block_states().is_correct_tool_for_drops(&stack, state)
    }

    fn spill(&mut self, pos: Pos, block: &str) -> Result<(), Reason> {
        if block != crate::core::corpses::BLOCK {
            return Err(Reason::Refused("not a decal".into()));
        }
        let at = crate::core::spill_cell(self, pos).ok_or_else(|| Reason::Refused("no free floor".into()))?;
        let state = {
            let host = self.host.borrow();
            let states = host.block_states();
            states.metadata().and_then(|meta| meta.default_state(meta.key(block)?).ok())
        }
        .ok_or_else(|| Reason::Refused("unknown block".into()))?;
        let level = self.level;
        let host = &mut **self.host.get_mut();
        match level.set_block(host, at, state, BlockUpdateFlags::CLIENTS) {
            Ok(true) => Ok(()),
            _ => Err(Reason::Refused("decal refused".into())),
        }
    }

    // ---- REPAIR-RP2
    fn full_state(&self, p: Pos) -> Option<(String, Vec<(String, String)>)> {
        let host = self.host.borrow();
        let host: &dyn Host = &**host;
        let state = self.level.block_state(host, p)?;
        let id = state.block().id(host)?.to_owned();
        let mut props = Vec::new();
        let meta = host.block_states().metadata()?;
        state.visit_properties(&*meta, &mut |k, v| props.push((k.to_owned(), v.to_owned()))).ok()?;
        Some((id, props))
    }

    fn restore_block(&mut self, pos: Pos, block: &str, props: &[(String, String)]) -> bool {
        let level = self.level;
        let state = {
            let host = self.host.borrow();
            let host: &dyn Host = &**host;
            let held = level.block_state(host, pos).filter(|s| s.block().id(host) == Some(block));
            host.block_states().metadata().and_then(|meta| {
                let mut state = match held {
                    Some(state) => state,
                    None => meta.default_state(meta.key(block)?).ok()?,
                };
                for (k, v) in props {
                    state = meta.with(state, k, v).unwrap_or(state);
                }
                Some(state)
            })
        };
        let Some(state) = state else { return false };
        let host = &mut **self.host.get_mut();
        super::rooms::changed(pos);
        intend_state(&*host, pos, state);
        matches!(level.set_block(host, pos, state, BlockUpdateFlags::CLIENTS | BlockUpdateFlags::KNOWN_SHAPE), Ok(true))
    }

    fn join_block(&mut self, pos: Pos) {
        let level = self.level;
        let host = &mut **self.host.get_mut();
        let Some(state) = level.block_state(&*host, pos) else { return };
        if !state.block().id(&*host).is_some_and(crate::core::joins_neighbours) {
            return;
        }
        let Ok(joined) = level.update_from_neighbour_shapes(host, pos, state) else { return };
        if joined != state {
            intend_state(&*host, pos, joined);
            let _ = level.set_block(host, pos, joined, BlockUpdateFlags::CLIENTS | BlockUpdateFlags::KNOWN_SHAPE);
        }
    }

    fn chunk_ticking(&self, p: Pos) -> bool {
        let host = self.host.borrow();
        self.level.should_tick_blocks_at(&**host, p).unwrap_or(false)
    }
    // ---- end REPAIR-RP2

    // ---- FILTH-FL1
    fn filth_at(&self, p: Pos) -> Option<(crate::core::filth::Kind, u8)> {
        let host = self.host.borrow();
        let host: &dyn Host = &**host;
        let state = self.level.block_state(host, p)?;
        super::filth::read(host, state, state.block().id(host)?)
    }

    fn set_filth(&mut self, p: Pos, filth: Option<(crate::core::filth::Kind, u8)>) -> Result<(), Reason> {
        let level = self.level;
        super::filth::write(&mut **self.host.get_mut(), level, p, filth)
    }

    fn plain_air(&self, p: Pos) -> bool {
        let host = self.host.borrow();
        let host: &dyn Host = &**host;
        self.level.block_state(host, p).is_some_and(|s| host.block_states().is_air(s) == Some(true))
    }

    fn sturdy_top(&self, p: Pos) -> bool {
        let host = self.host.borrow();
        self.level.block_face_sturdy(&**host, p, BlockFace::Up, SupportType::Full) == Some(true)
    }
    // ---- end FILTH-FL1

    fn clear_block(&mut self, pos: Pos, id: &str) -> Result<(), Reason> {
        if self.block(pos).id() != Some(id) {
            return Err(Reason::Refused("not there".into()));
        }
        let state = {
            let host = self.host.borrow();
            let states = host.block_states();
            states.metadata().and_then(|meta| meta.default_state(meta.key("minecraft:air")?).ok())
        }
        .ok_or_else(|| Reason::Refused("no air".into()))?;
        // REPAIR-RP2: what falls after the colony's own removal is no damage.
        super::damage::excuse(pos);
        let level = self.level;
        let host = &mut **self.host.get_mut();
        match level.set_block(host, pos, state, BlockUpdateFlags::CLIENTS) {
            Ok(true) => Ok(()),
            _ => Err(Reason::Refused("block stays".into())),
        }
    }

    fn can_drop(&self) -> bool {
        self.host.borrow().transaction_matches(None)
    }

    fn spill_gear(&mut self, key: u128, at: Pos, apparel: &mut Vec<crate::core::garments::Garment>, _gear: &[crate::core::corpses::Gear]) -> Result<crate::core::corpses::Spilled, Reason> {
        if self.block(at) == BlockView::Unloaded {
            return Err(Reason::Unloaded);
        }
        // Inside a transaction a mod keeping an item out is only known at the commit.
        if !self.can_drop() {
            return Err(Reason::Refused("inside a transaction".into()));
        }
        let level = self.level;
        let p = [f64::from(at[0]) + 0.5, f64::from(at[1]) + 0.5, f64::from(at[2]) + 0.5];
        let mut made = apparel
            .iter()
            .map(|g| {
                let mut stack = self.stack_of(&crate::core::wardrobe::item_of(g), 1)?;
                let host = self.host.borrow();
                let _ = stack.set_custom_name(&**host, Some(&Text::literal(g.name())));
                Some(stack_quality::with_quality(&**host, stack, g.quality))
            })
            .collect::<Vec<_>>()
            .into_iter();
        let host = &mut **self.host.get_mut();
        let mut any = false;
        let all = spill_body(apparel, self.cargo, key, |_| made.next().flatten(), |stack| {
            let landed = matches!(level.spawn_item(host, p[0], p[1], p[2], stack, 10), Ok(Some(_)));
            any |= landed;
            landed
        });
        Ok(crate::core::corpses::Spilled { any, all })
    }

    fn revival_burst(&mut self, pos: Pos) {
        let level = self.level;
        super::revival::celebrate(&mut **self.host.get_mut(), level, pos);
    }

    fn lay_grave(&mut self, pos: Pos, facing: u8, name: &str, day: u64) -> Result<(), Reason> {
        let state = {
            let host = self.host.borrow();
            let states = host.block_states();
            states.metadata().and_then(|meta| meta.default_state(meta.key(crate::core::corpses::NAMED_GRAVE)?).ok())
        }
        .ok_or_else(|| Reason::Refused("unknown block".into()))?;
        let level = self.level;
        let host = &mut **self.host.get_mut();
        if !matches!(level.set_block(host, pos, state, BlockUpdateFlags::CLIENTS), Ok(true)) {
            return Err(Reason::Refused("gravestone refused".into()));
        }
        let facing = ["south", "west", "north", "east"][usize::from(facing % 4)];
        if let Err(e) = level.set_block_property(host, pos, "facing", facing, BlockUpdateFlags::CLIENTS) {
            log::warn!("foundry: gravestone facing at {pos:?}: {e:?}");
        }
        super::graves::inscribe(host, level, pos, name, day);
        Ok(())
    }

    fn container_quality(&self, p: Pos) -> Vec<(String, u8, u32)> {
        let mut tally: BTreeMap<(String, u8), u32> = BTreeMap::new();
        let mut host = self.host.borrow_mut();
        let host: &mut dyn ServerHost = &mut **host;
        if let Some(cap) = self.level.capability(host, &ITEMS, p, None) {
            for i in 0..cap.size(host) {
                let n = cap.amount(host, i);
                let Some(res) = (n > 0).then(|| cap.resource(host, i)).flatten() else { continue };
                let q = stack_quality::resource_quality(&res);
                if q != Quality::Normal {
                    if let Some(id) = item_id(host, &res) {
                        *tally.entry((id, q.index())).or_default() += n;
                    }
                }
            }
        }
        tally.into_iter().map(|((i, q), n)| (i, q, n)).collect()
    }

    fn storage_in_chunk(&self, chunk: [i32; 2]) -> Option<Vec<Pos>> {
        let x = chunk[0].checked_mul(16)?;
        let z = chunk[1].checked_mul(16)?;
        let positions = {
            let host = self.host.borrow();
            let host: &dyn Host = &**host;
            if !self.level.is_loaded(host, [x, 0, z]) {
                return None;
            }
            self.level.block_entities(host, [x, i32::MIN, z], [x.checked_add(16)?, i32::MAX, z.checked_add(16)?])?
                .into_iter().map(|e| e.pos).collect::<Vec<_>>()
        };
        Some(positions.into_iter().filter(|&p| self.is_colony_storage(p) && self.storage_members(p).into_iter().min() == Some(p)).collect())
    }

    fn is_colony_storage(&self, p: Pos) -> bool {
        super::still::storage(p, || self.read_colony_storage(p))
    }

    fn storage_members(&self, p: Pos) -> Vec<Pos> {
        super::still::members(p, || self.read_storage_members(p))
    }
    fn container(&self, p: Pos) -> Option<Counts> {
        self.contents(p, false, false)
    }

    fn slot_contents(&self, p: Pos, slots: &[u32]) -> Option<Counts> {
        let block = self.block_id(p).unwrap_or_default();
        let mut host = self.host.borrow_mut();
        let host: &mut dyn ServerHost = &mut **host;
        let cap = self.level.capability(host, &ITEMS, p, None)?;
        tell_bad_slots(&block, slots, cap.size(host));
        let listed = super::item_slots::Listed::whole(host, &*cap, slots)?;
        let mut counts = Counts::new();
        for i in 0..listed.size(host) {
            let n = listed.amount(host, i);
            if n == 0 {
                continue;
            }
            if let Some(res) = listed.resource(host, i)
                && let Some(id) = super::state::logical_item_id(host, &res)
            {
                learn_armour(host, &id, &res);
                *counts.entry(id).or_default() += n;
            }
        }
        Some(counts)
    }

    fn plain_container(&self, p: Pos) -> Option<Counts> {
        self.contents(p, true, false)
    }

    fn worn_container(&self, p: Pos) -> Option<Counts> {
        self.contents(p, false, true)
    }

    fn durability_left(&self, p: Pos, item: &str) -> Option<u32> {
        let mut host = self.host.borrow_mut();
        let host: &mut dyn ServerHost = &mut **host;
        let cap = self.level.capability(host, &ITEMS, p, None)?;
        let mut best: Option<u32> = None;
        for i in 0..cap.size(host) {
            if cap.amount(host, i) == 0 {
                continue;
            }
            let Some(res) = cap.resource(host, i) else { continue };
            if super::state::logical_item_id(host, &res).as_deref() == Some(item) {
                best = best.max(uses_left(host, &res));
            }
        }
        best
    }

    fn take_sturdiest(&mut self, c: ColonistId, from: Pos, face: Face, item: &str, n: u32) -> Result<u32, Reason> {
        self.take_matching(c, from, face, item, n, false, false, true)
    }

    fn worn_cargo(&self, c: ColonistId, item: &str) -> u32 {
        let Some(cargo) = self.uuids.get(&c).and_then(|uuid| self.cargo.get(uuid)) else { return 0 };
        let host = self.host.borrow();
        cargo.stacks.iter().filter(|s| s.is_damaged() && super::state::logical_item_id(&**host, &ItemResource::of(s)).as_deref() == Some(item)).map(|s| s.count()).sum()
    }

    fn take_worn(&mut self, c: ColonistId, from: Pos, face: Face, item: &str, n: u32) -> Result<u32, Reason> {
        self.take_matching(c, from, face, item, n, false, true, false)
    }

    fn plain_cargo(&self, c: ColonistId, item: &str) -> u32 {
        let Some(cargo) = self.uuids.get(&c).and_then(|uuid| self.cargo.get(uuid)) else { return 0 };
        let host = self.host.borrow();
        cargo.stacks.iter().filter(|s| super::loom::is_plain(s) && super::state::logical_item_id(&**host, &ItemResource::of(s)).as_deref() == Some(item)).map(|s| s.count()).sum()
    }

    fn has_room(&self, p: Pos, item: &str) -> bool {
        let mut host = self.host.borrow_mut();
        let host: &mut dyn ServerHost = &mut **host;
        let Some(cap) = self.level.capability(host, &ITEMS, p, None) else { return false };
        let Some(stack) = Identifier::parse(super::weapon_profiles::native_id(&*host, item)).ok().and_then(|id| host.item_key(&id)).and_then(|key| ItemStack::new(key, 1)) else { return false };
        let res = ItemResource::of(&stack);
        let mut room = false;
        // Always aborted: a probe only.
        let _ = host.transaction(|h, tx| -> Result<(), ()> {
            room = cap.insert(h, tx, &res, 1).unwrap_or(0) == 1;
            Err(())
        });
        room
    }

    fn furnace_slots(&self, p: Pos) -> Option<crate::core::furnace_orders::FurnaceSlots> {
        let mut host = self.host.borrow_mut();
        let host: &mut dyn ServerHost = &mut **host;
        let cap = self.level.capability(host, &ITEMS, p, None)?;
        if cap.size(host) != 3 {
            return None;
        }
        let mut read = |i: usize| -> Option<(String, u32)> {
            let n = cap.amount(host, i);
            let res = (n > 0).then(|| cap.resource(host, i)).flatten()?;
            Some((super::state::logical_item_id(host, &res)?, n))
        };
        Some(crate::core::furnace_orders::FurnaceSlots { input: read(0), fuel: read(1), output: read(2) })
    }

    fn max_stack(&self, item: &str) -> u32 {
        let native = super::weapon_profiles::native_id(&**self.host.borrow(), item);
        let Some(stack) = self.stack_of(native, 1) else { return 64 };
        let Some(id) = ComponentId::new("minecraft:max_stack_size") else { return 64 };
        let host = self.host.borrow();
        match ItemResource::of(&stack).value(&**host, &id) {
            Some(Tag::Int(n)) => super::stack_limits::slot_limit(item, u32::try_from(n).map_or(64, |n| n.max(1)), |tag| {
                let host: &dyn Host = &**host;
                Identifier::parse(tag).ok().and_then(|id| host.tags().key(&id)).is_some_and(|tag| stack.item().is_in_tag(host.tags(), tag.typed()) == Some(true))
            }),
            _ => 64,
        }
    }

    fn burn_ticks(&self, item: &str) -> Option<u32> {
        let host = self.host.borrow();
        let id = Identifier::parse(super::weapon_profiles::native_id(&**host, item)).ok()?;
        let ticks = host.item_burn_time(host.item_key(&id)?)?;
        u32::try_from(ticks).ok().filter(|&ticks| ticks > 0)
    }

    fn cargo_free_slots(&self, c: ColonistId) -> usize {
        let used = self.uuids.get(&c).and_then(|uuid| self.cargo.get(uuid)).map_or(0, |cargo| cargo.stacks.len());
        Cargo::SLOTS.saturating_sub(used)
    }

    fn cargo(&self, c: ColonistId) -> Counts {
        let Some(uuid) = self.uuids.get(&c) else { return Counts::new() };
        let host = self.host.borrow();
        self.cargo.get(uuid).map(|cargo| cargo.counts(&**host)).unwrap_or_default()
    }

    fn has_material_sculpture(&self, c: ColonistId, item: &str, material_id: &str) -> bool {
        let Some(cargo) = self.uuids.get(&c).and_then(|uuid| self.cargo.get(uuid)) else { return false };
        let host = self.host.borrow();
        find_material_sculpture(&**host, cargo, item, material_id).is_some()
    }

    fn cargo_overflow(&self, c: ColonistId) -> Vec<(String, Option<Vec<u8>>)> {
        let Some(cargo) = self.uuids.get(&c).and_then(|uuid| self.cargo.get(uuid)) else { return Vec::new() };
        let host = self.host.borrow();
        cargo.inv_overflow().iter().map(|stack| {
            let item = super::state::logical_item_id(&**host, &ItemResource::of(stack)).unwrap_or_default();
            let identity = overflow_identity(&**host, stack);
            (item, identity)
        }).collect()
    }

    fn put_overflow(&mut self, c: ColonistId, to: Pos, index: usize, identity: &[u8]) -> Result<u32, Reason> {
        let uuid = *self.uuids.get(&c).ok_or(Reason::Unloaded)?;
        let host = &mut **self.host.get_mut();
        let cargo = self.cargo.entry(uuid).or_default();
        let Some(stack) = cargo.inv_overflow().get(index) else { return Ok(0) };
        let current = overflow_identity(host, stack);
        if current.as_deref() != Some(identity) { return Ok(0); }
        let item = stack.item().id(host).ok_or(Reason::Unloaded)?;
        if crate::core::part_spoil::is_loose_part(item) {
            return Err(Reason::Refused("no container takes a body part".into()));
        }
        let cap = self.level.capability(host, &ITEMS, to, direction(Face::Up)).ok_or(Reason::NoStation)?;
        let moved = transfer_overflow(cargo, index, |res, count| {
            host.transaction(|h, tx| cap.insert(h, tx, res, count).map_err(|_| ())).unwrap_or(0)
        });
        if moved > 0 {
            super::lids::used(host, self.level, to, self.time);
        }
        Ok(moved)
    }

    fn take(&mut self, c: ColonistId, from: Pos, face: Face, item: &str, n: u32) -> Result<u32, Reason> {
        self.take_matching(c, from, face, item, n, false, false, false)
    }

    fn take_by_hand(&mut self, c: ColonistId, from: Pos, slots: &[u32], item: &str, n: u32) -> Result<u32, Reason> {
        let level = self.level;
        let uuid = *self.uuids.get(&c).ok_or(Reason::Unloaded)?;
        let cargo = self.cargo.entry(uuid).or_default();
        let host = &mut **self.host.get_mut();
        Ok(super::item_slots::take_by_hand(host, level, from, cargo, slots, item, n))
    }

    fn take_plain(&mut self, c: ColonistId, from: Pos, face: Face, item: &str, n: u32) -> Result<u32, Reason> {
        self.take_matching(c, from, face, item, n, true, false, false)
    }

    fn put(&mut self, c: ColonistId, to: Pos, face: Face, item: &str, n: u32) -> Result<u32, Reason> {
        self.put_stacks(c, to, face, item, n, false, None)
    }

    fn put_apart(&mut self, c: ColonistId, to: Pos, face: Face, item: &str, n: u32) -> Result<u32, Reason> {
        self.put_stacks(c, to, face, item, n, true, None)
    }

    fn put_slots(&mut self, c: ColonistId, to: Pos, slots: &[u32], face: Face, item: &str, n: u32, apart: bool) -> Result<u32, Reason> {
        self.put_stacks(c, to, face, item, n, apart, Some(slots))
    }

    fn take_slots(&mut self, c: ColonistId, from: Pos, slots: &[u32], item: &str, n: u32) -> Result<u32, Reason> {
        let level = self.level;
        let uuid = *self.uuids.get(&c).ok_or(Reason::Unloaded)?;
        let cargo = self.cargo.entry(uuid).or_default();
        let host = &mut **self.host.get_mut();
        let cap = level.capability(host, &ITEMS, from, None).ok_or(Reason::NoStation)?;
        let listed = super::item_slots::Listed { inner: &*cap, listed: slots };
        let mut moved = super::item_slots::take_from(host, &listed, cargo, item, n, false, false, false);
        if moved > 0 {
            super::lids::used(host, level, from, self.time);
        }
        if moved < n {
            // Presses in an inscriber, ingredients in an orb: the handler gives them up to nobody.
            moved += self.take_by_hand(c, from, slots, item, n - moved)?;
        }
        Ok(moved)
    }

    fn place(&mut self, c: ColonistId, pos: Pos, item: &str, yaw: Option<f32>, props: &[(String, String)]) -> Result<(), Reason> {
        if !super::townhall::crew_may_edit(pos, PermissionAction::PlaceBlocks) { return Err(Reason::Protected); }
        // Already there (a second try after the first went in): clicking again would merge a slab
        // into a double one or waste the item.
        if self.block(pos).id() == Some(item) {
            return Ok(());
        }
        // A click needs a supporting face within the colonist's reach.
        let Some((support, hit)) = self.support(pos, item.ends_with("_slab")) else {
            return Err(Reason::Refused("nothing to build against".into()));
        };
        let point = hit.point;
        block_work_preflight(self.eye(c), point, super::townhall::crew_may_edit(support, PermissionAction::PlaceBlocks))?;
        let stack = {
            let host = self.host.borrow();
            let host: &dyn Host = &**host;
            let uuid = *self.uuids.get(&c).ok_or(Reason::Unloaded)?;
            self.cargo.get_mut(&uuid).and_then(|cargo| cargo.take_one(host, item))
        }
        .ok_or_else(|| Reason::WaitingFor(item.to_owned()))?;
        let result = super::townhall::with_crew_edit(|| self.act_facing(c, PlayerAction::UseOn { hand: Hand::Main, pos: support, hit }, Some(stack.clone()), point, true, yaw));
        match result {
            Ok(r) => {
                self.keep(c, &r);
                match r.outcome {
                    // Only a block that is really there now counts (a click can be consumed by
                    // something else).
                    ActionOutcome::Consumed if matches!(self.block(pos), BlockView::Block { .. }) => {
                        // The blueprint's exact state (stairs upside down, a log on its side, a door's
                        // hinge), as MineColonies' builders place it.
                        let level = self.level;
                        let host = &mut **self.host.get_mut();
                        if let Some(state) = level.block_state(&*host, pos).and_then(|s| with_props(&*host, s, props)) {
                            intend_state(&*host, pos, state);
                        }
                        for (k, v) in props {
                            if let Err(e) = level.set_block_property(host, pos, k, v, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS) {
                                log::debug!("foundry: {item} at {pos:?}: {k}={v} refused: {e:?}");
                            }
                        }
                        Ok(())
                    }
                    ActionOutcome::Consumed => {
                        log::warn!("foundry: placing {item} at {pos:?} was consumed but placed nothing");
                        Err(Reason::Refused("nothing placed".into()))
                    }
                    other => {
                        log::debug!("foundry: placing {item} at {pos:?} gave {other:?}");
                        Err(Reason::Refused(format!("{other:?}")))
                    }
                }
            }
            Err(reason) => {
                let _ = self.retain_output(c, stack, false);
                Err(reason)
            }
        }
    }

    fn set_exact(&mut self, c: ColonistId, pos: Pos, item: &str, block: &str, yaw: Option<f32>, props: &[(String, String)]) -> Result<(), Reason> {
        if !super::townhall::crew_may_edit(pos, PermissionAction::PlaceBlocks) { return Err(Reason::Protected); }
        let hands = self.hands.ok_or_else(|| Reason::Refused("no crew hands".into()))?;
        let level = self.level;
        if matches!(exact_probe_with_hands(&mut **self.host.get_mut(), hands, pos, log::Level::Warn), Err(Reason::Protected)) {
            return Err(Reason::Protected);
        }
        let state = exact_build_state(&mut **self.host.get_mut(), level, pos, block, yaw, props)
            .ok_or_else(|| Reason::Refused("unknown block".into()))?;
        let stack = {
            let host = self.host.borrow();
            let host: &dyn Host = &**host;
            let uuid = *self.uuids.get(&c).ok_or(Reason::Unloaded)?;
            self.cargo.get_mut(&uuid).and_then(|cargo| cargo.take_one(host, item))
        }
        .ok_or_else(|| Reason::WaitingFor(item.to_owned()))?;
        let host = &mut **self.host.get_mut();
        // `setPlacedBy` puts up a door's upper half, a bed's head and a tall plant's top.
        intend_state(&*host, pos, state);
        match super::townhall::with_crew_edit(|| hands.place_block(host, level, pos, state, BlockFace::Up, true)) {
            Ok(()) => {
                super::rooms::changed(pos);
                Ok(())
            }
            Err(refusal) => {
                let _ = self.retain_output(c, stack, false);
                match refusal {
                    PlayerWorldRefusal::Unchanged => Ok(()),
                    PlayerWorldRefusal::Canceled => Err(Reason::Protected),
                    other => {
                        log::warn!("foundry: setting {block} at {pos:?} refused: {other:?}");
                        Err(Reason::Refused(format!("{other:?}")))
                    }
                }
            }
        }
    }

    fn place_material_sculpture(&mut self, c: ColonistId, pos: Pos, item: &str, material_id: &str, yaw: Option<f32>, props: &[(String, String)]) -> Result<(), Reason> {
        let point = [pos[0] as f64 + 0.5, pos[1] as f64 + 0.5, pos[2] as f64 + 0.5];
        block_work_preflight(self.eye(c), point, super::townhall::crew_may_edit(pos, PermissionAction::PlaceBlocks))?;
        match self.block(pos) {
            BlockView::Unloaded => return Err(Reason::Unloaded),
            BlockView::Air => {},
            BlockView::Block { .. } => return Err(Reason::Refused("something is in the way".into())),
        }
        let hands = self.hands.ok_or_else(|| Reason::Refused("no crew hands".into()))?;
        let level = self.level;
        exact_probe_with_hands(&mut **self.host.get_mut(), hands, pos, log::Level::Warn)?;
        let state = exact_build_state(&mut **self.host.get_mut(), level, pos, item, yaw, props)
            .ok_or_else(|| Reason::Refused("unknown block".into()))?;
        let stack = {
            let host = self.host.borrow();
            let uuid = *self.uuids.get(&c).ok_or(Reason::Unloaded)?;
            self.cargo.get_mut(&uuid).and_then(|cargo| take_material_sculpture(&**host, cargo, item, material_id))
        }.ok_or_else(|| Reason::WaitingFor(item.to_owned()))?;
        let host = &mut **self.host.get_mut();
        intend_state(&*host, pos, state);
        match super::townhall::with_crew_edit(|| hands.place_block(host, level, pos, state, BlockFace::Up, true)) {
            Ok(()) => { super::rooms::changed(pos); Ok(()) }
            Err(refusal) => {
                let _ = self.retain_output(c, stack, false);
                match refusal {
                    PlayerWorldRefusal::Unchanged => Ok(()),
                    PlayerWorldRefusal::Canceled => Err(Reason::Protected),
                    other => Err(Reason::Refused(format!("{other:?}"))),
                }
            }
        }
    }

    fn place_sound(&mut self, pos: Pos) {
        let level = self.level;
        let host = &mut **self.host.get_mut();
        let Some(state) = level.block_state(&*host, pos) else { return };
        let Some(sound) = host.block_states().sound(state) else { return };
        let (volume, pitch) = crate::core::construction::place_sound_levels(sound.volume, sound.pitch);
        let at = [f64::from(pos[0]) + 0.5, f64::from(pos[1]) + 0.5, f64::from(pos[2]) + 0.5];
        level.play_sound(host, sound.place.as_str(), at, SoundSource::Blocks, volume, pitch, None);
    }

    fn harvest(&mut self, c: ColonistId, pos: Pos) -> Result<(), Reason> {
        self.break_with(c, pos, None)
    }

    fn use_on(&mut self, c: ColonistId, pos: Pos, item: &str) -> Result<(), Reason> {
        // A tool may already be in the colonist's hand (ready_tool put it there): take it from cargo
        // or the hand, and put what's left back the same way.
        let (stack, to_hand) = self.take_tool(c, item).ok_or_else(|| Reason::WaitingFor(item.to_owned()))?;
        let point = [pos[0] as f64 + 0.5, pos[1] as f64 + 1.0, pos[2] as f64 + 0.5];
        let hit = BlockHit::new(point, [0, 1, 0], false);
        match self.act(c, PlayerAction::UseOn { hand: Hand::Main, pos, hit }, Some(stack.clone()), point, false) {
            Ok(r) => {
                self.return_tool(c, r.held.clone(), to_hand);
                let returned: Vec<ItemStack> = r.other.iter().cloned().collect();
                for s in returned {
                    let _ = self.retain_output(c, s, true);
                }
                if r.outcome == ActionOutcome::Consumed { Ok(()) } else { Err(Reason::Refused(format!("{:?}", r.outcome))) }
            }
            Err(reason) => {
                self.return_tool(c, Some(stack), to_hand);
                Err(reason)
            }
        }
    }

    fn eat(&mut self, c: ColonistId, item: &str) -> Result<u32, Reason> {
        let food = crate::core::food::portion(item, false).map(|(n, _)| n.round().max(1.0) as u32).ok_or(Reason::NoFood)?;
        let host = self.host.borrow();
        let host: &dyn Host = &**host;
        let uuid = *self.uuids.get(&c).ok_or(Reason::Unloaded)?;
        self.cargo.get_mut(&uuid).and_then(|cargo| cargo.take_one(host, item)).ok_or(Reason::NoFood)?;
        super::citizens::emit_action_cue(uuid, super::action_poses::ActionPose::Eat, self.time);
        Ok(food)
    }

    fn stew_effects(&self, c: ColonistId, item: &str) -> Vec<(String, i32)> {
        if item != "minecraft:suspicious_stew" {
            return Vec::new();
        }
        let Some(cargo) = self.uuids.get(&c).and_then(|uuid| self.cargo.get(uuid)) else { return Vec::new() };
        let host = self.host.borrow();
        let Some(i) = cargo.pick(&**host, item) else { return Vec::new() };
        let tag = ComponentId::new("minecraft:suspicious_stew_effects").and_then(|id| ItemResource::of(&cargo.stacks[i]).component(&id));
        let Some(Tag::List(list)) = tag else { return Vec::new() };
        list.iter()
            .filter_map(|entry| {
                let Tag::Compound(map) = entry else { return None };
                let Some(Tag::String(id)) = map.get(&JavaString::from("id")) else { return None };
                let ticks = match map.get(&JavaString::from("duration")) {
                    Some(Tag::Int(t)) => *t,
                    _ => 160,
                };
                Some((id.to_string().ok()?, ticks))
            })
            .collect()
    }

    fn apply_effect(&mut self, c: ColonistId, effect: &str, ticks: i32, amplifier: i32) {
        let Some(&entity) = self.entities.get(&c) else { return };
        let host = &mut **self.host.get_mut();
        let Some(living) = host.living(entity) else { return };
        if let Some(key) = host.effect_key(effect) {
            let _ = living.add_effect(host, &ActiveEffect::new(key, ticks, amplifier, false, true, true));
        }
    }

    fn sleep(&mut self, c: ColonistId, bed: Option<Pos>) -> Result<(), Reason> {
        let e = *self.entities.get(&c).ok_or(Reason::Unloaded)?;
        if let Some(b) = bed {
            self.back_to_own_bed(c, b);
        }
        let own = bed.map(|b| self.bed_halves(b));
        let host = &mut **self.host.get_mut();
        let living = host.living(e).ok_or(Reason::Unloaded)?;
        let ok = match bed {
            // The game refuses an occupied bed even to its own sleeper, which the sleep task is after a carry.
            Some(b) => living.sleeping_pos(&*host).is_some_and(|p| own.is_some_and(|own| own.contains(&p))) || living.start_sleeping(host, b),
            None => living.stop_sleeping(host),
        };
        if ok || bed.is_none() { Ok(()) } else { Err(Reason::NoBed) }
    }

    fn break_with(&mut self, c: ColonistId, pos: Pos, tool: Option<&str>) -> Result<(), Reason> {
        let point = [pos[0] as f64 + 0.5, pos[1] as f64 + 0.5, pos[2] as f64 + 0.5];
        let eye = self.eye(c).map(|eye| break_eye(eye, pos));
        let eye = block_work_preflight(eye, point, super::townhall::crew_may_edit(pos, PermissionAction::BreakBlocks))?;
        let (stack, to_hand) = match tool {
            Some(t) => {
                let (s, h) = self.take_block_action_tool(c, t).ok_or_else(|| Reason::NoTool(t.to_owned()))?;
                (Some(s), h)
            }
            None => (None, false),
        };
        let before = self.items_near(pos);
        let broke = super::townhall::with_crew_edit(|| self.act_from(eye, PlayerAction::BreakBlock { pos }, stack.clone(), point, false, None, true));
        let r = match broke {
            Ok(r) => r,
            Err(e) => {
                self.return_tool(c, stack, to_hand);
                return Err(e);
            }
        };
        self.return_tool(c, r.held.clone(), to_hand);
        let returned: Vec<ItemStack> = r.other.iter().cloned().collect();
        for s in returned {
            let _ = self.retain_output(c, s, true);
        }
        if r.outcome != ActionOutcome::Consumed {
            return Err(Reason::Refused(format!("{:?}", r.outcome)));
        }
        // The drops fell into the world: gather the ones at the block.
        self.gather(c, pos, &before);
        Ok(())
    }

    fn dig_env(&self, c: ColonistId, pos: Pos, held: Option<&str>) -> Option<crate::core::dig_time::DigEnv> {
        let hardness = self.hardness(pos)?;
        let mut env = crate::core::dig_time::DigEnv::plain(hardness);
        let enchanted = |stack: &ItemStack, id: &str| -> u32 {
            let Some(Tag::Compound(map)) = ComponentId::new("minecraft:enchantments").and_then(|cid| ItemResource::of(stack).component(&cid)) else { return 0 };
            match map.get(&JavaString::from(id)) {
                Some(Tag::Int(v)) => (*v).max(0) as u32,
                Some(Tag::Short(v)) => (*v).max(0) as u32,
                Some(Tag::Byte(v)) => (*v).max(0) as u32,
                _ => 0,
            }
        };
        if let Some(stack) = held.and_then(|item| self.peek_tool(c, item)) {
            let host = self.host.borrow();
            let host: &dyn Host = &**host;
            env.harvests = self.level.block_state(host, pos).and_then(|state| host.block_states().is_correct_tool_for_drops(&stack, state));
            env.tool_speed = self.level.block_break_speed(host, pos, Some(&stack));
            env.efficiency = enchanted(&stack, "minecraft:efficiency");
            env.tainted_slow = super::taint::percent(&stack, "speed");
        }
        let feet = self.colonist_pos(c)?;
        let below = [feet[0].floor() as i32, (feet[1] - 0.05).floor() as i32, feet[2].floor() as i32];
        env.on_ground = !self.is_water(below) && self.block(below) != BlockView::Air && feet[1] - (below[1] as f64) < 1.1;
        let eye = [feet[0].floor() as i32, (feet[1] + 1.62).floor() as i32, feet[2].floor() as i32];
        env.submerged = self.is_water(eye);
        let Some(living) = self.living(c) else { return Some(env) };
        let host = self.host.borrow();
        let host: &dyn Host = &**host;
        let amplifier = |id: &str| host.effect_key(id).and_then(|key| living.effect(host, key)).map(|e| e.amplifier);
        env.break_speed = living.attribute_value(host, "minecraft:block_break_speed").map_or(1.0, |v| v as f32);
        env.haste = amplifier("minecraft:haste");
        env.fatigue = amplifier("minecraft:mining_fatigue");
        let head = living.with_equipment(host, EquipmentSlot::Head, |v| v.project()).flatten();
        env.aqua_affinity = head.is_some_and(|s| enchanted(&s, "minecraft:aqua_affinity") > 0);
        if held.is_none() {
            env.tainted_slow = living.with_equipment(host, EquipmentSlot::MainHand, |v| v.project()).flatten().map_or(0, |s| super::taint::percent(&s, "speed"));
        }
        Some(env)
    }

    fn set_active_mining_skill(&mut self, skill: Option<u32>) {
        super::ores::set_active_mining_skill(skill);
    }

    fn equipment(&self, c: ColonistId) -> BTreeMap<Slot, String> {
        let mut out = BTreeMap::new();
        let Some(living) = self.living(c) else { return out };
        let host = self.host.borrow();
        let host: &dyn Host = &**host;
        for slot in [Slot::Head, Slot::Chest, Slot::Legs, Slot::Feet, Slot::MainHand, Slot::OffHand] {
            if let Some(Some(stack)) = living.with_equipment(host, slot_of(slot), |v| v.project()) {
                if let Some(id) = super::state::logical_item_id(host, &ItemResource::of(&stack)) {
                    out.insert(slot, id);
                }
            }
        }
        out
    }

    fn melee_attack_pace(&self, c: ColonistId) -> u64 {
        let Some(living) = self.living(c) else { return crate::core::camp::attack_pace(None) };
        let host = self.host.borrow();
        let host: &dyn Host = &**host;
        let Some(stack) = living.with_equipment(host, EquipmentSlot::MainHand, |v| v.project()) else {
            return crate::core::camp::attack_pace(None);
        };
        super::weapon_stats::melee_pace(host, living, stack.as_ref()).unwrap_or_else(|_| {
            crate::core::camp::attack_pace(stack.as_ref().and_then(|s| s.item().id(host)))
        })
    }

    fn tainted_worn(&self, c: ColonistId) -> BTreeSet<Slot> {
        let Some(living) = self.living(c) else { return Default::default() };
        let host = self.host.borrow();
        let host: &dyn Host = &**host;
        Slot::ARMOUR
            .into_iter()
            .chain([Slot::MainHand, Slot::OffHand])
            .filter(|s| living.with_equipment(host, slot_of(*s), |v| v.project()).flatten().is_some_and(|s| stack_quality::resource_tainted(&ItemResource::of(&s))))
            .collect()
    }

    fn tainted_in(&self, pos: Pos, item: &str) -> u32 {
        let mut host = self.host.borrow_mut();
        let host: &mut dyn ServerHost = &mut **host;
        let Some(cap) = self.level.capability(host, &ITEMS, pos, None) else { return 0 };
        let mut n = 0;
        for i in 0..cap.size(host) {
            let Some(res) = cap.resource(host, i) else { continue };
            if stack_quality::resource_tainted(&res) && item_id(host, &res).as_deref() == Some(item) {
                n += cap.amount(host, i);
            }
        }
        n
    }

    fn tainted_cargo(&self, c: ColonistId, item: &str) -> u32 {
        let Some(cargo) = self.uuids.get(&c).and_then(|u| self.cargo.get(u)) else { return 0 };
        let host = self.host.borrow();
        let tainted = |s: &&ItemStack| s.item().id(&**host) == Some(item) && stack_quality::resource_tainted(&ItemResource::of(s));
        cargo.stacks.iter().filter(tainted).map(ItemStack::count).sum()
    }

    fn equip(&mut self, c: ColonistId, slot: Slot, item: Option<&str>) -> Result<(), Reason> {
        let r = self.equip_inner(c, slot, item);
        super::state::trace(format!("t={} c{} equip {slot:?} {item:?} -> {r:?}", self.time, c.0));
        r
    }

    fn stow_ranged_for_melee(&mut self, c: ColonistId, melee: &str) -> Result<(), Reason> {
        let uuid = *self.uuids.get(&c).ok_or(Reason::Unloaded)?;
        if self.cargo.get(&uuid).is_some_and(|cargo| cargo.stowed_ranged.is_some()) {
            return Err(Reason::Refused("ranged weapon already stowed".into()));
        }
        let living = self.living(c).ok_or(Reason::Unloaded)?;
        let held = living.with_equipment(&**self.host.borrow(), EquipmentSlot::MainHand, |v| v.project())
            .flatten().ok_or_else(|| Reason::Refused("no ranged weapon equipped".into()))?;
        let resource = ItemResource::of(&held);
        self.equip_inner(c, Slot::MainHand, Some(melee))?;
        self.cargo.entry(uuid).or_default().stowed_ranged = Some(resource);
        Ok(())
    }

    fn restore_stowed_ranged(&mut self, c: ColonistId) -> Result<(), Reason> {
        let uuid = *self.uuids.get(&c).ok_or(Reason::Unloaded)?;
        let resource = self.cargo.get_mut(&uuid).and_then(super::state::Cargo::stowed_bow)
            .ok_or_else(|| Reason::Refused("no ranged weapon stowed".into()))?;
        let id = super::state::logical_item_id(&**self.host.borrow(), &resource).ok_or_else(|| Reason::Refused("unknown ranged weapon".into()))?;
        self.equip_choice(c, Slot::MainHand, Some(EquipmentChoice::Exact(&resource, &id)))?;
        self.cargo.entry(uuid).or_default().stowed_ranged = None;
        Ok(())
    }

    fn stowed_ranged(&self, c: ColonistId) -> Option<String> {
        let uuid = self.uuids.get(&c)?;
        let resource = self.cargo.get(uuid)?.stowed_ranged.as_ref()?;
        super::state::logical_item_id(&**self.host.borrow(), resource)
    }

    fn health(&self, c: ColonistId) -> Option<(f32, f32)> {
        let living = self.living(c)?;
        let host = self.host.borrow();
        Some((living.health(&**host)?, living.max_health(&**host)?))
    }

    /// Drains typed hits recorded from `living_damage_post` (such as fire/lava burns) first;
    /// otherwise falls back to polling entity health every 20 ticks for untyped `minecraft:generic` blows.
    fn drain_hits(&mut self, c: ColonistId) -> Vec<Hit> {
        let (Some(&uuid), Some(living)) = (self.uuids.get(&c), self.living(c)) else { return Vec::new() };
        let Some(now_hp) = ({
            let host = self.host.borrow();
            living.health(&**host)
        }) else {
            return Vec::new();
        };
        let typed = COLONIST_TYPED_HITS
            .lock()
            .ok()
            .and_then(|mut g| g.as_mut().and_then(|m| m.remove(&uuid)))
            .unwrap_or_default();
        if !typed.is_empty() {
            if let Ok(mut guard) = LAST_HEALTH.lock() {
                guard.get_or_insert_with(HashMap::new).insert(uuid, (self.time, now_hp));
            }
            return typed;
        }
        let Ok(mut guard) = LAST_HEALTH.lock() else { return Vec::new() };
        let seen = guard.get_or_insert_with(HashMap::new).entry(uuid).or_insert((self.time, now_hp));
        if self.time >= seen.0 && self.time < seen.0 + POLL_EVERY {
            return Vec::new();
        }
        let drop = seen.1 - now_hp;
        *seen = (self.time, now_hp);
        if drop > 0.01 {
            vec![Hit { raw: drop, fin: drop, source: "minecraft:generic".into(), weapon: None, attacker: None, part: None, ray: None, height: None, aim: None, from: None, struck_as: None }]
        } else {
            Vec::new()
        }
    }

    fn armour(&self, c: ColonistId) -> Option<crate::core::body_armour::Armour> {
        let living = self.living(c)?;
        let host = self.host.borrow();
        Some(super::armour_data::worn_pieces(&**host, living))
    }

    fn wear_armour(&mut self, c: ColonistId, part: crate::core::body::Kind, damage: f32) {
        let Some(living) = self.living(c) else { return };
        let level = self.level;
        super::armour_data::wear_struck(&mut **self.host.get_mut(), level, living, part, damage);
    }

    fn penetration(&self, hit: &Hit) -> f32 {
        super::weapon_profiles::hit_penetration(hit)
    }

    fn hit_kind(&self, hit: &Hit) -> crate::core::body::HitKind {
        super::damage_types::classify(hit)
    }

    /// The body lives (`on`): the entity's lethal hits are clamped to 1 health left (`living_damage_pre`)
    /// and its death is cancelled and healed (`living_death`). Off before the body's own kill.
    fn protect_from_death(&mut self, c: ColonistId, on: bool) -> bool {
        let Some(e) = self.entities.get(&c) else { return false };
        super::set_protected(e.id().get() as i32, on);
        true
    }

    /// Lays the downed colonist in the bed through `living_start_sleeping`; where the game refuses (false),
    /// it falls back to the camp's sleep and logs it.
    fn lay_in_bed(&mut self, c: ColonistId, bed: Pos) -> Result<(), Reason> {
        let e = *self.entities.get(&c).ok_or(Reason::Unloaded)?;
        let host = &mut **self.host.get_mut();
        let living = host.living(e).ok_or(Reason::Unloaded)?;
        if living.start_sleeping(host, bed) {
            return Ok(());
        }
        log::warn!("foundry: living_start_sleeping refused for colonist c{} at {bed:?}; falling back to sleep", c.0);
        super::state::trace(format!("t={} c{} lay_in_bed refused at {bed:?}, fell back to sleep", self.time, c.0));
        self.sleep(c, Some(bed))
    }

    fn set_health(&mut self, c: ColonistId, health: f32) -> bool {
        let (Some(&uuid), Some(living)) = (self.uuids.get(&c), self.living(c)) else { return false };
        let host = &mut **self.host.get_mut();
        let ok = living.set_health(host, health);
        if ok {
            if let Ok(mut guard) = LAST_HEALTH.lock() {
                guard.get_or_insert_with(HashMap::new).insert(uuid, (self.time, health));
            }
        }
        ok
    }

    /// Writes the walk speed attribute for `factor` times a healthy colonist's pace (`speed_attribute`).
    /// From the colonist's fixed base, not the last value: the attribute is saved with the entity.
    fn set_move_speed(&mut self, c: ColonistId, factor: f32) -> bool {
        let (Some(&uuid), Some(living)) = (self.uuids.get(&c), self.living(c)) else { return false };
        let Ok(mut guard) = LAST_MOVE_SPEED.lock() else { return false };
        let cache = guard.get_or_insert_with(HashMap::new);
        let host = &mut **self.host.get_mut();
        let live = living.attribute_base(&*host, MOVE_SPEED);
        apply_move_speed(cache, uuid, factor, live, |want| living.set_attribute_base(host, MOVE_SPEED, want))
    }

    /// A low box for a colonist on the ground (`prone.rs`); a crawler neither jumps (so climbs nothing a
    /// step does not) nor paths through water. The last written jump strength is cached per UUID because
    /// modded entities lack a catalog live-attribute supplier.
    fn set_downed_body(&mut self, c: ColonistId, prone: bool, crawling: bool) {
        let Some(&e) = self.entities.get(&c) else { return };
        super::prone::lie(&mut super::prone::Mob { host: &mut **self.host.get_mut(), entity: e }, prone, crawling);
        super::prone::mark(&mut **self.host.get_mut(), e, prone && !crawling);
        let (Some(&uuid), Some(living)) = (self.uuids.get(&c), self.living(c)) else { return };
        let Ok(mut guard) = LAST_JUMP_STRENGTH.lock() else { return };
        let cache = guard.get_or_insert_with(HashMap::new);
        let host = &mut **self.host.get_mut();
        let live = living.attribute_base(&*host, JUMP_STRENGTH);
        let water_malus = apply_jump_strength(cache, uuid, crawling, live, |want| {
            living.set_attribute_base(host, JUMP_STRENGTH, want)
        });
        // The path costs are not saved: a crawler's are written again after a reload too.
        if let Some(malus) = water_malus {
            if let Some(mob) = host.mob(e) {
                let _ = mob.set_pathfinding_malus(host, PathType::Water, malus);
            }
        }
    }

    /// HEALTH_BOOST: one permanent `max_health` modifier with a stable id, replaced when the bonus changes
    /// (never stacked) and removed at 0. The last bonus written per entity is remembered, so an unchanged
    /// one costs no host call.
    fn set_health_bonus(&mut self, c: ColonistId, bonus: f32) -> bool {
        let (Some(&uuid), Some(living)) = (self.uuids.get(&c), self.living(c)) else { return false };
        let Ok(mut guard) = HEALTH_BONUS.lock() else { return false };
        let applied = guard.get_or_insert_with(HashMap::new);
        let last = applied.get(&uuid).copied().unwrap_or(0.0);
        if (last - bonus).abs() < 1e-6 {
            return true;
        }
        let Ok(id) = Identifier::parse(HEALTH_BOOST_ID) else { return false };
        let host = &mut **self.host.get_mut();
        let ok = if bonus <= 0.0 {
            // Nothing to remove is also fine: the entity never had it (a reload dropped the cache).
            living.remove_attribute_modifier(host, MAX_HEALTH, &id) || last <= 0.0
        } else {
            living.replace_attribute_modifier(host, MAX_HEALTH, AttributeModifier::new(id, f64::from(bonus), AttributeOperation::AddValue), ModifierLifetime::Permanent)
        };
        if ok {
            applied.insert(uuid, bonus.max(0.0));
        }
        ok
    }

    fn show_totem(&mut self, c: ColonistId) {
        let Some(&entity) = self.entities.get(&c) else { return };
        let host = &mut **self.host.get_mut();
        let Some(living) = host.living(entity) else { return };
        let _ = entity.extinguish_fire(host);
        let _ = living.remove_all_effects(host);
        for (id, ticks, amplifier) in [
            ("minecraft:regeneration", 900, 1),
            ("minecraft:absorption", 100, 1),
            ("minecraft:fire_resistance", 800, 0),
        ] {
            if let Some(key) = host.effect_key(id) {
                let _ = living.add_effect(host, &ActiveEffect::new(key, ticks, amplifier, false, true, true));
            }
        }
        let _ = entity.broadcast_event(host, 35);
    }

    fn kill(&mut self, c: ColonistId, cause: &Line) -> Result<(), Reason> {
        let entity = *self.entities.get(&c).ok_or(Reason::Unloaded)?;
        super::state::trace(format!("t={} c{} killed by its body: {}", self.time, c.0, cause.to_english()));
        let host = &mut **self.host.get_mut();
        entity.kill(host).map(|_| ()).map_err(|_| Reason::Refused("couldn't kill".into()))
    }

    fn treat(&mut self, healer: ColonistId, patient: ColonistId, item: &str, amount: f32) -> Result<(), Reason> {
        let living = self.living(patient).ok_or(Reason::Unloaded)?;
        self.consume(healer, item)?;
        let host = &mut **self.host.get_mut();
        if living.heal(host, amount) { Ok(()) } else { Err(Reason::Refused("couldn't heal".into())) }
    }

    // ---- ANIMALS: one call each into `engine::animals`.

    fn animal_def(&self, kind: &str) -> Option<crate::core::animals::data::AnimalDef> {
        super::animals::def(&**self.host.borrow(), kind)
    }

    fn animal_data(&self, handle: u64) -> Option<crate::core::animals::AnimalData> {
        let e = self.creature(handle)?;
        super::animals::read(&mut **self.host.borrow_mut(), e)
    }

    fn set_animal_data(&mut self, handle: u64, data: &crate::core::animals::AnimalData) -> bool {
        let Some(e) = self.creature(handle) else { return false };
        super::animals::write(&mut **self.host.get_mut(), e, data)
    }

    fn mark_kill(&mut self, handle: u64, corpse: bool) {
        if let Some(e) = self.creature(handle) {
            super::animals::corpse::mark_kill(&mut **self.host.get_mut(), e, corpse);
        }
    }

    fn tame_animal(&mut self, c: ColonistId, handle: u64, item: &str, sure: bool) -> Result<bool, Reason> {
        let e = self.animal(handle)?;
        super::animals::tame::attempt(self, c, e, item, sure)
    }

    fn train_animal(&mut self, c: ColonistId, handle: u64, item: &str, trainable: crate::core::animals::Trainable) -> Result<bool, Reason> {
        let e = self.animal(handle)?;
        super::animals::train::attempt(self, c, e, item, trainable)
    }

    fn feed_animal(&mut self, c: ColonistId, handle: u64, item: &str) -> Result<(), Reason> {
        let e = self.animal(handle)?;
        super::animals::hunger::feed(self, c, e, item)
    }

    fn stock_feed(&mut self, c: ColonistId, pos: Pos, item: &str, count: u32) -> Result<u32, Reason> {
        super::animals::hunger::stock(self, c, pos, item, count)
    }

    fn gather_product(&mut self, c: ColonistId, handle: u64, product: u8, item: &str) -> Result<(), Reason> {
        let e = self.animal(handle)?;
        super::animals::gather::gather(self, c, e, product, item)
    }

    fn leash_animal(&mut self, c: ColonistId, handle: u64, on: bool) -> Result<(), Reason> {
        let e = self.animal(handle)?;
        super::animals::pens::leash(self, c, e, on)
    }

    fn holds_lead(&self, c: ColonistId, handle: u64) -> bool {
        let (Some(animal), Some(&holder)) = (self.creature(handle), self.entities.get(&c)) else { return false };
        let host = self.host.borrow();
        matches!(animal.leash_holder(&**host), Some(LeashHolder::Entity(e)) if e == holder)
    }

    fn creature_pos(&self, handle: u64) -> Option<Vec3> {
        let entity = self.creature(handle)?;
        entity.position(&**self.host.borrow())
    }

    fn take_opened_ways(&mut self, c: ColonistId) -> Vec<Pos> {
        let Some(&e) = self.entities.get(&c) else { return Vec::new() };
        super::pathing::take_opened(&**self.host.borrow(), self.level, e)
    }

    fn walk_animal(&mut self, handle: u64, to: Pos) {
        if let Some(e) = self.creature(handle) {
            super::animals::pens::walk(self, e, to);
        }
    }

    fn animal_busy(&self, handle: u64) -> bool {
        self.creature(handle).is_some_and(|e| super::animals::trained::is_busy(e.id().get()) || super::animals::pens::on_lead(e.leash_holder(&**self.host.borrow())))
    }

    fn shut_way(&mut self, p: Pos) -> bool {
        super::pathing::shut(&mut **self.host.get_mut(), self.level, p)
    }

    fn shut_by_colonist(&self, p: Pos) -> bool {
        super::pathing::shut_lately(&**self.host.borrow(), self.level, p)
    }

    fn open_way(&mut self, p: Pos) -> bool {
        super::pathing::open(&mut **self.host.get_mut(), self.level, p)
    }

    fn slaughter_animal(&mut self, c: ColonistId, handle: u64) -> Result<(), Reason> {
        let e = self.animal(handle)?;
        super::animals::butcher::slaughter(self, c, e)
    }

    fn animal_hitbox(&self, handle: u64) -> Option<[f32; 2]> {
        let entity = self.creature(handle)?;
        let host = self.host.borrow();
        let host: &dyn Host = &**host;
        entity.dimensions(host).map(|[width, height]| [width as f32, height as f32])
    }

    fn carry_animal(&mut self, c: ColonistId, handle: u64, to: Option<Pos>) -> Result<(), Reason> {
        let e = self.animal(handle)?;
        super::animals::carry::carry(self, c, e, to)
    }

    fn butcher_animal(&mut self, c: ColonistId, handle: u64, table: Pos, factor: f32) -> Result<(), Reason> {
        let e = self.animal(handle)?;
        super::animals::butcher::butcher(self, c, e, table, factor)
    }

    fn restrict_animal(&mut self, handle: u64, area: Option<(Pos, i32)>) {
        if let Some(e) = self.creature(handle) {
            super::animals::pens::restrict(self, e, area);
        }
    }

    fn release_animal(&mut self, handle: u64) {
        if let Some(e) = self.creature(handle) {
            super::animals::tame::release(&mut **self.host.get_mut(), e);
        }
    }

    fn pack_load(&mut self, handle: u64, from: Pos, item: &str, count: u32) -> Result<u32, Reason> {
        let e = self.animal(handle)?;
        let level = self.level;
        let host = &mut **self.host.get_mut();
        let kind = e.kind(&*host).and_then(|k| k.id(&*host)).map(|n| n.as_str().to_owned()).unwrap_or_default();
        let mut data = super::animals::read(host, e).unwrap_or_default();
        let slots = super::animals::def(&*host, &kind)
            .map(|def| crate::core::mobs::pack::effective_pack_slots(&def, data.breed))
            .unwrap_or(0);
        if slots == 0 {
            return Err(Reason::Refused("not a pack animal".into()));
        }
        let key = if data.pack_key != 0 {
            data.pack_key
        } else {
            let uuid = e.uuid(host).ok_or_else(|| Reason::Refused("no animal uuid".into()))?;
            super::mobs::pack::pack_key_of(uuid)
        };
        let Some(cap) = level.capability(host, &ITEMS, from, direction(Face::Up)) else {
            return Err(Reason::Refused("no source container".into()));
        };
        let entry = self.cargo.entry(key).or_default();
        let mut moved = 0u32;
        for i in 0..cap.size(host) {
            if moved >= count || entry.stacks.len() >= usize::from(slots) {
                break;
            }
            let Some(res) = cap.resource(host, i) else { continue };
            if item_id(host, &res).as_deref() != Some(item) {
                continue;
            }
            let want = (count - moved).min(64);
            let got = host.transaction(|h, tx| cap.extract(h, tx, &res, want).map_err(|_| ())).unwrap_or(0);
            if got > 0 {
                if let Some(stack) = res.to_stack(got) {
                    entry.stacks.push(stack);
                    moved += got;
                }
            }
        }
        if moved > 0 && data.pack_key == 0 {
            data.pack_key = key;
            let _ = super::animals::write(host, e, &data);
        }
        if moved > 0 {
            super::lids::used(host, level, from, self.time);
        }
        Ok(moved)
    }

    fn pack_unload(&mut self, handle: u64, to: Pos) -> Result<u32, Reason> {
        let e = self.animal(handle)?;
        let level = self.level;
        let host = &mut **self.host.get_mut();
        let data = super::animals::read(host, e).unwrap_or_default();
        if data.pack_key == 0 {
            return Ok(0);
        }
        let Some(cargo) = self.cargo.remove(&data.pack_key) else {
            return Ok(0);
        };
        let Some(cap) = level.capability(host, &ITEMS, to, direction(Face::Up)) else {
            self.cargo.insert(data.pack_key, cargo);
            return Err(Reason::Refused("no destination container".into()));
        };
        let mut moved = 0u32;
        let mut leftover = Vec::new();
        for mut stack in cargo.stacks {
            let res = ItemResource::of(&stack);
            let want = stack.count();
            let put = host.transaction(|h, tx| cap.insert(h, tx, &res, want).map_err(|_| ())).unwrap_or(0);
            moved += put;
            if put < want {
                let _ = stack.set_count(want - put);
                leftover.push(stack);
            }
        }
        if !leftover.is_empty() {
            self.cargo.insert(data.pack_key, super::state::Cargo { stacks: leftover, ..Default::default() });
        }
        if moved > 0 {
            super::lids::used(host, level, to, self.time);
        }
        Ok(moved)
    }

    fn is_desert(&self, pos: Pos) -> bool {
        let host = self.host.borrow();
        self.level
            .biome_at(&**host, pos)
            .is_some_and(|b| b.contains("desert") || b.contains("badlands"))
    }

    fn terrain_at(&self, p: Pos) -> Option<crate::core::caravan::Terrain> {
        let host = self.host.borrow();
        let host: &dyn Host = &**host;
        // Unloaded land is asked of the generator: one sample, no chunk is made.
        let biome = self.level.biome_at(host, p).or_else(|| {
            let one = BiomeSearch::new(p, 0, 1, 4096);
            self.level.find_closest_biome(host, "#minecraft:is_overworld", one).map(|found| found.biome)
        })?;
        Some(crate::core::caravan_route::terrain_of_biome(&biome))
    }

    fn set_saddlebags(&mut self, uuid: u128, on: bool) -> bool {
        let level = self.level;
        let host = &mut **self.host.get_mut();
        let Some(entity) = level.entity_by_uuid(&*host, EntityUuid(uuid)) else { return false };
        super::mobs::pack::set_saddlebags(host, entity, on)
    }

    fn spawn_caravan_animal(&mut self, kind: &str, at: Vec3, leader: u128) -> Result<u128, ()> {
        let level = self.level;
        let host = &mut **self.host.get_mut();
        super::mobs::pack::spawn_caravan_animal(host, level, kind, at, leader)
    }

    fn colony_golems(&self, colony_id: u32, claim: &crate::core::claims::Claim) -> Vec<(u64, String, Vec3, f32, f32)> {
        let mut host = self.host.borrow_mut();
        let golems = super::mobs::golems::colony_golems(&mut **host, self.level, colony_id, claim);
        let mut known = self.known.borrow_mut();
        golems
            .into_iter()
            .map(|(_, uuid, kind, pos, health, max_health)| {
                let handle = creature_handle(uuid);
                known.insert(handle, uuid);
                (handle, kind, pos, health, max_health)
            })
            .collect()
    }

    fn build_golem(&mut self, c: ColonistId, colony_id: u32, claim: &crate::core::claims::Claim, kind: crate::core::mobs::GolemKind, pos: Pos) -> Result<(), Reason> {
        let uuid = *self.uuids.get(&c).ok_or(Reason::Unloaded)?;
        let staged = {
            let host = self.host.borrow();
            let host: &dyn Host = &**host;
            let cargo = self.cargo.get(&uuid).ok_or(Reason::Unloaded)?;
            let mut staged = Cargo { stacks: cargo.stacks.clone(), ..Default::default() };
            for &(item, count) in crate::core::mobs::golems::materials(kind) {
                for _ in 0..count {
                    staged.take_one(host, item).ok_or_else(|| Reason::WaitingFor(item.into()))?;
                }
            }
            staged
        };
        let level = self.level;
        let host = &mut **self.host.get_mut();
        super::mobs::golems::spawn_colony_golem(host, level, colony_id, claim, kind, pos)?;
        if let Some(cargo) = self.cargo.get_mut(&uuid) {
            cargo.stacks = staged.stacks;
        }
        Ok(())
    }

    fn repair_golem(&mut self, c: ColonistId, target: u64, amount: f32) -> Result<(), Reason> {
        let golem_uuid = self.known.borrow().get(&target).copied().ok_or(Reason::Unloaded)?;
        let uuid = *self.uuids.get(&c).ok_or(Reason::Unloaded)?;
        let staged = {
            let host = self.host.borrow();
            let host: &dyn Host = &**host;
            let cargo = self.cargo.get(&uuid).ok_or(Reason::Unloaded)?;
            let mut staged = Cargo { stacks: cargo.stacks.clone(), ..Default::default() };
            staged
                .take_one(host, crate::core::mobs::golems::IRON_INGOT)
                .ok_or_else(|| Reason::WaitingFor(crate::core::mobs::golems::IRON_INGOT.into()))?;
            staged
        };
        let level = self.level;
        let host = &mut **self.host.get_mut();
        if super::mobs::golems::repair_colony_golem(host, level, golem_uuid, amount)? {
            if let Some(cargo) = self.cargo.get_mut(&uuid) {
                cargo.stacks = staged.stacks;
            }
        }
        Ok(())
    }

    fn bodies_in(&self, min: Pos, max: Pos) -> Vec<crate::core::defences::Body> {
        let mut host = self.host.borrow_mut();
        super::defences::bodies(&mut **host, self.level, min, max)
    }

    fn clear_between(&self, from: crate::core::Vec3, to: crate::core::Vec3) -> bool {
        let host = self.host.borrow();
        self.level.line_of_sight(&**host, from, to) == Some(true)
    }

    fn creatures(&self, around: Pos, radius: i32) -> Vec<Creature> {
        let r = radius as f64;
        let min = [around[0] as f64 - r, around[1] as f64 - 8.0, around[2] as f64 - r];
        let max = [around[0] as f64 + r + 1.0, around[1] as f64 + 9.0, around[2] as f64 + r + 1.0];
        let mut seen = Vec::new();
        {
            let host = self.host.borrow();
            let host: &dyn Host = &**host;
            let _ = self.level.visit_entities_in(host, min, max, &mut |e| {
                if e.is_alive(host) != Some(true) || host.living(e).is_none() {
                    return std::ops::ControlFlow::Continue(());
                }
                let kind = e.kind(host).and_then(|k| k.id(host)).map(|n| n.as_str().to_owned()).unwrap_or_default();
                let def = super::animals::def(host, &kind);
                let cat = e.classification(host);
                let is_monster = matches!(cat, Some(MobCategory::Monster));
                let is_creature = matches!(cat, Some(MobCategory::Creature));
                if !crate::core::animals::data::is_tracked_creature(is_monster, is_creature, def.as_ref()) {
                    return std::ops::ControlFlow::Continue(());
                }
                if let Some(pos) = e.position(host) {
                    let hostile = crate::core::animals::data::is_hostile(is_monster, def.as_ref());
                    let woolly = crate::core::animals::data::is_woolly(&kind, def.as_ref());
                    seen.push((e, hostile, pos, kind, woolly));
                }
                std::ops::ControlFlow::Continue(())
            });
        }
        let mut host = self.host.borrow_mut();
        let host: &mut dyn ServerHost = &mut **host;
        let mut known = self.known.borrow_mut();
        if known.len() > 4096 {
            known.clear();
        }
        let mut out = Vec::new();
        for (e, hostile, pos, kind, woolly) in seen {
            let flags = super::animals::table::get(e.id().get());
            let Some(uuid) = e.uuid(host) else { continue };
            let handle = creature_handle(uuid);
            known.insert(handle, uuid);
            let crate::core::animals::Flags { tamed, downed, corpse, baby, owner, calm, mad, loot, .. } = flags;
            let prey = crate::core::mobs::piglins::is_piglin(&kind).then(|| super::mobs::piglins::prey_of(host, e)).flatten();
            let woolly = woolly && !e.nbt(host).is_some_and(|nbt| super::animals::gather::is_shorn(&nbt));
            out.push(Creature { handle, kind, pos, hostile, can_breed: !hostile && !baby, woolly, tamed, downed, corpse, baby, owner, calm, mad, carrying_loot: loot, prey });
        }
        out
    }

    fn cure_patients_in_claim(&self, claim: &crate::core::claims::Claim) -> Vec<Creature> {
        let mut host = self.host.borrow_mut();
        let Ok(patients) = super::mobs::cure::downed_in_claim(&mut **host, self.level, claim) else {
            return Vec::new();
        };
        let mut known = self.known.borrow_mut();
        patients.into_iter().map(|patient| {
            let handle = creature_handle(patient.uuid);
            known.insert(handle, patient.uuid);
            Creature { handle, kind: "minecraft:zombie_villager".into(), pos: patient.pos, downed: true, ..Default::default() }
        }).collect()
    }

    fn apply_bone_meal(&mut self, c: ColonistId, pos: Pos) -> Result<(), Reason> {
        let stack = self.stack_of("minecraft:bone_meal", 1).ok_or_else(|| Reason::Refused("unknown item".into()))?;
        let point = [pos[0] as f64 + 0.5, pos[1] as f64 + 1.0, pos[2] as f64 + 0.5];
        let hit = BlockHit::new(point, [0, 1, 0], false);
        let result = self.act(c, PlayerAction::UseOn { hand: Hand::Main, pos, hit }, Some(stack), point, false)?;
        if result.outcome == ActionOutcome::Consumed { Ok(()) } else { Err(Reason::Refused(format!("{:?}", result.outcome))) }
    }

    fn ready_to_breed(&self, handle: u64) -> bool {
        let Some(entity) = self.creature(handle) else { return false };
        let Some(nbt) = entity.nbt(&mut **self.host.borrow_mut()) else { return false };
        ["Age", "InLove"].iter().all(|key| matches!(nbt.get(&JavaString::from(*key)), None | Some(Tag::Int(0))))
    }

    fn bats_in_claim(&self, claim: &crate::core::claims::Claim) -> Vec<(u128, Vec3)> {
        super::mobs::apiary::bats_in_claim(&mut **self.host.borrow_mut(), self.level, claim)
    }

    fn items(&self, around: Pos, radius: i32) -> Vec<Loose> {
        let r = radius as f64;
        let min = [around[0] as f64 - r, around[1] as f64 - 6.0, around[2] as f64 - r];
        let max = [around[0] as f64 + r + 1.0, around[1] as f64 + 7.0, around[2] as f64 + r + 1.0];
        let mut seen = Vec::new();
        {
            let host = self.host.borrow();
            let host: &dyn Host = &**host;
            let _ = self.level.visit_entities_in(host, min, max, &mut |e| {
                if let Some(item) = host.item_entity(e) {
                    if let (Some(Some((id, count))), Some(pos)) = (item.with_stack(host, |v| v.project().and_then(|s| Some((s.item().id(host)?.to_owned(), s.count())))), e.position(host)) {
                        seen.push((e, id, count, pos));
                    }
                }
                std::ops::ControlFlow::Continue(())
            });
        }
        let mut host = self.host.borrow_mut();
        let host: &mut dyn ServerHost = &mut **host;
        let mut known = self.known.borrow_mut();
        let mut out = Vec::new();
        for (e, item, count, pos) in seen {
            let Some(uuid) = e.uuid(host) else { continue };
            let handle = (uuid as u64) ^ ((uuid >> 64) as u64);
            known.insert(handle, uuid);
            out.push(Loose { handle, item, count, pos });
        }
        out
    }

    fn ground_pickable(&self, handle: u64) -> bool {
        let Some(e) = self.creature(handle) else { return false };
        let host = self.host.borrow();
        let host: &dyn Host = &**host;
        let Some(item) = host.item_entity(e) else { return false };
        crate::core::loose_items::eligible_metadata(item.age(host), item.pickup_delay(host), item.target(host), item.owner(host).is_some())
    }

    fn loose_position(&self, handle: u64, _near: Pos) -> Option<Vec3> {
        self.creature(handle)?.position(&**self.host.borrow())
    }

    fn pick_up(&mut self, c: ColonistId, handle: u64) -> Result<u32, Reason> {
        let me = self.colonist_pos(c).ok_or(Reason::Unloaded)?;
        self.pick_up_from(c, handle, me)
    }

    fn pick_up_from(&mut self, c: ColonistId, handle: u64, me: Vec3) -> Result<u32, Reason> {
        let uuid = *self.uuids.get(&c).ok_or(Reason::Unloaded)?;
        let e = self.creature(handle).ok_or(Reason::Refused("gone".into()))?;
        let stack = {
            let host = self.host.borrow();
            let host: &dyn Host = &**host;
            let at = e.position(host).ok_or(Reason::Refused("gone".into()))?;
            if (0..3).map(|k| (at[k] - me[k]).powi(2)).sum::<f64>() > 9.0 {
                return Err(Reason::NoPath);
            }
            host.item_entity(e).and_then(|i| i.with_stack(host, |v| v.project())).flatten().ok_or(Reason::Refused("gone".into()))?
        };
        let host = &mut **self.host.get_mut();
        let cargo = self.cargo.entry(uuid).or_default();
        if cargo.inv_free(&*host, &ItemResource::of(&stack)) < stack.count() {
            return Ok(0);
        }
        if !e.discard(host) {
            return Err(Reason::Refused("gone".into()));
        }
        let n = stack.count();
        cargo.inv_add(&*host, &stack);
        Ok(n)
    }

    fn route_pick_up(&mut self, c: ColonistId, handle: u64, own: Pos) -> bool {
        let Some(uuid) = self.uuids.get(&c).copied() else { return false };
        let Some(e) = self.creature(handle) else { return false };
        let Some(me) = self.colonist_pos(c) else { return false };
        let host = &mut **self.host.get_mut();
        let Some(item) = host.item_entity(e) else { return false };
        let Some(at) = e.position(&*host) else { return false };
        if !at.iter().all(|v| v.is_finite()) { return false; }
        let foreign = super::townhall::foreign_claim(crate::core::camp::block_of(at), own);
        if !crate::core::loose_items::eligible_metadata(item.age(&*host), item.pickup_delay(&*host), item.target(&*host), item.owner(&*host).is_some()) { return false; }
        let Some(stack) = item.with_stack(&*host, |v| v.project()).flatten() else { return false };
        let cargo = self.cargo.entry(uuid).or_default();
        let free = cargo.inv_free(&*host, &ItemResource::of(&stack));
        if !crate::core::loose_items::may_pick_up(me, at, crate::core::loose_items::Origin::Other, foreign, stack.count(), free) { return false; }
        if !e.discard(host) { return false; }
        cargo.inv_add(&*host, &stack) == stack.count()
    }

    fn ranged_target_uuid(&self, handle: u64) -> Option<u128> {
        let uuid = *self.known.borrow().get(&handle)?;
        let host = self.host.borrow();
        let host: &dyn ServerHost = &**host;
        let entity = self.level.entity_by_uuid(host, EntityUuid(uuid))?;
        (entity.is_alive(host) == Some(true) && host.living(entity).is_some()).then_some(uuid)
    }

    fn sees(&self, c: ColonistId, target: u64) -> bool {
        let (Some(living), Some(e)) = (self.living(c), self.creature(target)) else { return false };
        living.has_line_of_sight(&**self.host.borrow(), e) == Some(true)
    }

    fn ranged_ammo(&self, c: ColonistId) -> Option<String> {
        let uuid = *self.uuids.get(&c)?;
        let living = self.living(c)?;
        let host = self.host.borrow();
        let host: &dyn Host = &**host;
        let weapon = living.with_equipment(host, EquipmentSlot::MainHand, |v| v.project()).flatten()?;
        let offhand = super::bow_ammo::off_hand(host, living);
        let empty = Cargo::default();
        let plan = super::bow_ammo::AmmoPlan::new(host, self.cargo.get(&uuid).unwrap_or(&empty), offhand.as_ref(), &weapon)?;
        plan.item_id(host).map(str::to_owned)
    }

    fn ranged_profile(&self, item: &str) -> Option<crate::core::weapon_profiles::Profile> {
        super::weapon_profiles::resolved_equipment_stats(item).map(|(profile, _)| profile).filter(|p| p.warmup_ticks.is_some())
    }

    fn bows(&self) -> Vec<String> {
        super::weapon_profiles::bows()
    }

    fn shoot(&mut self, c: ColonistId, from: Vec3, velocity: Vec3, arrow: &str, weapon: &str, wear: i32) -> Result<(), Reason> {
        if self.host.borrow().transaction_matches(None) {
            return self.fire(c, from, velocity, arrow, weapon, wear);
        }
        let uuid = *self.uuids.get(&c).ok_or(Reason::Unloaded)?;
        let shot = super::shots::QueuedShot { uuid, id: c, from, velocity, arrow: arrow.to_owned(), weapon: weapon.to_owned(), wear, at: self.time };
        if super::shots::queue(shot) { Ok(()) } else { Err(Reason::Refused("shot queue full".into())) }
    }

    fn crossbow_loaded(&self, c: ColonistId) -> bool {
        self.crossbow_is_loaded(c)
    }

    fn crossbow_quick_charge(&self, c: ColonistId) -> u32 {
        self.crossbow_quick(c)
    }

    fn crossbow_stamp(&self, c: ColonistId) -> u64 {
        self.crossbow_mark(c)
    }

    fn release_held(&mut self, c: ColonistId, slot: Slot) -> Result<bool, Reason> {
        self.release_hand(c, slot)
    }

    fn crossbow_load(&mut self, c: ColonistId) -> Result<(), Reason> {
        self.load_crossbow(c)
    }

    fn crossbow_shoot(&mut self, c: ColonistId, from: Vec3, velocity: Vec3, weapon: &str, wear: i32) -> Result<(), Reason> {
        if self.host.borrow().transaction_matches(None) {
            return self.fire_crossbow(c, from, velocity, weapon, wear);
        }
        let uuid = *self.uuids.get(&c).ok_or(Reason::Unloaded)?;
        let shot = super::shots::QueuedShot { uuid, id: c, from, velocity, arrow: String::new(), weapon: weapon.to_owned(), wear, at: self.time };
        if super::shots::queue(shot) { Ok(()) } else { Err(Reason::Refused("shot queue full".into())) }
    }

    fn attack(&mut self, c: ColonistId, target: u64) -> Result<bool, Reason> {
        self.attack_equipped(c, target, None)
    }

    fn attack_with_body(&mut self, c: ColonistId, target: u64, body: &crate::core::body::Body, min_efficiency: f32) -> Result<bool, Reason> {
        self.attack_equipped(c, target, Some((body, min_efficiency)))

    }

    fn facing_yaw(&self, c: ColonistId) -> Option<f32> {
        let e = self.entities.get(&c).copied()?;
        let host = self.host.borrow();
        e.body_yaw(&**host).or_else(|| e.rotation(&**host).map(|r| r[0]))
    }

    fn motion(&self, c: ColonistId) -> Option<crate::core::Motion> {
        let e = self.entities.get(&c).copied()?;
        let host = self.host.borrow();
        let host: &dyn Host = &**host;
        Some(crate::core::Motion {
            fall_distance: e.fall_distance(host)?,
            on_ground: e.on_ground(host)?,
            climbing: host.living(e).and_then(|l| l.is_climbing(host)).unwrap_or(false),
            in_water: e.is_in_water(host).unwrap_or(false),
        })
    }

    fn hop(&mut self, c: ColonistId) -> bool {
        let Some(e) = self.entities.get(&c).copied() else { return false };
        let host = &mut **self.host.get_mut();
        host.mob(e).is_some_and(|m| m.jump(host))
    }

    fn raise_shield(&mut self, c: ColonistId) -> bool {
        let Some(e) = self.entities.get(&c).copied() else { return false };
        let host = &mut **self.host.get_mut();
        let Some(living) = host.living(e) else { return false };
        if living.is_blocking(&*host).unwrap_or(false) {
            return true;
        }
        living.start_using_item(host, Hand::Off)
    }

    fn lower_shield(&mut self, c: ColonistId) -> bool {
        let Some(e) = self.entities.get(&c).copied() else { return false };
        let host = &mut **self.host.get_mut();
        host.living(e).is_some_and(|l| l.release_using_item(host))
    }

    fn wear_offhand(&mut self, c: ColonistId, amount: i32) -> Result<bool, Reason> {
        let living = self.living(c).ok_or(Reason::Unloaded)?;
        let level = self.level;
        let host = &mut **self.host.get_mut();
        let stack = living.with_equipment(&*host, EquipmentSlot::OffHand, |v| v.project()).flatten().ok_or_else(|| Reason::NoTool("shield".into()))?;
        match stack.hurt_and_break(host, level, amount, None) {
            Ok(left) => {
                let broke = left.is_none();
                living.set_equipment(host, EquipmentSlot::OffHand, left).map_err(|e| Reason::Refused(format!("{e:?}")))?;
                Ok(broke)
            }
            Err(e) => Err(Reason::Refused(format!("{e:?}"))),
        }
    }

    fn interact(&mut self, c: ColonistId, target: u64, item: &str) -> Result<(), Reason> {
        let e = self.creature(target).ok_or(Reason::Refused("gone".into()))?;
        let point = {
            let host = self.host.borrow();
            let p = e.position(&**host).ok_or(Reason::Refused("gone".into()))?;
            [p[0], p[1] + 0.5, p[2]]
        };
        let (stack, to_hand) = self.take_tool(c, item).ok_or_else(|| Reason::WaitingFor(item.to_owned()))?;
        let action = PlayerAction::InteractOn { hand: Hand::Main, target: e, location: [0.0, 0.5, 0.0] };
        let at = [point[0].floor() as i32, point[1].floor() as i32, point[2].floor() as i32];
        let before = self.items_near(at);
        match self.act(c, action, Some(stack.clone()), point, false) {
            Ok(r) => {
                self.return_tool(c, r.held.clone(), to_hand);
                let other: Vec<ItemStack> = r.other.iter().cloned().collect();
                for s in other {
                    let _ = self.retain_output(c, s, true);
                }
                // Wool and other drops land beside the animal.
                self.gather(c, at, &before);
                if r.outcome == ActionOutcome::Consumed { Ok(()) } else { Err(Reason::Refused(format!("{:?}", r.outcome))) }
            }
            Err(err) => {
                self.return_tool(c, Some(stack), to_hand);
                Err(err)
            }
        }
    }

    fn installed(&self, item: &str) -> bool {
        let host = self.host.borrow();
        Identifier::parse(item).ok().is_some_and(|id| host.item_key(&id).is_some())
    }

    fn recipe(&self, kind: &str, inputs: &[&str], width: u32) -> Option<Recipe> {
        let ty = Identifier::parse(&format!("minecraft:{kind}")).ok()?;
        let input = self.recipe_input(kind, inputs, width)?;
        let host = self.host.borrow();
        let found = self.level.recipe_for(&**host, &ty, &input).ok()??;
        let output = found.output.item().id(&**host)?.to_owned();
        let mut counts: BTreeMap<String, u32> = BTreeMap::new();
        for i in inputs.iter().filter(|i| !i.is_empty()) {
            *counts.entry((*i).to_owned()).or_default() += 1;
        }
        Some(Recipe { inputs: counts.into_iter().collect(), output, count: found.output.count(), execution: None })
    }

    fn melee_recipes(&self) -> Vec<Recipe> {
        let host = self.host.borrow();
        let ty = Identifier::parse("minecraft:crafting").expect("valid recipe type");
        host.recipes_of_type("minecraft:crafting").iter().filter_map(|recipe| {
            if recipe.json.get("type")?.as_str()? != "minecraft:crafting_shaped" || recipe.results.len() != 1 {
                return None;
            }
            let result = &recipe.results[0];
            let output = result.item().id(&**host)?.to_owned();
            super::weapon_stats::registered_melee_rank(&**host, result)?;
            if result.to_nbt(&**host)? != self.stack_of(&output, result.count())?.to_nbt(&**host)? { return None; }
            let rows = recipe.json.get("pattern")?.as_array()?;
            let width = rows.first()?.as_str()?.chars().count();
            if width == 0 || width > 3 || rows.len() > 3 { return None; }
            let mut ingredients = recipe.ingredients.iter();
            let mut grid = Vec::new();
            for row in rows {
                let row = row.as_str()?;
                if row.chars().count() != width { return None; }
                for cell in row.chars() {
                    if cell == ' ' {
                        grid.push(String::new());
                    } else {
                        let ingredient = ingredients.next()?;
                        if ingredient.custom.is_some() || ingredient.children.is_some() || ingredient.rule.is_some() || ingredient.items.len() != 1 { return None; }
                        grid.push(ingredient.items.iter().next()?.clone());
                    }
                }
            }
            if ingredients.next().is_some() { return None; }
            let cells: Vec<&str> = grid.iter().map(String::as_str).collect();
            let input = self.recipe_input("crafting", &cells, width as u32)?;
            let found = self.level.recipe_for(&**host, &ty, &input).ok()??;
            if found.recipe != Identifier::parse(&recipe.id).ok()? || found.output.to_nbt(&**host)? != result.to_nbt(&**host)? || found.remainders.iter().any(Option::is_some) { return None; }
            let mut counts = BTreeMap::new();
            for item in grid.into_iter().filter(|item| !item.is_empty()) { *counts.entry(item).or_default() += 1; }
            Some(Recipe { inputs: counts.into_iter().collect(), output, count: result.count(), execution: None })
        }).collect()
    }

    fn banner_pattern(&self, pattern: &str) -> Option<Option<String>> {
        super::loom::pattern_item(&**self.host.borrow(), pattern)
    }

    fn recipe_registry(&self) -> Option<std::sync::Arc<crate::core::recipes::RecipeRegistry>> {
        super::recipes::registry()
    }

    fn machines(&self) -> std::sync::Arc<crate::core::recipes::machines::Machines> {
        super::machine_data::live()
    }

    fn recipes_making(&self, output: &str) -> Vec<crate::core::craft_permission::Candidate> {
        use crate::core::craft_permission::{Candidate, Station};
        let host = self.host.borrow();
        let mut out = Vec::new();
        for (kind, smelt) in [("minecraft:crafting", false), ("minecraft:smelting", true)] {
            for recipe in host.recipes_of_type(kind).iter() {
                if recipe.results.len() != 1 || recipe.rule.is_some() { continue; }
                let result = &recipe.results[0];
                if super::state::logical_item_id(&**host, &ItemResource::of(result)).as_deref() != Some(output) { continue; }
                let Ok(count) = u32::try_from(result.count()) else { continue };
                let ty = recipe.json.get("type").and_then(|t| t.as_str()).unwrap_or_default();
                let station = if smelt {
                    Station::Furnace
                } else {
                    let wide = ty == "minecraft:crafting_shaped"
                        && recipe.json.get("pattern").and_then(|p| p.as_array()).is_some_and(|rows| rows.len() > 2 || rows.iter().any(|r| r.as_str().is_some_and(|r| r.chars().count() > 2)));
                    if wide || recipe.ingredients.len() > 4 { Station::Table } else { Station::Hand }
                };
                if recipe.ingredients.iter().any(|i| i.custom.is_some() || i.children.is_some() || i.rule.is_some() || i.items.is_empty()) { continue; }
                if station == Station::Table && ty != "minecraft:crafting_shaped" && ty != "minecraft:crafting_shapeless" {
                    continue;
                }
                let slots: Vec<Vec<String>> = recipe.ingredients.iter().map(|ingredient| {
                    let mut items: Vec<String> = ingredient.items.iter().cloned().collect();
                    items.sort();
                    items
                }).collect();
                for picked in crate::core::craft_permission::variants(&slots) {
                    let mut counts = BTreeMap::new();
                    for item in &picked { *counts.entry(item.clone()).or_default() += 1; }
                    let candidate_recipe = if station == Station::Table {
                        let Some(execution) = table_recipe_execution(&recipe.id, ty, recipe.json.get("pattern"), recipe.ingredients.len(), &picked) else { continue };
                        let Some(slots) = table_input_slots(&**host, &execution) else { continue };
                        let input = RecipeInput::Crafting { width: execution.width, height: execution.height, slots };
                        let Ok(Some(found)) = self.level.recipe_for(&**host, &Identifier::parse("minecraft:crafting").expect("valid recipe type"), &input) else { continue };
                        let candidate = Recipe { inputs: counts.into_iter().collect(), output: output.to_owned(), count, execution: None };
                        if !table_match_is_valid(&**host, &candidate, &execution, &found) { continue; }
                        Recipe { execution: Some(RecipeExecution::Crafting(execution)), ..candidate }
                    } else {
                        Recipe { inputs: counts.into_iter().collect(), output: output.to_owned(), count, execution: None }
                    };
                    out.push(Candidate { recipe: candidate_recipe, station });
                }
            }
        }
        let stonecutting_type = Identifier::parse("minecraft:stonecutting").expect("valid recipe type");
        for recipe in host.recipes_of_type("minecraft:stonecutting").iter() {
            let Some(RecipeRule::Stonecutting { input, result }) = &recipe.rule else { continue };
            if result.item().id(&**host) != Some(output) { continue; }
            let Ok(count) = u32::try_from(result.count()) else { continue };
            if count == 0 { continue; }
            if input.custom.is_some() || input.children.is_some() || input.rule.is_some() || input.items.is_empty() { continue; }
            let mut items: Vec<String> = input.items.iter().cloned().collect();
            items.sort();
            items.truncate(crate::core::craft_permission::MAX_VARIANTS);
            for item in items {
                let execution = stonecutter_recipe_execution(&recipe.id, &item);
                let Some(stack) = stonecutter_input_stack(&**host, &execution) else { continue };
                if !input.test(&**host, &stack) { continue; }
                let Ok(Some(found)) = self.level.recipe_for(&**host, &stonecutting_type, &RecipeInput::Single(stack)) else { continue };
                let candidate = Recipe { inputs: vec![(item, 1)], output: output.to_owned(), count, execution: None };
                if !stonecutter_match_is_valid(&**host, &candidate, &execution, result, &found) { continue; }
                out.push(Candidate {
                    recipe: Recipe { execution: Some(RecipeExecution::Stonecutting(execution)), ..candidate },
                    station: Station::Stonecutter,
                });
            }
        }
        out.sort_by(|a, b| {
            let a_total = a.recipe.inputs.iter().map(|(_, n)| *n).sum::<u32>();
            let b_total = b.recipe.inputs.iter().map(|(_, n)| *n).sum::<u32>();
            let station_order = |station: Station| match station { Station::Hand => 0, Station::Table => 1, Station::Stonecutter => 2, Station::Furnace => 3 };
            a_total.cmp(&b_total)
                .then_with(|| a.recipe.inputs.cmp(&b.recipe.inputs))
                .then_with(|| a.recipe.output.cmp(&b.recipe.output))
                .then_with(|| a.recipe.count.cmp(&b.recipe.count))
                .then_with(|| station_order(a.station).cmp(&station_order(b.station)))
                .then_with(|| recipe_execution_key(&a.recipe).cmp(&recipe_execution_key(&b.recipe)))
        });
        out.dedup_by(|a, b| a == b);
        out
    }

    fn replace_cargo_item(&mut self, c: ColonistId, input: &str, output: &str) -> Result<(), Reason> {
        let host = self.host.borrow();
        let host: &dyn Host = &**host;
        let uuid = *self.uuids.get(&c).ok_or(Reason::Unloaded)?;
        let cargo = self.cargo.get_mut(&uuid).ok_or_else(|| Reason::WaitingFor(input.to_owned()))?;
        replace_cargo_stack(host, cargo, input, output)
    }

    fn replace_garment_quality(&mut self, c: ColonistId, item: &str, quality: Quality) -> Result<(), Reason> {
        let host = self.host.borrow();
        let uuid = *self.uuids.get(&c).ok_or(Reason::Unloaded)?;
        let cargo = self.cargo.get_mut(&uuid).ok_or_else(|| Reason::WaitingFor(item.to_owned()))?;
        replace_cargo_garment_quality(&**host, cargo, item, quality)
    }

    fn consume(&mut self, c: ColonistId, item: &str) -> Result<(), Reason> {
        let host = self.host.borrow();
        let host: &dyn Host = &**host;
        let uuid = *self.uuids.get(&c).ok_or(Reason::Unloaded)?;
        self.cargo.get_mut(&uuid).and_then(|cargo| cargo.take_one(host, item)).map(|_| ()).ok_or_else(|| Reason::WaitingFor(item.to_owned()))
    }

    fn revive_doctor(&mut self, camp: &mut crate::core::camp::Camp, doctor: ColonistId, corpse: u32, pos: Pos, now: u64) -> Result<(), Reason> {
        let unavailable = || Reason::Refused("revival unavailable".into());
        if camp.revival_job(corpse, camp.revival_marks.contains(&corpse), 1, self).is_none()
            || !camp.corpses.iter().any(|body| body.id == corpse && body.pos == pos)
        {
            return Err(unavailable());
        }
        let doctor_uuid = *self.uuids.get(&doctor).ok_or(Reason::Unloaded)?;
        let mut staged = Cargo::default();
        staged.stacks = self.cargo.get(&doctor_uuid).ok_or_else(|| Reason::WaitingFor(crate::core::revival::SERUM_ITEM.into()))?.stacks.clone();
        {
            let host = self.host.borrow();
            staged.take_one(&**host, crate::core::revival::SERUM_ITEM).ok_or_else(|| Reason::WaitingFor(crate::core::revival::SERUM_ITEM.into()))?;
        }
        let at = [pos[0] as f64 + 0.5, pos[1] as f64, pos[2] as f64 + 0.5];
        let entity = {
            let host = &mut **self.host.get_mut();
            self.level.spawn_mob(host, super::COLONIST, at, SpawnReason::Command).ok_or_else(unavailable)?
        };
        let uuid = {
            let host = &mut **self.host.get_mut();
            entity.uuid(host)
        };
        let Some(uuid) = uuid else {
            let _ = entity.discard(&mut **self.host.get_mut());
            return Err(unavailable());
        };
        if camp.revival_job(corpse, camp.revival_marks.contains(&corpse), 1, self).is_none()
            || !camp.corpses.iter().any(|body| body.id == corpse && body.pos == pos)
        {
            let _ = entity.discard(&mut **self.host.get_mut());
            return Err(unavailable());
        }
        let (outcome, placed) = match camp.revive_corpse_record(corpse, uuid, now) {
            Ok(result) => result,
            Err(_) => {
                let _ = entity.discard(&mut **self.host.get_mut());
                return Err(unavailable());
            }
        };
        self.cargo.get_mut(&doctor_uuid).expect("doctor cargo staged above").stacks = staged.stacks;
        {
            let host = &mut **self.host.get_mut();
            super::colonist_joined(host, entity);
            let _ = entity.set_custom_name(host, Some(Text::literal(outcome.name)));
        }
        if placed && self.clear_block(pos, crate::core::corpses::BLOCK).is_err() {
            log::warn!("Foundry Settlements: revived corpse marker at {pos:?} could not be removed");
        }
        Ok(())
    }

    fn cure_patient_in_claim(&self, handle: u64, claim: &crate::core::claims::Claim) -> bool {
        let Some(uuid) = self.known.borrow().get(&handle).copied() else { return false };
        let host = self.host.borrow();
        let host: &dyn ServerHost = &**host;
        self.level.entity_by_uuid(host, EntityUuid(uuid)).is_some_and(|entity| {
            entity.is_alive(host) == Some(true)
                && host.living(entity).is_some()
                && entity.kind(host).and_then(|kind| kind.id(host)).is_some_and(|kind| kind.as_str() == "minecraft:zombie_villager")
                && entity.tags(host).is_some_and(|tags| tags.contains(crate::core::animals::TAG_DOWNED))
                && !super::animals::is_corpse(host, entity)
                && entity.position(host).is_some_and(|pos| pos.iter().all(|v| v.is_finite()) && claim.holds(pos.map(|v| v.floor() as i32)))
        })
    }

    fn cure_target_uuid(&self, handle: u64) -> Option<u128> {
        let uuid = self.known.borrow().get(&handle).copied()?;
        let host = self.host.borrow();
        self.level.entity_by_uuid(&**host, EntityUuid(uuid)).map(|_| uuid)
    }

    fn cure_patient_at_bed(&self, handle: u64, bed: Pos) -> bool {
        let Some(uuid) = self.cure_target_uuid(handle) else { return false };
        let host = self.host.borrow();
        let host: &dyn ServerHost = &**host;
        self.level.entity_by_uuid(host, EntityUuid(uuid)).is_some_and(|entity| {
            entity.tags(host).is_some_and(|tags| tags.contains(crate::core::animals::TAG_DOWNED))
                && entity.position(host).is_some_and(|pos| crate::core::animals::rescue::is_on_bed(pos, bed))
        })
    }

    fn consume_cure_items(&mut self, c: ColonistId, medicine: &str) -> Result<(), Reason> {
        let host = self.host.borrow();
        let host: &dyn Host = &**host;
        let uuid = *self.uuids.get(&c).ok_or(Reason::Unloaded)?;
        let cargo = self.cargo.get_mut(&uuid).ok_or(Reason::Unloaded)?;
        let mut staged = Cargo { stacks: cargo.stacks.clone(), ..Default::default() };
        staged.take_one(host, "minecraft:golden_apple").ok_or_else(|| Reason::WaitingFor("minecraft:golden_apple".into()))?;
        staged.take_one(host, medicine).ok_or_else(|| Reason::WaitingFor(medicine.into()))?;
        cargo.stacks = staged.stacks;
        Ok(())
    }

    fn craft(&mut self, c: ColonistId, recipe: &Recipe) -> Result<(), Reason> {
        if let Some(execution) = &recipe.execution {
            return match execution {
                RecipeExecution::Crafting(table) => self.craft_table_recipe(c, recipe, table),
                RecipeExecution::Stonecutting(stonecutter) => self.craft_stonecutter_recipe(c, recipe, stonecutter),
                RecipeExecution::Looming(loom) => self.craft_loom_recipe(c, recipe, loom),
                RecipeExecution::Brewing(b) => self.craft_at_arcana_station(c, b.station, "minecraft:brewing_stand", |host, staged| super::arcana::brew(host, staged, recipe, &b.potion)),
                RecipeExecution::Enchanting(e) => self.craft_at_arcana_station(c, e.station, "minecraft:enchanting_table", |host, staged| super::arcana::enchant(host, staged, &recipe.output, e.tier)),
                RecipeExecution::Smithing(s) if s.upgrade => self.craft_at_arcana_station(c, s.station, crate::core::smith_orders::SMITHING_TABLE, |host, staged| super::smithing::upgrade(host, staged, recipe)),
                RecipeExecution::Smithing(s) => {
                    let anvil = s.station.and_then(|p| self.block(p).id().filter(|id| crate::core::smith_orders::ANVILS.contains(id)).map(str::to_owned));
                    self.craft_at_arcana_station(c, s.station, anvil.as_deref().unwrap_or("minecraft:anvil"), |host, staged| super::smithing::repair(host, staged, recipe))
                }
            };
        }
        let output = self.stack_of(&recipe.output, recipe.count).ok_or_else(|| Reason::Refused("unknown output".into()))?;
        self.craft_with_output(c, recipe, output)
    }
    fn craft_material_sculpture(&mut self, c: ColonistId, recipe: &Recipe, material_id: &str) -> Result<(), Reason> {
        let output = self.stack_of(&recipe.output, recipe.count).ok_or_else(|| Reason::Refused("unknown output".into()))?;
        let mut output = {
            let host = self.host.borrow();
            crate::engine::sculpture_stack::material_stack(&**host, &output, material_id)
                .ok_or_else(|| Reason::Refused("invalid sculpture material".into()))?
        };
        {
            let host = self.host.borrow();
            crate::engine::sculpture_stack::name_material_stack(&**host, &mut output, material_id)
                .ok_or_else(|| Reason::Refused("cannot name sculpture material".into()))?;
        }
        self.craft_with_output(c, recipe, output)
    }
    fn give(&mut self, c: ColonistId, item: &str, label: Option<&str>) -> Result<(), Reason> {
        let mut stack = self.stack_of(item, 1).ok_or_else(|| Reason::Refused("unknown item".into()))?;
        if let Some(label) = label {
            let host = self.host.borrow();
            let _ = stack.set_custom_name(&**host, Some(&Text::literal(label.to_owned())));
        }
        self.retain_output(c, stack, true)
    }
    fn stack_components(&self, pos: Pos) -> Vec<crate::core::part_items::StackPart> {
        let mut host = self.host.borrow_mut();
        let host: &mut dyn ServerHost = &mut **host;
        let Some(cap) = self.level.capability(host, &ITEMS, pos, None) else { return Vec::new() };
        let mut out = Vec::new();
        for slot in 0..cap.size(host) {
            let n = cap.amount(host, slot);
            if n == 0 {
                continue;
            }
            let Some(res) = cap.resource(host, slot) else { continue };
            let Some(item) = item_id(host, &res) else { continue };
            if crate::core::part_items::is_part_item(&item) {
                out.push(crate::core::part_items::StackPart { slot, item, count: n, data: super::part_item::resource_part(&res) });
            }
        }
        out
    }
    fn set_stack_component(&mut self, pos: Pos, slot: usize, data: crate::core::part_items::PartData) -> bool {
        let level = self.level;
        let host = &mut **self.host.get_mut();
        let Some(cap) = level.capability(host, &ITEMS, pos, None) else { return false };
        let Some(res) = cap.resource(host, slot) else { return false };
        let Some(changed) = super::part_item::with_part(&*host, &res, data) else { return false };
        // The stack leaves its slot and goes back with the new numbers (a part stack holds one).
        host.transaction(|h, tx| {
            let got = cap.extract(h, tx, &res, 1).map_err(|_| ())?;
            if got == 0 {
                return Err(());
            }
            match cap.insert(h, tx, &changed, 1) {
                Ok(1) => Ok(()),
                _ => Err(()),
            }
        })
        .is_ok()
    }
    fn cargo_parts(&self, c: ColonistId) -> Vec<(String, Option<crate::core::part_items::PartData>, u32)> {
        let Some(uuid) = self.uuids.get(&c) else { return Vec::new() };
        let host = self.host.borrow();
        let Some(cargo) = self.cargo.get(uuid) else { return Vec::new() };
        cargo
            .stacks
            .iter()
            .filter_map(|s| {
                let id = s.item().id(&**host)?.to_owned();
                crate::core::part_items::is_part_item(&id).then(|| (id, super::part_item::resource_part(&ItemResource::of(s)), s.count()))
            })
            .collect()
    }
    fn placed_parts(&self) -> Vec<crate::core::part_spoil::PlacedPart> {
        super::part_block::rows()
    }
    fn place_part(&mut self, c: ColonistId, pos: Pos, part: &crate::core::part_spoil::HeldPart) -> Result<(), Reason> {
        let owner = self.uuids.get(&c).copied();
        let (level, now) = (self.level, self.time);
        let host = &mut **self.host.get_mut();
        super::part_block::place_part(host, level, pos, part, owner, now)
    }
    fn take_part(&mut self, _c: ColonistId, pos: Pos) -> Result<crate::core::part_spoil::HeldPart, Reason> {
        let (level, now) = (self.level, self.time);
        let host = &mut **self.host.get_mut();
        super::part_block::take_part(host, level, pos, now)
    }
    fn give_part(&mut self, c: ColonistId, item: &str, data: crate::core::part_items::PartData) -> Result<(), Reason> {
        let mut stack = self.stack_of(item, 1).ok_or_else(|| Reason::Refused("unknown item".into()))?;
        {
            let host = self.host.borrow();
            stack = super::part_item::part_stack(&**host, stack, data);
        }
        self.retain_output(c, stack, true)
    }
    fn can_store_part_after(&self, c: ColonistId, consumed: &[(&str, u32)], item: &str, data: crate::core::part_items::PartData) -> bool {
        let Some(uuid) = self.uuids.get(&c) else { return false };
        let Some(mut stack) = self.stack_of(item, 1) else { return false };
        let host = self.host.borrow();
        stack = super::part_item::part_stack(&**host, stack, data);
        let empty = Cargo::default();
        let cargo = self.cargo.get(uuid).unwrap_or(&empty);
        can_store_part_after_consumed(&**host, cargo, consumed, &stack)
    }
    fn spill_part(&mut self, at: Pos, item: &str, data: crate::core::part_items::PartData) -> Result<(), Reason> {
        let mut stack = self.stack_of(item, 1).ok_or_else(|| Reason::Refused("unknown item".into()))?;
        {
            let host = self.host.borrow();
            stack = super::part_item::part_stack(&**host, stack, data);
        }
        let level = self.level;
        let host = &mut **self.host.get_mut();
        match level.spawn_item(host, f64::from(at[0]) + 0.5, f64::from(at[1]) + 1.2, f64::from(at[2]) + 0.5, stack, 10) {
            Ok(Some(_)) => Ok(()),
            _ => Err(Reason::NoStorageSpace),
        }
    }
    fn spawn_body_item(&mut self, at: Vec3, item: &str, data: &crate::core::part_items::BodyData) -> Result<(), Reason> {
        let level = self.level;
        let host = &mut **self.host.get_mut();
        let stack = super::part_item::body_stack(&*host, item, data).ok_or_else(|| Reason::Refused("unknown item".into()))?;
        level.spawn_item(host, at[0], at[1] + 0.5, at[2], stack, 10).map(|_| ()).map_err(|_| Reason::Refused("no room".into()))
    }
    fn light_at(&self, p: Pos) -> Option<f32> {
        let host = self.host.borrow();
        let block = self.level.brightness(&**host, LightLayer::Block, p)?;
        let sky = self.level.brightness(&**host, LightLayer::Sky, p)?;
        let darken = self.level.get_sky_darken(&**host).unwrap_or(0);
        Some(((block.max(sky - darken)).clamp(0, 15) as f32) / 15.0)
    }
    fn give_quality(&mut self, c: ColonistId, item: &str, quality: Quality, label: Option<&str>) -> Result<(), Reason> {
        let mut stack = self.stack_of(item, 1).ok_or_else(|| Reason::Refused("unknown item".into()))?;
        {
            let host = self.host.borrow();
            if let Some(label) = label {
                let _ = stack.set_custom_name(&**host, Some(&Text::literal(label.to_owned())));
            }
            stack = stack_quality::with_quality(&**host, stack, quality);
        }
        self.retain_output(c, stack, true)
    }
    fn consume_gear(&mut self, c: ColonistId, item: &str) -> Result<(Quality, u32), Reason> {
        let host = self.host.borrow();
        let uuid = *self.uuids.get(&c).ok_or(Reason::Unloaded)?;
        let stack = self.cargo.get_mut(&uuid).and_then(|cargo| cargo.take_one(&**host, item)).ok_or_else(|| Reason::WaitingFor(item.to_owned()))?;
        Ok((stack_quality::resource_quality(&ItemResource::of(&stack)), super::gear::used(&stack)))
    }
    fn give_gear(&mut self, c: ColonistId, item: &str, quality: Quality, used: u32) -> Result<(), Reason> {
        let stack = self.gear_stack(item, quality, used)?;
        self.retain_output(c, stack, true)
    }
    fn spill_gear_item(&mut self, at: Pos, item: &str, quality: Quality, used: u32) -> Result<(), Reason> {
        if self.block(at) == BlockView::Unloaded {
            return Err(Reason::Unloaded);
        }
        if !self.can_drop() {
            return Err(Reason::Refused("inside a transaction".into()));
        }
        let stack = self.gear_stack(item, quality, used)?;
        let level = self.level;
        match level.spawn_item(&mut **self.host.get_mut(), f64::from(at[0]) + 0.5, f64::from(at[1]) + 0.5, f64::from(at[2]) + 0.5, stack, 10) {
            Ok(Some(_)) => {
                self.save_soon();
                Ok(())
            }
            _ => Err(Reason::Refused("no room".into())),
        }
    }
    fn gear_fx(&mut self, fx: crate::core::utility_gear::GearFx, at: Vec3) {
        let level = self.level;
        super::gear::fx(&mut **self.host.get_mut(), level, fx, at);
    }
    fn rocket_burst(&mut self, blast: crate::core::utility_gear::Blast) {
        super::gear::queue_blast(blast);
    }
    fn players_around(&self, at: Vec3, radius: f64) -> Vec<u128> {
        let host = self.host.borrow();
        let host: &dyn ServerHost = &**host;
        let near = |p: Vec3| (0..3).map(|k| (p[k] - at[k]).powi(2)).sum::<f64>() <= radius * radius;
        host.players()
            .server_players()
            .into_iter()
            .filter(|p| p.level(host) == Some(self.level) && p.game_mode(host) != Some(GameMode::Spectator))
            .filter(|p| p.body(host).and_then(|b| b.entity().position(host)).is_some_and(near))
            .map(|p| p.uuid())
            .collect()
    }
    fn raider_mark(&self, uuid: u128) -> Option<(Vec3, crate::core::utility_gear::Struck)> {
        let mut host = self.host.borrow_mut();
        let host: &mut dyn ServerHost = &mut **host;
        let raider = self.level.entity_by_uuid(&*host, EntityUuid(uuid))?;
        let target = host.mob(raider)?.target(&*host)?.entity();
        Some((target.position(&*host)?, super::gear::struck(host, target)?))
    }
    fn raider_turn_on(&mut self, uuid: u128, frenzied: bool, foe: Option<u128>) {
        let level = self.level;
        super::gear::turn_on(&mut **self.host.get_mut(), level, uuid, frenzied, foe);
    }
    fn raider_brain_burn(&mut self, uuid: u128) {
        let level = self.level;
        let host = &mut **self.host.get_mut();
        if let Some(entity) = level.entity_by_uuid(&*host, EntityUuid(uuid)) {
            super::raider_body::burn_brain(host, entity);
        }
    }
    fn garment_stock(&self, stockpiles: &[Pos], colonists: &[ColonistId]) -> Vec<(String, Quality, bool, u32)> {
        let mut tally: BTreeMap<(String, Quality, bool), u32> = BTreeMap::new();
        let mut host = self.host.borrow_mut();
        let host: &mut dyn ServerHost = &mut **host;
        for &p in stockpiles {
            let Some(cap) = self.level.capability(host, &ITEMS, p, None) else { continue };
            for i in 0..cap.size(host) {
                let n = cap.amount(host, i);
                if n == 0 {
                    continue;
                }
                let Some(res) = cap.resource(host, i) else { continue };
                if let Some(id) = item_id(host, &res) {
                    *tally.entry((id, stack_quality::resource_quality(&res), stack_quality::resource_tainted(&res))).or_default() += n;
                }
            }
        }
        for c in colonists {
            let Some(cargo) = self.uuids.get(c).and_then(|u| self.cargo.get(u)) else { continue };
            for s in &cargo.stacks {
                if let Some(id) = s.item().id(&*host) {
                    let res = ItemResource::of(s);
                    *tally.entry((id.to_owned(), stack_quality::resource_quality(&res), stack_quality::resource_tainted(&res))).or_default() += s.count();
                }
            }
        }
        tally.into_iter().map(|((i, q, t), n)| (i, q, t, n)).collect()
    }

    // ---- recreation

    fn block_id(&self, p: Pos) -> Option<String> {
        let host = self.host.borrow();
        let host: &dyn Host = &**host;
        Seen::with(host, self.level.block_state(host, p)?, |seen| seen.id.clone())?
    }

    fn property(&self, p: Pos, key: &str) -> Option<String> {
        let host = self.host.borrow();
        let host: &dyn Host = &**host;
        let state = self.level.block_state(host, p)?;
        let meta = host.block_states().metadata()?;
        match state.property(&*meta, key) {
            Ok(Some(v)) => Some(v.to_string()),
            _ => None,
        }
    }

    fn weather(&self, p: Pos) -> Weather {
        let host = self.host.borrow();
        let host: &dyn Host = &**host;
        let raining = self.level.is_raining(host).unwrap_or(false);
        let props = self.level.biome_at(host, p).and_then(|b| self.level.biome_properties(host, &b));
        match props {
            Some(b) => Weather { temperature: b.temperature, precipitation: b.has_precipitation, raining },
            None => Weather { temperature: 1.0, precipitation: false, raining },
        }
    }

    fn open_sky(&self, p: Pos) -> bool {
        let host = self.host.borrow();
        self.level.can_see_sky(&**host, p).unwrap_or(false)
    }

    // ---- FIRE-F2 (begin): see `engine/fire.rs`. `clear_fire` keeps the default over `clear_block`.
    fn block_in_tag(&self, p: Pos, tag: &str) -> bool {
        super::fire::block_in_tag(&**self.host.borrow(), self.level, p, tag)
    }

    fn fire_odds(&self, p: Pos) -> Option<(i32, i32)> {
        super::fire::fire_odds(&**self.host.borrow(), self.level, p)
    }

    fn is_water(&self, p: Pos) -> bool {
        super::fire::is_water(&**self.host.borrow(), self.level, p)
    }

    fn rain_on(&self, p: Pos) -> Option<crate::core::fire_weather::Precip> {
        let sky = self.weather(p);
        super::fire::rain_on(&**self.host.borrow(), self.level, p, sky)
    }

    fn fire_ticking(&self, p: Pos) -> bool {
        super::fire::ticking(&**self.host.borrow(), self.level, p)
    }

    fn ignite_visual(&mut self, fuel: Pos) -> Option<Pos> {
        let level = self.level;
        super::fire::ignite_visual(&mut **self.host.get_mut(), level, fuel)
    }

    fn burn_away(&mut self, pos: Pos, block: &str) -> bool {
        let level = self.level;
        super::fire::burn_away(&mut **self.host.get_mut(), level, pos, block)
    }

    fn prime_tnt(&mut self, pos: Pos) -> bool {
        let level = self.level;
        super::fire::prime_tnt(&mut **self.host.get_mut(), level, pos)
    }
    // ---- FIRE-F2 (end)

    // ---- FIRE-F5
    fn stored_stacks(&self, p: Pos) -> Vec<crate::core::fire_aftermath::Stored> {
        let mut host = self.host.borrow_mut();
        let host: &mut dyn ServerHost = &mut **host;
        let Some(cap) = self.level.capability(host, &ITEMS, p, None) else { return Vec::new() };
        let mut stacks = Vec::new();
        for slot in 0..cap.size(host) {
            let n = cap.amount(host, slot);
            // A double chest answers as one: the other half's slots are not this block's.
            if n == 0 || cap.backing(host, slot).is_some_and(|b| b.pos != p) {
                continue;
            }
            if let Some(item) = cap.resource(host, slot).and_then(|res| item_id(host, &res)) {
                stacks.push(crate::core::fire_aftermath::Stored { slot, item, n });
            }
        }
        stacks
    }

    fn burn_stack(&mut self, p: Pos, slot: usize, n: u32) -> u32 {
        let level = self.level;
        let host = &mut **self.host.get_mut();
        let Some(cap) = level.capability(host, &ITEMS, p, None) else { return 0 };
        let Some(res) = cap.resource(host, slot) else { return 0 };
        let oil = item_id(&*host, &res).as_deref() == Some(crate::core::animals::volatile_oil::VOLATILE_OIL);
        let burned = host.transaction(|h, tx| cap.extract_at(h, tx, slot, &res, n).map_err(|_| ())).unwrap_or(0);
        if oil && burned > 0 { crate::engine::animals::volatile_oil::burned_stack(host, level, p, burned); }
        burned
    }

    fn armour_rank(&self, item: &str) -> u32 {
        super::armour_data::snapshot().rank(item)
    }
    fn registered_melee_rank(&self, item: &str) -> Option<u32> {
        let stack = self.stack_of(item, 1)?;
        super::weapon_stats::registered_melee_rank(&**self.host.borrow(), &stack)
    }

    fn item_in_tag(&self, item: &str, tag: &str) -> bool {
        let Some(stack) = self.stack_of(item, 1) else { return false };
        let host = self.host.borrow();
        let Some(key) = Identifier::parse(tag).ok().and_then(|id| host.tags().key(&id)) else { return false };
        host.tags().is_in_tag(stack.item(), key.typed::<ItemKey>()) == Some(true)
    }

    fn item_tag_exists(&self, tag: &str) -> bool {
        let Ok(tag) = Identifier::parse(tag) else { return false };
        self.host.borrow().tags().item_tag_names().is_some_and(|names| names.contains(&tag))
    }

    fn leaves_container(&self, item: &str) -> bool {
        self.stack_of(item, 1).is_some_and(|stack| self.host.borrow().item_crafting_remainder(&stack).is_some())
    }

    fn drop_item(&mut self, p: Pos, item: &str) -> bool {
        let Some(stack) = self.stack_of(item, 1) else { return false };
        let level = self.level;
        let host = &mut **self.host.get_mut();
        level.spawn_item(host, f64::from(p[0]) + 0.5, f64::from(p[1]) + 0.25, f64::from(p[2]) + 0.5, stack, 10).is_ok()
    }
    fn drop_cargo(&mut self, c: ColonistId, at: Pos, item: &str, n: u32) -> Result<u32, Reason> {
        let uuid = *self.uuids.get(&c).ok_or(Reason::Unloaded)?;
        let level = self.level;
        let mut left = n;
        while left > 0 {
            let host = &mut **self.host.get_mut();
            let Some(stack) = self.cargo.get_mut(&uuid).and_then(|cargo| cargo.split_off(&*host, item, left)) else { break };
            let count = stack.count();
            if !matches!(level.spawn_item(host, f64::from(at[0]) + 0.5, f64::from(at[1]) + 0.25, f64::from(at[2]) + 0.5, stack.clone(), 10), Ok(Some(_))) {
                self.cargo.entry(uuid).or_default().stacks.push(stack);
                return Err(Reason::NoStorageSpace);
            }
            left -= count.min(left);
        }
        Ok(n - left)
    }
    // ---- end FIRE-F5

    fn place_colonist(&mut self, c: ColonistId, at: Vec3) {
        let Some(e) = self.entities.get(&c).copied() else { return };
        let level = self.level;
        let host = &mut **self.host.get_mut();
        if log::log_enabled!(target: "foundry_settlements::horse_travel", log::Level::Info)
            && e.is_passenger(&*host) == Some(true)
        {
            log::info!(target: "foundry_settlements::horse_travel",
                "tick {}: relocating mounted colonist c{} from {:?} to {at:?}",
                self.time, c.0, e.position(&*host));
        }
        super::pathing::stop(host, level, e);
        let _ = e.teleport_to(host, at, None);
    }

    fn escort_animal(&mut self, uuid: u128, to: Vec3, place: bool) {
        let level = self.level;
        let host = &mut **self.host.get_mut();
        let Some(e) = level.entity_by_uuid(&*host, EntityUuid(uuid)) else { return };
        if place {
            let _ = e.teleport_to(host, to, None);
            return;
        }
        let Some(from) = e.position(&*host) else { return };
        let d2: f64 = (0..3).map(|i| (from[i] - to[i]).powi(2)).sum();
        let Some(mob) = host.mob(e) else { return };
        let _ = mob.clear_restriction(host);
        if crate::core::animals::tame::follow_step(d2) != crate::core::animals::tame::FollowStep::Idle {
            let _ = mob.move_to(host, to, 1.15);
        }
    }

    fn animal_pos(&self, uuid: u128) -> Option<Vec3> {
        let host = self.host.borrow();
        self.level.entity_by_uuid(&**host, EntityUuid(uuid))?.position(&**host)
    }

    fn hold_chunk(&mut self, at: Pos, hold: bool) -> bool {
        let level = self.level;
        let host = &mut **self.host.get_mut();
        level.chunk_ref(&*host, crate::core::claims::chunk(at)).is_some_and(|c| c.set_forced(host, hold))
    }

    fn stow_entity(&mut self, uuid: u128) -> bool {
        let level = self.level;
        let host = &mut **self.host.get_mut();
        let Some(entity) = level.entity_by_uuid(&*host, EntityUuid(uuid)) else { return false };
        if entity.is_alive(&*host) != Some(true) {
            return false;
        }
        let kind = super::kind_of(&*host, entity);
        let Some(mut saved) = entity.nbt(host) else { return false };
        saved.remove_str("Passengers");
        saved.insert(JavaString::from("id"), Tag::String(JavaString::from(kind.as_str())));
        super::pathing::leave(host, level, entity);
        if kind.is_empty() || !entity.discard(host) {
            return false;
        }
        super::set_protected(entity.id().get() as i32, false);
        self.cargo.entry(uuid).or_default().entity = Some(saved);
        self.entities.retain(|c, _| self.uuids.get(c) != Some(&uuid));
        self.save_soon();
        true
    }

    fn restore_entity(&mut self, uuid: u128, at: Vec3) -> bool {
        let level = self.level;
        let host = &mut **self.host.get_mut();
        // Still in the world when the server stopped before the removal was saved.
        let entity = if let Some(entity) = level.entity_by_uuid(&*host, EntityUuid(uuid)) {
            let _ = entity.teleport_to(host, at, None);
            entity
        } else {
            let Some(saved) = self.cargo.get(&uuid).and_then(|c| c.entity.clone()) else { return false };
            let Some(Tag::String(kind)) = saved.get_str("id") else { return false };
            let Ok(kind) = kind.to_string() else { return false };
            let Ok(Some(entity)) = level.summon(host, &kind, at, saved) else { return false };
            entity
        };
        if let Some(cargo) = self.cargo.get_mut(&uuid) {
            cargo.entity = None;
        }
        if let Some((&c, _)) = self.uuids.iter().find(|(_, u)| **u == uuid) {
            self.entities.insert(c, entity);
        }
        self.save_soon();
        true
    }

    fn sit(&mut self, c: ColonistId, at: Vec3, face: Vec3) {
        let Some(e) = self.entities.get(&c).copied() else { return };
        let (dx, dz) = (face[0] - at[0], face[2] - at[2]);
        // Minecraft yaw: 0 faces south (+z), 90 west (-x).
        let yaw = (-dx).atan2(dz).to_degrees() as f32;
        let level = self.level;
        let host = &mut **self.host.get_mut();
        super::pathing::stop(host, level, e);
        let _ = e.teleport_to(host, at, Some([yaw, 0.0]));
    }

    fn fish(&mut self, c: ColonistId, water: Pos, luck: f32, tool: &str) -> Result<Vec<(String, u32)>, Reason> {
        if self.block_id(water).as_deref() != Some("minecraft:water") {
            return Err(Reason::Refused("no water there".into()));
        }
        if self.cargo_mut(c).is_none() {
            return Err(Reason::Unloaded);
        }
        let at = [f64::from(water[0]) + 0.5, f64::from(water[1]) + 0.5, f64::from(water[2]) + 0.5];
        let rod = self.peek_tool(c, tool);
        let level = self.level;
        let rolled = level.roll_loot(&mut **self.host.get_mut(), crate::core::fishing::LOOT_TABLE, at, rod.as_ref(), None, luck);
        let stacks = match rolled {
            Ok(Some(stacks)) => stacks,
            Ok(None) => return Err(Reason::Refused("no fishing table".into())),
            Err(e) => return Err(Reason::Refused(format!("{e:?}"))),
        };
        let host = self.host.borrow();
        let uuid = *self.uuids.get(&c).ok_or(Reason::Unloaded)?;
        let cargo = self.cargo.get_mut(&uuid).ok_or(Reason::Unloaded)?;
        let mut staged = Cargo { stacks: cargo.stacks.clone(), ..Default::default() };
        let mut caught = Vec::new();
        for stack in stacks {
            let item = stack.item().id(&**host).ok_or_else(|| Reason::Refused("unknown loot".into()))?.to_owned();
            if staged.inv_free(&**host, &ItemResource::of(&stack)) < stack.count() {
                return Err(Reason::NoStorageSpace);
            }
            staged.inv_add(&**host, &stack);
            caught.push((item, stack.count()));
        }
        cargo.stacks = staged.stacks;
        drop(host);
        self.gesture(c, at, true);
        Ok(caught)
    }

    fn fish_ink(&mut self, c: ColonistId, water: Pos) -> Result<Vec<(String, u32)>, Reason> {
        if self.block_id(water).as_deref() != Some("minecraft:water") {
            return Err(Reason::Refused("no water there".into()));
        }
        if self.cargo_mut(c).is_none() {
            return Err(Reason::Unloaded);
        }
        let item_id = if super::mobs::water::has_glow_squid_near(&**self.host.borrow(), self.level, water) {
            "minecraft:glow_ink_sac"
        } else {
            "minecraft:ink_sac"
        };
        let key = self
            .host
            .borrow()
            .item_key(&Identifier::parse(item_id).map_err(|_| Reason::Refused("bad item".into()))?)
            .ok_or_else(|| Reason::Refused("unknown ink sac".into()))?;
        let stack = ItemStack::new(key, 1).ok_or_else(|| Reason::Refused("empty stack".into()))?;
        {
            let host = self.host.borrow();
            let uuid = *self.uuids.get(&c).ok_or(Reason::Unloaded)?;
            let cargo = self.cargo.get_mut(&uuid).ok_or(Reason::Unloaded)?;
            if cargo.inv_free(&**host, &ItemResource::of(&stack)) < stack.count() {
                return Err(Reason::NoStorageSpace);
            }
            cargo.inv_add(&**host, &stack);
        }
        let at = [f64::from(water[0]) + 0.5, f64::from(water[1]) + 0.5, f64::from(water[2]) + 0.5];
        self.gesture(c, at, true);
        Ok(vec![(item_id.to_owned(), 1)])
    }

    fn water_life_near(&self, water: Pos) -> crate::core::mobs::water::WaterCounts {
        super::mobs::water::count_near(&**self.host.borrow(), self.level, water)
    }

    /// The tool's stack wears by `amount` (`ItemStack::hurt_and_break`): the damage stays on the stack,
    /// which goes back where it was; at its most damage the rod breaks away and is not given back.
    fn wear_tool(&mut self, c: ColonistId, tool: &str, amount: i32) -> Result<bool, Reason> {
        let (stack, to_hand) = self.take_tool(c, tool).ok_or_else(|| Reason::NoTool(tool.to_owned()))?;
        let level = self.level;
        let worn = stack.hurt_and_break(&mut **self.host.get_mut(), level, amount, None);
        match worn {
            Ok(Some(s)) => {
                self.return_tool(c, Some(s), to_hand);
                Ok(false)
            }
            Ok(None) => Ok(true),
            Err(e) => {
                self.return_tool(c, Some(stack), to_hand);
                Err(Reason::Refused(format!("{e:?}")))
            }
        }
    }

    fn gesture(&mut self, c: ColonistId, at: Vec3, swing: bool) {
        let Some(e) = self.entities.get(&c).copied() else { return };
        let host = &mut **self.host.get_mut();
        if let Some(mob) = host.mob(e) {
            let _ = mob.look_at(host, at);
        }
        if swing {
            if let Some(living) = host.living(e) {
                let _ = living.swing(host, Hand::Main, false);
            }
        }
    }

    fn heal(&mut self, c: ColonistId, amount: f32) -> bool {
        let Some(living) = self.living(c) else { return false };
        let host = &mut **self.host.get_mut();
        living.heal(host, amount)
    }

    fn snowman(&mut self, _c: ColonistId, at: Pos) -> Result<(), Reason> {
        let refused = || Reason::Refused("nothing there".into());
        if self.block_id(at).as_deref() != Some("minecraft:snow") {
            return Err(refused());
        }
        let top = [at[0], at[1] + 1, at[2]];
        if !matches!(self.block(top), BlockView::Air) || self.block_id(top).is_some() {
            return Err(Reason::Refused("occupied".into()));
        }
        let state = {
            let host = self.host.borrow();
            let states = host.block_states();
            states.metadata().and_then(|meta| meta.default_state(meta.key("minecraft:snow_block")?).ok())
        }
        .ok_or_else(refused)?;
        let level = self.level;
        let host = &mut **self.host.get_mut();
        // Clients only, as builders set parts: neighbour updates from here stop the server.
        for p in [at, top] {
            if !matches!(level.set_block(host, p, state, BlockUpdateFlags::CLIENTS), Ok(true)) {
                return Err(refused());
            }
        }
        Ok(())
    }

    fn downed(&self, handle: u64) -> bool {
        let Some(e) = self.creature(handle) else { return false };
        let host = self.host.borrow();
        let Some(living) = host.living(e) else { return false };
        match (living.health(&**host), living.max_health(&**host)) {
            (Some(h), Some(m)) => crate::core::prison::is_downed(h, m),
            _ => false,
        }
    }

    fn capture(&mut self, _c: ColonistId, handle: u64) -> Result<(), Reason> {
        let e = self.creature(handle).ok_or(Reason::Refused("gone".into()))?;
        let host = &mut **self.host.get_mut();
        // Picked up: the raider leaves the world; the cell gets its prisoner when it is carried there.
        if let Some(uuid) = e.uuid(host) {
            super::raid_world::note(crate::core::raids::Note::Captured { uuid });
        }
        if e.discard(host) { Ok(()) } else { Err(Reason::Refused("gone".into())) }
    }

    fn jail(&mut self, name: &str, cot: Pos) -> Result<u128, Reason> {
        let level = self.level;
        let host = &mut **self.host.get_mut();
        let at = [cot[0] as f64 + 0.5, cot[1] as f64 + 0.6, cot[2] as f64 + 0.5];
        let entity = level.spawn_mob(host, super::COLONIST, at, SpawnReason::Event).ok_or(Reason::Refused("not now".into()))?;
        let uuid = entity.uuid(host).ok_or(Reason::Refused("not now".into()))?;
        super::colonist_joined(host, entity);
        let _ = entity.set_custom_name(host, Some(Text::literal(name.to_owned())));
        if let Some(living) = host.living(entity) {
            for (slot, item) in [(EquipmentSlot::Chest, crate::core::prison::UNIFORM[0]), (EquipmentSlot::Legs, crate::core::prison::UNIFORM[1])] {
                let stack = host.item_key(&Identifier::parse(item).map_err(|_| Reason::Refused("not now".into()))?).and_then(|k| ItemStack::new(k, 1));
                let _ = living.set_equipment(host, slot, stack);
            }
        }
        Ok(uuid)
    }

    fn undress(&mut self, c: ColonistId) {
        let Some(living) = self.living(c) else { return };
        let host = &mut **self.host.get_mut();
        for slot in [EquipmentSlot::Chest, EquipmentSlot::Legs] {
            let _ = living.set_equipment(host, slot, None);
        }
    }

    fn execute(&mut self, c: ColonistId) {
        let Some(e) = self.entities.get(&c).copied() else { return };
        let host = &mut **self.host.get_mut();
        super::set_protected(e.id().get() as i32, false);
        let _ = e.kill(host);
    }

    fn dismiss(&mut self, c: ColonistId) {
        let Some(e) = self.entities.get(&c).copied() else { return };
        let level = self.level;
        let host = &mut **self.host.get_mut();
        super::pathing::leave(host, level, e);
        super::set_protected(e.id().get() as i32, false);
        let _ = e.discard(host);
    }

    fn see_off(&mut self, c: ColonistId, uuid: u128) {
        self.dismiss(c);
        self.entities.remove(&c);
        self.cargo.remove(&uuid);
    }

    fn leader_pos(&self, owner: u128) -> Option<Vec3> {
        let host = self.host.borrow();
        let e = self.level.entity_by_uuid(&**host, EntityUuid(owner))?;
        e.position(&**host)
    }

    fn peaceful(&self) -> bool {
        let host = self.host.borrow();
        self.level.difficulty(&**host) == Some("peaceful")
    }

    fn strike(&mut self, c: ColonistId, victim: ColonistId, damage: f32) -> bool {
        let (Some(a), Some(v)) = (self.entities.get(&c).copied(), self.entities.get(&victim).copied()) else { return false };
        let host = &mut **self.host.get_mut();
        matches!(v.hurt(host, "minecraft:mob_attack", damage, Some(a), Some(a)), Some(true))
    }

    fn punch(&mut self, c: ColonistId, victim: ColonistId, damage: f32) -> bool {
        let (Some(living), Some(target)) = (self.living(c), self.entities.get(&victim).map(|v| v.id().get() as i32)) else { return false };
        let Ok(held) = super::weapon_stats::read_main_hand(&**self.host.borrow(), living) else { return false };
        // The game reads the weapon in the hand for armour, shields and enchantments, so it is put away for the blow.
        if held.is_some() && !self.set_hand(c, living, None) {
            return false;
        }
        // The blow itself deals 1, which the punch scales.
        let punch = super::unarmed::Punch { target, damage, penetration: 0.0, damage_type: "foundry_settlements:blunt".into(), spent: false };
        let landed = super::unarmed::with_punch(Some(punch), || self.strike(c, victim, 1.0));
        if let Some(held) = held {
            let empty = matches!(super::weapon_stats::read_main_hand(&**self.host.borrow(), living), Ok(None));
            if !empty || !self.set_hand(c, living, Some(held.clone())) {
                let _ = self.retain_output(c, held, true);
            }
        }
        landed
    }

    fn hit_player(&mut self, c: ColonistId, owner: u128, damage: f32) -> Result<bool, Reason> {
        // Vanilla rules: peaceful means no damage; the game's own hurt applies armour, creative mode
        // and invulnerability.
        if self.peaceful() {
            return Ok(false);
        }
        let a = *self.entities.get(&c).ok_or(Reason::Unloaded)?;
        let p = {
            let host = self.host.borrow();
            self.level.entity_by_uuid(&**host, EntityUuid(owner)).ok_or(Reason::Unloaded)?
        };
        let host = &mut **self.host.get_mut();
        Ok(matches!(p.hurt(host, "minecraft:mob_attack", damage, Some(a), Some(a)), Some(true)))
    }

    fn ignite(&mut self, c: ColonistId, pos: Pos) -> Result<(), Reason> {
        let _ = c;
        let state = {
            let host = self.host.borrow();
            let states = host.block_states();
            states.metadata().and_then(|meta| meta.default_state(meta.key("minecraft:fire")?).ok())
        }
        .ok_or_else(|| Reason::Refused("no fire".into()))?;
        let level = self.level;
        let host = &mut **self.host.get_mut();
        match level.set_block(host, pos, state, BlockUpdateFlags::CLIENTS) {
            Ok(true) => Ok(()),
            _ => Err(Reason::Refused("nothing lit".into())),
        }
    }

    fn set_door(&mut self, pos: Pos, open: bool) {
        let level = self.level;
        let host = &mut **self.host.get_mut();
        let _ = level.set_block_property(host, pos, "open", if open { "true" } else { "false" }, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS);
    }

    fn throw(&mut self, c: ColonistId, item: &str, at: Vec3) -> Result<(), Reason> {
        let from = self.eye(c).ok_or(Reason::Unloaded)?;
        let stack = {
            let host = self.host.borrow();
            let host: &dyn Host = &**host;
            let uuid = *self.uuids.get(&c).ok_or(Reason::Unloaded)?;
            self.cargo.get_mut(&uuid).and_then(|cargo| cargo.take_one(host, item))
        }
        .ok_or_else(|| Reason::WaitingFor(item.to_owned()))?;
        let (dx, dy, dz) = (at[0] - from[0], at[1] - from[1], at[2] - from[2]);
        let len = (dx * dx + dy * dy + dz * dz).sqrt().max(0.1);
        let motion = [dx / len * 0.35, 0.25, dz / len * 0.35];
        let level = self.level;
        let host = &mut **self.host.get_mut();
        match level.spawn_item_with_motion(host, from[0], from[1], from[2], stack.clone(), motion, 40) {
            Ok(Some(_)) => Ok(()),
            _ => {
                let _ = self.retain_output(c, stack, false);
                Err(Reason::Refused("nothing placed".into()))
            }
        }
    }

    fn living_in(&self, min: Pos, max: Pos) -> Vec<(u128, Vec3)> {
        let mut host = self.host.borrow_mut();
        super::roof_collapse::living_in(&mut **host, self.level, min, max)
    }

    // ---- guests and trade (RC2, RC3)
    fn guest_spawn(&mut self, name: &str, at: Vec3) -> Result<u128, Reason> {
        let level = self.level;
        let host = &mut **self.host.get_mut();
        let entity = level.spawn_mob(host, super::COLONIST, at, SpawnReason::Event).ok_or(Reason::Refused("not now".into()))?;
        let uuid = entity.uuid(host).ok_or(Reason::Refused("not now".into()))?;
        super::colonist_joined(host, entity);
        let _ = entity.set_custom_name(host, Some(Text::literal(name.to_owned())));
        Ok(uuid)
    }

    fn guest_pos(&self, uuid: u128) -> Option<Vec3> {
        let host = self.host.borrow();
        let host = &**host;
        self.level.entity_by_uuid(host, EntityUuid(uuid))?.position(host)
    }

    fn guest_arm(&mut self, uuid: u128, colour: &str) {
        let level = self.level;
        let host = &mut **self.host.get_mut();
        if let Some(e) = level.entity_by_uuid(&*host, EntityUuid(uuid)) {
            super::faction_npcs::dress(host, e, colour, Some(2));
        }
    }

    fn guest_swing(&mut self, uuid: u128) {
        super::citizens::emit_action_cue(uuid, super::action_poses::ActionPose::Swing, self.time);
    }

    fn guest_walk(&mut self, uuid: u128, target: Pos, speed: f64) {
        let (level, now) = (self.level, self.time);
        let host = &mut **self.host.get_mut();
        if let Some(e) = level.entity_by_uuid(&*host, EntityUuid(uuid)) {
            super::pathing::walk(host, level, e, target, speed, now, None);
        }
    }

    fn guest_place(&mut self, uuid: u128, at: Vec3) {
        let level = self.level;
        let host = &mut **self.host.get_mut();
        if let Some(e) = level.entity_by_uuid(&*host, EntityUuid(uuid)) {
            super::pathing::stop(host, level, e);
            let _ = e.teleport_to(host, at, None);
        }
    }

    fn guest_rename(&mut self, uuid: u128, name: &str) {
        let level = self.level;
        let host = &mut **self.host.get_mut();
        if let Some(e) = level.entity_by_uuid(&*host, EntityUuid(uuid)) {
            super::pathing::stop(host, level, e);
            let _ = e.set_custom_name(host, Some(Text::literal(name.to_owned())));
        }
    }

    fn guest_attack(&mut self, uuid: u128, victim: ColonistId, damage: f32) -> bool {
        let level = self.level;
        let Some(v) = self.entities.get(&victim).copied() else { return false };
        let host = &mut **self.host.get_mut();
        let Some(a) = level.entity_by_uuid(&*host, EntityUuid(uuid)) else { return false };
        // The attack target, where the guest's brain takes one. The colonist is a villager, whose brain
        // has no attack memory, so this usually answers false and the blow below is the whole effect.
        let mut done = false;
        if let (Some(mob), Some(target)) = (host.mob(a), host.living(v)) {
            done = mob.set_target(host, Some(target)) || mob.set_brain_target(host, Some(target));
            let _ = mob.set_aggressive(host, true);
        }
        // Peaceful means no damage, as for a colonist's blow at the leader.
        if level.difficulty(&*host) != Some("peaceful") {
            done |= matches!(v.hurt(host, "minecraft:mob_attack", damage, Some(a), Some(a)), Some(true));
        }
        done
    }

    fn guest_remove(&mut self, uuid: u128) {
        let level = self.level;
        let host = &mut **self.host.get_mut();
        if let Some(e) = level.entity_by_uuid(&*host, EntityUuid(uuid)) {
            super::pathing::leave(host, level, e);
            let _ = e.discard(host);
        }
    }

    // ---- RAIDS: each forwards to the file of the slice that fills it.
    fn day_time(&self) -> u64 {
        let host = self.host.borrow();
        self.level.day_time(&**host).unwrap_or(0).rem_euclid(24_000) as u64
    }

    fn day_clock(&self) -> u64 {
        let host = self.host.borrow();
        self.level.day_time(&**host).unwrap_or(0).max(0) as u64
    }

    fn difficulty_id(&self) -> u8 {
        let host = self.host.borrow();
        match self.level.difficulty(&**host) {
            Some("peaceful") => 0,
            Some("easy") => 1,
            Some("hard") => 3,
            _ => 2,
        }
    }

    fn any_online(&self, players: &[u128]) -> bool {
        super::raid_world::any_online(&**self.host.borrow(), players)
    }

    fn colony_players(&self, players: &[u128], heart: Pos, chunks: i32) -> u32 {
        super::raid_world::colony_players(&**self.host.borrow(), self.level, players, heart, chunks)
    }

    fn foreign_claim(&self, p: Pos, own: Pos) -> bool {
        super::townhall::foreign_claim(p, own)
    }

    fn raid_biome(&self, p: Pos) -> crate::core::raids::Biome {
        let host = self.host.borrow();
        let host: &dyn Host = &**host;
        super::raid_world::biome(host, self.level, p)
    }

    fn raider_spawn(&mut self, raider: &crate::core::raids::Spawn) -> Vec<u128> {
        let level = self.level;
        super::raid_world::spawn(&mut **self.host.get_mut(), level, raider)
    }

    fn turned_spawn(&mut self, raider: &crate::core::turned::TurnedSpawn) -> Option<u128> {
        let level = self.level;
        super::turned::spawn(&mut **self.host.get_mut(), level, raider)
    }

    fn raider_pos(&self, uuid: u128) -> Option<Vec3> {
        let host = self.host.borrow();
        super::raid_world::pos(&**host, self.level, uuid)
    }

    fn raider_leaves_shut(&mut self, uuid: u128, door: Pos) {
        let host = self.host.borrow();
        if let Some(entity) = self.level.entity_by_uuid(&**host, EntityUuid(uuid)) {
            // Told every few ticks: a little over that is enough.
            super::pathing::leave_shut(entity, door, self.time, self.time + 20);
        }
    }

    fn raider_remove(&mut self, uuid: u128) {
        let level = self.level;
        super::raid_world::remove(&mut **self.host.get_mut(), level, uuid);
    }

    fn raider_glow(&mut self, uuid: u128) {
        let level = self.level;
        super::raid_world::glow(&mut **self.host.get_mut(), level, uuid);
    }

    fn raid_sound(&mut self, players: &[u128], sound: &str) {
        super::raid_world::sound(&mut **self.host.get_mut(), players, sound);
    }

    fn event_letter_sound(&mut self, players: &[u128], sound: &str) {
        super::events::letter_sound(&mut **self.host.get_mut(), players, sound);
    }

    fn raid_bar(&mut self, bar: &crate::core::raids::Bar) {
        super::raid_world::bar(&mut **self.host.get_mut(), bar);
    }

    fn raid_bar_remove(&mut self, key: (Pos, u64)) {
        super::raid_world::bar_remove(&mut **self.host.get_mut(), key);
    }

    fn raider_creature(&self, uuid: u128) -> Option<Creature> {
        let host = self.host.borrow();
        let host: &dyn ServerHost = &**host;
        let entity = self.level.entity_by_uuid(host, EntityUuid(uuid)).filter(|e| e.is_alive(host) == Some(true))?;
        let (pos, kind) = (entity.position(host)?, entity.kind(host)?.id(host)?.as_str().to_owned());
        let handle = creature_handle(uuid);
        self.known.borrow_mut().insert(handle, uuid);
        Some(Creature { handle, kind, pos, hostile: true, can_breed: false, woolly: false, ..Default::default() })
    }

    fn raider_walk(&mut self, uuid: u128, target: Pos, speed: f64) {
        let level = self.level;
        super::raider_goals::walk(&mut **self.host.get_mut(), level, uuid, target, speed);
    }

    fn raider_carry_walk(&mut self, uuid: u128, target: Pos, speed: f64) {
        let level = self.level;
        super::raider_goals::carry_walk(&mut **self.host.get_mut(), level, uuid, target, speed);
    }

    fn raider_stroll(&mut self, uuid: u128, target: Pos, speed: f64) {
        let level = self.level;
        super::raider_goals::stroll(&mut **self.host.get_mut(), level, uuid, target, speed);
    }

    fn raider_foe(&self, uuid: u128) -> Option<Vec3> {
        super::raider_goals::foe(&**self.host.borrow(), self.level, uuid)
    }

    fn raider_break(&mut self, pos: Pos, drop: bool) -> bool {
        let level = self.level;
        super::raider_goals::break_block(&mut **self.host.get_mut(), level, pos, drop)
    }

    fn raider_hurt(&mut self, uuid: u128, amount: f32) {
        let level = self.level;
        super::raider_goals::hurt(&mut **self.host.get_mut(), level, uuid, amount);
    }

    fn hardness(&self, pos: Pos) -> Option<f32> {
        let host = self.host.borrow();
        let host: &dyn Host = &**host;
        super::raider_goals::hardness(host, self.level, pos)
    }

    fn raider_health(&self, uuid: u128) -> Option<(f32, f32)> {
        let host = self.host.borrow();
        super::raid_damage::health(&**host, self.level, uuid)
    }

    fn raider_hits(&mut self, uuid: u128) -> Vec<crate::core::downed_fate::HitCtx> {
        let host = self.host.borrow();
        super::raid_damage::take_hits(&**host, self.level, uuid)
    }

    fn hit_report(&mut self, report: &crate::core::body_armour::HitReport) {
        super::hitscan::debug::report(&mut **self.host.get_mut(), report);
    }

    fn raider_body_down(&mut self, uuid: u128) -> bool {
        let level = self.level;
        super::raid_damage::body_down(&mut **self.host.get_mut(), level, uuid)
    }

    fn raider_down(&mut self, uuid: u128, down: bool) {
        let level = self.level;
        super::raid_damage::down(&mut **self.host.get_mut(), level, uuid, down);
    }

    fn construct_halt(&mut self, uuid: u128, halt: bool) {
        let level = self.level;
        super::mobs::constructs::halt_uuid(&mut **self.host.get_mut(), level, uuid, halt);
    }

    fn raider_kill(&mut self, uuid: u128) {
        let level = self.level;
        super::raid_damage::kill(&mut **self.host.get_mut(), level, uuid);
    }

    fn raider_rules(&mut self, uuid: u128, walking: bool, floor: f32) {
        let level = self.level;
        super::raid_damage::rules(&**self.host.get_mut(), level, uuid, walking, floor);
    }

    fn raider_speed(&mut self, uuid: u128, ticks: i32) {
        let level = self.level;
        super::raid_damage::speed(&mut **self.host.get_mut(), level, uuid, ticks);
    }

    fn raider_carry(&mut self, carrier: u128, ally: u128) -> bool {
        let level = self.level;
        super::raid_damage::carry(&mut **self.host.get_mut(), level, carrier, ally)
    }

    fn raider_dismount(&mut self, ally: u128) {
        let level = self.level;
        super::raid_damage::dismount(&mut **self.host.get_mut(), level, ally);
    }

    // RAIDS-R4B
    fn raider_offhand(&mut self, uuid: u128, item: Option<&str>) {
        let level = self.level;
        super::raid_fire::offhand(&mut **self.host.get_mut(), level, uuid, item);
    }

    fn raider_both_hands(&self, uuid: u128) -> bool {
        let host = self.host.borrow();
        self.level.entity_by_uuid(&**host, EntityUuid(uuid)).is_none_or(|e| super::raider_body::both_hands(e.id().get()))
    }

    fn raider_loot(&mut self, at: Pos, stacks: usize) -> Vec<(String, u32)> {
        let level = self.level;
        let host = &mut **self.host.get_mut();
        let Some(cap) = level.capability(host, &ITEMS, at, direction(Face::Up)) else { return Vec::new() };
        let mut taken = Vec::new();
        for i in 0..cap.size(host) {
            if taken.len() == stacks {
                break;
            }
            let n = cap.amount(host, i);
            let Some(res) = cap.resource(host, i).filter(|_| n > 0) else { continue };
            let Some(item) = item_id(host, &res) else { continue };
            let got = host.transaction(|h, tx| cap.extract(h, tx, &res, n).map_err(|_| ())).unwrap_or(0);
            if got > 0 {
                taken.push((item, got));
            }
        }
        taken
    }

    fn kidnap_carry(&mut self, carrier: u128, captive: ColonistId) -> bool {
        let Some(&captive) = self.entities.get(&captive) else { return false };
        let level = self.level;
        super::kidnap_world::carry(&mut **self.host.get_mut(), level, carrier, captive)
    }

    fn kidnap_drop(&mut self, captive: ColonistId) {
        let Some(&captive) = self.entities.get(&captive) else { return };
        super::kidnap_world::drop(&mut **self.host.get_mut(), captive);
    }

    // KIDNAP (begin)
    fn world_seed(&self) -> u64 {
        let host = self.host.borrow();
        self.level.seed(&**host).unwrap_or(0) as u64
    }

    fn player_within(&self, pos: Pos, radius: f64) -> bool {
        let host = self.host.borrow();
        let host: &dyn ServerHost = &**host;
        players_in(host, self.level).any(|(_, at)| {
            let (dx, dz) = (at[0] - f64::from(pos[0]) - 0.5, at[2] - f64::from(pos[2]) - 0.5);
            dx * dx + dz * dz <= radius * radius
        })
    }

    fn player_near(&self, pos: Pos, radius: f64) -> bool {
        let host = self.host.borrow();
        players_in(&**host, self.level).any(|(_, at)| (0..3).map(|i| (at[i] - f64::from(pos[i]) - 0.5).powi(2)).sum::<f64>() <= radius * radius)
    }

    fn player_pos(&self, player: u128) -> Option<Vec3> {
        let host = self.host.borrow();
        let host: &dyn ServerHost = &**host;
        let p = host.player(player)?;
        if p.level(host) != Some(self.level) || p.game_mode(host) == Some(GameMode::Spectator) {
            return None;
        }
        p.body(host)?.entity().position(host)
    }

    fn player_foe(&self, player: u128) -> Option<Creature> {
        self.player_pos(player)?;
        {
            let host = self.host.borrow();
            let host: &dyn ServerHost = &**host;
            if host.player(player)?.game_mode(host) == Some(GameMode::Creative) {
                return None;
            }
        }
        self.raider_creature(player)
    }

    fn has_block_entity(&self, pos: Pos) -> bool {
        let host = self.host.borrow();
        host.block_entity(self.level, pos).is_some()
    }

    fn outpost_spawn_guard(&mut self, camp_center: Pos, record_id: u32, spawn: &crate::core::raids::Spawn) -> Option<u128> {
        let level = self.level;
        super::prison_camp_world::spawn_guard(&mut **self.host.get_mut(), level, camp_center, record_id, spawn)
    }

    fn outpost_spawn_captive(&mut self, camp_center: Pos, record_id: u32, name: &str, at: Vec3, downed: bool) -> Option<u128> {
        let level = self.level;
        super::prison_camp_world::spawn_captive(&mut **self.host.get_mut(), level, camp_center, record_id, name, at, downed)
    }

    fn outpost_set_captive_free(&mut self, uuid: u128, free: bool) {
        let level = self.level;
        super::prison_camp_world::set_captive_free(&mut **self.host.get_mut(), level, uuid, free);
    }

    fn spawn_betrayed_sleeper(&mut self, camp_center: Pos, colonist_uuid: u128, spawn: &crate::core::turned::TurnedSpawn) -> Option<u128> {
        let level = self.level;
        super::rumour_world::spawn_betrayed(&mut **self.host.get_mut(), level, camp_center, colonist_uuid, spawn)
    }

    fn outpost_clear_tags(&mut self, uuid: u128) {
        let level = self.level;
        super::prison_camp_world::clear_tags(&mut **self.host.get_mut(), level, uuid);
    }

    fn set_child_scale(&mut self, c: ColonistId, child: bool) {
        let (Some(&uuid), Some(living)) = (self.uuids.get(&c), self.living(c)) else { return };
        let host = &mut **self.host.get_mut();
        super::children::sync_scale(host, living, uuid, child);
    }
    // KIDNAP (end)

    fn spawn_raiders(&mut self, at: Pos, n: u32) -> u32 {
        let level = self.level;
        let host = &mut **self.host.get_mut();
        let mut made = 0;
        for k in 0..n {
            let spot = [f64::from(at[0]) + 0.5 + f64::from(k % 3), f64::from(at[1]), f64::from(at[2]) + 0.5 + f64::from(k / 3)];
            if level.spawn_mob(host, "minecraft:pillager", spot, SpawnReason::Event).is_some() {
                made += 1;
            }
        }
        made
    }

    fn siege_crew(&mut self, kind: &'static str, at: Pos) -> Option<u128> {
        let level = self.level;
        super::raiders::spawn_camp(&mut **self.host.get_mut(), level, kind, at)
    }

    fn siege_post(&mut self, uuid: u128) {
        let level = self.level;
        super::raiders::hold_post(&mut **self.host.get_mut(), level, uuid);
    }

    fn skyfall_smoke(&mut self, at: Pos) {
        super::event_marks::skyfall(&mut **self.host.get_mut(), self.level, at);
    }

    fn mortar_burst(&mut self, at: Pos) {
        let level = self.level;
        let from = [f64::from(at[0]) + 0.5, f64::from(at[1]) + 0.5, f64::from(at[2]) + 0.5];
        level.play_sound(&mut **self.host.get_mut(), "minecraft:entity.generic.explode", from, SoundSource::Hostile, 4.0, 0.8, None);
    }

    fn turret_targets(&self, at: Pos, radius: f64) -> Vec<Vec3> {
        let host = self.host.borrow();
        let host: &dyn ServerHost = &**host;
        let centre = at.map(|v| f64::from(v) + 0.5);
        host.players()
            .server_players()
            .into_iter()
            .filter(|p| {
                p.level(host) == Some(self.level)
                    && !matches!(p.game_mode(host), Some(GameMode::Spectator | GameMode::Creative))
            })
            .filter_map(|p| p.body(host)?.entity().position(host))
            .map(|p| [p[0], p[1] + 1.0, p[2]])
            .filter(|p| (0..3).map(|i| (p[i] - centre[i]).powi(2)).sum::<f64>() <= radius * radius)
            .collect()
    }

    fn turret_shoot(&mut self, from: Vec3, velocity: Vec3) -> bool {
        super::shots::queue_turret(from, velocity, self.time)
    }

    fn spawn_event_mobs(&mut self, entity: &str, at: Pos, count: u32, disposition: crate::core::event_registry::MobDisposition) -> u32 {
        use crate::core::event_registry::MobDisposition;
        let level = self.level;
        let host = &mut **self.host.get_mut();
        let mut made = 0;
        for k in 0..count {
            let spot = [f64::from(at[0]) + 0.5 + f64::from(k % 3), f64::from(at[1]), f64::from(at[2]) + 0.5 + f64::from(k / 3)];
            if let Some(mob) = level.spawn_mob(host, entity, spot, SpawnReason::Event) {
                match disposition {
                    MobDisposition::Hostile => {}
                    MobDisposition::Frenzied => {
                        super::animals::table::set_mob_tag(host, mob, crate::core::mobs::traits::MobTag::Mad, true);
                    }
                    MobDisposition::Tame => {
                        let _ = mob.add_tag(host, crate::core::animals::TAG_TAMED);
                    }
                }
                made += 1;
            }
        }
        made
    }

    fn event_spawn_herd(&mut self, colony: u32, entity: &str, at: Pos, count: u32) -> u32 {
        if super::animals::def(&**self.host.borrow(), entity).is_none() {
            return self.spawn_event_mobs(entity, at, count, crate::core::event_registry::MobDisposition::Tame);
        }
        let (level, now) = (self.level, self.time);
        super::animals::tame::event_herd(&mut **self.host.get_mut(), level, colony, entity, at, count, now)
    }

    fn event_wild_animal(&mut self, colony: u32, near: Pos, radius: u32, change: crate::core::event_registry::AnimalChange, seed: u64) -> Option<u128> {
        let (level, now) = (self.level, self.time);
        super::animals::tame::event_wild(&mut **self.host.get_mut(), level, colony, near, radius, change, seed, now)
    }

    fn mad_animal(&self, uuid: u128) -> crate::core::easy_events::MadState {
        let host = self.host.borrow();
        super::animals::tame::mad_state(&**host, self.level, uuid)
    }

    fn calm_animal(&mut self, uuid: u128) {
        super::animals::tame::calm(&mut **self.host.get_mut(), self.level, uuid);
    }

    fn event_falling_crate(&mut self, from: Pos) {
        super::event_marks::falling_crate(&mut **self.host.get_mut(), self.level, from);
    }

    fn blight_mark(&mut self, at: Pos) {
        super::event_marks::blight(&mut **self.host.get_mut(), self.level, at);
    }

    fn spawn_event_items(&mut self, at: Pos, loot_table: Option<&str>, item: Option<&str>, count: u32, crates: bool) -> u32 {
        let x = f64::from(at[0]) + 0.5;
        let y = f64::from(at[1]) + if crates { 16.0 } else { 1.2 };
        let z = f64::from(at[2]) + 0.5;
        let mut dropped = 0u32;
        if let Some(table) = loot_table {
            let level = self.level;
            let host = &mut **self.host.get_mut();
            if let Ok(Some(stacks)) = level.roll_loot(host, table, [x, y, z], None, None, 0.0) {
                for stack in stacks {
                    if level.spawn_item(host, x, y, z, stack, 10).is_ok() {
                        dropped += 1;
                    }
                }
            }
        }
        if let Some(item_id) = item {
            let mut left = count.max(1);
            while left > 0 {
                let k = left.min(64);
                let Some(stack) = self.trade_stack(item_id, k) else { break };
                let level = self.level;
                let host = &mut **self.host.get_mut();
                if level.spawn_item(host, x, y, z, stack, 10).is_ok() {
                    dropped += 1;
                }
                left -= k;
            }
        }
        dropped
    }

    fn event_structure_size(&mut self, id: &str, at: Pos) -> Option<Pos> {
        let level = self.level;
        super::event_structures::template_size(&mut **self.host.get_mut(), level, id, at)
    }

    fn event_volume_empty(&self, at: Pos, size: Pos) -> bool {
        super::event_structures::volume_empty(&**self.host.borrow(), self.level, at, size)
    }

    fn event_place_structure(&mut self, id: &str, at: Pos) -> Option<bool> {
        if super::event_structures::queue_place(id, at) { None } else { Some(false) }
    }

    fn event_structure_result(&mut self, at: Pos) -> Option<bool> {
        super::event_structures::take_result(at)
    }

    fn event_run_function(&mut self, id: &str) -> bool {
        super::event_structures::queue_function(id)
    }

    fn persist_soon(&mut self) {
        self.save_soon();
    }

    fn event_flood_river(&self, center: Pos, radius: i32) -> Option<Pos> {
        super::river_flood::river(&**self.host.borrow(), self.level, center, radius)
    }

    fn event_flood_probe(&self, p: Pos) -> crate::core::river_flood::FloodProbe {
        super::river_flood::probe(&**self.host.borrow(), self.level, p)
    }

    fn event_volcanic(&self, p: Pos) -> bool {
        super::river_flood::volcanic(&**self.host.borrow(), self.level, p)
    }

    fn event_fluid_put(&mut self, p: Pos, fluid: crate::core::river_flood::Fluid) {
        super::river_flood::put(&mut **self.host.get_mut(), self.level, p, fluid);
    }

    fn event_fluid_clear(&mut self, p: Pos, leave: Option<&str>) -> bool {
        super::river_flood::clear(&mut **self.host.get_mut(), self.level, p, leave)
    }

    fn event_fluid_chunks(&mut self, now: u64) -> Vec<[i32; 2]> {
        super::river_flood::chunks(&**self.host.get_mut(), now)
    }

    fn event_fluid_record(&mut self, chunk: [i32; 2]) -> Option<crate::core::river_flood::FloodRecord> {
        super::river_flood::record(&mut **self.host.get_mut(), self.level, chunk)
    }

    fn set_event_fluid_record(&mut self, chunk: [i32; 2], record: &crate::core::river_flood::FloodRecord) -> bool {
        super::river_flood::set_record(&mut **self.host.get_mut(), chunk, record)
    }

    fn event_fluid_strays(&mut self, max: usize) -> Vec<Pos> {
        super::river_flood::strays(max)
    }

    fn event_lightning_target(&mut self, x: i32, z: i32) -> Option<Pos> {
        let level = self.level;
        let host = &mut **self.host.get_mut();
        let top = column_height(&*host, level, x, z, Heightmap::MotionBlocking)?;
        level.lightning_target(host, [x, top, z])
    }

    fn event_lightning(&mut self, at: Pos) -> bool {
        let level = self.level;
        level.strike_lightning(&mut **self.host.get_mut(), [f64::from(at[0]) + 0.5, f64::from(at[1]), f64::from(at[2]) + 0.5], false)
    }

    fn owners_near(&self, at: Pos, radius: i32) -> Vec<crate::core::animals::Owner> {
        let host = self.host.borrow();
        let mut owners = super::animals::allegiance::owners_near(&**host, self.level, at, radius);
        // The entity visit does not list the server's players.
        owners.extend(players_in(&**host, self.level).filter(|(_, p)| in_box(*p, at, radius)).map(|(id, _)| crate::core::animals::Owner::Player(id)));
        owners
    }

    fn surface_y(&self, x: i32, z: i32) -> Option<i32> {
        let host = self.host.borrow();
        Some(column_height(&**host, self.level, x, z, Heightmap::MotionBlockingNoLeaves)? - 1)
    }

    fn event_set_block(&mut self, at: Pos, id: &str) -> bool {
        let state = {
            let host = self.host.borrow();
            let states = host.block_states();
            states.metadata().and_then(|meta| meta.default_state(meta.key(id)?).ok())
        };
        let Some(state) = state else { return false };
        let level = self.level;
        let host = &mut **self.host.get_mut();
        matches!(level.set_block(host, at, state, BlockUpdateFlags::CLIENTS), Ok(true))
    }

    fn event_crate(&mut self, at: Pos, loot_table: &str) -> bool {
        let level = self.level;
        let host = &mut **self.host.get_mut();
        let centre = [f64::from(at[0]) + 0.5, f64::from(at[1]) + 0.5, f64::from(at[2]) + 0.5];
        let Ok(Some(stacks)) = level.roll_loot(host, loot_table, centre, None, None, 0.0) else {
            log::warn!("foundry: crate loot table {loot_table} did not roll; it is tried again");
            return false;
        };
        let Some(before) = level.block_state(&*host, at) else { return false };
        let there = matches!(self.block(at), BlockView::Block { ref id, .. } if id == "minecraft:barrel");
        if !there && !self.event_set_block(at, "minecraft:barrel") {
            return false;
        }
        let host = &mut **self.host.get_mut();
        let Some(cap) = level.capability(host, &ITEMS, at, direction(Face::Up)) else {
            log::warn!("foundry: crate at {at:?} has no item storage; it is tried again");
            // No barrel is left behind, or every try would hand out another one.
            if !there {
                let _ = level.set_block(host, at, before, BlockUpdateFlags::CLIENTS);
            }
            return false;
        };
        // From here on the crate is delivered: what the barrel does not take is held for `event_crate_rest`.
        for stack in &stacks {
            let res = ItemResource::of(stack);
            let put = host.transaction(|h, tx| cap.insert(h, tx, &res, stack.count()).map_err(|_| ())).unwrap_or(0);
            let left = stack.count().saturating_sub(put);
            if left > 0 && let Some(rest) = res.to_stack(left) {
                self.cargo.entry(crate_rest_key(at)).or_default().stacks.push(rest);
            }
        }
        log::info!("foundry: crate at {at:?} got {} stacks", stacks.len());
        true
    }

    fn event_crate_rest(&mut self, at: Pos) -> bool {
        let key = crate_rest_key(at);
        let Some(cargo) = self.cargo.get_mut(&key) else { return true };
        let level = self.level;
        let host = &mut **self.host.get_mut();
        let top = [f64::from(at[0]) + 0.5, f64::from(at[1]) + 1.2, f64::from(at[2]) + 0.5];
        let before = cargo.stacks.len();
        cargo.stacks.retain(|stack| !matches!(level.spawn_item(host, top[0], top[1], top[2], stack.clone(), 10), Ok(Some(_))));
        let left = cargo.stacks.len();
        if left == 0 {
            self.cargo.remove(&key);
        }
        if left < before {
            self.save_soon();
        }
        left == 0
    }

    fn network_ready(&self, at: Pos) -> bool {
        let host = self.host.borrow();
        super::ae2_net::ready(&**host, at)
    }

    fn network_items(&mut self, at: Pos) -> Counts {
        let host = &mut **self.host.get_mut();
        let mut counts = Counts::new();
        for (res, n) in super::ae2_net::items(host, at) {
            if let Some(id) = super::state::logical_item_id(host, &res) {
                learn_armour(host, &id, &res);
                let total = counts.entry(id).or_default();
                *total = total.saturating_add(n);
            }
        }
        counts
    }

    fn network_take(&mut self, c: ColonistId, at: Pos, item: &str, n: u32) -> Result<u32, Reason> {
        let uuid = *self.uuids.get(&c).ok_or(Reason::Unloaded)?;
        let cargo = self.cargo.entry(uuid).or_default();
        let host = &mut **self.host.get_mut();
        Ok(super::ae2_net::take(host, cargo, at, item, n))
    }

    fn network_put(&mut self, c: ColonistId, at: Pos, item: &str, n: u32) -> Result<u32, Reason> {
        let uuid = *self.uuids.get(&c).ok_or(Reason::Unloaded)?;
        if crate::core::part_spoil::is_loose_part(item) {
            return Err(Reason::Refused("no container takes a body part".into()));
        }
        let cargo = self.cargo.entry(uuid).or_default();
        let host = &mut **self.host.get_mut();
        Ok(super::ae2_net::put(host, cargo, at, item, n))
    }

    fn network_remove(&mut self, at: Pos, item: &str, n: u32) -> u32 {
        let host = &mut **self.host.get_mut();
        super::ae2_net::remove(host, at, item, n)
    }

    fn network_add(&mut self, at: Pos, item: &str, n: u32) -> u32 {
        let Some(stack) = self.trade_stack(item, 1) else { return 0 };
        let host = &mut **self.host.get_mut();
        super::ae2_net::add(host, at, &stack, n)
    }

    fn stock_take(&mut self, at: Pos, item: &str, n: u32) -> u32 {
        let level = self.level;
        let host = &mut **self.host.get_mut();
        let Some(cap) = level.capability(host, &ITEMS, at, direction(Face::Up)) else { return 0 };
        let mut left = n;
        for i in 0..cap.size(host) {
            if left == 0 {
                break;
            }
            let Some(res) = cap.resource(host, i) else { continue };
            if super::state::logical_item_id(host, &res).as_deref() != Some(item) {
                continue;
            }
            let want = left;
            let got = host.transaction(|h, tx| cap.extract(h, tx, &res, want).map_err(|_| ())).unwrap_or(0);
            left -= got.min(left);
        }
        n - left
    }

    fn stock_take_plain(&mut self, at: Pos, item: &str, n: u32) -> u32 {
        let level = self.level;
        let host = &mut **self.host.get_mut();
        let Some(cap) = level.capability(host, &ITEMS, at, direction(Face::Up)) else { return 0 };
        let mut left = n;
        for i in 0..cap.size(host) {
            if left == 0 {
                break;
            }
            let Some(res) = cap.resource(host, i) else { continue };
            if !res.to_stack(1).is_some_and(|s| super::loom::is_plain(&s)) || super::state::logical_item_id(host, &res).as_deref() != Some(item) {
                continue;
            }
            let want = left;
            let got = host.transaction(|h, tx| cap.extract_at(h, tx, i, &res, want).map_err(|_| ())).unwrap_or(0);
            left -= got.min(left);
        }
        n - left
    }

    fn stock_give(&mut self, at: Pos, item: &str, n: u32) -> u32 {
        let Some(stack) = self.trade_stack(item, 1) else { return 0 };
        let res = ItemResource::of(&stack);
        let level = self.level;
        let host = &mut **self.host.get_mut();
        let Some(cap) = level.capability(host, &ITEMS, at, direction(Face::Up)) else { return 0 };
        host.transaction(|h, tx| cap.insert(h, tx, &res, n).map_err(|_| ())).unwrap_or(0)
    }

    fn stock_exchange(&mut self, take: &[(Pos, String, u32)], give: &[(Pos, String, u32)]) -> bool {
        let Some(outputs) = give.iter().map(|(p, item, n)| self.trade_stack(item, 1).map(|s| (*p, ItemResource::of(&s), *n))).collect::<Option<Vec<_>>>() else { return false };
        let level = self.level;
        let host = &mut **self.host.get_mut();
        host.transaction(|h, tx| {
            for (pos, item, count) in take {
                let cap = level.capability(h, &ITEMS, *pos, direction(Face::Up)).ok_or(())?;
                let mut left = *count;
                for slot in 0..cap.size(h) {
                    if left == 0 { break; }
                    let Some(resource) = cap.resource(h, slot) else { continue };
                    if item_id(h, &resource).as_deref() != Some(item.as_str()) { continue; }
                    let got = cap.extract(h, tx, &resource, left).map_err(|_| ())?;
                    left = left.saturating_sub(got);
                }
                if left != 0 { return Err(()); }
            }
            for (pos, resource, count) in &outputs {
                let cap = level.capability(h, &ITEMS, *pos, direction(Face::Up)).ok_or(())?;
                if cap.insert(h, tx, resource, *count).map_err(|_| ())? != *count { return Err(()); }
            }
            Ok(())
        }).is_ok()
    }

    fn merchants(&self, around: Pos, radius: i32) -> Vec<crate::core::village_trade::Merchant> {
        super::village_trade::merchants(&mut **self.host.borrow_mut(), self.level, around, radius)
    }

    fn merchant_trade(&mut self, merchant: u128, deal: &crate::core::village_trade::Deal, take: &[(Pos, String, u32)], into: &[Pos]) -> bool {
        let (level, now) = (self.level, self.time);
        super::village_trade::trade(&mut **self.host.get_mut(), level, merchant, deal, take, into, now)
    }

    fn pod_land(&mut self, at: Pos) {
        super::pod_launcher::land(&mut **self.host.get_mut(), self.level, at);
    }

    fn pod_launch(&mut self, tubes: &[Pos]) {
        super::pod_launcher::rise(&mut **self.host.get_mut(), self.level, tubes);
    }

    fn surface(&self, x: i32, z: i32) -> Option<i32> {
        let host = self.host.borrow();
        let mut top = None;
        let _ = self.level.visit_surface_heights(&**host, &[(x, z)], Heightmap::MotionBlockingNoLeaves, &mut |_, h| {
            top = h;
            std::ops::ControlFlow::Continue(())
        });
        top
    }

    fn stock_spill(&mut self, at: Pos, item: &str, n: u32) -> u32 {
        // A book move stacks as the book it gives, whatever its id claims.
        let max = self.max_stack(crate::core::traders::parse_book_move(item).map_or(item, |b| b.0));
        crate::core::stack_limits::spill_in_stacks(n, max, |k| {
            let Some(stack) = self.trade_stack(item, k) else { return false };
            let level = self.level;
            let host = &mut **self.host.get_mut();
            matches!(level.spawn_item(host, f64::from(at[0]) + 0.5, f64::from(at[1]) + 1.2, f64::from(at[2]) + 0.5, stack, 10), Ok(Some(_)))
        })
    }
}

pub(super) fn exact_build_state(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, block: &str, yaw: Option<f32>, props: &[(String, String)]) -> Option<BlockState> {
    let state = {
        let states = host.block_states();
        let meta = states.metadata()?;
        let mut state = meta.default_state(meta.key(block)?).ok()?;
        for (k, v) in props {
            if let Ok(next) = meta.with(state, k, v) {
                state = next;
            }
        }
        let two = block.ends_with("_door") || crate::core::blueprint::is_two_part_bed(block);
        if let Some(yaw) = yaw.filter(|_| two || !props.iter().any(|(k, _)| k == "facing")) {
            let away = two || block.ends_with("_stairs") || block.ends_with("_fence_gate");
            let turn = ((yaw / 90.0).round() as i32 + if away { 0 } else { 2 }).rem_euclid(4) as usize;
            if let Ok(next) = meta.with(state, "facing", ["south", "west", "north", "east"][turn]) {
                state = next;
            }
        }
        state
    };
    Some(if crate::core::joins_neighbours(block) {
        level.update_from_neighbour_shapes(host, pos, state).unwrap_or(state)
    } else {
        state
    })
}

/// Every player in `level` who is not spectating, and where they stand.
fn players_in(host: &dyn ServerHost, level: LevelRef) -> impl Iterator<Item = (u128, Vec3)> + '_ {
    host.players().server_players().into_iter().filter_map(move |p| {
        let here = p.level(host) == Some(level) && p.game_mode(host) != Some(GameMode::Spectator);
        Some((p.uuid(), p.body(host).filter(|_| here)?.entity().position(host)?))
    })
}

/// Whether `p` is within `radius` blocks of block `at` on every axis.
fn in_box(p: Vec3, at: Pos, radius: i32) -> bool {
    (0..3).all(|i| (f64::from(at[i] - radius)..=f64::from(at[i] + radius + 1)).contains(&p[i]))
}

/// One above the highest block of a column that counts on `map`; None when unloaded.
fn column_height(host: &dyn Host, level: LevelRef, x: i32, z: i32, map: Heightmap) -> Option<i32> {
    let mut top = None;
    let _ = level.visit_surface_heights(host, &[(x, z)], map, &mut |_, h| {
        top = h;
        std::ops::ControlFlow::Continue(())
    });
    top
}

fn exact_probe_with_hands(host: &mut dyn ServerHost, hands: PlayerRef, pos: Pos, refusal: log::Level) -> Result<(), Reason> {
    let top = [pos[0] as f64 + 0.5, pos[1] as f64 + 1.0, pos[2] as f64 + 0.5];
    let eye = [top[0], top[1] + 1.0, top[2]];
    let (dx, dy, dz) = (top[0] - eye[0], top[1] - eye[1], top[2] - eye[2]);
    let yaw = (-dx).atan2(dz).to_degrees() as f32;
    let pitch = (-dy).atan2((dx * dx + dz * dz).sqrt()).to_degrees() as f32;
    let action = PlayerAction::UseOn { hand: Hand::Main, pos, hit: BlockHit::new(top, [0, 1, 0], false) };
    let setup = PlayerActionSetup::new(None, eye, yaw, pitch, false);
    hands.perform_action_scoped(host, action, setup).map(|_| ()).map_err(|e| {
        log::log!(refusal, "foundry: crew action refused: {e:?}");
        match e {
            ActionRefused::Protected => Reason::Protected,
            other => Reason::Refused(format!("{other:?}")),
        }
    })
}

/// Uses the block at `pos` as the crew's hands would from `eye` (a lever, a button).
pub(super) fn use_block(host: &mut dyn ServerHost, level: LevelRef, eye: Vec3, pos: Pos) -> Result<(), Reason> {
    let hands = host.fake_player(level, super::FAKE_UUID, "FoundryCrew").ok_or_else(|| Reason::Refused("no crew hands".into()))?;
    let point = [pos[0] as f64 + 0.5, pos[1] as f64 + 0.5, pos[2] as f64 + 0.5];
    let (dx, dy, dz) = (point[0] - eye[0], point[1] - eye[1], point[2] - eye[2]);
    let yaw = (-dx).atan2(dz).to_degrees() as f32;
    let pitch = (-dy).atan2((dx * dx + dz * dz).sqrt()).to_degrees() as f32;
    let axis = [dx.abs(), dy.abs(), dz.abs()].iter().enumerate().fold(0, |m, (i, v)| if *v > [dx.abs(), dy.abs(), dz.abs()][m] { i } else { m });
    let mut face = [0, 0, 0];
    face[axis] = if [dx, dy, dz][axis] > 0.0 { -1 } else { 1 };
    let action = PlayerAction::UseOn { hand: Hand::Main, pos, hit: BlockHit::new(point, face, false) };
    hands.perform_action_scoped(host, action, PlayerActionSetup::new(None, eye, yaw, pitch, false)).map(|_| ()).map_err(|e| Reason::Refused(format!("{e:?}")))
}

pub(super) fn exact_placement_probe(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, refusal: log::Level) -> Result<(), Reason> {
    let hands = host.fake_player(level, super::FAKE_UUID, "FoundryCrew").ok_or_else(|| Reason::Refused("no crew hands".into()))?;
    exact_probe_with_hands(host, hands, pos, refusal)
}

fn with_props(host: &dyn Host, state: BlockState, props: &[(String, String)]) -> Option<BlockState> {
    let meta = host.block_states().metadata()?;
    Some(props.iter().fold(state, |s, (k, v)| meta.with(s, k, v).unwrap_or(s)))
}

/// Tells the damage hooks which state Foundry is about to write at `pos`, so its follow-up change is no damage.
pub(super) fn intend_state(host: &dyn Host, pos: Pos, state: BlockState) {
    let (Some(meta), Some(id)) = (host.block_states().metadata(), state.block().id(host)) else { return };
    let mut props = Vec::new();
    if state.visit_properties(&*meta, &mut |k, v| props.push((k.to_owned(), v.to_owned()))).is_ok() {
        super::damage::intend(pos, id.to_owned(), props);
    }
}

impl SunriseWorld<'_, '_> {
    fn trade_stack(&self, item: &str, n: u32) -> Option<ItemStack> {
        let Some((id, ench, lvl)) = crate::core::traders::parse_book_move(item) else {
            return self.stack_of(item, n);
        };
        let stack = self.stack_of(id, n)?;
        let Some(component) = ComponentId::new("minecraft:stored_enchantments") else { return Some(stack) };
        let host = self.host.borrow();
        let value = Tag::compound([(ench, Tag::Int(lvl as i32))]);
        match ItemResource::of(&stack).with_component(&**host, &component, value) {
            Ok(r) => r.to_stack(stack.count()).or(Some(stack)),
            Err(e) => {
                log::warn!("foundry: minecraft:stored_enchantments was refused: {e:?}");
                Some(stack)
            }
        }
    }

    fn recipe_input(&self, kind: &str, inputs: &[&str], width: u32) -> Option<RecipeInput> {
        if kind != "crafting" {
            return Some(RecipeInput::Single(self.stack_of(inputs.first()?, 1)?));
        }
        let mut slots = Vec::with_capacity(inputs.len());
        for i in inputs {
            slots.push(if i.is_empty() { None } else { Some(self.stack_of(i, 1)?) });
        }
        let width = width.max(1);
        Some(RecipeInput::Crafting { width, height: inputs.len() as u32 / width, slots })
    }
}

/// Teaches the camp the armour slot of an item it hasn't seen yet, from its `equippable` component
/// (a mod's armour named otherwise than `_helmet`, `_chestplate`, `_leggings`, `_boots`).
fn learn_armour(host: &dyn Host, id: &str, res: &ItemResource) {
    static SEEN: std::sync::LazyLock<std::sync::Mutex<std::collections::HashSet<String>>> = std::sync::LazyLock::new(Default::default);
    let Ok(mut seen) = SEEN.lock() else { return };
    if !seen.insert(id.to_owned()) || Slot::of_armour(id).is_some() {
        return;
    }
    let slot = match res.equippable_slot(host).as_deref() {
        Some("head") => Slot::Head,
        Some("chest") => Slot::Chest,
        Some("legs") => Slot::Legs,
        Some("feet") => Slot::Feet,
        _ => return,
    };
    Slot::learn_armour(id, slot);
}

pub(crate) fn slot_of(slot: Slot) -> EquipmentSlot {
    match slot {
        Slot::Head => EquipmentSlot::Head,
        Slot::Chest => EquipmentSlot::Chest,
        Slot::Legs => EquipmentSlot::Legs,
        Slot::Feet => EquipmentSlot::Feet,
        Slot::MainHand => EquipmentSlot::MainHand,
        Slot::OffHand => EquipmentSlot::OffHand,
    }
}

fn apply_move_speed(
    cache: &mut HashMap<u128, f64>,
    uuid: u128,
    factor: f32,
    live_base: Option<f64>,
    write_base: impl FnOnce(f64) -> bool,
) -> bool {
    let want = crate::core::crawl::speed_attribute(factor);
    let current = live_base.or_else(|| cache.get(&uuid).copied());
    if current.is_some_and(|now| (now - want).abs() < 1e-6) {
        cache.insert(uuid, want);
        return true;
    }
    let ok = write_base(want);
    if ok {
        cache.insert(uuid, want);
    }
    ok
}

fn apply_jump_strength(
    cache: &mut HashMap<u128, f64>,
    uuid: u128,
    crawling: bool,
    live_base: Option<f64>,
    write_base: impl FnOnce(f64) -> bool,
) -> Option<f32> {
    let want = if crawling { 0.0 } else { JUMP };
    let current = live_base.or_else(|| cache.get(&uuid).copied());
    let changed = !current.is_some_and(|now| (now - want).abs() < 1e-6);
    if !changed {
        cache.insert(uuid, want);
    } else if write_base(want) {
        cache.insert(uuid, want);
    }
    (crawling || changed).then_some(if crawling { -1.0 } else { WATER_MALUS })
}

/// The items lying after an action that did not lie there before it: its drops, never what someone else left.
fn dropped_since<E: PartialEq, T>(before: &[(E, T)], after: Vec<(E, T)>) -> Vec<(E, T)> {
    after.into_iter().filter(|(e, _)| !before.iter().any(|(b, _)| b == e)).collect()
}

#[cfg(test)]
mod gather_tests {
    use super::dropped_since;

    #[test]
    fn only_what_the_action_dropped_is_taken() {
        // A thrown item and a player's drop lie there already; the break adds one of the same kind.
        let before = [(1, "thrown"), (2, "cobblestone")];
        let after = vec![(1, "thrown"), (2, "cobblestone"), (3, "cobblestone")];
        assert_eq!(dropped_since(&before, after), vec![(3, "cobblestone")]);
        assert_eq!(dropped_since(&before, before.to_vec()), Vec::new());
    }
}

#[cfg(test)]
mod move_speed_tests {
    use super::*;

    #[test]
    fn hazard_bolt_box_counts_players_on_every_axis() {
        let at = [90, 70, -20];
        for near in [[90.5, 70.0, -19.5], [82.0, 78.9, -28.0], [99.0, 62.0, -11.0]] {
            assert!(in_box(near, at, 8), "{near:?}");
        }
        for far in [[81.9, 70.0, -19.5], [90.5, 79.1, -19.5], [90.5, 61.9, -19.5], [90.5, 70.0, -10.9]] {
            assert!(!in_box(far, at, 8), "{far:?}");
        }
    }

    #[test]
    fn writes_movement_speed_when_attribute_base_read_returns_none() {
        let mut cache = HashMap::new();
        let mut written = Vec::new();
        assert!(apply_move_speed(&mut cache, 1, 1.0, None, |v| {
            written.push(v);
            true
        }));
        assert!(apply_move_speed(&mut cache, 1, 1.0, None, |v| {
            written.push(v);
            true
        }));
        assert!(apply_move_speed(&mut cache, 1, 0.3, None, |v| {
            written.push(v);
            true
        }));
        assert!(apply_move_speed(&mut cache, 1, 1.25, None, |v| {
            written.push(v);
            true
        }));
        assert_eq!(written.len(), 3);
        let [healthy, peg_missing, bionic] = [written[0], written[1], written[2]];
        assert!((healthy - 0.5).abs() < 1e-6);
        assert!(peg_missing < healthy && healthy < bionic, "{peg_missing} < {healthy} < {bionic}");
    }

    #[test]
    fn writes_jump_strength_when_attribute_base_read_returns_none() {
        let mut cache = HashMap::new();
        let mut written = Vec::new();
        // Crawling with no live attribute base: writes 0.0 and forbids water pathing.
        assert_eq!(
            apply_jump_strength(&mut cache, 1, true, None, |v| {
                written.push(v);
                true
            }),
            Some(-1.0)
        );
        // Repeated crawl tick: skips redundant attribute write, keeps refreshing water malus.
        assert_eq!(
            apply_jump_strength(&mut cache, 1, true, None, |v| {
                written.push(v);
                true
            }),
            Some(-1.0)
        );
        // Recovery: restores jump strength and water malus.
        assert_eq!(
            apply_jump_strength(&mut cache, 1, false, None, |v| {
                written.push(v);
                true
            }),
            Some(WATER_MALUS)
        );
        // Steady standing state: no further attribute or malus writes.
        assert_eq!(
            apply_jump_strength(&mut cache, 1, false, None, |v| {
                written.push(v);
                true
            }),
            None
        );
        assert_eq!(written, vec![0.0, JUMP]);
    }

    #[test]
    fn failed_jump_strength_write_is_not_cached() {
        let mut cache = HashMap::new();
        let mut calls = 0;
        assert_eq!(
            apply_jump_strength(&mut cache, 7, true, None, |_| {
                calls += 1;
                false
            }),
            Some(-1.0)
        );
        assert_eq!(
            apply_jump_strength(&mut cache, 7, true, None, |_| {
                calls += 1;
                true
            }),
            Some(-1.0)
        );
        assert_eq!(calls, 2);
        assert_eq!(cache.get(&7).copied(), Some(0.0));
    }
}
