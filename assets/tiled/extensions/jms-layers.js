// Tiled extension: the JMS "Z Level" layer structure — create or repair it,
// step through it, and check a map against what the game's loader rejects
// (Tiled 1.12+).
//
// A z layer of the game is a "Z Level" here. Its maps are laid out as one
// top-level group per Z Level, and these commands keep that layout honest:
//
//     Layer {z}              GroupLayer, class jms::plugins::tiling::LayerType,
//                            float property z, offset (0, -11*z)
//     ├─ tile layers         TileLayer, no class, no properties — any number
//     └─ Object Layer {z}    ObjectGroup, no class, no properties
//
// Tiled has no elevation: a layer's class adds its z to the z of the groups
// above it, and its vertical offset backs that (11 px per z, negative being
// up on screen). The loader fails the map unless the offset is exactly that
// and the horizontal one is 0. Names carry no meaning to the game — Layer
// {z}, Tile Layer {z} and Object Layer {z} are only the names new layers
// are created with, never something to repair or require. The groups are
// kept in ascending z, and a group's tile layers may stack by the game's
// tile categories (Tiled Editor.md §Category), which the tileset tiles'
// own properties declare — an extra layer needs no name or property of its
// own to say "wall".
//
// Commands, in the Map menu (bind shortcuts in Edit -> Preferences ->
// Keyboard by searching for their text):
//
//     Make Z Levels        jms.MakeZLevels     create or repair Z Levels [M..N]
//     Next Z Level         jms.NextZLevel      the selection one Z Level up
//     Previous Z Level     jms.PreviousZLevel  the selection one Z Level down
//     Validate Map (JMS)   jms.ValidateMap     read-only check of the map
//
// Make Z Levels asks for an inclusive range (negatives allowed) with a
// Dialog — the ScriptDialog class, `Dialog` in scripts, read back from its
// text inputs — and reconciles every Z Level in it, idempotently:
// a missing group is created; an existing one has its class, z and offsets
// repaired, its name left alone. Loose tile and object layers — those under
// no Z Level group — whose chain to the top declares a z move under the
// group of that z level (the z properties sum down the chain, as the game
// reads it), their own class, z and offset handed over to it, so they stay
// on the same Z Level; a group still without a tile layer then gets one
// named "Tile Layer {z}", sized to the map, and one without an object layer
// gets "Object Layer {z}". That invariant holds for groups of the LayerType
// class only — a group without it is never given layers, staying free to
// organize metadata in the editor. Loose layers that declare no z anywhere
// are not touched, and loose layers whose z level lies outside the range
// are left for another run. Nothing is deleted, no tile or object is
// touched, and adopted layers join the group after its existing children.
// The whole run is one undo step.
//
// Validate Map mirrors the loader (`src/third_party/tiled.rs`,
// `src/plugins/tiling/parse.rs` and `classes.rs`): an [error] means the game
// will not load the map, a [warning] that it loads it off-convention. Keep
// these checks in sync when the loader's rules change. Every tileset tile is
// checked like the loader reads them before the layers: its class, the
// classes of the TileType members it declares, and that it fits one of the
// game's render categories (Tiled Editor.md §Category). Point
// objects are checked against the loader's lattice from their raw pixel
// position — the offsets of the groups above an object layer are the rise of
// their z, not a move on the grid, and do not enter, as in the loader.
//
// Not checkable from a script:
//
// - the TMX `version` attribute (the loader wants "1.11") is not exposed;
// - whether an object's class is a registered component (the loader only
//   warns there), the EdgeState enum's members (Tiled validates typed values
//   itself) — anything needing the Rust type registry;
// - a tile rotated 120° keeps its flag inside its tile id, which the loader
//   cannot see either: it is a [warning] here, since the map still loads,
//   with another tile.
//
// Editing this file re-loads it automatically.

const LAYER_TYPE_CLASS = 'jms::plugins::tiling::LayerType';
const TILE_TYPE_CLASS = 'jms::plugins::tiling::TileType';
const TILE_STATE_CLASS = 'jms::components::tile::TileState';
const EDGE_STATE_CLASS = 'jms::components::tile::EdgeState';

// The members of a TileType tile the game reads, each of which must hold a
// value of the given class (classes.rs, `TileType::parse`).
const TILE_TYPE_MEMBERS = {
    state: TILE_STATE_CLASS,
    north_west: EDGE_STATE_CLASS,
    north: EDGE_STATE_CLASS,
    north_east: EDGE_STATE_CLASS,
    south_west: EDGE_STATE_CLASS,
    south: EDGE_STATE_CLASS,
    south_east: EDGE_STATE_CLASS,
};

// The game's grid in pixels (projection.rs): one step on the lattice of
// points, and the rise of one Z Level, which a group's offset must back.
const DX_PX = 8;
const DY_PX = 5;
const Z_STEP_PX = 11;

