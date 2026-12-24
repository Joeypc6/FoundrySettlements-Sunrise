//! Applies `core::stack_limits` to item defaults at startup, and a data pack's rows to what colonists carry.

use crate::core::stack_limits::{BUNDLED, FOLDER, SETTING, StackLimits};
use mod_api::*;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, RwLock};

static ENABLED: AtomicBool = AtomicBool::new(true);

static PACKS: LazyLock<RwLock<Arc<StackLimits>>> = LazyLock::new(Default::default);

/// What one slot takes of `item`, whose own limit is `own`, after the data packs' rows.
pub fn slot_limit(item: &str, own: u32, in_tag: impl Fn(&str) -> bool) -> u32 {
    if !ENABLED.load(Ordering::Relaxed) {
        return own;
    }
    PACKS.read().unwrap_or_else(|e| e.into_inner()).cap(item, own, in_tag)
}

struct Reload;

impl ServerReloadListener for Reload {
    fn prepare(&self, context: &ServerReloadContext) -> Result<Box<dyn FnOnce() + Send + 'static>, ReloadResourceError> {
        let files = context.list().filter_map(|id| match std::str::from_utf8(context.read(id)?) {
            Ok(text) => Some((id.namespace(), id.path(), text)),
            Err(e) => {
                log::warn!("Foundry Settlements: foundry_stacks: {id} is not UTF-8: {e}");
                None
            }
        });
        let (limits, problems) = StackLimits::from_files(files);
        for line in problems.into_iter().chain(limits.clamped()) {
            log::warn!("Foundry Settlements: foundry_stacks: {line}");
        }
        Ok(Box::new(move || *PACKS.write().unwrap_or_else(|e| e.into_inner()) = Arc::new(limits)))
    }
}

pub fn add_reload_listener(listeners: &mut dyn ServerReloadListeners) {
    let added = Identifier::parse("foundry_settlements:stacks")
        .ok()
        .zip(FileToIdConverter::json(FOLDER).ok())
        .is_some_and(|(id, files)| listeners.add_listener(id, files, Arc::new(Reload)).is_ok());
    if !added {
        log::error!("Foundry Settlements: could not register the stack table reload listener");
    }
}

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
    let setting = context.setting("foundry_settlements", SETTING);
    ENABLED.store(setting != Some("false"), Ordering::Relaxed);
    if let Some(size) = LIMITS.limit(event.item, setting, damageable) {
        event.components.insert(
            "minecraft:max_stack_size".into(),
            mod_api::serde_json::json!(size),
        );
    }
}
