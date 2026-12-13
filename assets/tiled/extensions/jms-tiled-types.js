// Tiled extension: one-command sync of the game's exported Tiled custom
// property types into the open project (Tiled 1.12+).
//
// Replaces the manual Custom Types Editor import:
//
//     syncJmsTypes()                       (scripting console)
//     tiled.trigger('jms.SyncTiledTypes')  (also in the Edit menu,
//                                           above Preferences)
//
// The sync first runs `cargo run -- --export-tiled-properties <path>` from
// the repo root, so the export is always fresh; Tiled is busy while cargo
// runs (instant when the build is up to date). Then it reconciles the
// project's game types with the export:
//
// - unchanged types are left completely alone, keeping their id; when
//   nothing changed at all, the project file is not rewritten;
// - changed types are updated in place, also keeping their id (stable ids
//   keep the type references stored inside member values valid);
// - a type is only recreated when its kind changed (class <-> enum), and
//   removed when it vanished from the export (renamed or dropped in Rust);
// - hand-made types (no "::" in the name) are left untouched.
//
// An export containing no types aborts the sync instead of wiping the
// project. Members are rebuilt through the scripting API with their types
// intact: class and enum values are wrapped through `tiled.propertyValue`,
// while built-ins are plain values or gadgets (tiled.color / tiled.filePath /
// tiled.objectRef), because propertyValue resolves only custom types. List
// members — including sets and the `:::MapItem` items a map exports as — are
// recreated as typed items, and nested class members recurse into their
// exported defaults.
// Reconstruction bottoms out at a depth guard; deeper nesting keeps the
// type's current default with a warning.
//
// First use: with the project open, Tiled prompts once to enable project
// extensions (this folder). Editing this file re-loads it automatically.

const CARGO_PROGRAM = 'cargo';
// Relative to the repo root (the Tiled project lives at
// <root>/assets/tiled/jms.tiled-project).
const EXPORT_PATH = 'target/tiled_properties.json';

// "use as" context -> ClassPropertyType.ClassUsageFlag bit
// (src/tiled/scriptpropertytype.h in Tiled).
const USE_AS_FLAGS = {
    property: 0x001,
    layer: 0x002,
    object: 0x004,
    map: 0x008,
    tileset: 0x010,
    tile: 0x020,
    wangset: 0x040,
    wangcolor: 0x080,
    project: 0x100,
};

// Tiled enum storage types (ScriptEnumPropertyType.StorageType).
const ENUM_STORAGE = { string: 0, int: 1 };

// Primitive property type names exactly as the export spells them (see
// `field_type_by_path` in tiled_types_export.rs); any other type name
// references another exported type. Bare primitives are not registered with
// the game's type registry, so their exported list-item defaults come
// through as JSON `null` and are normalized below.
//
// Built-in typed values cannot go through tiled.propertyValue: it resolves
// only custom property types (Tiled's PropertyTypes::findPropertyValueType),
// so any built-in name throws "Unknown type". A built-in member is instead a
// plain value whose QVariant metatype carries its type — numbers become
// Tiled "float" members — while color, file, and object values must come
// from the tiled.color / tiled.filePath / tiled.objectRef gadgets to keep
// that metatype instead of degrading to string.
const BASIC_VALUES = {
    bool: (raw) => raw,
    color: (raw) => tiled.color(String(raw)),
    file: (raw) => tiled.filePath(String(raw)),
    float: (raw) => raw,
    int: (raw) => raw,
    object: (raw) => tiled.objectRef(raw),
    string: (raw) => raw,
};

const BASIC_DEFAULTS = {
    bool: false,
    color: '#ff000000',
    file: '',
    float: 0,
    int: 0,
    object: 0,
    string: '',
};

// Beyond this many nested class references, stop recursing and keep the
// type's current default instead (exported defaults terminate long before
// this; the guard only bounds pathological cycles).
const MAX_DEPTH = 6;

// The export, keyed by name; set at the start of each sync.
let exportedByName = null;

function isPlainObject(value) {
    return value !== null && typeof value === 'object' && !Array.isArray(value);
}

function requireSupportedTiled() {
    if (typeof tiled.propertyValue !== 'function')
        throw new Error('JMS type sync needs the custom property type scripting API (Tiled 1.12 or newer).');
}

function projectRoot() {
    // <root>/assets/tiled/jms.tiled-project -> <root>
    // fileName is a Q_PROPERTY read, not a call.
    const projectFile = tiled.project.fileName;
    if (!projectFile)
        throw new Error('Open the JMS Tiled project before syncing types.');
    const parentOf = (path) => path.substring(0, path.lastIndexOf('/'));
    return parentOf(parentOf(parentOf(projectFile)));
}