// The only map layout the game loads (third_party/tiled.rs, `check_layout`).
const MAP_TILE_WIDTH = 32;
const MAP_TILE_HEIGHT = 20;
const MAP_HEX_SIDE_LENGTH = 16;

// Make Z Levels refuses a wider range: each Z Level is a group with at
// least two layers, and a mistyped range should not freeze the editor.
const MAX_RANGE = 200;

// Beyond this many validation issues, the rest are only counted.
const MAX_ISSUES = 500;

// The names new layers are created with — defaults only, nothing requires
// them. `kind` is 'group', 'tile' or 'object'.
const KIND_PREFIX = { group: 'Layer ', tile: 'Tile Layer ', object: 'Object Layer ' };

function canonicalName(kind, z) {
    return KIND_PREFIX[kind] + z;
}

// Whether `layer` is of `kind` ('group', 'tile' or 'object').
function isOfKind(layer, kind) {
    if (kind === 'group')
        return layer.isGroupLayer;
    return kind === 'tile' ? layer.isTileLayer : layer.isObjectLayer;
}

function layerKindName(layer) {
    if (layer.isGroupLayer)
        return 'group';
    if (layer.isTileLayer)
        return 'tile layer';
    if (layer.isObjectLayer)
        return 'object layer';
    return 'image layer';
}

function describe(layer) {
    return layerKindName(layer) + ' "' + layer.name + '"';
}

// The layer, and the group it is in (the top level when it has none).
function describeIn(layer) {
    const parent = layer.parentLayer;
    return describe(layer) + (parent ? ' of ' + describe(parent) : ' (top level)');
}

// Visits every layer of `layers` in document order, depth first, handing
// each its parent group (null at the top level).
function walkLayers(layers, parent, visit) {
    for (const layer of layers) {
        visit(layer, parent);
        if (layer.isGroupLayer)
            walkLayers(layer.layers, layer, visit);
    }
}

// The open map, or null — after saying so — when no map is active.
function activeMap() {
    const asset = tiled.activeAsset;
    if (!asset || !asset.isTileMap) {
        tiled.alert('Open a map first: this command works on the active map.', 'JMS');
        return null;
    }
    return asset;
}

// The z a layer of class LayerType adds to that of its parent, as the game
// reads it (classes.rs, `LayerType::parse`): its `z` property when it has
// one — it must be a number, and whole — and 0 otherwise. `error` describes a
// z the loader rejects instead of a `z`.
function readLayerZ(layer) {
    const value = layer.property('z');
    if (value === undefined)
        return { z: 0 };
    if (typeof value !== 'number')
        return { error: 'its z property must be a number' };
    if (!Number.isInteger(value) || Math.abs(value) >= 2147483648)
        return { error: 'its z property must be whole, not ' + value };
    return { z: value };
}

// Where the offsets of a layer of z `z` disagree with it (parse.rs,
// `local_z`), or null: the horizontal offset must be 0, and the vertical one
// exactly -11 px per z.
function offsetProblem(layer, z) {
    const offset = layer.offset;
    if (offset.x !== 0)
        return 'offsetx ' + offset.x + ' is not 0';
    const steps = Math.round(-offset.y / Z_STEP_PX);
    if (-offset.y !== Z_STEP_PX * steps || steps !== z)
        return 'offsety ' + offset.y + ' px does not match its z ' + z
            + ', which Tiled shows at ' + (-Z_STEP_PX * z) + ' px';
    return null;
}

// The z a top-level group is a Z Level at: the z property of one of class
// LayerType, as the game reads it. `undefined` for any other layer, and
// `null` for a Z Level group whose z property the game cannot read. Names
// play no part: a group of another class, or of none, is not a Z Level
// group, whatever it is called.
function zLevelZ(layer) {
    if (!layer.isGroupLayer || layer.parentLayer !== null)
        return undefined;
    if (layer.className !== LAYER_TYPE_CLASS)
        return undefined;
    const read = readLayerZ(layer);
    return read.z !== undefined ? read.z : null;
}

function isZLevelGroup(layer) {
    return zLevelZ(layer) !== undefined;
}

// Where `layer` sits among the layers of `owner` (a map or a group), or -1.
// Layers are matched by identity, and by id as a fallback.
function indexOfLayer(owner, layer) {
    const layers = owner.layers;
    for (let i = 0; i < layers.length; i++) {
        const other = layers[i];
        if (other === layer || (layer.id !== 0 && other.id === layer.id))
            return i;
    }
    return -1;
}

// ===== Make Z Levels =====

