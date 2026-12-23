use std::cell::RefCell;
use std::sync::{Arc, LazyLock, RwLock};

use mod_api::*;

use crate::core::unarmed::{FOLDER, Registry};

static FISTS: LazyLock<RwLock<Arc<Registry>>> =
    LazyLock::new(|| RwLock::new(Arc::new(Registry::shipped())));

pub fn snapshot() -> Arc<Registry> {
    Arc::clone(&FISTS.read().unwrap_or_else(|e| e.into_inner()))
}

/// A punch being thrown.
#[derive(Clone, Debug, PartialEq)]
pub struct Punch {
    pub target: i32,
    pub damage: f32,
    pub penetration: f32,
    pub damage_type: String,
    /// Its damage has been applied.
    pub spent: bool,
}

thread_local! {
    static PUNCH: RefCell<Option<Punch>> = const { RefCell::new(None) };
}

/// Runs a punch as the crew's ordinary attack, so every attack and damage protection still sees it.
pub fn with_punch<R>(punch: Option<Punch>, attack: impl FnOnce() -> R) -> R {
    struct Reset(Option<Punch>);
    impl Drop for Reset {
        fn drop(&mut self) {
            PUNCH.set(self.0.take());
        }
    }
    let _reset = Reset(PUNCH.replace(punch));
    attack()
}

/// The damage and penetration of the punch on `entity`, once.
fn take(entity: i32) -> Option<(f32, f32)> {
    PUNCH.with_borrow_mut(|punch| {
        let punch = punch.as_mut().filter(|p| p.target == entity && !p.spent)?;
        punch.spent = true;
        Some((punch.damage, punch.penetration))
    })
}

/// The damage type of the punch thrown at `entity` right now.
pub fn punch_type(entity: i32) -> Option<String> {
    PUNCH.with_borrow(|punch| punch.as_ref().filter(|p| p.target == entity).map(|p| p.damage_type.clone()))
}

/// An empty hand deals 1, so scaling keeps what earlier listeners did to the blow.
pub fn incoming(event: &mut LivingIncomingDamageEvent<'_>) {
    if let Some((damage, penetration)) = take(event.entity) {
        let scaled = event.container.new_damage() * damage;
        if let Err(error) = event.container.set_new_damage(scaled) {
            log::warn!("foundry: punch damage refused: {error:?}");
        }
        event.container.add_reduction_modifier(Reduction::Armor, move |_, amount| pierced(amount, penetration));
    }
}

/// What armour still absorbs of a blow with this penetration.
fn pierced(absorbed: f32, penetration: f32) -> f32 {
    absorbed * (1.0 - penetration.clamp(0.0, 1.0))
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

    fn punch() -> Option<Punch> {
        Some(Punch {
            target: 7,
            damage: 3.0,
            penetration: 0.2,
            damage_type: "foundry_settlements:blunt".into(),
            spent: false,
        })
    }

    #[test]
    fn a_punch_reaches_only_its_target_once_and_never_outlives_the_attack() {
        with_punch(punch(), || {
            assert_eq!(take(8), None);
            assert_eq!(take(7), Some((3.0, 0.2)));
            assert_eq!(take(7), None);
            assert_eq!(punch_type(7).as_deref(), Some("foundry_settlements:blunt"));
            assert_eq!(punch_type(8), None);
        });
        with_punch(punch(), || {});
        assert_eq!(take(7), None);
        assert_eq!(punch_type(7), None);
    }

    #[test]
    fn penetration_lowers_what_armour_absorbs() {
        assert_eq!(pierced(10.0, 0.0), 10.0);
        assert_eq!(pierced(10.0, 0.25), 7.5);
        assert_eq!(pierced(10.0, 1.0), 0.0);
    }
}
