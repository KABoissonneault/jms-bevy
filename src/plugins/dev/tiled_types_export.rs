//! Export of reflected game types as Tiled custom property types, for
//! importing through Tiled's Custom Types Editor
//! (https://doc.mapeditor.org/en/stable/manual/custom-properties/). This
//! data-drives the Tiled maps: a `reflect_component!` such as
//!
//! ```text
//! reflect_component! {
//!     #[derive(Component, Default)]
//!     pub struct Door {
//!         pub open: bool,
//!     }
//! }
//! ```
//!
//! (registered in `components::register_reflected`) exports as a Tiled class
//! with an `open` boolean member, so a level can set properties that
//! deserialize back onto the components.
//!
//! Run with the dev feature and the `--export-tiled-properties` flag (see
//! `cli`): the game writes the export file and exits instead of starting.
//! The flag's value is the output path, relative to the working directory
//! (or absolute), defaulting to `tiled_properties.json`. The export reflects
//! types only, so no plugin is built and no display is needed.
//!
//! Which types are exported follows `bevy_ecs_tiled`, with two filter lists:
//! [`TYPE_FILTERS`] picks the candidate types by type path, and the
//! [`USE_AS_FILTERS`] regexes decide the Tiled "use as" contexts each
//! candidate is exported with. A candidate matching no context is not
//! exported, and with every filter empty (the default) nothing is exported;
//! extend the filters to turn exports on, e.g. `(UseAs::Property,
//! &[r"^jms::"])`. Types a candidate references are exported along with it
//! as properties, which Tiled requires to resolve its members.

use std::{
    borrow::Cow,
    collections::{HashMap, HashSet, hash_map::Entry},
    fmt::{self, Display, Formatter},
    fs,
    io::{self, BufWriter, Write},
    path::{Path, PathBuf},
};

use bevy::{
    color::Color,
    ecs::reflect::{AppTypeRegistry, ReflectBundle, ReflectComponent, ReflectResource},
    prelude::*,
    reflect::{
        NamedField, ReflectRef, Type, TypeInfo, TypeRegistration, TypeRegistry, UnnamedField,
        array::ArrayInfo,
        enums::{EnumInfo, VariantInfo},
        list::ListInfo,
        map::MapInfo,
        set::SetInfo,
        std_traits::ReflectDefault,
        structs::StructInfo,
        tuple::TupleInfo,
        tuple_struct::TupleStructInfo,
    },
};
use regex::RegexSet;
use serde::Serialize;
use serde_json::{Value, json};

/// Color of the exported classes in Tiled's editor.
const DEFAULT_COLOR: &str = "#000000";

/// "Use as" of the classes that exist only as members of another exported
/// type (enum variant classes, map items): Tiled resolves member references
/// only among types usable as properties.
const USE_AS_PROPERTY: [UseAs; 1] = [UseAs::Property];

/// Type-path regexes deciding which registered types are export candidates,
/// matched against full type paths such as `jms::components::tile::Tile`.
/// The "use as" filters ([`USE_AS_FILTERS`]) then decide which candidates are
/// exported and how. To consider more types (of this crate or of Bevy),
/// extend this list.
const TYPE_FILTERS: &[&str] = &[r"^jms::"];

/// "Use as" contexts of Tiled's custom types, each with the type-path regexes
/// selecting the candidates ([`TYPE_FILTERS`]) exported for that context. A
/// type is exported with every context matching it, and matching none means
/// it is not exported at all.
const USE_AS_FILTERS: &[(UseAs, &[&str])] = &[
    (UseAs::Property, &[r"::EdgeState"]),
    (UseAs::Map, &[]),
    (UseAs::Layer, &[r"::LayerType"]),
    (UseAs::Object, &[r"::PlayerSpawn"]),
    (UseAs::Tile, &[r"::TileType"]),
    (UseAs::Tileset, &[]),
    (UseAs::WangColor, &[]),
    (UseAs::WangSet, &[]),
    (UseAs::Project, &[]),
];