// What the map holds that Make Z Levels works with: the Z Level groups by
// z (the first in document order when two share a z), and the loose tile
// and object layers — those under no Z Level group — whose chain to the top
// declares a z, which Make Z Levels adopts into the group of that z level
// (the sum of the z properties down the chain, as the game reads it).
// Loose layers that declare no z anywhere belong where they are and are not
// listed; the Z Level groups whose z property the game cannot read are.
function inventory(map) {
    const groups = new Map();
    const unreadableGroups = [];
    const loose = [];
    const unreadableLoose = [];

    walkLayers(map.layers, null, (layer) => {
        const groupZ = zLevelZ(layer);
        if (groupZ !== undefined) {
            if (groupZ === null)
                unreadableGroups.push(layer);
            else if (!groups.has(groupZ))
                groups.set(groupZ, layer);
            return;
        }
        if (!layer.isTileLayer && !layer.isObjectLayer)
            return;

        // Climbs to the top, collecting the z the layer's chain declares and
        // stopping at a Z Level group: under one, the layer is placed
        // already, whatever it declares.
        let placed = false;
        let z = 0;
        let declared = false;
        let unreadable = null;
        let ancestor = layer.parentLayer;
        while (ancestor !== null && !placed) {
            if (isZLevelGroup(ancestor)) {
                placed = true;
            } else {
                if (ancestor.className === LAYER_TYPE_CLASS && ancestor.property('z') !== undefined) {
                    const read = readLayerZ(ancestor);
                    if (read.error !== undefined)
                        unreadable = read.error;
                    else {
                        z += read.z;
                        declared = true;
                    }
                }
                ancestor = ancestor.parentLayer;
            }
        }
        if (placed)
            return;
        if (layer.className === LAYER_TYPE_CLASS && layer.property('z') !== undefined) {
            const read = readLayerZ(layer);
            if (read.error !== undefined)
                unreadable = read.error;
            else {
                z += read.z;
                declared = true;
            }
        }
        if (unreadable !== null) {
            unreadableLoose.push(layer);
        } else if (declared) {
            loose.push({ layer: layer, z: z });
        }
    });

    return {
        groups: groups,
        unreadableGroups: unreadableGroups,
        loose: loose,
        unreadableLoose: unreadableLoose,
    };
}

// Brings the Z Level group `group` in line for z `z`: class, z property (a
// float, as the LayerType class declares the member) and offsets. The name
// is left alone — names are defaults for new layers only. Records what
// changed, unless the group was just created (it is then only listed as
// created).
function repairGroup(group, z, summary, created) {
    const note = (line) => { if (!created) summary.fixed.push(line); };
    if (group.className !== LAYER_TYPE_CLASS) {
        group.className = LAYER_TYPE_CLASS;
        note(describe(group) + ': class set to ' + LAYER_TYPE_CLASS);
    }
    if (group.property('z') !== z) {
        group.setFloatProperty('z', z);
        note(describe(group) + ': z set to ' + z);
    }
    const offsetY = -Z_STEP_PX * z;
    if (group.offset.x !== 0 || group.offset.y !== offsetY) {
        group.offset = Qt.point(0, offsetY);
        note(describe(group) + ': offset set to (0, ' + offsetY + ')');
    }
}

// Puts `layer` at index `index` of the group `group`, taking it out of
// wherever it is. The layer ends up with exactly `index` layers before it.
function placeInGroup(group, layer, index, summary) {
    const owner = layer.parentLayer !== null ? layer.parentLayer : layer.map;
    if (owner === null) {
        // A layer just created: in no map yet.
        group.insertLayerAt(index, layer);
        return;
    }
    const at = indexOfLayer(owner, layer);
    if (at === -1)
        throw new Error('jms: could not find ' + describe(layer) + ' among the layers of its parent.');
    if (owner === group && at === index)
        return;
    owner.removeLayerAt(at);
    group.insertLayerAt(index, layer);
    summary.moved.push(describe(layer) + ' moved to index ' + index + ' of ' + describe(group));
}

// Hands the z a loose layer declared itself over to its Z Level group,
// which now carries it: without this, a top-level `Tile Layer -1` of class
// LayerType moved into `Layer -1` would stack to z -2. Its tiles and objects
// are not touched, and its name stays.
function moveToGroupZ(layer, summary) {
    if (layer.className === LAYER_TYPE_CLASS) {
        layer.className = '';
        summary.fixed.push(describe(layer) + ': its LayerType class moved to its Z Level group');
    }
    if (layer.property('z') !== undefined) {
        layer.removeProperty('z');
        summary.fixed.push(describe(layer) + ': its z property moved to its Z Level group');
    }
    if (layer.offset.x !== 0 || layer.offset.y !== 0) {
        layer.offset = Qt.point(0, 0);
        summary.fixed.push(describe(layer) + ': its offset moved to its Z Level group');
    }
}

