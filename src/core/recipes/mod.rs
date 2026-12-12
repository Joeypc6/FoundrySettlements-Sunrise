//! Data-only snapshot of the server's recipe graph.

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
    pub station: Option<Ingredient>,
    pub time_ticks: Option<u64>,
    pub energy: Option<u64>,
}

/// An exact stack's component patch and damage, or unavailable metadata.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Metadata {
    Unknown,
    Known {
        components: Option<Nbt>,
        damage: Option<u32>,
    },
}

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
