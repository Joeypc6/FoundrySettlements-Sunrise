//! H2-research-tree: MineColonies' research tree (217 nodes in four branches, copied by
//! `tools/import_research.py`) plus Foundry's own nodes ([`FOUNDRY_NODES`]), the camp's research state
//! and the rules that start, progress and finish a research.
//!
//! * A node's time is `72 x branch multiplier x 2^(depth-1)` units (`GlobalResearchBranch.java:85`); one
//!   unit is [`UNIT_TICKS`] game ticks and each staffed researcher advances one research per unit
//!   (`BuildingUniversity.onColonyTick`).
//! * A research's costs are items taken from the stockpile when it starts and refunded when it is cancelled.
//! * Effects are read through `research_effects`; the ones Foundry has no system for yet are stored and shown.

use std::collections::{BTreeSet, HashMap};
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

use super::camp::Camp;
use super::{Line, World, building, research_text};
use crate::line;

const TREE_JSON: &str = include_str!("../../data/foundry_settlements/research/tree.json");
const EFFECTS_JSON: &str = include_str!("../../data/foundry_settlements/research/effects.json");

/// `BASE_RESEARCH_TIME = 60*60/25/2`.
pub const BASE_UNITS: u32 = 72;
/// Game ticks in one progress unit (MineColonies' 25 s colony tick).
pub const UNIT_TICKS: u64 = 500;

// ---------------------------------------------------------------------------------------------
// The tree
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Debug, Deserialize)]
pub struct Branch {
    pub id: String,
    pub name: String,
    pub time_multiplier: f64,
    pub sort: i32,
    pub hidden: bool,
}

/// What a node needs built: `sum` (levels added up over every such building), `single` (one building at
/// that level) or `alternate` (the sum over any one of the listed buildings).
#[derive(Clone, Debug, Deserialize)]
pub struct BuildingReq {
    pub kind: String,
    pub buildings: Vec<String>,
    pub level: u8,
}

/// An item (or an item tag) and how many.
#[derive(Clone, Debug, Deserialize)]
pub struct Cost {
    #[serde(default)]
    pub item: Option<String>,
    #[serde(default)]
    pub tag: Option<String>,
    pub count: u32,
}

#[derive(Clone, Debug, Deserialize)]
pub struct EffectRef {
    pub id: String,
    pub level: u32,
}

#[derive(Clone, Debug, Deserialize)]
struct RawIcon {
    #[serde(default)]
    item: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
struct RawNode {
    id: String,
    branch: String,
    parent: Option<String>,
    name: String,
    subtitle: String,
    icon: Option<RawIcon>,
    sort: i32,
    only_child: bool,
    autostart: bool,
    instant: bool,
    hidden: bool,
    building_reqs: Vec<BuildingReq>,
    research_reqs: Vec<String>,
    costs: Vec<Cost>,
    effects: Vec<EffectRef>,
}

#[derive(Clone, Debug, Deserialize)]
struct RawTree {
    branches: Vec<Branch>,
    nodes: Vec<RawNode>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Effect {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub subtitle: String,
    #[serde(default)]
    pub levels: Vec<f64>,
    /// The building a hut-unlock effect opens (MineColonies' id).
    #[serde(default)]
    pub unlocks: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
struct RawEffects {
    effects: Vec<Effect>,
}

#[derive(Clone, Debug)]
pub struct TreeNode {
    pub id: String,
    pub branch: String,
    pub parent: Option<String>,
    pub name: String,
    pub subtitle: String,
    /// The item that stands for it in the chest page.
    pub icon: String,
    pub sort: i32,
    pub only_child: bool,
    pub autostart: bool,
    pub instant: bool,
    pub hidden: bool,
    pub building_reqs: Vec<BuildingReq>,
    pub research_reqs: Vec<String>,
    pub costs: Vec<Cost>,
    pub effects: Vec<EffectRef>,
    /// 1 for a root, the parent's plus one below it.
    pub depth: u32,
    /// Progress units to finish it (0: instant).
    pub units: u32,
    /// A Foundry node (not one of MineColonies' 217).
    pub foundry: bool,
}

#[derive(Debug)]
pub struct Tree {
    pub branches: Vec<Branch>,
    pub nodes: Vec<TreeNode>,
    index: HashMap<String, usize>,
    pub effects: HashMap<String, Effect>,
}

impl Tree {
    pub fn node(&self, id: &str) -> Option<&TreeNode> {
        self.index.get(id).map(|&i| &self.nodes[i])
    }

    pub fn branch(&self, id: &str) -> Option<&Branch> {
        self.branches.iter().find(|b| b.id == id)
    }

    pub fn effect(&self, id: &str) -> Option<&Effect> {
        self.effects.get(id)
    }

    /// The nodes of a branch, in their order.
    pub fn in_branch<'a>(&'a self, branch: &str) -> impl Iterator<Item = &'a TreeNode> + use<'a> {
        let branch = branch.to_owned();
        self.nodes.iter().filter(move |n| n.branch == branch)
    }

    /// The nodes with an effect that opens `building` (a Foundry building id).
    pub fn unlockers(&self, building: &str) -> Vec<&TreeNode> {
        self.nodes
            .iter()
            .filter(|n| n.effects.iter().any(|e| self.effects.get(&e.id).and_then(|e| e.unlocks.as_deref()).and_then(building::canonical).as_deref() == Some(building)))
            .collect()
    }

    /// The nodes whose only effect opens `building` (a Foundry building id).
    pub fn unlock_nodes(&self, building: &str) -> Vec<&TreeNode> {
        self.nodes
            .iter()
            .filter(|n| {
                n.effects.len() == 1
                    && self.effects.get(&n.effects[0].id).and_then(|e| e.unlocks.as_deref()).and_then(building::canonical).as_deref() == Some(building)
            })
            .collect()
    }
}

/// Foundry's own nodes: what the camp's old eight topics did that MineColonies' tree has no node for.
/// Every other lane (BN1, RC4, B-corpses, ILL) appends its rows here, with ids outside `civilian/` etc.
#[derive(Clone, Copy, Debug)]
pub struct FoundryNode {
    pub id: &'static str,
    pub name: &'static str,
    /// What it does, one line.
    pub blurb: &'static str,
    pub parent: Option<&'static str>,
    /// Item costs.
    pub costs: &'static [(&'static str, u32)],
    /// A building (a Foundry id) at a level the camp needs first.
    pub building: Option<(&'static str, u8)>,
    /// Other nodes that must be done besides the parent.
    pub requires: &'static [&'static str],
    pub icon: &'static str,
}