/// Exports the types registered for reflection and selected by the filters
/// as Tiled custom property types to `path`, creating its parent directories
/// if needed.
///
/// The registry is built on a bare [`App`]: reflection needs no plugins, so
/// the export also runs headless. Progress is reported on stdout/stderr
/// rather than through a log plugin, which does not run here.
pub fn export_tiled_types(path: &Path) -> io::Result<()> {
    let mut app = App::new();
    // The same registration the world inspector uses.
    crate::components::register_reflected(&mut app);

    let registry = app.world().resource::<AppTypeRegistry>().read();
    let type_filter = RegexSet::new(TYPE_FILTERS).expect("TYPE_FILTERS holds invalid regexes");
    let use_as_filters = USE_AS_FILTERS
        .iter()
        .map(|(use_as, patterns)| {
            (
                *use_as,
                RegexSet::new(patterns.iter().copied())
                    .expect("USE_AS_FILTERS holds invalid regexes"),
            )
        })
        .collect::<Vec<_>>();
    let exports = TypeExports::from_registry(&registry, &type_filter, &use_as_filters).into_vec();

    if let Some(parent) = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        fs::create_dir_all(parent)?;
    }
    let mut writer = BufWriter::new(fs::File::create(path)?);
    serde_json::to_writer_pretty(&mut writer, &exports).map_err(io::Error::other)?;
    writer.flush()?;

    println!(
        "Exported {} Tiled types to {}",
        exports.len(),
        path.display()
    );
    Ok(())
}

/// The types selected for export, with the "use as" contexts each is
/// exported for.
#[derive(Default)]
struct Selection {
    contexts: HashMap<&'static str, Vec<UseAs>>,
    /// Selected paths in discovery order (candidates sorted by type path,
    /// then the types they reference).
    order: Vec<&'static str>,
}

impl Selection {
    /// Selects `type_path` (if new) and adds `use_as` to its contexts.
    /// Returns whether the type is new, so the types it references are only
    /// walked once.
    fn select(&mut self, type_path: &'static str, use_as: Vec<UseAs>) -> bool {
        match self.contexts.entry(type_path) {
            Entry::Vacant(entry) => {
                entry.insert(use_as);
                self.order.push(type_path);
                true
            }
            Entry::Occupied(mut entry) => {
                let contexts = entry.get_mut();
                for context in use_as {
                    if !contexts.contains(&context) {
                        contexts.push(context);
                    }
                }
                false
            }
        }
    }

    fn contains(&self, type_path: &str) -> bool {
        self.contexts.contains_key(type_path)
    }

    fn use_as(&self, type_path: &str) -> Vec<UseAs> {
        self.contexts.get(type_path).cloned().unwrap_or_default()
    }

    /// All selected type paths, dependencies before dependents.
    fn in_dependency_order(&self, registry: &TypeRegistry) -> Vec<&'static str> {
        let mut sorted = Vec::with_capacity(self.order.len());
        let mut done = HashSet::new();
        for path in &self.order {
            visit_dependencies(path, registry, self, &mut done, &mut sorted);
        }
        sorted
    }
}

/// Depth-first post-order: pushes `type_path` after the selected types it
/// depends on. Self-references are broken by `done`.
fn visit_dependencies(
    type_path: &'static str,
    registry: &TypeRegistry,
    selection: &Selection,
    done: &mut HashSet<&'static str>,
    sorted: &mut Vec<&'static str>,
) {
    if !done.insert(type_path) {
        return;
    }
    if let Some(registration) = registry.get_with_type_path(type_path) {
        for dependency in direct_dependencies(registration) {
            if selection.contains(dependency) {
                visit_dependencies(dependency, registry, selection, done, sorted);
            }
        }
    }
    sorted.push(type_path);
}

/// The "use as" contexts whose filters match `type_path`.
fn use_as_for(type_path: &str, filters: &[(UseAs, RegexSet)]) -> Vec<UseAs> {
    filters
        .iter()
        .filter(|(_, filter)| filter.is_match(type_path))
        .map(|(use_as, _)| *use_as)
        .collect()
}

/// The Tiled exports built from a [`TypeRegistry`].
#[derive(Default)]
struct TypeExports {
    /// Exports of each type: one class, or several entries for enums (the
    /// variant picker plus one class per variant). Keyed by type path so a
    /// type shared by several exported types is exported only once.
    exports: HashMap<&'static str, Vec<TypeExport>>,
    id: u32,
}