// Creates the Z Levels from `from` to `to`, both included, and repairs the
// layout of the top-level Z Level groups.
function reconcileZLevels(map, from, to, summary) {
    const found = inventory(map);
    for (const group of found.unreadableGroups)
        summary.skipped.push(describe(group) + ' (its z property is not a whole number)');
    for (const layer of found.unreadableLoose)
        summary.skipped.push(describe(layer) + ' (its z property is not a whole number)');

    // The loose layers that declare a z in the range adopt into the group of
    // that z; the rest stay where they are — out of range for another run,
    // or declaring no z, for good.
    const adopted = new Map();
    for (const { layer, z } of found.loose) {
        if (z < from || z > to) {
            summary.skipped.push(describe(layer) + ' (its z ' + z + ' is outside ' + from + '..' + to + ')');
            continue;
        }
        if (!adopted.has(z))
            adopted.set(z, []);
        adopted.get(z).push(layer);
    }

    for (let z = from; z <= to; z++) {
        let group = found.groups.get(z);
        let created = false;
        if (group === undefined) {
            group = new GroupLayer(canonicalName('group', z));
            map.addLayer(group);
            summary.created.push(describe(group));
            created = true;
        }
        repairGroup(group, z, summary, created);

        // Adopted layers join after the group's existing children; a loose
        // layer keeps its tiles and objects, only its z moves to the group.
        for (const layer of adopted.get(z) || []) {
            moveToGroupZ(layer, summary);
            placeInGroup(group, layer, group.layers.length, summary);
        }

        // A Z Level group needs at least one tile layer: when adoption left
        // it without, a defaulted one is created at the bottom of the group.
        if (!group.layers.some((layer) => layer.isTileLayer)) {
            const tileLayer = new TileLayer(canonicalName('tile', z));
            // A tile layer added to a group is not sized to the map, unlike
            // one added to the map itself (EditableMap::insertLayerAt).
            tileLayer.size = Qt.size(map.width, map.height);
            summary.created.push(describe(tileLayer) + ' (' + map.width + 'x' + map.height + ')');
            placeInGroup(group, tileLayer, 0, summary);
        }
        if (!group.layers.some((layer) => layer.isObjectLayer)) {
            const objectLayer = new ObjectGroup(canonicalName('object', z));
            summary.created.push(describe(objectLayer));
            placeInGroup(group, objectLayer, group.layers.length, summary);
        }
    }

    orderZLevelGroups(map, summary);
}

// Puts the top-level Z Level groups in ascending z, each one in a slot a Z
// Level group already occupied, so every other top-level layer keeps its
// place (the loader stacks layers in document order, bottom first).
function orderZLevelGroups(map, summary) {
    const groups = [];
    for (const layer of map.layers) {
        const z = zLevelZ(layer);
        if (z !== undefined && z !== null)
            groups.push({ layer: layer, z: z });
    }

    const sorted = groups.slice().sort((a, b) => a.z - b.z || groups.indexOf(a) - groups.indexOf(b));
    const same = sorted.every((entry, i) => entry === groups[i]);
    if (same)
        return;

    // Taken out from the bottom up, so the slots above stay valid.
    const slots = groups.map((entry) => indexOfLayer(map, entry.layer));
    for (let i = slots.length - 1; i >= 0; i--)
        map.removeLayerAt(slots[i]);
    for (let i = 0; i < sorted.length; i++)
        map.insertLayerAt(slots[i], sorted[i].layer);

    summary.reordered = sorted.map((entry) => entry.layer.name).join(', ');
}

// The z of the Z Level group currently selected, or null.
function selectedZLevelZ(map) {
    const candidates = [map.currentLayer].concat(map.selectedLayers);
    for (const layer of candidates) {
        const z = layer ? zLevelZ(layer) : undefined;
        if (z !== undefined && z !== null)
            return z;
    }
    return null;
}

// The whole number in `text`, or null.
function parseWhole(text) {
    return /^\s*[-+]?\d+\s*$/.test(text) ? parseInt(text, 10) : null;
}

// Asks for the inclusive range of Z Levels to make, or returns null when
// cancelled or when the input is not a range (said with an alert).
function askRange(map) {
    let from = 0;
    let to = 0;
    const selected = selectedZLevelZ(map);
    if (selected !== null) {
        from = selected;
        to = selected;
    } else {
        const zs = Array.from(inventory(map).groups.keys()).sort((a, b) => a - b);
        if (zs.length > 0) {
            from = zs[0];
            to = zs[zs.length - 1];
        }
    }

    const dialog = new Dialog('Make Z Levels');
    dialog.addLabel('Creates or repairs every Z Level in the range, negatives allowed.'
                    + ' Nothing is deleted, and it is one undo step.');
    dialog.addNewRow();
    const fromInput = dialog.addTextInput('From z', String(from));
    dialog.addNewRow();
    const toInput = dialog.addTextInput('To z', String(to));
    dialog.addNewRow();
    dialog.addButton('OK').clicked.connect(function() { dialog.accept(); });
    dialog.addButton('Cancel').clicked.connect(function() { dialog.reject(); });

    // ScriptDialog sets WA_DeleteOnClose: the dialog and its child widgets
    // (including these inputs) are deleted when it closes, so reading .text
    // after exec() returns yields undefined. Copy the values out in
    // accepted(), which still runs while the widgets exist.
    let fromText = null;
    let toText = null;
    dialog.accepted.connect(function() {
        fromText = fromInput.text;
        toText = toInput.text;
    });

    if (dialog.exec() !== Dialog.Accepted || fromText === null)
        return null;

    from = parseWhole(fromText);
    to = parseWhole(toText);
    if (from === null || to === null) {
        tiled.alert('Make Z Levels needs two whole numbers for its range, not "'
                    + fromText + '" and "' + toText + '".', 'JMS');
        return null;
    }
    if (from > to) {
        tiled.alert('"From z" (' + from + ') must not be greater than "To z" (' + to + ').', 'JMS');
        return null;
    }
    if (to - from + 1 > MAX_RANGE) {
        tiled.alert('The range ' + from + '..' + to + ' is wider than the ' + MAX_RANGE
                    + ' Z Levels Make Z Levels makes at once.', 'JMS');
        return null;
    }
    return { from: from, to: to };
}

