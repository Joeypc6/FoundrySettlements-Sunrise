//! The GORE setting on the client (spec GORE-setting, ART-part-icons "Switching"): the `Options > Mods` toggle
//! (default ON), the `foundry_settlements:gore` item-model property the part icons dispatch on and the block model
//! property of the same id the blood decal's and placed parts' blockstates select by (sunrise#8281).
//! Client-side only: the server never reads it and nothing about it is stored in blocks or items or sent on the wire.

use crate::core::gore::{self as core, GoreMode};
use crate::core::part_models;
use mod_api::*;
use std::sync::{Arc, OnceLock};

/// The registered setting's handle, kept for reads.
static KEY: OnceLock<SettingKey> = OnceLock::new();
static PART_ITEMS: OnceLock<Vec<ItemKey>> = OnceLock::new();

struct PartGroundExtensions;

impl ClientItemExtensions for PartGroundExtensions {
    fn should_bob_as_entity(&self, _host: &dyn ClientHost, _stack: &ItemStack) -> bool {
        false
    }

    fn should_spread_as_entity(&self, _host: &dyn ClientHost, _stack: &ItemStack) -> bool {
        false
    }
}

/// Register the toggle (label and tooltip are lang keys).
pub fn register(r: &mut dyn Registrar) {
    super::gore_client::register(r);
    let keys = part_models::all_part_specs().into_iter().map(|spec| r.item_key(&spec.item_id)).collect();
    let _ = PART_ITEMS.set(keys);
    let spec = SettingSpec::toggle(core::KEY, "setting.foundry_settlements.gore", core::DEFAULT).tooltip("setting.foundry_settlements.gore.tip");
    match r.register_setting(spec) {
        Ok(key) => {
            let _ = KEY.set(key);
        }
        Err(e) => log::error!("Foundry Settlements: the gore setting was refused: {e}"),
    }
}

pub fn register_client_item_extensions(extensions: &mut dyn ClientItemExtensionsRegistrar) {
    let Some(keys) = PART_ITEMS.get() else { return };
    let provider: Arc<dyn ClientItemExtensions> = Arc::new(PartGroundExtensions);
    for &item in keys {
        if let Err(e) = extensions.client_item_extensions(item, Arc::clone(&provider)) {
            log::error!("Foundry Settlements: part ground item extension refused: {e}");
        }
    }
}

/// Whether gore visuals are on for this player (default ON when unregistered or unreadable). The one call every
/// gore consumer makes; client side only.
pub fn gore_on(host: &dyn Host) -> bool {
    core::gore_on(|| match KEY.get() {
        Some(key) => host.setting_bool(*key),
        None => Err(SettingAccessError::UnknownKey),
    })
}

fn mode_of(word: &str) -> Option<bool> {
    match word {
        "on" => Some(true),
        "off" => Some(false),
        _ => None,
    }
}

/// Client: `/foundry_gore <on|off>`, this player's own switch as in `Options > Mods`.
pub fn command() -> ClientCommandRegistration {
    Command::new("foundry_gore <mode:word>").executes_client(|host, cmd| {
        let on = mode_of(super::commands::word(cmd, "mode")?)?;
        match host.set_setting(*KEY.get()?, SettingValue::Toggle(on)) {
            Ok(_) => Some(1),
            Err(e) => {
                log::warn!("foundry: the gore setting was not changed: {e:?}");
                None
            }
        }
    })
}

/// Block model property `foundry_settlements:gore`: `on` or `off` for this player. Asked when resources load and when
/// `gore_client` refreshes after a change, never while a section meshes.
pub fn register_block_property(event: &mut RegisterBlockStateModelsEvent<'_>) {
    let Ok(id) = Identifier::parse(core::PROPERTY) else {
        log::error!("Foundry Settlements: bad property id {}", core::PROPERTY);
        return;
    };
    event.register_model_property(id, |host: &dyn ClientHost| {
        let mode = GoreMode::of(gore_on(host));
        super::gore_client::blocks_answered(mode);
        Some(core::block_value(mode).to_owned())
    });
}

/// Item-model property `foundry_settlements:gore`: 1.0 with gore on, 0.0 with it off (read per item draw, so a
/// toggle shows on the next frame).
pub fn register_property(event: &mut RegisterRangeSelectItemModelPropertyEvent<'_>) {
    let Ok(id) = Identifier::parse(core::PROPERTY) else {
        log::error!("Foundry Settlements: bad property id {}", core::PROPERTY);
        return;
    };
    event.register(id, |_config: &Tag| {
        Ok(|host: &dyn ClientHost, _input: &ItemModelPropertyInput<'_>| core::property_value(gore_on(host)))
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_command_knows_on_and_off_only() {
        assert_eq!(["on", "off", "ON", "", "1"].map(mode_of), [Some(true), Some(false), None, None, None]);
    }
}
