//! Applies `core::stack_limits` to item defaults at startup.

use crate::core::stack_limits::{BUNDLED, SETTING, StackLimits};
use mod_api::*;
use std::sync::LazyLock;

static LIMITS: LazyLock<StackLimits> = LazyLock::new(|| {
    let (limits, problems) = StackLimits::load(BUNDLED);
    for problem in problems {
        log::error!("Foundry Settlements: foundry_stacks: {problem}");
    }
    limits
});

pub fn register(r: &mut dyn Registrar) {
    let spec = SettingSpec::toggle(SETTING, "setting.foundry_settlements.stack_overrides", true)
        .tooltip("setting.foundry_settlements.stack_overrides.tip");
    if let Err(e) = r.register_setting(spec) {
        log::error!("Foundry Settlements: the stack limit setting was refused: {e}");
    }
}

pub fn default_components(
    context: &dyn DataLoadContext,
    event: &mut ModifyDefaultComponentsEvent<'_>,
) {
    let damageable = event.components.contains_key("minecraft:max_damage");
    if let Some(size) = LIMITS.limit(
        event.item,
        context.setting("foundry_settlements", SETTING),
        damageable,
    ) {
        event.components.insert(
            "minecraft:max_stack_size".into(),
            mod_api::serde_json::json!(size),
        );
    }
}
