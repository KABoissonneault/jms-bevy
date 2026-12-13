---
name: jms-type
description: Reference for designing JMS components, resources, bundles, or other types. When to use unconditional vs dev-only reflection, and where registration goes. Use when adding or changing game-relevant types.
---

# Reflection and Registration

Reflection is compiled per type, so it is opt-in per type: reflected types cost compile time everywhere they are enabled, and every reflected type must also be registered with the type registry before anything can resolve it. JMS splits reflection requirements into two groups:

1. **Unconditional reflection** — for types that gameplay resolves through reflection in every build.
2. **Conditional reflection** — for types where the only flows that depend on a feature. For example, the world inspector (`plugins/dev/debug.rs`, F1) can show and edit fields. Release and web builds get neither the derive nor the registration, keeping them lean.

Rule of thumb: **does any non-dev code path resolve this type by name through
the registry?** If yes → unconditional; if it is only there for the inspector
→ dev-only. When in doubt, start dev-only; promoting later is a one-line
change.

## Attributes

Unconditional: `#[derive(Reflect), reflect(...)]`
Conditional: `#[cfg_attr(feature = "<feature>", derive(Reflect), reflect(...))]` or `#[cfg_attr(any(feature = "<feature>", feature = "<...>"), derive(Reflect), reflect(...))]`

The contents of `reflect` will depend on the flow.

## Registration

Every reflected type must be registered in the Bevy app, or registry lookups by its type path fail.

Each section of code should have its own registration function, usually in its mod.rs. Plugins can register their own types on initialization. This function will be split into two sections: unconditional, and dev-only. The dev-only section will be guarded by `#[cfg(feature = "dev")]`.

Put each new type in the section matching its requirements. Registering a type also recursively registers its field types.

## Unconditional flows

### Tiled Type Import

Types used when importing Tiled data. A comment should be left on the structure when this is depended on.

- Reflection of `Default`

#### Object Class

In Tiled Object layers, a JMS component may be used as a type for objects. These have additional restrictions.

- Reflection of `Component`
- A Tiled-flow type left in the dev section works in dev and silently degrades in release: the object class warns "not a registered component" and stays a plain point. Example symptom: player does not spawn in a release build.

## Conditional Features

### World Inspector

Feature: `inspector`.

Used to debug entities and their components.

- Reflection of `Component` and `Default`

### Tiled Type Export

Feature: `tiled_export`

Used to make JMS and Bevy types available to the Tiled Editor. These will fit under any of the filters in `tiled_types_export.rs`.

- Reflection of `Default`

## Pitfalls

- A reflected type missing from `register_reflected` never resolves, even in dev.
- The Tiled export selects from the same registry (see the `jms-tiled` skill): dev-only types can only be exported from dev builds.
