use std::cell::Cell;
use std::sync::{Arc, LazyLock, RwLock};

use mod_api::*;

use crate::core::unarmed::{FOLDER, Registry};

static FISTS: LazyLock<RwLock<Arc<Registry>>> =
    LazyLock::new(|| RwLock::new(Arc::new(Registry::shipped())));

pub fn snapshot() -> Arc<Registry> {
    Arc::clone(&FISTS.read().unwrap_or_else(|e| e.into_inner()))
}

thread_local! {
    /// The punch being thrown: the target's id and the fist's damage.
    static PUNCH: Cell<Option<(i32, f32)>> = const { Cell::new(None) };
}

/// Runs a punch as the crew's ordinary attack, so every attack and damage protection still sees it.
pub fn with_punch<R>(punch: Option<(i32, f32)>, attack: impl FnOnce() -> R) -> R {
    struct Reset(Option<(i32, f32)>);
    impl Drop for Reset {
        fn drop(&mut self) {
            PUNCH.set(self.0);
        }
    }
    let _reset = Reset(PUNCH.replace(punch));
    attack()
}

fn take(entity: i32) -> Option<f32> {
    let (target, damage) = PUNCH.get()?;
    if target != entity {
        return None;
    }
    PUNCH.set(None);
    Some(damage)
}

/// An empty hand deals 1, so scaling keeps what earlier listeners did to the blow.
pub fn incoming(event: &mut LivingIncomingDamageEvent<'_>) {
    if let Some(damage) = take(event.entity) {
        let scaled = event.container.new_damage() * damage;
        if let Err(error) = event.container.set_new_damage(scaled) {
            log::warn!("foundry: punch damage refused: {error:?}");
        }
    }
}

struct Reload;

impl ServerReloadListener for Reload {
    fn prepare(
        &self,
        context: &ServerReloadContext,
    ) -> Result<Box<dyn FnOnce() + Send + 'static>, ReloadResourceError> {
        let mut fists = Registry::shipped();
        for id in context.list() {
            let Some(bytes) = context.read(id) else {
                continue;
            };
            let result = std::str::from_utf8(bytes)
                .map_err(|e| e.to_string())
                .and_then(|json| fists.insert_json(&id.to_string(), json));
            if let Err(error) = result {
                log::warn!("foundry: body part {id}: {error}");
            }
        }
        Ok(Box::new(move || {
            *FISTS.write().unwrap_or_else(|e| e.into_inner()) = Arc::new(fists)
        }))
    }
}

pub fn add_reload_listener(listeners: &mut dyn ServerReloadListeners) {
    let added = Identifier::parse("foundry_settlements:body_parts")
        .ok()
        .zip(FileToIdConverter::json(FOLDER).ok())
        .is_some_and(|(id, files)| listeners.add_listener(id, files, Arc::new(Reload)).is_ok());
    if !added {
        log::error!("foundry: could not register body parts reload listener");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_punch_reaches_only_its_target_once_and_never_outlives_the_attack() {
        with_punch(Some((7, 3.0)), || {
            assert_eq!(take(8), None);
            assert_eq!(take(7), Some(3.0));
            assert_eq!(take(7), None);
        });
        with_punch(Some((7, 3.0)), || {});
        assert_eq!(take(7), None);
    }
}