function runExport(root, exportPath) {
    const process = new Process();
    process.workingDirectory = root;
    const exitCode = process.exec(CARGO_PROGRAM,
                                  ['run', '--quiet', '--', '--export-tiled-properties', exportPath]);
    const output = process.readStdOut().trim();
    if (output)
        tiled.log(output);
    // Without this check, a failed cargo run (compile error, rustup missing)
    // would silently fall back to syncing the previous run's export file.
    if (exitCode !== 0) {
        const errors = process.readStdErr().trim();
        throw new Error('Export failed with exit code ' + exitCode + '.'
                        + (errors ? '\n' + errors : ''));
    }
}

function readExport(exportPath) {
    if (!File.exists(exportPath))
        throw new Error('Export file not found: ' + exportPath);
    const file = new TextFile(exportPath);
    const text = file.readAll();
    file.close();

    const exported = JSON.parse(text);
    if (!Array.isArray(exported))
        throw new Error('Unexpected export contents (expected an array of types).');
    if (exported.length === 0)
        throw new Error('Export contains no types; refusing to replace the project types. Check TYPE_FILTERS/USE_AS_FILTERS in tiled_types_export.rs.');
    return exported;
}

function projectType(name) {
    const type = tiled.project.findTypeByName(name);
    if (!type)
        throw new Error('"' + name + '" was not found in the project.');
    return type;
}

// Structural equality for wrapped property values ({typeName, value} —
// typeId is ignored on purpose), lists, and default-value maps. Symmetric
// by construction: both sides are products of Tiled's own value wrapping.
function valuesEqual(a, b) {
    if (a === b)
        return true;
    if (Array.isArray(a) || Array.isArray(b)) {
        return Array.isArray(a) && Array.isArray(b)
            && a.length === b.length
            && a.every((item, index) => valuesEqual(item, b[index]));
    }
    if (isPlainObject(a) && isPlainObject(b)) {
        if (a.typeName !== undefined || b.typeName !== undefined)
            return a.typeName === b.typeName && valuesEqual(a.value, b.value);
        const aKeys = Object.keys(a);
        const bKeys = Object.keys(b);
        return aKeys.length === bKeys.length
            && aKeys.every((key) => valuesEqual(a[key], b[key]));
    }
    return false;
}

// QColor value wrappers expose r/g/b/a components (0.0-1.0). If a future
// Tiled wraps them differently, treat the color as changed: that costs a
// redundant write, never a wrong result.
function colorMatches(existing, hex) {
    if (!existing || typeof existing !== 'object' || existing.r === undefined)
        return false;
    const desired = tiled.color(hex);
    return ['r', 'g', 'b', 'a'].every((channel) =>
        Math.abs(existing[channel] - desired[channel]) < 0.004);
}

// A wrapped value for one member or list item. `typeName` is either a
// primitive property type or a type path from the export; `raw` is the
// exported default (which may be `null`).
function typedValue(typeName, raw, depth) {
    const basic = BASIC_VALUES[typeName];
    if (basic) {
        if (raw === null || raw === undefined)
            raw = BASIC_DEFAULTS[typeName];
        return basic(raw);
    }

    const entry = exportedByName.get(typeName);
    if (!entry)
        throw new Error('"' + typeName + '" is not in the export.');

    if (entry.type === 'enum') {
        // Enum members save the variant name (string storage) or index.
        if (raw === null || raw === undefined)
            return projectType(typeName).defaultValue;
        return tiled.propertyValue(typeName, raw);
    }

    if (depth > MAX_DEPTH) {
        tiled.warn('"' + typeName + '" nested deeper than ' + MAX_DEPTH + ' classes; keeping its current default.');
        return projectType(typeName).defaultValue;
    }
    if (!isPlainObject(raw) && raw !== null && raw !== undefined)
        throw new Error('Unexpected default for class "' + typeName + '".');

    // Recreate the class default from the export, wrapping each member so
    // nested classes and enums keep their types.
    const map = {};
    for (const spec of entry.members) {
        const provided = isPlainObject(raw) && raw[spec.name] !== undefined
            ? raw[spec.name]
            : spec.value;
        map[spec.name] = memberValue(spec, provided, depth + 1);
    }
    return tiled.propertyValue(typeName, map);
}

// The typed value of one member spec. List members store the item type on
// their default item(s), not on the member itself, and their items restart
// the depth guard. Shared with nested class defaults: without the list
// branch here, a nested class's list member (a Vec field exports as a class
// whose "list" member is list-typed) would reach typedValue as the unknown
// primitive "list" and abort the sync.
function memberValue(spec, provided, depth) {
    if (spec.type === 'list') {
        const items = Array.isArray(provided) ? provided : [];
        return items.map((item) =>
            typedValue((item && item.propertyType) || (item && item.type) || 'string',
                       item ? item.value : null, 0));
    }
    return typedValue(spec.propertyType || spec.type, provided, depth);
}