function makeZLevels() {
    const map = activeMap();
    if (!map)
        return;

    const range = askRange(map);
    if (range === null)
        return;

    const summary = {
        created: [],
        fixed: [],
        moved: [],
        skipped: [],
        reordered: null,
    };
    // The selection does not survive a group being taken out and put back.
    const current = map.currentLayer;
    map.macro('Make Z Levels ' + range.from + '..' + range.to, function() {
        reconcileZLevels(map, range.from, range.to, summary);
    });
    if (current !== null && map.currentLayer !== current)
        map.currentLayer = current;

    tiled.log('jms: Made Z Levels ' + range.from + '..' + range.to + ': '
              + summary.created.length + ' created, ' + summary.fixed.length + ' repaired, '
              + summary.moved.length + ' moved, ' + summary.skipped.length + ' skipped.');
    for (const line of summary.created.concat(summary.fixed, summary.moved, summary.skipped))
        tiled.log('jms:   ' + line);
    if (summary.reordered !== null)
        tiled.log('jms:   Z Level groups reordered bottom to top: ' + summary.reordered);
}

// ===== Next / Previous Z Level =====

// The Z Level group `layer` sits in, or null for none: the nearest ancestor
// group the layout calls a Z Level. Nested groups are off-convention, but
// the game reads them, so stepping still works from within one.
function zLevelGroupOf(layer) {
    let parent = layer.parentLayer;
    while (parent !== null && !isZLevelGroup(parent))
        parent = parent.parentLayer;
    return parent;
}

// Selects the tile or object layer one Z Level `delta` away, keeping the
// layer's place among its kind: the first tile layer of one z steps to the
// first tile layer of the destination z, the second to the second, clamped
// to how many the destination group actually has. Nothing here reads names —
// a Z Level group may hold any number of tile layers — a layer steps by its
// kind, its group, and its index. Logs and does nothing when the selection
// is not a tile or object layer in a Z Level group, or the destination has
// nothing of the kind to select.
function stepZLevel(map, delta) {
    const current = map.currentLayer;
    if (current === null) {
        tiled.log('jms: Select a tile or object layer to step through Z Levels.');
        return;
    }
    const kind = current.isTileLayer ? 'tile' : (current.isObjectLayer ? 'object' : null);
    if (kind === null) {
        tiled.log('jms: ' + describeIn(current) + ' is not a tile or object layer; nothing to step from.');
        return;
    }

    const from = zLevelGroupOf(current);
    if (from === null) {
        tiled.log('jms: ' + describeIn(current) + ' is not in a Z Level group; nothing to step from.');
        return;
    }
    const fromZ = zLevelZ(from);
    if (fromZ === null) {
        tiled.log('jms: ' + describe(from) + ': its z property cannot be read; nothing to step from.');
        return;
    }

    // The layer's place among the same-kind layers of its parent (the Z
    // Level group itself, unless it sits in a nested group).
    const parent = current.parentLayer;
    const siblings = parent.layers.filter((layer) => isOfKind(layer, kind));
    let at = siblings.findIndex((layer) => layer === current
                                           || (current.id !== 0 && layer.id === current.id));
    if (at === -1)
        at = 0;

    const toZ = fromZ + delta;
    const to = inventory(map).groups.get(toZ);
    if (to === undefined) {
        tiled.log('jms: There is no Z Level ' + toZ + ' group in this map.');
        return;
    }
    const candidates = to.layers.filter((layer) => isOfKind(layer, kind));
    if (candidates.length === 0) {
        tiled.log('jms: ' + describe(to) + ' has no '
                  + (kind === 'tile' ? 'tile' : 'object') + ' layer to step to.');
        return;
    }
    map.currentLayer = candidates[Math.min(at, candidates.length - 1)];
}

function nextZLevel() {
    const map = activeMap();
    if (map)
        stepZLevel(map, 1);
}

function previousZLevel() {
    const map = activeMap();
    if (map)
        stepZLevel(map, -1);
}

// ===== Validate Map (JMS) =====

function errorIssue(text) {
    return { severity: 'error', text: text };
}

function warningIssue(text) {
    return { severity: 'warning', text: text };
}