impl TypeExports {
    /// Exports every registered type matching
    /// `type_filter`, with the "use as" contexts selected by
    /// `use_as_filters`, and the types they reference exported along.
    fn from_registry(
        registry: &TypeRegistry,
        type_filter: &RegexSet,
        use_as_filters: &[(UseAs, RegexSet)],
    ) -> Self {
        // Selection comes first: a type's "use as" is the union of every
        // context it is exported for, which is only known once every
        // candidate has been seen, since a type may be both a candidate and
        // a member of another one.
        let mut selection = Selection::default();

        // Sorted walk, so the generated ids are stable across runs.
        let mut registrations = registry.iter().collect::<Vec<_>>();
        registrations.sort_by(|a, b| a.type_info().type_path().cmp(b.type_info().type_path()));

        for top_level in registrations {
            let type_path = top_level.type_info().type_path();
            if !type_filter.is_match(type_path) || selection.contains(type_path) {
                continue;
            }

            // A candidate matching no "use as" is not exported.
            let own = use_as_for(type_path, use_as_filters);
            if own.is_empty() {
                eprintln!("'{type_path}' matches no 'use as' filter; not exported");
                continue;
            }
            selection.select(type_path, own);

            // The types a candidate references are members of it, and Tiled
            // resolves member references only among types usable as
            // properties: they are exported as properties, plus any context
            // matching them.
            let mut queue = vec![top_level];
            while let Some(registration) = queue.pop() {
                for dependency in direct_dependencies(registration) {
                    let Some(dependency) = registry.get_with_type_path(dependency) else {
                        continue;
                    };
                    let dependency_path = dependency.type_info().type_path();
                    let mut use_as = use_as_for(dependency_path, use_as_filters);
                    if !use_as.contains(&UseAs::Property) {
                        use_as.push(UseAs::Property);
                    }
                    if selection.select(dependency_path, use_as) {
                        queue.push(dependency);
                    }
                }
            }
        }

        // Generation, dependencies before dependents. A type that cannot be
        // exported also takes out the types depending on it, which would
        // otherwise reference a missing class in Tiled.
        let mut out = Self::default();
        let mut skipped = HashSet::new();
        for type_path in selection.in_dependency_order(registry) {
            if skipped.contains(type_path) {
                continue;
            }
            let registration = registry
                .get_with_type_path(type_path)
                .expect("selected types are registered");
            if direct_dependencies(registration)
                .iter()
                .any(|dependency| skipped.contains(dependency))
            {
                eprintln!("'{type_path}' will not be exported: it depends on a skipped type");
                skipped.insert(type_path);
                continue;
            }
            let use_as = selection.use_as(type_path);
            match out.generate_export(registration, registry, use_as) {
                Ok(exports) => {
                    out.exports.insert(type_path, exports);
                }
                Err(err) => {
                    eprintln!("skipped '{type_path}': {err}");
                    skipped.insert(type_path);
                }
            }
        }
        out
    }

    /// All exports, ordered by id as they are written to the file.
    fn into_vec(self) -> Vec<TypeExport> {
        let mut out = self.exports.into_values().flatten().collect::<Vec<_>>();
        out.sort_by_key(|export| export.id);
        out
    }

    fn next_id(&mut self) -> u32 {
        self.id += 1;
        self.id
    }

    /// The exports of one type: its own class or enum entries, in an order
    /// where referenced types come first.
    fn generate_export(
        &mut self,
        registration: &TypeRegistration,
        registry: &TypeRegistry,
        use_as: Vec<UseAs>,
    ) -> ExportResult {
        let boxed_default = registration.data::<ReflectDefault>().map(|d| d.default());
        let default_value = boxed_default.as_deref().map(|v| v.as_partial_reflect());

        match registration.type_info() {
            TypeInfo::Struct(info) => self.generate_struct_export(info, default_value, use_as),
            TypeInfo::TupleStruct(info) => {
                self.generate_tuple_struct_export(info, default_value, use_as)
            }
            TypeInfo::Tuple(info) => self.generate_tuple_export(info, default_value, use_as),
            TypeInfo::List(info) => self.generate_list_export(info, registry, use_as),
            TypeInfo::Array(info) => self.generate_array_export(info, registry, use_as),
            TypeInfo::Map(info) => self.generate_map_export(info, registry, use_as),
            TypeInfo::Set(info) => self.generate_set_export(info, registry, use_as),
            TypeInfo::Enum(info) => self.generate_enum_export(info, default_value, use_as),
            TypeInfo::Opaque(_) => Ok(vec![]),
        }
    }

