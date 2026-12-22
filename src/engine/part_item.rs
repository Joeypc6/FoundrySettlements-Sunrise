//! BP2: the `foundry_settlements:part` component (a compound of floats `hp` and `age` on a part stack,
//! none for a fresh part) and the `foundry_settlements:body` component (the person's `BodyData` as a JSON
//! string on a body item), their tooltip lines, and the item entity a dead colonist leaves.

use super::lang;
use crate::core::part_items::{self, BODY_COMPONENT, BodyData, COMPONENT, PartData};
use crate::core::part_spoil;
use mod_api::text::TextStyle;
use mod_api::*;
use std::sync::Arc;

fn component_id() -> Option<ComponentId> {
    ComponentId::new(COMPONENT)
}

fn body_component_id() -> Option<ComponentId> {
    ComponentId::new(BODY_COMPONENT)
}

fn float(tag: Option<&Tag>) -> Option<f32> {
    match tag {
        Some(Tag::Float(bits)) => Some(f32::from_bits(*bits)),
        Some(Tag::Int(i)) => Some(*i as f32),
        _ => None,
    }
}

/// The part data of an item resource (`None`: no component, a fresh part).
pub fn resource_part(res: &ItemResource) -> Option<PartData> {
    let tag = component_id().and_then(|id| res.component(&id))?;
    let hp = float(tag.get("hp")).unwrap_or(1.0);
    let age = float(tag.get("age")).unwrap_or(0.0);
    let stamp = match tag.get("stamp") {
        Some(Tag::Long(v)) => (*v).max(0) as u64,
        Some(Tag::Int(v)) => (*v).max(0) as u64,
        _ => 0,
    };
    Some(PartData { hp, age, stamp })
}

/// The resource carrying `data` (a fresh part stays the plain item).
pub fn with_part(host: &dyn Host, res: &ItemResource, data: PartData) -> Option<ItemResource> {
    with_part_rate(host, res, data, None)
}

/// [`with_part`] plus the rate the part last rotted at (the tooltip's "frozen" or "4x faster").
pub fn with_part_rate(host: &dyn Host, res: &ItemResource, data: PartData, rate: Option<f32>) -> Option<ItemResource> {
    let id = component_id()?;
    let mut fields = vec![("hp", Tag::Float(data.hp.to_bits())), ("age", Tag::Float(data.age.to_bits())), ("stamp", Tag::Long(data.stamp as i64))];
    if let Some(r) = rate {
        fields.push(("rate", Tag::Float(r.to_bits())));
    }
    res.with_component(host, &id, Tag::compound(fields)).ok()
}

/// The rate a part stack last rotted at, if a pass wrote one.
pub fn resource_rate(res: &ItemResource) -> Option<f32> {
    let tag = component_id().and_then(|id| res.component(&id))?;
    float(tag.get("rate"))
}

fn spoil_component_id() -> Option<ComponentId> {
    ComponentId::new(part_spoil::SPOIL_COMPONENT)
}

/// What a food stack in a player's inventory carries: its rot (0..1), when that was settled and the rate.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spoil {
    pub rot: f32,
    pub stamp: u64,
    pub rate: Option<f32>,
}

/// The spoil data of a food stack (`None`: fresh, no component).
pub fn resource_spoil(res: &ItemResource) -> Option<Spoil> {
    let tag = spoil_component_id().and_then(|id| res.component(&id))?;
    let stamp = match tag.get("stamp") {
        Some(Tag::Long(v)) => (*v).max(0) as u64,
        Some(Tag::Int(v)) => (*v).max(0) as u64,
        _ => 0,
    };
    Some(Spoil { rot: float(tag.get("rot")).unwrap_or(0.0), stamp, rate: float(tag.get("rate")) })
}

/// The stack carrying `spoil` (rot rounded to 0.01 so alike stacks merge).
pub fn with_spoil(host: &dyn Host, stack: &ItemStack, spoil: Spoil) -> Option<ItemStack> {
    let id = spoil_component_id()?;
    let mut fields = vec![("rot", Tag::Float(part_spoil::round_rot(spoil.rot).to_bits())), ("stamp", Tag::Long(spoil.stamp as i64))];
    if let Some(r) = spoil.rate {
        fields.push(("rate", Tag::Float(r.to_bits())));
    }
    ItemResource::of(stack).with_component(host, &id, Tag::compound(fields)).ok()?.to_stack(stack.count())
}

/// A part stack carrying `data`.
pub fn part_stack(host: &dyn Host, stack: ItemStack, data: PartData) -> ItemStack {
    if data == PartData::default() {
        return stack;
    }
    with_part(host, &ItemResource::of(&stack), data).and_then(|r| r.to_stack(stack.count())).unwrap_or(stack)
}

/// A body item carrying the person's data.
pub fn body_stack(host: &dyn Host, item: &str, data: &BodyData) -> Option<ItemStack> {
    let key = host.item_key(&Identifier::parse(item).ok()?)?;
    let stack = ItemStack::new(key, 1)?;
    let id = body_component_id()?;
    let json = ::serde_json::to_string(data).ok()?;
    let tag = Tag::compound([("data", Tag::String(json.as_str().into()))]);
    let res = ItemResource::of(&stack).with_component(host, &id, tag).ok()?;
    res.to_stack(1)
}

