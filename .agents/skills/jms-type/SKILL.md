---
name: jms-type
description: Reference for designing JMS components, resources, bundles, or other types. When to use unconditional vs dev-only reflection, and where registration goes. Use when adding or changing game-relevant types.
---

# JMS Types: reflection and registration

Reflection is compiled per type, so it is opt-in per type: reflected types cost
compile time everywhere they are enabled, and every reflected type must also be
registered with the type registry before anything can resolve it. JMS splits
types into two groups:

1. **Unconditional reflection** — for types that gameplay resolves through
   reflection in every build. An example of this is the **Tiled import game flow**: a
   Tiled object whose class (its `type` attribute) is a component's type path
   spawns that component on an entity (`plugins/tiling.rs`). Release and web
   builds load maps too, so these types reflect and register everywhere.
2. **Dev-only reflection** — for types where the only flows that depend on it are dev-only. For example, the world inspector (`plugins/dev/debug.rs`, F1) can show and edit fields. Release and web builds get neither the derive nor the registration, keeping them lean.

Rule of thumb: **does any non-dev code path resolve this type by name through
the registry?** If yes → unconditional; if it is only there for the inspector
→ dev-only. When in doubt, start dev-only; promoting later is a one-line
change.

## Attributes

Unconditional: `#[derive(Reflect), reflect(...)]`
Dev-only: `#[cfg_attr(feature = "dev", derive(Reflect), reflect(...))]`

The contents of `reflect` will depend on the flow.

## Registration (`components::register_reflected`)

Every reflected type must be registered in the Bevy app, or registry lookups by its type path fail.

Each section of code should have its own registration function, usually in its mod.rs. Plugins can register their own types on initialization. This function will be split into two sections: unconditional, and dev-only. The dev-only section will be guarded by `#[cfg(feature = "dev")]`.

Put each new type in the section matching its requirements. Registering a type also recursively registers its field types.

## Flows

### World Inspector

Used to debug entities and their components.

- Dev-only reflection of `Component` and `Default`
- This can be ignored for tag components without any fields

### Tiled Type Export

Used to make JMS and Bevy types available to the Tiled Editor. These will fit under any of the filters in `tiled_types_export.rs`.

- Dev-only reflection of `Default`

### Tiled Type Import

Types used when importing Tiled data.

- Unconditional reflection of `Default`

#### Object Class

In Tiled Object layers, a JMS component may be used as a type for objects. These have additional restrictions.

- Unconditional reflection of `Component`
- A Tiled-flow type left in the dev section works in dev and silently degrades in release: the object class warns "not a registered component" and stays a plain point. Example symptom: player does not spawn in a release build.

## Pitfalls

- A reflected type missing from `register_reflected` never resolves, even in dev.
- The Tiled export selects from the same registry (see the `jms-tiled` skill): dev-only types can only be exported from dev builds.