    fn generate_struct_export(
        &mut self,
        info: &StructInfo,
        default_value: Option<&dyn PartialReflect>,
        use_as: Vec<UseAs>,
    ) -> ExportResult {
        Ok(vec![TypeExport {
            id: self.next_id(),
            name: info.type_path().to_string(),
            type_data: TypeData::Class(Class {
                use_as,
                color: DEFAULT_COLOR.to_string(),
                draw_fill: true,
                members: info
                    .iter()
                    .map(|field| {
                        let (type_field, property_type) = named_field_type(field)?;
                        Ok(Member {
                            name: field.name().to_string(),
                            property_type,
                            type_field,
                            value: named_field_json_value(default_value, field),
                        })
                    })
                    .collect::<Result<_, _>>()?,
            }),
        }])
    }

    fn generate_tuple_struct_export(
        &mut self,
        info: &TupleStructInfo,
        default_value: Option<&dyn PartialReflect>,
        use_as: Vec<UseAs>,
    ) -> ExportResult {
        Ok(vec![TypeExport {
            id: self.next_id(),
            name: info.type_path().to_string(),
            type_data: TypeData::Class(Class {
                use_as,
                color: DEFAULT_COLOR.to_string(),
                draw_fill: true,
                members: info
                    .iter()
                    .map(|field| {
                        let (type_field, property_type) = unnamed_field_type(field)?;
                        Ok(Member {
                            name: field.index().to_string(),
                            property_type,
                            type_field,
                            value: unnamed_field_json_value(default_value, field),
                        })
                    })
                    .collect::<Result<_, _>>()?,
            }),
        }])
    }

    fn generate_tuple_export(
        &mut self,
        info: &TupleInfo,
        default_value: Option<&dyn PartialReflect>,
        use_as: Vec<UseAs>,
    ) -> ExportResult {
        Ok(vec![TypeExport {
            id: self.next_id(),
            name: info.type_path().to_string(),
            type_data: TypeData::Class(Class {
                use_as,
                color: DEFAULT_COLOR.to_string(),
                draw_fill: true,
                members: info
                    .iter()
                    .map(|field| {
                        let (type_field, property_type) = unnamed_field_type(field)?;
                        Ok(Member {
                            name: field.index().to_string(),
                            property_type,
                            type_field,
                            value: unnamed_field_json_value(default_value, field),
                        })
                    })
                    .collect::<Result<_, _>>()?,
            }),
        }])
    }

    /// A fixed-size array exports as a class with one member per cell.
    fn generate_array_export(
        &mut self,
        info: &ArrayInfo,
        registry: &TypeRegistry,
        use_as: Vec<UseAs>,
    ) -> ExportResult {
        let (type_field, property_type) = item_field_type(&info.item_ty(), registry)?;

        Ok(vec![TypeExport {
            id: self.next_id(),
            name: info.type_path().to_string(),
            type_data: TypeData::Class(Class {
                use_as,
                color: DEFAULT_COLOR.to_string(),
                draw_fill: true,
                members: (0..info.capacity())
                    .map(|index| Member {
                        name: format!("[{index}]"),
                        property_type: property_type.clone(),
                        type_field,
                        value: Value::default(),
                    })
                    .collect(),
            }),
        }])
    }

    /// A list (`Vec<T>`) exports as a class holding a list member with one
    /// item of the element type.
    fn generate_list_export(
        &mut self,
        info: &ListInfo,
        registry: &TypeRegistry,
        use_as: Vec<UseAs>,
    ) -> ExportResult {
        let (type_field, property_type) = item_field_type(&info.item_ty(), registry)?;

        Ok(vec![TypeExport {
            id: self.next_id(),
            name: info.type_path().to_string(),
            type_data: TypeData::Class(Class {
                use_as,
                color: DEFAULT_COLOR.to_string(),
                draw_fill: true,
                members: vec![Member {
                    name: "list".to_string(),
                    property_type: None,
                    type_field: FieldType::List,
                    value: json!([ListItem {
                        property_type,
                        type_field,
                        value: item_default_json(&info.item_ty(), registry),
                    }]),
                }],
            }),
        }])
    }