// MineColonies has no equivalent nodes; the time is the tree's formula for the node's depth. Every
// MineColonies node keeps MineColonies' values. The five general nodes' costs are Foundry's own and tunable.
//
// The body-part chain (Prosthetics at depth 3 under Masonry and Metallurgy, Bionics 4, Advanced Bionics 5,
// Relic 6) is priced as MineColonies prices a node of that depth: costs are items and amounts that
// MineColonies' own nodes of the same depth ask (iron 32 and leather 32 at depth 3; gold 64 and redstone 512
// at depth 4; diamond 64 at depth 5; netherite ingot 5 and a nether star at depth 6), and the university level
// follows MineColonies' rule that a university of level N researches depth N, level 5 also depth 6.
pub const FOUNDRY_NODES: &[FoundryNode] = &[
    FoundryNode {
        id: "foundry/masonry",
        name: "Masonry",
        blurb: "Stone and brick huts (tier 3 and up)",
        parent: None,
        costs: &[("minecraft:stone_bricks", 32)],
        building: None,
        requires: &[],
        icon: "minecraft:stone_bricks",
    },
    FoundryNode {
        id: "foundry/metallurgy",
        name: "Metallurgy",
        blurb: "Smiths craft missing tools",
        parent: Some("foundry/masonry"),
        costs: &[("minecraft:iron_ingot", 16)],
        building: None,
        requires: &[],
        icon: "minecraft:iron_ingot",
    },
    FoundryNode {
        id: "foundry/husbandry",
        name: "Husbandry",
        blurb: "Ranchers breed animals",
        parent: None,
        costs: &[("minecraft:wheat", 16)],
        building: None,
        requires: &[],
        icon: "minecraft:wheat",
    },
    FoundryNode {
        id: "foundry/medicine",
        name: "Medicine",
        blurb: "Doctors tend 0.1 quality better",
        parent: None,
        costs: &[("minecraft:golden_carrot", 4)],
        building: None,
        requires: &[],
        icon: "minecraft:golden_carrot",
    },
    FoundryNode {
        id: "foundry/logistics",
        name: "Logistics",
        blurb: "Haulers carry up to 8 more per slot",
        parent: None,
        costs: &[("minecraft:barrel", 4)],
        building: None,
        requires: &[],
        icon: "minecraft:barrel",
    },
    // BN1: what the fabrication bench may make (the wooden prosthetics need none of these).
    FoundryNode {
        id: "foundry/prosthetics",
        name: "Prosthetics",
        blurb: "Smiths make simple prosthetics",
        parent: Some("foundry/metallurgy"),
        costs: &[("minecraft:iron_ingot", 32), ("minecraft:leather", 32)],
        building: Some(("university", 3)),
        requires: &[],
        icon: "foundry_settlements:simple_prosthetic_arm",
    },
    FoundryNode {
        id: "foundry/bionics",
        name: "Bionics",
        blurb: "Smiths make bionic parts",
        parent: Some("foundry/prosthetics"),
        costs: &[("minecraft:gold_ingot", 64), ("minecraft:redstone", 512)],
        building: Some(("university", 4)),
        requires: &["foundry/medicine"],
        icon: "foundry_settlements:bionic_arm",
    },
    FoundryNode {
        id: "foundry/advanced_bionics",
        name: "Advanced Bionics",
        blurb: "Smiths make advanced bionic parts",
        parent: Some("foundry/bionics"),
        costs: &[("minecraft:diamond", 64)],
        building: Some(("university", 5)),
        requires: &["civilian/hamlet"],
        icon: "foundry_settlements:advanced_bionic_arm",
    },
    // BN1-relic: the parts are bought from traders; this lets a doctor fit them.
    FoundryNode {
        id: "foundry/relic",
        name: "Relic",
        blurb: "Doctors may fit relic parts",
        parent: Some("foundry/advanced_bionics"),
        costs: &[("minecraft:netherite_ingot", 5), ("minecraft:nether_star", 1)],
        building: Some(("university", 5)),
        requires: &[],
        icon: "foundry_settlements:relic_arm",
    },
    FoundryNode {
        id: "foundry/revival_serum",
        name: "Revival Serum",
        blurb: "End-of-tree revival serum synthesis and administration",
        parent: Some("foundry/relic"),
        costs: &[("minecraft:nether_star", 2), ("minecraft:echo_shard", 16), ("minecraft:netherite_ingot", 4)],
        building: Some(("university", 5)),
        requires: &[],
        icon: "foundry_settlements:revival_serum",
    },
    // FILTH-FL6: sterile flooring for hospitals and kitchens.
    FoundryNode {
        id: "foundry/sterile_tiles",
        name: "Sterile Tiles",
        blurb: "Craft sterile floor tiles (+0.6 cleanliness)",
        parent: Some("foundry/medicine"),
        costs: &[("minecraft:quartz", 32)],
        building: None,
        requires: &["foundry/masonry"],
        icon: "foundry_settlements:sterile_tile",
    },
    FoundryNode {
        id: "foundry/golemcraft",
        name: "Golemcraft",
        blurb: "Order iron and snow golems",
        parent: Some("foundry/metallurgy"),
        costs: &[("minecraft:iron_block", 4), ("minecraft:carved_pumpkin", 2)],
        building: Some(("smith", 1)),
        requires: &[],
        icon: "minecraft:carved_pumpkin",
    },
    // MED4: appended, so earlier nodes keep their order and rows.
    FoundryNode {
        id: "foundry/advanced_medicine",
        name: "Advanced Medicine",
        blurb: "Smiths make advanced medicine",
        parent: Some("foundry/bionics"),
        costs: &[("minecraft:diamond", 64)],
        building: Some(("university", 5)),
        requires: &[],
        icon: "foundry_settlements:advanced_medicine",
    },
    // NET5: hidden without AE2 (see `AE2_NODES`).
    FoundryNode {
        id: NETWORKED_COLONY,
        name: "Networked Colony",
        blurb: "The colony joins its AE2 network",
        parent: Some("foundry/logistics"),
        costs: &[("ae2:controller", 1), ("ae2:fluix_crystal", 16)],
        building: Some(("university", 3)),
        requires: &["foundry/masonry"],
        icon: "foundry_settlements:infrastructure_cable",
    },
    // ENDGAME1 (#927): each opens one part of the ark; the validator ignores a part without it.
    FoundryNode {
        id: "foundry/sky_framing",
        name: "Sky Framing",
        blurb: "Structural Keels count towards an ark",
        parent: Some("foundry/metallurgy"),
        costs: &[("minecraft:iron_block", 16), ("minecraft:phantom_membrane", 8)],
        building: Some(("university", 3)),
        requires: &[],
        icon: "foundry_settlements:structural_keel",
    },
    FoundryNode {
        id: "foundry/stasis_berths",
        name: "Stasis Berths",
        blurb: "Colonists sleep the voyage away in berths",
        parent: Some("foundry/sky_framing"),
        costs: &[("minecraft:amethyst_shard", 64), ("minecraft:gold_ingot", 64)],
        building: Some(("university", 4)),
        requires: &["foundry/prosthetics"],
        icon: "foundry_settlements:stasis_berth",
    },
    FoundryNode {
        id: "foundry/sky_thrusters",
        name: "Sky-Thrusters",
        blurb: "Thrusters lift an ark off the ground",
        parent: Some("foundry/sky_framing"),
        costs: &[("minecraft:blaze_rod", 32), ("minecraft:redstone", 512)],
        building: Some(("university", 4)),
        requires: &[],
        icon: "foundry_settlements:sky_thruster",
    },
    FoundryNode {
        id: "foundry/aether_reactor",
        name: "Aether Reactor",
        blurb: "Start the reactor that powers an ark",
        parent: Some("foundry/sky_thrusters"),
        costs: &[("minecraft:nether_star", 1), ("minecraft:diamond", 64)],
        building: Some(("university", 5)),
        requires: &["foundry/bionics"],
        icon: "foundry_settlements:aether_reactor",
    },
    FoundryNode {
        id: "foundry/helm_console",
        name: "Helm Console",
        blurb: "Steer an ark, and hear a dormant one far away",
        parent: Some("foundry/stasis_berths"),
        costs: &[("minecraft:echo_shard", 8), ("minecraft:diamond", 32)],
        building: Some(("university", 5)),
        requires: &["foundry/bionics"],
        icon: "foundry_settlements:helm_console",
    },
];

