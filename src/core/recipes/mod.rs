//! Data-only snapshot of the server's recipe graph.

use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use self::machines::Machines;

pub mod campfire;
pub mod fuel;
pub mod gather;
pub mod jobs;
pub mod machines;
pub mod mod_decode;
pub mod plan;
pub mod planning;
pub mod reusable;
pub mod run;

/// NBT values retain Java UTF-16 code units and floating-point bit patterns.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Nbt {
    End,
    Byte(i8),
    Short(i16),
    Int(i32),
    Long(i64),
    Float(u32),
    Double(u64),
    ByteArray(Vec<u8>),
    String(Vec<u16>),
    List(Vec<Nbt>),
    Compound(Vec<(Vec<u16>, Nbt)>),
    IntArray(Vec<i32>),
    LongArray(Vec<i64>),
}

/// A complete replacement captured from one server recipe-table generation.
#[derive(Clone, Debug, PartialEq)]
pub struct RecipeGraph {
    pub generation: u64,
    pub recipes: Vec<Recipe>,
    pub diagnostics: Vec<Diagnostic>,
}

/// A recipe whose known fields came from the authoritative server table.
#[derive(Clone, Debug, PartialEq)]
pub struct Recipe {
    pub id: String,
    pub kind: String,
    pub inputs: Option<Vec<Input>>,
    pub outputs: Option<Vec<Output>>,
    pub station: Option<BlockId>,
    pub time_ticks: Option<u64>,
    pub energy: Option<u64>,
}

/// Exact fields with None mean known absence; Unknown means metadata was not verified.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Metadata {
    Unknown,
    IdOnly,
    Exact {
        components: Option<Nbt>,
        damage: Option<u32>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct BlockId(pub String);

/// Identity and any stack metadata that constrains it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ingredient {
    Item {
        id: String,
        metadata: Metadata,
    },
    ItemTag(String),
    Fluid {
        id: String,
        metadata: Metadata,
    },
    FluidTag(String),
    AnyOf(Vec<Ingredient>),
    AllOf(Vec<Ingredient>),
    Difference {
        base: Box<Ingredient>,
        excluded: Box<Ingredient>,
    },
    Unknown,
}

/// An input amount is an item count or fluid millibuckets, according to its identity.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Input {
    pub ingredient: Ingredient,
    pub amount: Option<u64>,
    pub consumption: Consumption,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Consumption {
    Consumed,
    Reusable,
    Unknown,
}

/// An output chance is a probability in the inclusive range 0 through 1 when known.
#[derive(Clone, Debug, PartialEq)]
pub struct Output {
    pub ingredient: Ingredient,
    pub amount: Option<u64>,
    pub chance: Option<f64>,
}

/// An immutable tag result captured with the recipe graph.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TagMembership {
    Members(Vec<String>),
    Missing,
    Unavailable,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TagSnapshot {
    generation: u64,
    item_tags: HashMap<String, TagMembership>,
    fluid_tags: HashMap<String, TagMembership>,
}