    /// A map exports as a class holding a list of `{key, value}` items, with
    /// the item class exported alongside.
    fn generate_map_export(
        &mut self,
        info: &MapInfo,
        registry: &TypeRegistry,
        use_as: Vec<UseAs>,
    ) -> ExportResult {
        let (key_type_field, key_property_type) = item_field_type(&info.key_ty(), registry)?;
        let (value_type_field, value_property_type) = item_field_type(&info.value_ty(), registry)?;
        let item_name = format!("{}:::MapItem", info.type_path());

        let map_item = TypeExport {
            id: self.next_id(),
            name: item_name.clone(),
            type_data: TypeData::Class(Class {
                use_as: USE_AS_PROPERTY.to_vec(),
                color: DEFAULT_COLOR.to_string(),
                draw_fill: true,
                members: vec![
                    Member {
                        name: "key".to_string(),
                        property_type: key_property_type,
                        type_field: key_type_field,
                        value: item_default_json(&info.key_ty(), registry),
                    },
                    Member {
                        name: "value".to_string(),
                        property_type: value_property_type,
                        type_field: value_type_field,
                        value: item_default_json(&info.value_ty(), registry),
                    },
                ],
            }),
        };

        Ok(vec![
            TypeExport {
                id: self.next_id(),
                name: info.type_path().to_string(),
                type_data: TypeData::Class(Class {
                    use_as,
                    color: DEFAULT_COLOR.to_string(),
                    draw_fill: true,
                    members: vec![Member {
                        name: "map".to_string(),
                        property_type: None,
                        type_field: FieldType::List,
                        value: json!([ListItem {
                            property_type: Some(item_name),
                            type_field: FieldType::Class,
                            value: Value::default(),
                        }]),
                    }],
                }),
            },
            map_item,
        ])
    }

    fn generate_set_export(
        &mut self,
        info: &SetInfo,
        registry: &TypeRegistry,
        use_as: Vec<UseAs>,
    ) -> ExportResult {
        let (type_field, property_type) = item_field_type(&info.value_ty(), registry)?;

        Ok(vec![TypeExport {
            id: self.next_id(),
            name: info.type_path().to_string(),
            type_data: TypeData::Class(Class {
                use_as,
                color: DEFAULT_COLOR.to_string(),
                draw_fill: true,
                members: vec![Member {
                    name: "set".to_string(),
                    property_type: None,
                    type_field: FieldType::List,
                    value: json!([ListItem {
                        property_type,
                        type_field,
                        value: item_default_json(&info.value_ty(), registry),
                    }]),
                }],
            }),
        }])
    }

    /// An enum exports as three kinds of entries: a Tiled enum holding the
    /// Rust variant names, one class per variant with fields, and a root
    /// class with a `:variant` member picking the variant plus one class
    /// member per variant.
    fn generate_enum_export(
        &mut self,
        info: &EnumInfo,
        default_value: Option<&dyn PartialReflect>,
        use_as: Vec<UseAs>,
    ) -> ExportResult {
        // An extra ':' keeps the name clear of a variant named "Variant" and
        // sorts the member first in Tiled's editor.
        let variants_name = format!("{}:::Variant", info.type_path());
        let default_variant = default_value.and_then(|value| match value.reflect_ref() {
            ReflectRef::Enum(value) => Some(value.variant_name().to_string()),
            _ => None,
        });

        let mut out = vec![TypeExport {
            id: self.next_id(),
            name: variants_name.clone(),
            type_data: TypeData::Enum(Enum {
                storage_type: StorageType::String,
                values_as_flags: false,
                values: info
                    .iter()
                    .map(|variant| variant.name().to_string())
                    .collect(),
            }),
        }];

        let mut members = vec![Member {
            name: ":variant".to_string(),
            property_type: Some(variants_name),
            type_field: FieldType::String,
            value: info
                .iter()
                .find(|variant| {
                    default_variant
                        .as_deref()
                        .is_none_or(|default| default == variant.name())
                })
                .map(|variant| Value::String(variant.name().to_string()))
                .unwrap_or_default(),
        }];

        for variant in info.iter() {
            let variant_members = match variant {
                VariantInfo::Struct(variant) => variant
                    .iter()
                    .map(|field| {
                        let (type_field, property_type) = named_field_type(field)?;
                        Ok(Member {
                            name: field.name().to_string(),
                            property_type,
                            type_field,
                            value: Value::default(),
                        })
                    })
                    .collect::<Result<Vec<_>, _>>()?,
                VariantInfo::Tuple(variant) => variant
                    .iter()
                    .map(|field| {
                        let (type_field, property_type) = unnamed_field_type(field)?;
                        Ok(Member {
                            name: field.index().to_string(),
                            property_type,
                            type_field,
                            value: Value::default(),
                        })
                    })
                    .collect::<Result<Vec<_>, _>>()?,
                VariantInfo::Unit(_) => continue,
            };

            let variant_class_name = format!("{}::{}", info.type_path(), variant.name());
            out.push(TypeExport {
                id: self.next_id(),
                name: variant_class_name.clone(),
                type_data: TypeData::Class(Class {
                    use_as: USE_AS_PROPERTY.to_vec(),
                    color: DEFAULT_COLOR.to_string(),
                    draw_fill: true,
                    members: variant_members,
                }),
            });
            members.push(Member {
                name: variant.name().to_string(),
                property_type: Some(variant_class_name),
                type_field: FieldType::Class,
                value: Value::default(),
            });
        }

        out.push(TypeExport {
            id: self.next_id(),
            name: info.type_path().to_string(),
            type_data: TypeData::Class(Class {
                use_as,
                color: DEFAULT_COLOR.to_string(),
                draw_fill: true,
                members,
            }),
        });
        Ok(out)
    }
}