pub const NETWORKED_COLONY: &str = "foundry/networked_colony";
/// The nodes that only exist while AE2 is installed.
const AE2_NODES: &[&str] = &[NETWORKED_COLONY];

fn missing_mod(camp: &Camp, node: &TreeNode) -> bool {
    !camp.rt.ae2 && AE2_NODES.contains(&node.id.as_str())
}

/// Left off the research pages; a running one stays so it can be cancelled.
pub fn hidden(camp: &Camp, node: &TreeNode) -> bool {
    missing_mod(camp, node) && !camp.research.active.iter().any(|a| a.id == node.id)
}

/// The networked colony: researched, and AE2 still there.
pub fn networked_unlocked(camp: &Camp) -> bool {
    camp.rt.ae2 && camp.research.done.contains(NETWORKED_COLONY)
}

/// The camp's old eight topics: the Foundry node it became, the other nodes it marks done (a hut it
/// opened has MineColonies' unlock node; the cap topics become the cap nodes) and the huts it opened.
const LEGACY: &[(&str, Option<&str>, &[&str], &[&str])] = &[
    ("Masonry", Some("foundry/masonry"), &[], &["stonesmeltery", "smeltery"]),
    ("Metallurgy", Some("foundry/metallurgy"), &[], &["crusher", "sifter", "glassblower"]),
    ("Husbandry", Some("foundry/husbandry"), &[], &["chickenherder", "swineherder", "shepherd", "rabbithutch", "beekeeper", "stable"]),
    ("Medicine", Some("foundry/medicine"), &[], &["alchemist"]),
    ("Logistics", Some("foundry/logistics"), &[], &["warehouse"]),
    ("Tactics", None, &[], &["barracks", "barrackstower", "gatehouse", "combatacademy"]),
    ("Community", None, &["civilian/outpost"], &["tavern"]),
    ("Township", None, &["civilian/outpost", "civilian/hamlet"], &["school", "enchanter", "mysticalsite"]),
];

