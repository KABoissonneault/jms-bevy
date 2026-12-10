---
name: jms-type
description: Reference for designing JMS components, resources, and bundles — the reflect_component vs dev_reflect_component macros, when unconditional vs dev-only reflection applies, and where registration goes. Use when adding or changing a component, resource, or bundle, deciding whether a type takes part in the Tiled→game flow, or touching the type registry.
---

# JMS Types: reflection and registration

Reflection is compiled per type, so it is opt-in per type: reflected types cost
compile time everywhere they are enabled, and every reflected type must also be
registered with the type registry before anything can resolve it. JMS splits
types into two groups:

1. **Unconditional reflection** — for types that gameplay resolves through
   reflection in every build. Today that is exactly the **Tiled→game flow**: a
   Tiled object whose class (its `type` attribute) is a component's type path
   spawns that component on an entity (`plugins/tiling.rs`). Release and web
   builds load maps too, so these types reflect and register everywhere.
2. **Dev-only reflection** — for everything else, currently just so the world
   inspector (`plugins/dev/debug.rs`, F1) can show and edit fields. Release and
   web builds get neither the derive nor the registration, keeping them lean.

Rule of thumb: **does any non-dev code path resolve this type by name through
the registry?** If yes → unconditional; if it is only there for the inspector
→ dev-only. When in doubt, start dev-only; promoting later is a one-line
change (swap the macro, move the registration line).

## The macros (`src/components/mod.rs`)

Both expand to `Reflect` + `#[reflect(Component, Default)]` (so the type must
derive `Default`), and both use `bevy::prelude` paths, so the wrapping file
only needs `use bevy::prelude::*;`.

```rust
// Unconditional: reflected in every build. Tiled→game flow types.
reflect_component! {
    #[derive(Component, Default)]
    #[require(GamePos)]
    pub struct PlayerSpawn;
}

// Dev-only: reflected for the world inspector.
dev_reflect_component! {
    #[derive(Component, Default, Debug, Clone, Copy, PartialEq, Eq)]
    pub struct GamePos { ... }
}
```

Resources and bundles follow the same principle, but no macros exist for them
yet: gate dev-only ones with `#[cfg_attr(feature = "dev", derive(Reflect),
reflect(Resource))]` (mirroring `dev_reflect_component!`), and make any
Tiled→game participant unconditional. Add a macro next to the existing ones
when a second type needs it.

## Registration (`components::register_reflected`)

Every reflected type must be registered, or registry lookups by its type path
fail. `components::register_reflected` is the single place, called
unconditionally by `AppPlugin::build` (`src/lib.rs`):

```rust
pub(super) fn register_reflected(app: &mut App) {
    // Unconditional: the Tiled→game flow names these by class.
    app.register_type::<PlayerSpawn>();

    // Dev-only: the world inspector's types.
    #[cfg(feature = "dev")]
    app.register_type::<Character>() ...
}
```

Put each new type in the section matching its macro. Field types do **not**
need registration for gameplay (required components insert as plain typed
defaults), but registering a type also recursively registers its field types,
which the inspector and the Tiled export rely on.

## Pitfalls

- A Tiled-flow type left in the dev section works in dev and silently degrades
  in release: the object class warns "not a registered component" and stays a
  plain point. Symptom: player does not spawn in a release build.
- A reflected type missing from `register_reflected` never resolves, even in
  dev.
- The macros require `Default`; `#[reflect(Component, Default)]` also registers
  `ReflectDefault`, which the Tiled object spawner uses for the initial value.
- The Tiled export selects from the same registry (see the `jms-tiled` skill):
  dev-only types can only be exported from dev builds.