function desiredMemberValue(member) {
    return memberValue(member, member.value, 0);
}

function setMemberOn(klass, member) {
    klass.setMember(member.name, desiredMemberValue(member));
}

// Updates an existing class in place, keeping its id. Returns whether
// anything changed.
function syncClassType(klass, entry) {
    const desired = {};
    for (const member of entry.members)
        desired[member.name] = desiredMemberValue(member);
    const existing = klass.members;
    let changed = false;

    const desiredFlags = (entry.useAs || []).reduce(
        (flags, useAs) => flags | (USE_AS_FLAGS[useAs] || 0), 0);
    if (klass.usageFlags !== desiredFlags) {
        klass.usageFlags = desiredFlags;
        changed = true;
    }
    if (klass.drawFill !== entry.drawFill) {
        klass.drawFill = entry.drawFill;
        changed = true;
    }
    if (!colorMatches(klass.color, entry.color)) {
        klass.color = tiled.color(entry.color);
        changed = true;
    }

    for (const name of Object.keys(existing)) {
        if (!(name in desired)) {
            klass.removeMember(name);
            changed = true;
        }
    }
    for (const name of Object.keys(desired)) {
        if (!valuesEqual(desired[name], existing[name])) {
            klass.setMember(name, desired[name]);
            changed = true;
        }
    }
    return changed;
}

function syncEnumType(enumType, entry) {
    let changed = false;

    const storage = ENUM_STORAGE[entry.storageType];
    const desiredStorage = storage === undefined ? ENUM_STORAGE.string : storage;
    if (enumType.storageType !== desiredStorage) {
        enumType.storageType = desiredStorage;
        changed = true;
    }
    const desiredValues = entry.values.slice();
    if (!valuesEqual(enumType.values, desiredValues)) {
        enumType.values = desiredValues;
        changed = true;
    }
    return changed;
}

function syncJmsTypes() {
    requireSupportedTiled();

    const root = projectRoot();
    const exportPath = root + '/' + EXPORT_PATH;
    runExport(root, exportPath);
    const exported = readExport(exportPath);
    exportedByName = new Map(exported.map((entry) => [entry.name, entry]));

    const exportedNames = new Set(exported.map((entry) => entry.name));
    const project = tiled.project;

    // Drop game types that are no longer exported (renamed or removed in
    // Rust). Game type names are Rust type paths and contain "::".
    const removed = [];
    for (const type of project.propertyTypes) {
        if (type.name.indexOf('::') !== -1 && !exportedNames.has(type.name))
            removed.push(type.name);
    }
    for (const name of removed)
        project.removeTypeByName(name);
    if (removed.length > 0)
        tiled.log('Removed ' + removed.length + ' stale type(s): ' + removed.join(', '));

    let created = 0;
    let updated = 0;
    let kept = 0;

    for (const entry of exported) {
        const existing = project.findTypeByName(entry.name);

        // Update in place when the kind matches, so the type's id stays
        // stable; recreate only when the kind itself changed.
        if (existing && (entry.type === 'enum') === existing.isEnum) {
            if (entry.type === 'enum' ? syncEnumType(existing, entry)
                                      : syncClassType(existing, entry))
                updated++;
            else
                kept++;
            continue;
        }

        if (existing)
            project.removeTypeByName(entry.name);

        if (entry.type === 'enum') {
            const enumType = project.addEnumType(entry.name);
            const storage = ENUM_STORAGE[entry.storageType];
            enumType.storageType = storage === undefined ? ENUM_STORAGE.string : storage;
            enumType.values = entry.values.slice();
            if (entry.valuesAsFlags)
                tiled.warn('Enum "' + entry.name + '" uses valuesAsFlags, which Tiled scripting cannot set.');
        } else {
            const klass = project.addClassType(entry.name);
            klass.color = tiled.color(entry.color);
            klass.drawFill = entry.drawFill;
            klass.usageFlags = (entry.useAs || []).reduce(
                (flags, useAs) => flags | (USE_AS_FLAGS[useAs] || 0), 0);
            for (const member of entry.members)
                setMemberOn(klass, member);
        }
        created++;
    }

    tiled.log('Synced: ' + created + ' created, ' + updated + ' updated, '
              + kept + ' unchanged.');
}

tiled.registerAction('jms.SyncTiledTypes', syncJmsTypes).text = 'Sync JMS Tiled Types';

// registerAction alone makes the action searchable ("Search Actions...") and
// shortcut-assignable, but adds it to no menu; extendMenu pins it into the
// Edit menu, above Preferences. Menus don't exist in command-line scripting,
// so skip silently there.
if (tiled.menus.indexOf('Edit') !== -1) {
    tiled.extendMenu('Edit', [
        { separator: true, before: 'Preferences' },
        { action: 'jms.SyncTiledTypes', before: 'Preferences' },
    ]);
}
