//! The colony management key: the server answers a press with the book of the colony the player stands in.

use super::state::with_state;
use super::{DIMENSION, screens};
use crate::core::claims;
use crate::core::screens::Screen;
use crate::tr;
use mod_api::*;
use std::sync::OnceLock;

const MOD_ID: &str = "foundry_settlements";
const KEY_ID: &str = "colony_menu";
const NET_OPEN: &str = "foundry_settlements:colony_menu";
const BUILD_KEY_ID: &str = "build_menu";
const NET_BUILD_OPEN: &str = "foundry_settlements:build_menu";

static TO_SERVER: OnceLock<ToServer<u8>> = OnceLock::new();
static TO_SERVER_BUILD: OnceLock<ToServer<u8>> = OnceLock::new();

pub fn register(r: &mut dyn Registrar) {
    r.register_key_mapping(
        KeyRegistration::new(KEY_ID, "key.keyboard.y")
            .label("key.foundry_settlements.colony_menu")
            .category("key.categories.foundry_settlements")
            .context(KeyConflictContext::InGame),
    );
    r.register_key_mapping(
        KeyRegistration::new(BUILD_KEY_ID, "key.keyboard.b")
            .label("key.foundry_settlements.build_menu")
            .category("key.categories.foundry_settlements")
            .context(KeyConflictContext::InGame),
    );
    let token = r.payload_handlers().registrar("1").play_to_server_typed::<u8>(PayloadId(NET_OPEN.into()), |_, cx| {
        let player = cx.player().map_err(|e| format!("{e:?}"))?;
        let host = cx.server_host().map_err(|e| format!("{e:?}"))?;
        open_here(host, player, Screen::Camp);
        Ok(())
    });
    let _ = TO_SERVER.set(token);
    let build_token = r.payload_handlers().registrar("1").play_to_server_typed::<u8>(PayloadId(NET_BUILD_OPEN.into()), |category, cx| {
        if crate::core::build_menu::Category::from_u8(category).is_none() { return Ok(()); }
        let player = cx.player().map_err(|e| format!("{e:?}"))?;
        let host = cx.server_host().map_err(|e| format!("{e:?}"))?;
        open_here(host, player, Screen::Build(category));
        Ok(())
    });
    let _ = TO_SERVER_BUILD.set(build_token);
}

fn open_here(host: &mut dyn ServerHost, player: PlayerRef, screen: Screen) {
    let overworld = player.level(&*host).is_some_and(|l| host.level(DIMENSION) == Some(l));
    let at = overworld.then(|| player.body(&*host).and_then(|body| body.entity().position(&*host))).flatten();
    let camp = at.and_then(|p| {
        let pos = p.map(|v| v.floor() as i32);
        with_state(|s| claims::own_colony_at(&s.camps, player.uuid(), pos).map(|i| (s.camps[i].owner, s.camps[i].name.clone())))
    });
    let said = match camp {
        Some(id) => screens::open_in(host, player, id, screen),
        None => Err(tr!("message.foundry_settlements.not_in_colony", "Not in a colony.")),
    };
    if let Err(why) = said {
        let _ = player.tell(host, why);
    }
}

fn poll_key(host: &mut dyn ClientHost, key_id: &str, channel: &OnceLock<ToServer<u8>>, value: u8) {
    let Ok(mapping) = host.mod_key_mapping(MOD_ID, key_id) else { return };
    let mut pressed = false;
    while mapping.consume_click(host).unwrap_or(false) {
        pressed = true;
    }
    let Some(token) = channel.get().filter(|_| pressed && host.observed_screen_id().is_none()) else { return };
    if let Err(e) = token.send(host, &value) {
        log::warn!("foundry: key '{key_id}' request wasn't sent: {e:?}");
    }
}

pub fn client_tick(host: &mut dyn ClientHost) {
    poll_key(host, KEY_ID, &TO_SERVER, 0);
    poll_key(host, BUILD_KEY_ID, &TO_SERVER_BUILD, super::window::last_category());
}

pub fn screen_key(host: &mut dyn ClientHost, event: &ScreenKeyPressedPreEvent<'_>) -> Flow {
    if event.repeat || event.screen.menu != Some(super::window::MENU) || !super::window::is_build() { return Flow::Continue; }
    let Ok(mapping) = host.mod_key_mapping(MOD_ID, BUILD_KEY_ID) else { return Flow::Continue };
    let Ok((key, modifiers)) = mapping.binding(host) else { return Flow::Continue };
    if key == event.key && modifiers.bits == event.modifiers {
        host.close_screen();
        Flow::Cancel
    } else { Flow::Continue }
}