// The map layout the game loads, property by property (third_party/tiled.rs,
// `check_layout`).
function checkGeometry(map, issues) {
    if (map.orientation !== TileMap.Hexagonal)
        issues.add(errorIssue('Map: orientation must be hexagonal'));
    if (map.staggerAxis !== TileMap.StaggerX)
        issues.add(errorIssue('Map: staggeraxis must be x'));
    if (map.staggerIndex !== TileMap.StaggerOdd)
        issues.add(errorIssue('Map: staggerindex must be odd'));
    if (map.tileWidth !== MAP_TILE_WIDTH)
        issues.add(errorIssue('Map: tilewidth must be ' + MAP_TILE_WIDTH + ' px, not ' + map.tileWidth + ' px'));
    if (map.tileHeight !== MAP_TILE_HEIGHT)
        issues.add(errorIssue('Map: tileheight must be ' + MAP_TILE_HEIGHT + ' px, not ' + map.tileHeight + ' px'));
    if (map.hexSideLength !== MAP_HEX_SIDE_LENGTH)
        issues.add(errorIssue('Map: hexsidelength must be ' + MAP_HEX_SIDE_LENGTH + ' px, not ' + map.hexSideLength));
    if (map.infinite)
        issues.add(errorIssue('Map: infinite maps are not supported'));
}

// The tilesets the loader accepts: rendered at tile size, with one image
// (third_party/tiled.rs).
function checkTilesets(map, issues) {
    for (const tileset of map.tilesets) {
        const name = 'Tileset "' + tileset.name + '"';
        if (tileset.tileRenderSize !== Tileset.TileSize)
            issues.add(errorIssue(name + ': tilerendersize must be "tile"'));
        if (tileset.imageFileName === '')
            issues.add(errorIssue(name + ': it is an image collection tileset, which is not supported; it needs a single image'));
    }
}

// The tiles of a tile layer: none rotated. A tileset tile's class, members
// and render category are checked once per tileset tile
// (checkTilesetTiles), like the loader reads them before the layers.
function checkTiles(layer, z, issues) {
    for (const rect of layer.region().rects) {
        for (let y = rect.y; y < rect.y + rect.height; y++) {
            for (let x = rect.x; x < rect.x + rect.width; x++) {
                const cell = layer.cellAt(x, y);
                if (cell.empty)
                    continue;
                const at = 'Tiled tile at (' + x + ', ' + y + ') of Z Level ' + z;
                // Tiled's anti-diagonal flag is its 60° hex rotation, which
                // the loader rejects; its 120° one it cannot even see.
                if (cell.flippedAntiDiagonally)
                    issues.add(errorIssue(at + ': rotated tiles are not supported'));
                else if (cell.rotatedHexagonal120)
                    issues.add(warningIssue(at + ': rotated 120°, a flag the game cannot read; it loads another tile there'));
            }
        }
    }
}

function checkTileTypeMembers(tile, at, issues) {
    for (const member of Object.keys(TILE_TYPE_MEMBERS)) {
        const value = tile.property(member);
        if (value === undefined)
            continue;
        const expected = TILE_TYPE_MEMBERS[member];
        const found = (value !== null && typeof value === 'object') ? value.typeName : undefined;
        if (found !== expected)
            issues.add(errorIssue(at + ' has property "' + member + '" of '
                                  + (found === undefined ? 'no class' : 'class "' + found + '"')
                                  + ', expected "' + expected + '"'));
    }
}

// Every tileset tile, checked like the loader reads them before the layers
// (parse.rs `parse_map`): its class, the classes of the TileType members it
// declares, and that it fits one of the game's render categories
// (classes.rs `TileType::category`, Tiled Editor.md §Category).
function checkTilesetTiles(map, issues) {
    for (const tileset of map.tilesets) {
        for (let id = 0; id < tileset.tileCount; id++) {
            const tile = tileset.tile(id);
            if (tile === null)
                continue;
            const at = 'Tileset "' + tileset.name + '" tile ' + id;
            if (tile.className !== '' && tile.className !== TILE_TYPE_CLASS) {
                issues.add(errorIssue(at + ' has class "' + tile.className
                                      + '", which is not supported; it must have no class or "' + TILE_TYPE_CLASS + '"'));
                continue;
            }
            checkTileTypeMembers(tile, at, issues);
            if (tileCategory(tile) === null)
                issues.add(errorIssue(at + ' fits no tile category: a free tile must not block edges on both its north and south sides (Tiled Editor.md §Category)'));
        }
    }
}

// The variant a tileset tile's class-typed property holds: the member's
// `:variant` when set — Tiled leaves it out at the enum's default, Free —
// and Free for a property of no usable value, like the loader's read falls
// back on the enum's default. A class value reaches scripts as a
// PropertyValue whose `value` holds the members, and the exported enums
// store their variants as strings.
function tilePropertyVariant(tile, member) {
    const property = tile.property(member);
    if (property === null || typeof property !== 'object')
        return 'Free';
    const members = property.value;
    if (members === null || typeof members !== 'object')
        return 'Free';
    const variant = members[':variant'];
    return variant === undefined ? 'Free' : String(variant);
}

