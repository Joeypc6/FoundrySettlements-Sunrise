//! AP-quality-stack: the `foundry_settlements:quality` component. It is an Int 0..6 on a garment stack
//! (Normal is the item's own default, 2, so "no component"); this registers the component type, reads
//! and writes it, and adds the quality, insulation and hit point lines to garment tooltips.

use super::lang;
use crate::core::garments::Quality;
use crate::core::quality_stack::{self, COMPONENT, TAINTED_COMPONENT};
use mod_api::text::TextStyle;
use mod_api::*;
use std::sync::Arc;

/// The component's id.
fn component_id() -> Option<ComponentId> {
    ComponentId::new(COMPONENT)
}

/// The quality of an item resource: its component, Normal without one.
pub fn resource_quality(res: &ItemResource) -> Quality {
    let value = component_id().and_then(|id| res.component(&id));
    quality_stack::stack_quality(match value {
        Some(Tag::Int(i)) => Some(i),
        _ => None,
    })
}

/// `stack` carrying `quality` (unchanged for Normal, which is the plain item).
pub fn with_quality(host: &dyn Host, stack: ItemStack, quality: Quality) -> ItemStack {
    let (Some(value), Some(id)) = (quality_stack::quality_component(quality), component_id()) else { return stack };
    ItemResource::of(&stack).with_component(host, &id, Tag::Int(value)).ok().and_then(|r| r.to_stack(stack.count())).unwrap_or(stack)
}

/// Whether the resource is an armour piece taken off a body.
pub fn resource_tainted(res: &ItemResource) -> bool {
    ComponentId::new(TAINTED_COMPONENT).is_some_and(|id| res.component(&id).is_some())
}

/// `stack` marked as taken off a body.
pub fn with_taint(host: &dyn Host, stack: ItemStack) -> ItemStack {
    let Some(id) = ComponentId::new(TAINTED_COMPONENT) else { return stack };
    ItemResource::of(&stack).with_component(host, &id, Tag::Int(1)).ok().and_then(|r| r.to_stack(stack.count())).unwrap_or(stack)
}

/// The lines under a garment's name.
struct QualityTooltip;

impl TooltipAppender for QualityTooltip {
    fn append(&self, host: &dyn ClientHost, stack: &ItemStack, _context: &TooltipAppendContext, lines: &mut Vec<(Text, u32)>) {
        let Some(item) = stack.item().id(host) else { return };
        let component = match component_id().and_then(|id| ItemResource::of(stack).component(&id)) {
            Some(Tag::Int(i)) => Some(i),
            _ => None,
        };
        for (line, colour) in quality_stack::lines_for_item(item, component) {
            let mut style = TextStyle::default();
            style.color = Some(colour.into());
            lines.push((lang::text(&line).with_style(style), u32::MAX));
        }
    }
}

/// Registers the tooltip lines (the component type itself is declared by the `component_types` hook).
pub fn register(r: &mut dyn Registrar) {
    r.register_tooltip_appender(COMPONENT, TooltipPlacement::AfterAll, Arc::new(QualityTooltip));
}

/// The component types this mod adds.
pub fn component_types(event: &mut ComponentTypesEvent<'_>) {
    event.register(ComponentType::new(COMPONENT));
    event.register(ComponentType::new(TAINTED_COMPONENT));
}