fn parse_tree() -> Tree {
    let raw: RawTree = serde_json::from_str(TREE_JSON).expect("research/tree.json parses");
    let effects: RawEffects = serde_json::from_str(EFFECTS_JSON).expect("research/effects.json parses");
    let mut branches = raw.branches;
    branches.push(Branch { id: "foundry".into(), name: "Foundry".into(), time_multiplier: 1.0, sort: 250, hidden: false });
    let mut effect_map: HashMap<String, Effect> = effects.effects.into_iter().map(|e| (e.id.clone(), e)).collect();
    let mut nodes: Vec<TreeNode> = Vec::new();
    let mut index: HashMap<String, usize> = HashMap::new();
    let mult = |branches: &[Branch], id: &str| branches.iter().find(|b| b.id == id).map_or(1.0, |b| b.time_multiplier);
    for r in raw.nodes {
        let depth = r.parent.as_ref().and_then(|p| index.get(p)).map_or(1, |&i| nodes[i].depth + 1);
        let units = (f64::from(BASE_UNITS) * mult(&branches, &r.branch) * f64::from(1u32 << (depth - 1).min(20))).round() as u32;
        let icon = r.icon.and_then(|i| i.item).unwrap_or_else(|| "minecraft:book".to_owned());
        let icon = match icon.strip_prefix("foundry_settlements:hut_") {
            Some("home") => "foundry_settlements:hut_residence".to_owned(),
            Some(hut) => format!("foundry_settlements:hut_{}", building::canonical(hut).expect("a research icon names a hut")),
            None => icon,
        };
        index.insert(r.id.clone(), nodes.len());
        nodes.push(TreeNode {
            id: r.id,
            branch: r.branch,
            parent: r.parent,
            name: r.name,
            subtitle: r.subtitle,
            icon,
            sort: r.sort,
            only_child: r.only_child,
            autostart: r.autostart,
            instant: r.instant,
            hidden: r.hidden,
            building_reqs: r.building_reqs,
            research_reqs: r.research_reqs,
            costs: r.costs,
            effects: r.effects,
            depth,
            units,
            foundry: false,
        });
    }
    for (sort, f) in FOUNDRY_NODES.iter().enumerate() {
        let depth = f.parent.and_then(|p| index.get(p)).map_or(1, |&i| nodes[i].depth + 1);
        let effect = format!("foundry:{}", f.id.trim_start_matches("foundry/"));
        effect_map.insert(effect.clone(), Effect { id: effect.clone(), name: f.blurb.to_owned(), subtitle: String::new(), levels: vec![1.0], unlocks: None });
        index.insert(f.id.to_owned(), nodes.len());
        nodes.push(TreeNode {
            id: f.id.to_owned(),
            branch: "foundry".into(),
            parent: f.parent.map(str::to_owned),
            name: f.name.to_owned(),
            subtitle: String::new(),
            icon: f.icon.to_owned(),
            sort: sort as i32 + 1,
            only_child: false,
            autostart: false,
            instant: false,
            hidden: false,
            building_reqs: f.building.map(|(b, l)| BuildingReq { kind: "single".into(), buildings: vec![b.to_owned()], level: l }).into_iter().collect(),
            research_reqs: f.requires.iter().map(|r| (*r).to_owned()).collect(),
            costs: f.costs.iter().map(|(i, n)| Cost { item: Some((*i).to_owned()), tag: None, count: *n }).collect(),
            effects: vec![EffectRef { id: effect, level: 1 }],
            depth,
            units: BASE_UNITS * (1u32 << (depth - 1)),
            foundry: true,
        });
    }
    Tree { branches, nodes, index, effects: effect_map }
}