/// The types a registration directly refers to through its fields or items.
fn direct_dependencies(registration: &TypeRegistration) -> Vec<&'static str> {
    match registration.type_info() {
        TypeInfo::Struct(info) => field_type_paths(info.iter().map(NamedField::type_info)),
        TypeInfo::TupleStruct(info) => field_type_paths(info.iter().map(UnnamedField::type_info)),
        TypeInfo::Tuple(info) => field_type_paths(info.iter().map(UnnamedField::type_info)),
        TypeInfo::List(info) => vec![info.item_ty().path()],
        TypeInfo::Array(info) => vec![info.item_ty().path()],
        TypeInfo::Map(info) => vec![info.key_ty().path(), info.value_ty().path()],
        TypeInfo::Set(info) => vec![info.value_ty().path()],
        TypeInfo::Enum(info) => info
            .iter()
            .flat_map(|variant| match variant {
                VariantInfo::Struct(variant) => {
                    field_type_paths(variant.iter().map(NamedField::type_info))
                }
                VariantInfo::Tuple(variant) => {
                    field_type_paths(variant.iter().map(UnnamedField::type_info))
                }
                VariantInfo::Unit(_) => Vec::new(),
            })
            .collect(),
        TypeInfo::Opaque(_) => Vec::new(),
    }
}

/// Type paths of the field type infos (untyped fields are skipped).
fn field_type_paths<'a, I>(infos: I) -> Vec<&'static str>
where
    I: IntoIterator<Item = Option<&'a TypeInfo>>,
{
    infos
        .into_iter()
        .flatten()
        .map(|info| info.type_path())
        .collect()
}

/// Tiled member type of a named field.
fn named_field_type(field: &NamedField) -> Result<(FieldType, Option<String>), UnsupportedType> {
    type_field(
        field
            .type_info()
            .ok_or(UnsupportedType(String::from("<unknown>")))?,
    )
}

/// Tiled member type of an unnamed field.
fn unnamed_field_type(
    field: &UnnamedField,
) -> Result<(FieldType, Option<String>), UnsupportedType> {
    type_field(
        field
            .type_info()
            .ok_or(UnsupportedType(String::from("<unknown>")))?,
    )
}

/// Tiled member type of a reflected type: primitives map to their Tiled
/// counterparts, everything else exports as a `class` member referencing the
/// type's own export.
fn type_field(info: &TypeInfo) -> Result<(FieldType, Option<String>), UnsupportedType> {
    field_type_by_path(info.type_path(), matches!(info, TypeInfo::Opaque(_)))
}

/// Tiled member type of a list, array, map, or set item, which need not be
/// registered (bare primitives are not); an unregistered non-primitive item
/// cannot be exported.
fn item_field_type(
    ty: &Type,
    registry: &TypeRegistry,
) -> Result<(FieldType, Option<String>), UnsupportedType> {
    match registry
        .get(ty.id())
        .map(|registration| registration.type_info())
    {
        Some(info) => type_field(info),
        None => field_type_by_path(ty.path(), true),
    }
}

fn field_type_by_path(
    path: &str,
    is_opaque: bool,
) -> Result<(FieldType, Option<String>), UnsupportedType> {
    Ok(match path {
        "bool" => (FieldType::Bool, None),
        "f32" | "f64" => (FieldType::Float, None),
        "i8" | "i16" | "i32" | "i64" | "i128" | "isize" | "u8" | "u16" | "u32" | "u64" | "u128"
        | "usize" => (FieldType::Int, None),

        "bevy_ecs::entity::Entity"
        | "core::option::Option<bevy_ecs::entity::Entity>"
        | "std::option::Option<bevy_ecs::entity::Entity>" => (FieldType::Object, None),
        "bevy_ecs::name::Name" | "alloc::borrow::Cow<str>" | "alloc::string::String" | "char" => {
            (FieldType::String, None)
        }

        "bevy_color::color::Color" => (FieldType::Color, None),
        "std::path::PathBuf" => (FieldType::File, None),
        path if path.starts_with("bevy_asset::handle::Handle") => (FieldType::File, None),
        _ if is_opaque => return Err(UnsupportedType(path.to_string())),
        path => (FieldType::Class, Some(path.to_string())),
    })
}

