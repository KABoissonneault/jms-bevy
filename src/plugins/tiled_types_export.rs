//! Export of reflected game types as Tiled custom property types, for
//! importing through Tiled's Custom Types Editor
//! (https://doc.mapeditor.org/en/stable/manual/custom-properties/). This
//! data-drives the Tiled maps: a `dev_reflect_component!` such as
//!
//! ```text
//! dev_reflect_component! {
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
//! Nothing is hardcoded per type, following `bevy_ecs_tiled`: every type
//! registered for reflection (see `components::register_reflected`) whose type
//! path matches a [`TYPE_FILTERS`] regex is exported, together with every
//! non-primitive type its fields need (nested structs, enums, lists, arrays,
//! maps, sets, and tuples). Extending the feature only means extending the
//! filters.

use std::{
    borrow::Cow,
    collections::{HashMap, HashSet},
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

/// Type-path regexes deciding which registered types are exported, matched
/// against full type paths such as `jms::components::tile::Tile`. To export
/// more types (of this crate or of Bevy), extend this list.
const TYPE_FILTERS: &[&str] = &[r"^jms::"];

/// Classes exported from this module are usable as custom properties only.
const USE_AS_PROPERTY: [UseAs; 1] = [UseAs::Property];

/// Exports the types registered for reflection and matching [`TYPE_FILTERS`]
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
    let filter = RegexSet::new(TYPE_FILTERS).expect("TYPE_FILTERS holds invalid regexes");
    let exports = TypeExports::from_registry(&registry, &filter).into_vec();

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
    /// Exports every registered component, resource, or bundle whose type
    /// path matches `filter`, with the types they need exported before them.
    fn from_registry(registry: &TypeRegistry, filter: &RegexSet) -> Self {
        let mut out = Self::default();

        // Sorted walk, so the generated ids are stable across runs.
        let mut registrations = registry.iter().collect::<Vec<_>>();
        registrations.sort_by(|a, b| a.type_info().type_path().cmp(b.type_info().type_path()));

        for top_level in registrations {
            // Only property targets: the types Tiled properties deserialize
            // onto.
            if top_level.data::<ReflectComponent>().is_none()
                && top_level.data::<ReflectResource>().is_none()
                && top_level.data::<ReflectBundle>().is_none()
            {
                continue;
            }
            let type_path = top_level.type_info().type_path();
            if !filter.is_match(type_path) || out.exports.contains_key(type_path) {
                continue;
            }

            // Export the type together with its transitive dependencies, leaf
            // types first. If any of them cannot be exported, none is.
            let mut to_export: Vec<&TypeRegistration> = dependencies(top_level, registry)
                .into_iter()
                .filter(|dependency| !out.exports.contains_key(*dependency))
                .filter_map(|dependency| registry.get_with_type_path(dependency))
                .collect();
            to_export.push(top_level);

            let mut failed = false;
            for registration in &to_export {
                let path = registration.type_info().type_path();
                match out.generate_export(registration, registry) {
                    Ok(exports) => {
                        out.exports.insert(path, exports);
                    }
                    Err(err) => {
                        eprintln!("skipped '{path}': {err}");
                        failed = true;
                        break;
                    }
                }
            }
            if failed {
                eprintln!("'{type_path}' will not be exported");
                for registration in &to_export {
                    out.exports.remove(registration.type_info().type_path());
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
    ) -> ExportResult {
        let boxed_default = registration.data::<ReflectDefault>().map(|d| d.default());
        let default_value = boxed_default.as_deref().map(|v| v.as_partial_reflect());

        match registration.type_info() {
            TypeInfo::Struct(info) => self.generate_struct_export(info, default_value),
            TypeInfo::TupleStruct(info) => self.generate_tuple_struct_export(info, default_value),
            TypeInfo::Tuple(info) => self.generate_tuple_export(info, default_value),
            TypeInfo::List(info) => self.generate_list_export(info, registry),
            TypeInfo::Array(info) => self.generate_array_export(info, registry),
            TypeInfo::Map(info) => self.generate_map_export(info, registry),
            TypeInfo::Set(info) => self.generate_set_export(info, registry),
            TypeInfo::Enum(info) => self.generate_enum_export(info, default_value),
            TypeInfo::Opaque(_) => Ok(vec![]),
        }
    }

    fn generate_struct_export(
        &mut self,
        info: &StructInfo,
        default_value: Option<&dyn PartialReflect>,
    ) -> ExportResult {
        Ok(vec![TypeExport {
            id: self.next_id(),
            name: info.type_path().to_string(),
            type_data: TypeData::Class(Class {
                use_as: USE_AS_PROPERTY.to_vec(),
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
    ) -> ExportResult {
        Ok(vec![TypeExport {
            id: self.next_id(),
            name: info.type_path().to_string(),
            type_data: TypeData::Class(Class {
                use_as: USE_AS_PROPERTY.to_vec(),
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
    ) -> ExportResult {
        Ok(vec![TypeExport {
            id: self.next_id(),
            name: info.type_path().to_string(),
            type_data: TypeData::Class(Class {
                use_as: USE_AS_PROPERTY.to_vec(),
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
    fn generate_array_export(&mut self, info: &ArrayInfo, registry: &TypeRegistry) -> ExportResult {
        let (type_field, property_type) = item_field_type(&info.item_ty(), registry)?;

        Ok(vec![TypeExport {
            id: self.next_id(),
            name: info.type_path().to_string(),
            type_data: TypeData::Class(Class {
                use_as: USE_AS_PROPERTY.to_vec(),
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
    fn generate_list_export(&mut self, info: &ListInfo, registry: &TypeRegistry) -> ExportResult {
        let (type_field, property_type) = item_field_type(&info.item_ty(), registry)?;

        Ok(vec![TypeExport {
            id: self.next_id(),
            name: info.type_path().to_string(),
            type_data: TypeData::Class(Class {
                use_as: USE_AS_PROPERTY.to_vec(),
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
    fn generate_map_export(&mut self, info: &MapInfo, registry: &TypeRegistry) -> ExportResult {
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
                    use_as: USE_AS_PROPERTY.to_vec(),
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

    fn generate_set_export(&mut self, info: &SetInfo, registry: &TypeRegistry) -> ExportResult {
        let (type_field, property_type) = item_field_type(&info.value_ty(), registry)?;

        Ok(vec![TypeExport {
            id: self.next_id(),
            name: info.type_path().to_string(),
            type_data: TypeData::Class(Class {
                use_as: USE_AS_PROPERTY.to_vec(),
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
                use_as: USE_AS_PROPERTY.to_vec(),
                color: DEFAULT_COLOR.to_string(),
                draw_fill: true,
                members,
            }),
        });
        Ok(out)
    }
}

/// All transitive dependencies of `registration`, leaf types first, without
/// duplicates and without `registration` itself (so self-references cannot
/// cycle).
fn dependencies(registration: &TypeRegistration, registry: &TypeRegistry) -> Vec<&'static str> {
    let mut visited = HashSet::from([registration.type_info().type_path()]);
    let mut out = Vec::new();
    collect_dependencies(registration, registry, &mut visited, &mut out);
    out
}

fn collect_dependencies(
    registration: &TypeRegistration,
    registry: &TypeRegistry,
    visited: &mut HashSet<&'static str>,
    out: &mut Vec<&'static str>,
) {
    for dependency in direct_dependencies(registration) {
        if !visited.insert(dependency) {
            continue;
        }
        if let Some(registration) = registry.get_with_type_path(dependency) {
            collect_dependencies(registration, registry, visited, out);
        }
        // Post-order: after the dependency's own dependencies.
        out.push(dependency);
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
/// shape.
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
        ("bevy_color::color::Color", _) => {
            json!(format!(
                "#{:08x}",
                value
                    .try_downcast_ref::<Color>()
                    .unwrap()
                    .to_linear()
                    .as_u32()
            ))
        }
        ("std::path::PathBuf", ReflectRef::Opaque(v)) => {
            json!(
                v.try_downcast_ref::<PathBuf>()
                    .unwrap()
                    .display()
                    .to_string()
            )
        }
        // Asset handles have no meaningful default file.
        (path, _) if path.starts_with("bevy_asset::handle::Handle") => json!(""),
        // An enum's variant is held by the ':variant' member instead.
        (_, ReflectRef::Enum(_)) => Value::default(),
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

#[derive(Serialize, Clone, Copy)]
#[serde(rename_all = "lowercase")]
enum UseAs {
    /// The only use the exporter emits. Tiled also accepts map, layer,
    /// object, tile, tileset, wangcolor, wangset, and project.
    Property,
}