/// The tree, loaded once.
pub fn tree() -> &'static Tree {
    static TREE: OnceLock<Tree> = OnceLock::new();
    TREE.get_or_init(parse_tree)
}

/// A node by its id, its last path segment (`stamina`) or an old topic's name, in any case.
pub fn find(name: &str) -> Option<&'static TreeNode> {
    let t = tree();
    let lower = name.to_ascii_lowercase();
    t.node(&lower)
        .or_else(|| LEGACY.iter().find(|l| l.0.eq_ignore_ascii_case(name)).and_then(|l| l.1).and_then(|id| t.node(id)))
        .or_else(|| t.nodes.iter().find(|n| n.id.rsplit('/').next() == Some(lower.as_str())))
}

// ---------------------------------------------------------------------------------------------
// Effect keys: MineColonies' effect id -> the short key the camp reads
// ---------------------------------------------------------------------------------------------

/// Wave 1: the effects Foundry has a system for.
pub const EFFECT_KEYS: &[(&str, &str)] = &[
    ("minecolonies:effects/citizencapaddition", "CITIZEN_CAP"),
    ("minecolonies:effects/happinessmultiplier", "HAPPINESS"),
    ("minecolonies:effects/walkingmultiplier", "WALKING"),
    ("minecolonies:effects/blockplacespeedmultiplier", "BLOCK_PLACE_SPEED"),
    ("minecolonies:effects/blockbreakspeedmultiplier", "BLOCK_BREAK_SPEED"),
    ("minecolonies:effects/farmingmultiplier", "FARMING"),
    ("minecolonies:effects/moreoresmultiplier", "MORE_ORES"),
    ("minecolonies:effects/tooldurabilitymultiplier", "TOOL_DURABILITY"),
    ("minecolonies:effects/levelingmultiplier", "LEVELING"),
    ("minecolonies:effects/saturationmultiplier", "SATURATION"),
    ("minecolonies:effects/regenerationmultiplier", "REGENERATION"),
    ("minecolonies:effects/healthaddition", "HEALTH_BOOST"),
    ("minecolonies:effects/workingdayhaddition", "WORK_LONGER"),
    ("minecolonies:effects/recipemodeunlock", "RECIPE_MODE"),
    ("minecolonies:effects/buildermodeunlock", "BUILDER_MODE"),
];

/// The wave-1 key of an effect id (`None`: wave 2, stored but does nothing yet).
pub fn effect_key(id: &str) -> Option<&'static str> {
    EFFECT_KEYS.iter().find(|(i, _)| *i == id).map(|(_, k)| *k)
}

/// Whether an effect does something in Foundry: a wave-1 effect, a hut unlock, or a Foundry node's own.
pub fn effect_works(e: &Effect) -> bool {
    effect_key(&e.id).is_some() || e.unlocks.as_deref().and_then(building::canonical).is_some() || e.id.starts_with("foundry:")
}

// ---------------------------------------------------------------------------------------------
// The camp's research state
// ---------------------------------------------------------------------------------------------

/// A research under way.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Active {
    pub id: String,
    pub units_left: u32,
    pub started: u64,
    /// What it cost, as taken (refunded on cancel).
    #[serde(default)]
    pub paid: Vec<(String, u32)>,
}

/// The right that starts, queues and cancels research, in the window and by command.
pub const RIGHT: super::permissions::Action = super::permissions::Action::ManageHuts;

/// A command's research request by `player`, answered at once: refused without [`RIGHT`] or when the topic can't take it.
pub fn ask(camp: &mut Camp, w: &mut dyn World, player: u128, request: &Request, now: u64) -> Result<(), Line> {
    if !camp.can(player, RIGHT) {
        return Err(line!("message.foundry_settlements.no_manage_huts", "Your rank may not manage huts."));
    }
    answer(camp, w, request, now)
}

fn answer(camp: &mut Camp, w: &mut dyn World, request: &Request, now: u64) -> Result<(), Line> {
    match request {
        Request::Start(id) => start(camp, w, id, now),
        Request::Cancel(id) => cancel(camp, w, id),
        Request::Queue(id) => super::research_queue::add(camp, id),
        Request::Unqueue(id) => {
            super::research_queue::remove(camp, id);
            Ok(())
        }
    }
}