/// Default value of an item type as JSON, if it implements `Default`.
fn item_default_json(ty: &Type, registry: &TypeRegistry) -> Value {
    registry
        .get(ty.id())
        .and_then(|registration| registration.data::<ReflectDefault>())
        .map(|default| value_to_json(default.default().as_partial_reflect()))
        .unwrap_or_default()
}

/// JSON value of a reflected value, used for the default a member starts
/// with. Class, list, map, and set members default to their exported empty
/// shape, and an enum to its class shape: the `:variant` member plus the
/// active variant's payload.
fn value_to_json(value: &dyn PartialReflect) -> Value {
    let Some(type_info) = value.get_represented_type_info() else {
        return Value::default();
    };

    match (type_info.type_path(), value.reflect_ref()) {
        ("bool", ReflectRef::Opaque(v)) => json!(*v.try_downcast_ref::<bool>().unwrap()),
        ("f32", ReflectRef::Opaque(v)) => json!(*v.try_downcast_ref::<f32>().unwrap()),
        ("f64", ReflectRef::Opaque(v)) => json!(*v.try_downcast_ref::<f64>().unwrap()),
        ("i8", ReflectRef::Opaque(v)) => json!(*v.try_downcast_ref::<i8>().unwrap()),
        ("i16", ReflectRef::Opaque(v)) => json!(*v.try_downcast_ref::<i16>().unwrap()),
        ("i32", ReflectRef::Opaque(v)) => json!(*v.try_downcast_ref::<i32>().unwrap()),
        ("i64", ReflectRef::Opaque(v)) => json!(*v.try_downcast_ref::<i64>().unwrap()),
        ("i128", ReflectRef::Opaque(v)) => json!(*v.try_downcast_ref::<i128>().unwrap()),
        ("isize", ReflectRef::Opaque(v)) => json!(*v.try_downcast_ref::<isize>().unwrap()),
        ("u8", ReflectRef::Opaque(v)) => json!(*v.try_downcast_ref::<u8>().unwrap()),
        ("u16", ReflectRef::Opaque(v)) => json!(*v.try_downcast_ref::<u16>().unwrap()),
        ("u32", ReflectRef::Opaque(v)) => json!(*v.try_downcast_ref::<u32>().unwrap()),
        ("u64", ReflectRef::Opaque(v)) => json!(*v.try_downcast_ref::<u64>().unwrap()),
        ("u128", ReflectRef::Opaque(v)) => json!(*v.try_downcast_ref::<u128>().unwrap()),
        ("usize", ReflectRef::Opaque(v)) => json!(*v.try_downcast_ref::<usize>().unwrap()),
        ("alloc::string::String", ReflectRef::Opaque(v)) => {
            json!(*v.try_downcast_ref::<String>().unwrap())
        }
        ("alloc::borrow::Cow<str>", ReflectRef::Opaque(v)) => {
            json!(*v.try_downcast_ref::<Cow<str>>().unwrap())
        }
        ("char", ReflectRef::Opaque(v)) => json!(*v.try_downcast_ref::<char>().unwrap()),
        // `Name` holds a hashed string with no meaningful default.
        (
            "bevy_platform::hash::Hashed<alloc::borrow::Cow<str>, bevy_platform::hash::FixedHasher>",
            ReflectRef::Opaque(_),
        ) => json!(""),
        ("bevy_color::color::Color", _) => json!(format!(
            "#{:08x}",
            value
                .try_downcast_ref::<Color>()
                .unwrap()
                .to_linear()
                .as_u32()
        )),
        ("std::path::PathBuf", ReflectRef::Opaque(v)) => json!(
            v.try_downcast_ref::<PathBuf>()
                .unwrap()
                .display()
                .to_string()
        ),
        // Asset handles have no meaningful default file.
        (path, _) if path.starts_with("bevy_asset::handle::Handle") => json!(""),
        // An enum exports as a class: the active variant lands in the
        // ':variant' member, and a fieldful variant's payload in the member
        // named after the variant.
        (_, ReflectRef::Enum(value)) => {
            let mut object = json!({ ":variant": value.variant_name() });
            if value.field_len() > 0 {
                object[value.variant_name()] = (0..value.field_len())
                    .map(|index| {
                        let name = value.name_at(index).map_or(index.to_string(), String::from);
                        let field = value.field_at(index).map(value_to_json).unwrap_or_default();
                        (name, field)
                    })
                    .collect::<Value>();
            }
            object
        }
        (_, ReflectRef::Struct(value)) => type_info
            .as_struct()
            .unwrap()
            .iter()
            .map(|field| (field.name(), named_field_json_value(Some(value), field)))
            .collect(),
        (_, ReflectRef::TupleStruct(value)) => type_info
            .as_tuple_struct()
            .unwrap()
            .iter()
            .map(|field| {
                (
                    field.index().to_string(),
                    unnamed_field_json_value(Some(value), field),
                )
            })
            .collect(),
        (_, ReflectRef::Tuple(value)) => type_info
            .as_tuple()
            .unwrap()
            .iter()
            .map(|field| {
                (
                    field.index().to_string(),
                    unnamed_field_json_value(Some(value), field),
                )
            })
            .collect(),
        (_, ReflectRef::List(_))
        | (_, ReflectRef::Array(_))
        | (_, ReflectRef::Map(_))
        | (_, ReflectRef::Set(_)) => Value::default(),
        (path, _) => {
            eprintln!("cannot turn the default value of '{path}' into JSON; using null");
            Value::default()
        }
    }
}