impl TagSnapshot {
    pub fn new(
        generation: u64,
        item_tags: HashMap<String, TagMembership>,
        fluid_tags: HashMap<String, TagMembership>,
    ) -> Self {
        Self {
            generation,
            item_tags,
            fluid_tags,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GenerationError {
    Mismatch,
    NonIncreasing,
}

/// Owns the currently published graph and its immutable tag snapshot.
pub struct RecipeRegistry {
    graph: RecipeGraph,
    tags: TagSnapshot,
    machines: Arc<Machines>,
    /// Recipes by the item or fluid they make, built on first use.
    made_by: OnceLock<HashMap<String, Vec<usize>>>,
}

impl RecipeRegistry {
    pub fn new(graph: RecipeGraph, tags: TagSnapshot) -> Result<Self, GenerationError> {
        if graph.generation != tags.generation {
            return Err(GenerationError::Mismatch);
        }
        Ok(Self { graph, tags, machines: Arc::clone(Machines::builtin()), made_by: OnceLock::new() })
    }

    pub fn publish(
        &mut self,
        graph: RecipeGraph,
        tags: TagSnapshot,
    ) -> Result<(), GenerationError> {
        if graph.generation != tags.generation {
            return Err(GenerationError::Mismatch);
        }
        if graph.generation <= self.graph.generation {
            return Err(GenerationError::NonIncreasing);
        }
        self.graph = graph;
        self.tags = tags;
        self.made_by = OnceLock::new();
        Ok(())
    }

    /// The recipes of the graph that make `id`.
    pub fn makers(&self, id: &str) -> &[usize] {
        let index = self.made_by.get_or_init(|| {
            let mut index = HashMap::<String, Vec<usize>>::new();
            for (i, recipe) in self.graph.recipes.iter().enumerate() {
                for output in recipe.outputs.iter().flatten() {
                    if let Ingredient::Item { id, .. } | Ingredient::Fluid { id, .. } = &output.ingredient {
                        let makers = index.entry(id.clone()).or_default();
                        if makers.last() != Some(&i) {
                            makers.push(i);
                        }
                    }
                }
            }
            index
        });
        index.get(id).map_or(&[], Vec::as_slice)
    }

    pub fn graph(&self) -> &RecipeGraph {
        &self.graph
    }

    pub fn machines(&self) -> &Arc<Machines> {
        &self.machines
    }

    pub fn set_machines(&mut self, machines: Arc<Machines>) {
        self.machines = machines;
    }

    fn check_generation(&self, generation: u64) -> Result<(), GenerationError> {
        if generation == self.graph.generation {
            Ok(())
        } else {
            Err(GenerationError::Mismatch)
        }
    }

    pub fn resolve_item_tag(
        &self,
        generation: u64,
        id: &str,
    ) -> Result<&TagMembership, GenerationError> {
        self.check_generation(generation)?;
        Ok(self
            .tags
            .item_tags
            .get(id)
            .unwrap_or(&TagMembership::Unavailable))
    }

    pub fn resolve_fluid_tag(
        &self,
        generation: u64,
        id: &str,
    ) -> Result<&TagMembership, GenerationError> {
        self.check_generation(generation)?;
        Ok(self
            .tags
            .fluid_tags
            .get(id)
            .unwrap_or(&TagMembership::Unavailable))
    }

    fn ingredient_known(&self, ingredient: &Ingredient) -> bool {
        match ingredient {
            Ingredient::Item { metadata, .. } | Ingredient::Fluid { metadata, .. } => {
                *metadata != Metadata::Unknown
            }
            Ingredient::ItemTag(id) => {
                matches!(self.tags.item_tags.get(id), Some(TagMembership::Members(_)))
            }
            Ingredient::FluidTag(id) => matches!(
                self.tags.fluid_tags.get(id),
                Some(TagMembership::Members(_))
            ),
            Ingredient::AnyOf(parts) | Ingredient::AllOf(parts) => {
                parts.iter().all(|part| self.ingredient_known(part))
            }
            Ingredient::Difference { base, excluded } => {
                self.ingredient_known(base) && self.ingredient_known(excluded)
            }
            Ingredient::Unknown => false,
        }
    }

    pub fn checked_debit(&self, generation: u64, input: &Input) -> Result<Debit, GenerationError> {
        self.check_generation(generation)?;
        if !self.ingredient_known(&input.ingredient) {
            return Ok(Debit::Unknown);
        }
        Ok(match (input.consumption, input.amount) {
            (Consumption::Consumed, Some(amount)) => Debit::Gross(amount),
            (Consumption::Reusable, Some(amount)) => Debit::Reusable(amount),
            _ => Debit::Unknown,
        })
    }
}

/// Gross input cost never subtracts recipe outputs; reusable requirements stay distinct.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Debit {
    Gross(u64),
    Reusable(u64),
    Unknown,
}

/// Extraction limitations, retained alongside the graph rather than silently omitted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    pub recipe_id: Option<String>,
    pub kind: Option<String>,
    pub serializer: Option<String>,
    pub reason: String,
}

#[cfg(test)]
mod tests;