/// A click or command that asks the camp to start or cancel a research; the camp's tick answers it
/// (it needs the stockpile).
#[derive(Clone, Debug, PartialEq)]
pub enum Request {
    Start(String),
    Cancel(String),
    Queue(String),
    Unqueue(String),
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Research {
    /// Finished research ids.
    #[serde(default)]
    pub done: BTreeSet<String>,
    #[serde(default)]
    pub active: Vec<Active>,
    /// Topics to start next, first first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub queue: Vec<String>,
    /// Why the first queued topic can't start.
    #[serde(skip)]
    pub queue_wait: Option<Line>,
    /// The game time the last progress unit was counted at.
    #[serde(default)]
    pub last_unit: u64,
    /// Before H2-research-tree: the finished topics' names. Read on load, mapped into `done`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unlocked: Vec<String>,
    #[serde(skip)]
    pub requests: Vec<Request>,
    /// The answer to the last start or cancel (shown on the page).
    #[serde(skip)]
    pub note: Option<Line>,
    /// The research page's view: branch tab and page.
    #[serde(skip)]
    pub view: (u8, u8),
}

impl Research {
    /// Whether a node (by id) or an old topic's name is finished.
    pub fn has(&self, topic: &str) -> bool {
        self.done.contains(topic) || self.done.contains(&format!("foundry/{}", topic.to_ascii_lowercase())) || self.unlocked.iter().any(|t| t == topic)
    }

    /// Marks a node (or old topic) finished now, with no cost: ops, tests and the migration.
    pub fn grant(&mut self, topic: &str) {
        if let Some(l) = LEGACY.iter().find(|l| l.0.eq_ignore_ascii_case(topic)) {
            self.migrate_one(l);
            return;
        }
        if let Some(n) = find(topic) {
            self.done.insert(n.id.clone());
            self.active.retain(|a| a.id != n.id);
        }
    }

    fn migrate_one(&mut self, l: &(&str, Option<&str>, &[&str], &[&str])) {
        let t = tree();
        if let Some(id) = l.1 {
            self.done.insert(id.to_owned());
        }
        self.done.extend(l.2.iter().map(|s| (*s).to_owned()));
        for b in l.3 {
            for n in t.unlock_nodes(b) {
                self.done.insert(n.id.clone());
            }
        }
    }

    /// Marks done every node that unlocks `building` (ops and tests).
    pub fn grant_huts(&mut self, building: &str) {
        let Some(id) = building::canonical(building) else { return };
        self.done.extend(tree().unlockers(&id).into_iter().map(|n| n.id.clone()));
    }