fn named_field_json_value(parent_value: Option<&dyn PartialReflect>, field: &NamedField) -> Value {
    match parent_value.map(|value| value.reflect_ref()) {
        Some(ReflectRef::Struct(value)) => value
            .field(field.name())
            .map(value_to_json)
            .unwrap_or_default(),
        _ => Value::default(),
    }
}

fn unnamed_field_json_value(
    parent_value: Option<&dyn PartialReflect>,
    field: &UnnamedField,
) -> Value {
    match parent_value.map(|value| value.reflect_ref()) {
        Some(ReflectRef::TupleStruct(value)) => value
            .field(field.index())
            .map(value_to_json)
            .unwrap_or_default(),
        Some(ReflectRef::Tuple(value)) => value
            .field(field.index())
            .map(value_to_json)
            .unwrap_or_default(),
        _ => Value::default(),
    }
}

/// A reflected type with no Tiled representation, which keeps every type
/// using it from being exported.
#[derive(Debug)]
struct UnsupportedType(String);

impl Display for UnsupportedType {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        write!(formatter, "field type '{}' is not supported", self.0)
    }
}

type ExportResult = Result<Vec<TypeExport>, UnsupportedType>;

/// One entry of the export file: a Tiled class or enum type. The format
/// matches Tiled's Custom Types Editor
/// (https://doc.mapeditor.org/en/stable/manual/custom-properties/).
#[derive(Serialize)]
struct TypeExport {
    id: u32,
    name: String,
    #[serde(flatten)]
    type_data: TypeData,
}

#[derive(Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
enum TypeData {
    Enum(Enum),
    Class(Class),
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Class {
    use_as: Vec<UseAs>,
    color: String,
    draw_fill: bool,
    members: Vec<Member>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Enum {
    storage_type: StorageType,
    values: Vec<String>,
    values_as_flags: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Member {
    name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    property_type: Option<String>,
    #[serde(rename = "type")]
    type_field: FieldType,
    value: Value,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ListItem {
    #[serde(skip_serializing_if = "Option::is_none")]
    property_type: Option<String>,
    #[serde(rename = "type")]
    type_field: FieldType,
    value: Value,
}

#[derive(Serialize)]
#[serde(rename_all = "lowercase")]
enum StorageType {
    /// Tiled enums can also store `int`; the exporter only emits strings.
    String,
}

#[derive(Serialize, Clone, Copy)]
#[serde(rename_all = "lowercase")]
enum FieldType {
    Bool,
    Color,
    Float,
    File,
    Int,
    Object,
    String,
    List,
    Class,
}

#[derive(Serialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum UseAs {
    Property,
    Map,
    Layer,
    Object,
    Tile,
    Tileset,
    WangColor,
    WangSet,
    Project,
}