/// The body data a body item carries.
pub fn resource_body(res: &ItemResource) -> Option<BodyData> {
    let tag = body_component_id().and_then(|id| res.component(&id))?;
    match tag.get("data") {
        Some(Tag::String(s)) => ::serde_json::from_str(&s.to_string_lossy()).ok(),
        _ => None,
    }
}

pub fn migration_token(res: &ItemResource) -> Option<String> {
    let tag = body_component_id().and_then(|id| res.component(&id))?;
    match tag.get("migration") { Some(Tag::String(s)) => Some(s.to_string_lossy()), _ => None }
}

pub fn mark_body(host: &dyn Host, stack: &ItemStack, data: &BodyData, token: &str) -> Option<ItemStack> {
    let json = ::serde_json::to_string(data).ok()?;
    let tag = Tag::compound([("data", Tag::String(json.as_str().into())), ("migration", Tag::String(token.into()))]);
    ItemResource::of(stack).with_component(host, &body_component_id()?, tag).ok()?.to_stack(stack.count())
}

/// The lines under a part's name: condition, health and age.
struct PartTooltip;

const RED: &str = "#ff5555";
const GREY: &str = "#aaaaaa";

fn push(lines: &mut Vec<(Text, u32)>, line: &crate::core::Line, colour: &str) {
    let mut style = TextStyle::default();
    style.color = Some(colour.to_owned());
    lines.push((lang::text(line).with_style(style), u32::MAX));
}

impl TooltipAppender for PartTooltip {
    fn append(&self, host: &dyn ClientHost, stack: &ItemStack, _context: &TooltipAppendContext, lines: &mut Vec<(Text, u32)>) {
        let Some(item) = stack.item().id(host) else { return };
        let res = ItemResource::of(stack);
        let data = resource_part(&res);
        for (line, colour) in part_items::tooltip_lines(item, data) {
            push(lines, &line, colour);
        }
        // TS4: the time left, at the rate the last pass found (a stack nobody settled yet is held: 4x).
        if part_spoil::is_loose_part(item) {
            let rot = data.map_or(0.0, |d| part_spoil::rot_of_age(d.age));
            let rate = resource_rate(&res).unwrap_or(part_spoil::HELD_PART_MULT);
            let (line, urgent) = part_spoil::part_tooltip(rot, rate, rate >= part_spoil::HELD_PART_MULT);
            push(lines, &line, if urgent { RED } else { GREY });
        }
    }
}

/// `item_tooltip`: a prosthetic's efficiency and slot, or a medicine's strength, right under its name. A global hook, as the component
/// appender above is not asked for a fresh part.
pub fn bionic_tooltip(host: &dyn ClientHost, event: &mut ItemTooltipEvent<'_>) {
    let Some(item) = event.stack.item().id(host) else { return };
    let mut lines = part_items::bionic_lines(item);
    lines.extend(crate::core::revival::tooltip_lines(item));
    lines.extend(crate::core::body::medicine_tooltip_lines(item));
    for (i, line) in lines.iter().enumerate() {
        let mut style = TextStyle::default();
        style.color = Some(GREY.to_owned());
        let at = (i + 1).min(event.lines.len());
        let _ = event.lines.insert(at, lang::text(line).with_style(style), u32::MAX);
    }
}

/// The lines under a food stack that spoils in a player's inventory.
struct SpoilTooltip;

impl TooltipAppender for SpoilTooltip {
    fn append(&self, host: &dyn ClientHost, stack: &ItemStack, _context: &TooltipAppendContext, lines: &mut Vec<(Text, u32)>) {
        let Some(item) = stack.item().id(host) else { return };
        let Some(days) = crate::core::perish::rot_days(item).filter(|_| crate::core::perish::is_food(item)) else { return };
        let Some(spoil) = resource_spoil(&ItemResource::of(stack)) else { return };
        let rate = spoil.rate.unwrap_or(crate::core::perish::rate(20.0) * part_spoil::PLAYER_FOOD_MULT);
        let (line, urgent) = part_spoil::food_tooltip(spoil.rot, days, rate);
        push(lines, &line, if urgent { RED } else { GREY });
    }
}

/// Registers the tooltip lines (the component types are declared by the `component_types` hook).
pub fn register(r: &mut dyn Registrar) {
    r.register_tooltip_appender(COMPONENT, TooltipPlacement::AfterAll, Arc::new(PartTooltip));
    r.register_tooltip_appender(part_spoil::SPOIL_COMPONENT, TooltipPlacement::AfterAll, Arc::new(SpoilTooltip));
}

/// The component types this adds.
pub fn component_types(event: &mut ComponentTypesEvent<'_>) {
    event.register(ComponentType::new(COMPONENT));
    event.register(ComponentType::new(BODY_COMPONENT));
    event.register(ComponentType::new(part_spoil::SPOIL_COMPONENT));
}