    /// Reads a save from before the tree: the topic names become nodes; an unknown one is dropped with
    /// one warning.
    pub fn migrate(&mut self) {
        for name in std::mem::take(&mut self.unlocked) {
            match LEGACY.iter().find(|l| l.0 == name) {
                Some(l) => self.migrate_one(l),
                None => log::warn!("foundry: dropped unknown research topic {name}"),
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------
// What a node needs
// ---------------------------------------------------------------------------------------------

/// The levels of the buildings with `building` as their id: each workplace's tier and each finished order's.
fn levels_of(camp: &Camp, building_id: &str) -> Vec<u32> {
    let want = building::canonical(building_id).unwrap_or_else(|| building_id.to_owned());
    let mut out: Vec<u32> = camp.workplaces.iter().filter(|w| w.upgrading.is_none() && w.building_id() == want).map(|w| u32::from(w.tier)).collect();
    for o in camp.orders.iter().filter(|o| o.done) {
        let name = &o.blueprint.name;
        let Some((b, l)) = name.rsplit_once('_') else { continue };
        if b == want && matches!(b, "residence" | "townhall" | "tavern") {
            out.extend(l.parse::<u32>().ok());
        }
    }
    out
}

fn req_met(camp: &Camp, r: &BuildingReq) -> bool {
    let need = u32::from(r.level);
    match r.kind.as_str() {
        "single" => r.buildings.iter().any(|b| levels_of(camp, b).into_iter().any(|l| l >= need)),
        _ => r.buildings.iter().any(|b| levels_of(camp, b).into_iter().sum::<u32>() >= need),
    }
}

fn building_name(id: &str) -> String {
    building::canonical(id).map_or_else(|| id.to_owned(), |c| building::title(&c))
}

/// Why a node can't start now (`None`: it can).
pub fn blocked(camp: &Camp, node: &TreeNode) -> Option<Line> {
    if camp.research.done.contains(&node.id) {
        return Some(line!("screen.foundry_settlements.research_is_done", "Researched"));
    }
    if missing_mod(camp, node) {
        return Some(line!("error.foundry_settlements.research_needs_ae2", "Needs the AE2 mod"));
    }
    let t = tree();
    if let Some(p) = &node.parent {
        if !camp.research.done.contains(p) {
            return Some(line!("screen.foundry_settlements.needs_topic", "Needs the %s research first", research_text::node_by_id(p)));
        }
    }
    for r in &node.research_reqs {
        if t.node(r).is_some() && !camp.research.done.contains(r) {
            return Some(line!("screen.foundry_settlements.needs_topic", "Needs the %s research first", research_text::node_by_id(r)));
        }
    }
    for r in &node.building_reqs {
        if !req_met(camp, r) {
            let names: Vec<String> = r.buildings.iter().map(|b| building_name(b)).collect();
            return Some(line!("screen.foundry_settlements.needs_building", "Needs %s at level %s", names.join(" or "), r.level));
        }
    }
    None
}

/// The items a cost can be paid in.
pub fn cost_items(c: &Cost) -> Vec<String> {
    if let Some(i) = &c.item {
        return vec![i.clone()];
    }
    let tag = c.tag.as_deref().unwrap_or("");
    let colours = ["white", "orange", "magenta", "light_blue", "yellow", "lime", "pink", "gray", "light_gray", "cyan", "purple", "blue", "brown", "green", "red", "black"];
    match tag {
        "#foundry_settlements:concrete" => colours.iter().map(|c| format!("minecraft:{c}_concrete")).collect(),
        "#minecraft:planks" => ["oak", "spruce", "birch", "jungle", "acacia", "dark_oak", "mangrove", "cherry", "bamboo", "crimson", "warped"].iter().map(|w| format!("minecraft:{w}_planks")).collect(),
        "#minecraft:iron_ores" => vec!["minecraft:iron_ore".into(), "minecraft:deepslate_iron_ore".into()],
        "#minecraft:gold_ores" => vec!["minecraft:gold_ore".into(), "minecraft:deepslate_gold_ore".into(), "minecraft:nether_gold_ore".into()],
        other => vec![other.trim_start_matches('#').to_owned()],
    }
}

fn cost_name(c: &Cost) -> String {
    match (&c.item, &c.tag) {
        (Some(i), _) => super::modules::item_name(i),
        (None, Some(t)) => super::modules::item_name(t.rsplit(':').next().unwrap_or(t)),
        _ => String::new(),
    }
}

/// How much of a cost the stockpile holds.
pub fn have(camp: &Camp, w: &dyn World, c: &Cost) -> u32 {
    cost_items(c).iter().map(|i| camp.stock(w, i)).sum()
}

// ---------------------------------------------------------------------------------------------
// Start, cancel, progress
// ---------------------------------------------------------------------------------------------

/// The researchers: colonists employed at a university (`BuildingUniversity`: one per level at most).
pub fn researchers(camp: &Camp) -> usize {
    camp.colonists.iter().filter(|c| c.workplace.is_some_and(|id| camp.workplaces.iter().any(|w| w.id == id && w.building_id() == "university"))).count()
}

/// Whether a university stands with a researcher at work.
pub fn has_university(camp: &Camp) -> bool {
    researchers(camp) > 0
}

fn pay(camp: &mut Camp, w: &mut dyn World, node: &TreeNode) -> Result<Vec<(String, u32)>, Line> {
    // Read the network again, so the check and the payment see the same items.
    camp.rt.net.read = None;
    let now = w.time();
    camp.refresh_network(w, now);
    for c in &node.costs {
        let got = have(camp, w, c);
        if got < c.count {
            return Err(line!("error.foundry_settlements.research_needs", "Needs %s %s (have %s)", c.count, cost_name(c), got));
        }
    }
    let stores: Vec<_> = camp.stock_places().collect();
    let mut paid: Vec<(String, u32)> = Vec::new();
    for c in &node.costs {
        let mut left = c.count;
        for item in cost_items(c) {
            for &p in &stores {
                if left == 0 {
                    break;
                }
                let take = camp.available(w, p, &item).min(left);
                if take == 0 {
                    continue;
                }
                let n = if camp.is_terminal(p) {
                    let n = w.network_remove(p, &item, take).min(take);
                    camp.net_took(&item, n);
                    n
                } else {
                    w.stock_take(p, &item, take).min(take)
                };
                left -= n;
                if n > 0 {
                    paid.push((item.clone(), n));
                }
            }
        }
    }
    Ok(paid)
}

/// Starts a research: its costs leave the stockpile.
pub fn start(camp: &mut Camp, w: &mut dyn World, id: &str, now: u64) -> Result<(), Line> {
    let node = find(id).ok_or_else(|| line!("message.foundry_settlements.no_topic", "No such topic."))?;
    if camp.research.active.iter().any(|a| a.id == node.id) {
        return Err(line!("error.foundry_settlements.research_running", "%s is already being researched", research_text::node(node)));
    }
    if let Some(why) = blocked(camp, node) {
        return Err(why);
    }
    let paid = pay(camp, w, node)?;
    camp.research.active.push(Active { id: node.id.clone(), units_left: node.units, started: now, paid });
    if node.units == 0 {
        complete(camp, &node.id);
    }
    Ok(())
}

/// Cancels a running research: the cost goes back to the stockpile, the progress is lost.
pub fn cancel(camp: &mut Camp, w: &mut dyn World, id: &str) -> Result<(), Line> {
    let node = find(id).ok_or_else(|| line!("message.foundry_settlements.no_topic", "No such topic."))?;
    let at = camp.research.active.iter().position(|a| a.id == node.id).ok_or_else(|| line!("error.foundry_settlements.research_not_running", "%s isn't being researched", research_text::node(node)))?;
    let a = camp.research.active.remove(at);
    let stockpiles = camp.rt.stockpiles.clone();
    for (item, n) in a.paid {
        let mut left = n;
        for &p in &stockpiles {
            if left == 0 {
                break;
            }
            left -= w.stock_give(p, &item, left).min(left);
        }
    }
    Ok(())
}

/// Marks a research finished, applies its effects (they are read from `done`) and starts what it
/// automatically starts.
pub fn complete(camp: &mut Camp, id: &str) {
    camp.research.active.retain(|a| a.id != id);
    camp.research.done.insert(id.to_owned());
    let name = tree().node(id).map_or_else(|| id.to_owned(), |n| n.name.clone());
    camp.chronicle_add(super::chronicle::What::Researched, name, camp.rt.last_tick.unwrap_or(0));
    auto_start(camp, 0);
}

/// Researches that start themselves (the unlockables) once their parent and buildings allow.
fn auto_start(camp: &mut Camp, depth: u32) {
    if depth > 8 {
        return;
    }
    let t = tree();
    let ready: Vec<&TreeNode> = t.nodes.iter().filter(|n| n.autostart && !camp.research.done.contains(&n.id) && !camp.research.active.iter().any(|a| a.id == n.id) && blocked(camp, n).is_none()).collect();
    for n in ready {
        if n.instant || n.units == 0 {
            camp.research.done.insert(n.id.clone());
        } else {
            camp.research.active.push(Active { id: n.id.clone(), units_left: n.units, started: 0, paid: Vec::new() });
        }
    }
}

/// Adds progress units to the first `n` running researches; finished ones complete (their ids returned).
pub fn advance(camp: &mut Camp, n: usize, units: u32) -> Vec<String> {
    let mut finished = Vec::new();
    let ae2 = camp.rt.ae2;
    // A research whose mod is gone waits and holds no researcher.
    for a in camp.research.active.iter_mut().filter(|a| ae2 || !AE2_NODES.contains(&a.id.as_str())).take(n) {
        a.units_left = a.units_left.saturating_sub(units);
        if a.units_left == 0 {
            finished.push(a.id.clone());
        }
    }
    for id in &finished {
        complete(camp, id);
    }
    finished
}

/// A desk session: the researcher studies the first running research for `units` more.
pub fn study(camp: &mut Camp, units: u32) -> Vec<String> {
    advance(camp, 1, units)
}

/// Ticks the camp's research: answers the queued starts and cancels, then counts progress units
/// (every [`UNIT_TICKS`]; `rt.research_speed` percent) for the staffed researchers.
pub fn tick(camp: &mut Camp, w: &mut dyn World, now: u64) {
    for req in std::mem::take(&mut camp.research.requests) {
        camp.research.note = answer(camp, w, &req, now).err();
    }
    auto_start(camp, 0);
    super::research_queue::run(camp, w, now);
    let speed = if camp.rt.research_speed > 0 { camp.rt.research_speed as u64 } else { 100 };
    let speed = (speed * super::colonist_requests::direction::research_pct(camp) / 100).max(1);
    let step = (UNIT_TICKS * 100 / speed).max(1);
    if camp.research.last_unit == 0 || camp.research.last_unit > now {
        camp.research.last_unit = now;
        return;
    }
    let mut counted = 0;
    while now - camp.research.last_unit >= step && counted < 64 {
        camp.research.last_unit += step;
        counted += 1;
        // A research whose building is gone waits (Foundry rule): only the unblocked ones progress.
        let n = researchers(camp);
        if n > 0 {
            let _ = advance(camp, n, 1);
        }
    }
    if counted == 64 {
        camp.research.last_unit = now;
    }
}

// ---------------------------------------------------------------------------------------------
// For the pages and commands
// ---------------------------------------------------------------------------------------------

/// A node's hours at the displayed 25 s per unit (`time x 25 / 3600`).
pub fn hours(units: u32) -> f64 {
    f64::from(units) * 25.0 / 3600.0
}

/// The visible branches, in their order (the hidden unlockable branch only once a node of it is done).
pub fn visible_branches(camp: &Camp) -> Vec<&'static Branch> {
    let t = tree();
    let mut v: Vec<&Branch> = t.branches.iter().filter(|b| !b.hidden || t.in_branch(&b.id).any(|n| camp.research.done.contains(&n.id))).collect();
    v.sort_by_key(|b| b.sort);
    v
}

/// The cost lines of a node ("8 golden carrot").
pub fn cost_text(node: &TreeNode) -> String {
    node.costs.iter().map(|c| format!("{} {}", c.count, cost_name(c))).collect::<Vec<_>>().join(", ")
}