// The game's render category of a tileset tile (classes.rs
// `TileType::category`): 'north', 'south', 'decoration' or 'obstacle' — or
// null when the tile fits none.
function tileCategory(tile) {
    if (tile.className !== TILE_TYPE_CLASS)
        return 'obstacle'; // No class: the defaults, which are solid.
    const state = tile.property('state') === undefined
                  ? 'Solid' // No property at all: the field's default.
                  : tilePropertyVariant(tile, 'state');
    // A variant the TileState enum no longer has falls back on its default,
    // Free, as the loader's read does.
    if (state === 'Solid' || state === 'Obstructed')
        return 'obstacle';
    const northBlocked = ['north_west', 'north', 'north_east']
        .some((member) => tilePropertyVariant(tile, member) === 'Blocked');
    const southBlocked = ['south_west', 'south', 'south_east']
        .some((member) => tilePropertyVariant(tile, member) === 'Blocked');
    if (northBlocked && southBlocked)
        return null;
    if (northBlocked)
        return 'north';
    if (southBlocked)
        return 'south';
    return 'decoration';
}

// The Tiled tile the world origin sits on for a map `width` by `height`
// tiles (parse.rs `origin_tile`).
function originTile(width, height) {
    return { col: (Math.trunc(width / 2) & ~1), row: Math.trunc(height / 2) };
}

// Whether the Tiled pixel `(x, y)` is on the game's lattice of points for a
// map `width` by `height` tiles: a multiple of 8 px in x and of 5 px in y
// from the origin tile's center (parse.rs `point_game_pos`). Tiled's y
// points down, the game's up.
function isLatticePoint(x, y, width, height) {
    const origin = originTile(width, height);
    const dx = x - 2 * DX_PX - 3 * DX_PX * origin.col;
    const dy = 2 * DY_PX + 4 * DY_PX * origin.row - y;
    return dx % DX_PX === 0 && dy % DY_PX === 0;
}

function shapeName(object) {
    if (object.shape === MapObject.Rectangle)
        return 'a rectangle';
    if (object.shape === MapObject.Ellipse)
        return 'an ellipse';
    if (object.shape === MapObject.Polygon)
        return 'a polygon';
    if (object.shape === MapObject.Polyline)
        return 'a polyline';
    if (object.shape === MapObject.Text)
        return 'a text object';
    return 'of another shape';
}

// The objects of an object layer: points only, on the lattice (parse.rs
// `add_objects`).
function checkObjects(map, layer, z, issues) {
    const where = describe(layer) + ' (Z Level ' + z + ')';
    for (const object of layer.objects) {
        const who = 'Tiled object "' + object.name + '" of ' + where;
        if (object.shape !== MapObject.Point) {
            issues.add(errorIssue(who + ': only point objects are supported, not ' + shapeName(object)));
            continue;
        }
        if (!isLatticePoint(object.x, object.y, map.width, map.height))
            issues.add(errorIssue(who + ': (' + object.x + ', ' + object.y + ') px is not on the game\'s lattice of points '
                                  + DX_PX + ' px apart in x and ' + DY_PX + ' px in y from the origin tile\'s center'));
    }
}

// What the walk gathers for the checks that need the whole map.
function newStructureState() {
    return {
        // Top-level groups of class LayerType, in document order.
        zGroups: [],
    };
}

// The warnings on one layer's place in the layout (the map still loads).
function checkConventions(map, layer, parent, state, issues) {
    const where = describeIn(layer);
    const classed = layer.className === LAYER_TYPE_CLASS;
    // 0 when the z is unreadable: that error is already reported.
    const ownZ = readLayerZ(layer).z;
    const z = ownZ === undefined ? 0 : ownZ;

    // A Z Level group is itself a top-level LayerType layer: that is the
    // layout. A LayerType tile or object layer loose at the top level is
    // exactly what Make Z Levels adopts. A group of no class at the top
    // level is nothing to the game but a place its children read from —
    // free for organizing metadata in the editor, and warned about only
    // through what it holds.
    if (parent === null && classed && !layer.isGroupLayer)
        issues.add(warningIssue(where + ': a LayerType layer outside any Z Level group; Make Z Levels for '
                                + z + ' adopts it into the Z Level group at that z'));

    if (parent === null && (layer.isTileLayer || layer.isObjectLayer) && layer.className === '')
        issues.add(warningIssue(where + ': outside any Z Level group and declaring no z, so the game reads it at z 0'
                                + '; give it the LayerType class and a z property for Make Z Levels to place it'));

    if (parent !== null && (layer.className !== '' || layer.property('z') !== undefined
                            || layer.offset.x !== 0 || layer.offset.y !== 0))
        issues.add(warningIssue(where + ': a child layer carrying its own class, z or offset; the game stacks that onto its group\'s z,'
                                + ' but only Z Level groups should carry one'));

    if (classed && parent === null && layer.isGroupLayer && ownZ !== undefined)
        state.zGroups.push({ layer: layer, z: ownZ });
}

