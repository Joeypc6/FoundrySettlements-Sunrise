fn mob_renderers(
    context: &mod_api::RegistrationContext,
    renderers: &mut mod_api::EntityRendererRegistry,
) -> ::core::ops::ControlFlow<()> {
    crate::game::native_hooks::fire::fire_register_entity_renderers(context, |listen| {
        renderers.register_listener(&mut |edits: &mut dyn mod_api::EntityRenderers| {
            mod_foundry_settlements::watch_renderers(edits, &mut *listen)
        })
    });
    ::core::ops::ControlFlow::Break(())
}