// Checks `layer` and, recursively, its children: what the loader rejects,
// then the conventions. `parentZ` is the z the layers above add.
function checkLayer(map, layer, parent, parentZ, state, issues) {
    // An editor-only backdrop: not part of the map, whatever its class.
    if (layer.isImageLayer)
        return;

    const where = describeIn(layer);
    let z = 0;
    let readable = true;
    if (layer.className !== '' && layer.className !== LAYER_TYPE_CLASS) {
        issues.add(errorIssue(where + ': class "' + layer.className + '" is not supported; it must have no class or "'
                              + LAYER_TYPE_CLASS + '"'));
        readable = false;
    } else if (layer.className === LAYER_TYPE_CLASS) {
        const read = readLayerZ(layer);
        if (read.error !== undefined) {
            issues.add(errorIssue(where + ': ' + read.error));
            readable = false;
        } else {
            z = read.z;
        }
    }
    if (readable) {
        const problem = offsetProblem(layer, z);
        if (problem !== null)
            issues.add(errorIssue(where + ': ' + problem));
    }

    const effectiveZ = parentZ + z;
    if (layer.isTileLayer)
        checkTiles(layer, effectiveZ, issues);
    if (layer.isObjectLayer)
        checkObjects(map, layer, effectiveZ, issues);
    checkConventions(map, layer, parent, state, issues);

    if (layer.isGroupLayer) {
        for (const child of layer.layers)
            checkLayer(map, child, layer, effectiveZ, state, issues);
    }
}

// The warnings that need the whole map: Z Level groups sharing a z or out
// of order, and groups without any tile layer to hold.
function checkStructure(state, issues) {
    const byZ = new Map();
    for (const entry of state.zGroups) {
        const other = byZ.get(entry.z);
        if (other !== undefined)
            issues.add(warningIssue(describe(entry.layer) + ': shares z ' + entry.z + ' with "' + other.name
                                    + '"; Make Z Levels merges their layers into one'));
        else
            byZ.set(entry.z, entry.layer);

        if (!entry.layer.layers.some((child) => child.isTileLayer))
            issues.add(warningIssue(describe(entry.layer) + ': has no tile layer; Make Z Levels creates one'));
    }

    const ascending = state.zGroups.every((entry, i) => i === 0 || state.zGroups[i - 1].z <= entry.z);
    if (!ascending)
        issues.add(warningIssue('Z Level groups are not in ascending z order, bottom to top: '
                                + state.zGroups.map((entry) => entry.layer.name).join(', ')
                                + '; Make Z Levels reorders them'));
}

// Collects issues up to MAX_ISSUES, counting the rest.
function newIssues() {
    return {
        list: [],
        omitted: 0,
        add(issue) {
            if (this.list.length < MAX_ISSUES)
                this.list.push(issue);
            else
                this.omitted++;
        },
    };
}

function validateMap() {
    const map = activeMap();
    if (!map)
        return;

    const issues = newIssues();
    checkGeometry(map, issues);
    checkTilesets(map, issues);
    checkTilesetTiles(map, issues);
    const state = newStructureState();
    for (const layer of map.layers)
        checkLayer(map, layer, null, 0, state, issues);
    checkStructure(state, issues);

    const errors = issues.list.filter((issue) => issue.severity === 'error').length;
    const warnings = issues.list.filter((issue) => issue.severity === 'warning').length;
    tiled.alert('Validate Map (JMS): ' + errors + ' error(s), ' + warnings + ' warning(s). '
                + (errors > 0 ? 'The game would NOT load this map.' : 'The game would load this map.')
                + (issues.omitted > 0 ? ' (' + issues.omitted + ' more issues not listed)' : '')
                + '\nDetails in the Console window.', 'JMS');

    for (const issue of issues.list)
        tiled.log('jms-validate: [' + issue.severity + '] ' + issue.text);
    if (issues.omitted > 0)
        tiled.log('jms-validate: [warning] ' + issues.omitted + ' more issue(s) not listed');
}

// ===== Registration =====

tiled.registerAction('jms.MakeZLevels', makeZLevels).text = 'Make Z Levels';
tiled.registerAction('jms.NextZLevel', nextZLevel).text = 'Next Z Level';
tiled.registerAction('jms.PreviousZLevel', previousZLevel).text = 'Previous Z Level';
tiled.registerAction('jms.ValidateMap', validateMap).text = 'Validate Map (JMS)';

// registerAction alone makes the actions searchable and shortcut-assignable;
// extendMenu pins them into the Map menu. Menus don't exist in command-line
// scripting, so skip silently there.
if (tiled.menus.indexOf('Map') !== -1) {
    tiled.extendMenu('Map', [
        { separator: true },
        { action: 'jms.MakeZLevels' },
        { action: 'jms.NextZLevel' },
        { action: 'jms.PreviousZLevel' },
        { action: 'jms.ValidateMap' },
    ]);
}
