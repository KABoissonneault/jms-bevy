// Tiled extension: the JMS "Z Level" layer structure — create or repair it,
// step through it, and check a map against what the game's loader rejects
// (Tiled 1.12+).
//
// A z layer of the game is a "Z Level" here. Its maps are laid out as one
// top-level group per Z Level, and these commands keep that layout honest:
//
//     Layer {z}              GroupLayer, class jms::plugins::tiling::LayerType,
//                            float property z, offset (0, -11*z)
//     ├─ Tile Layer {z}      TileLayer, no class, no properties
//     └─ Object Layer {z}    ObjectGroup, no class, no properties
//
// Tiled has no elevation: a layer's class adds its z to the z of the groups
// above it, and its vertical offset backs that (11 px per z, negative being
// up on screen). The loader fails the map unless the offset is exactly that
// and the horizontal one is 0. Layers stack in document order, bottom first,
// so the groups are kept in ascending z, and so are a group's two children.
// Legacy "front" layers named like `Tile Layer 1.5` are deprecated: never
// created here, only warned about.
//
// Commands, in the Map menu (bind shortcuts in Edit -> Preferences ->
// Keyboard by searching for their text):
//
//     Make Z Levels        jms.MakeZLevels     create or repair Z Levels [M..N]
//     Next Z Level         jms.NextZLevel      Tile/Object Layer {z} -> {z+1}
//     Previous Z Level     jms.PreviousZLevel  Tile/Object Layer {z} -> {z-1}
//     Validate Map (JMS)   jms.ValidateMap     read-only check of the map
//
// Make Z Levels asks for an inclusive range (negatives allowed) with a
// Dialog — the ScriptDialog class, `Dialog` in scripts, read back from its
// text inputs — and reconciles every Z Level in it, idempotently:
// a missing group is created; an existing one has its class, z, offsets and
// name repaired; the canonical `Tile Layer {z}` / `Object Layer {z}` are
// moved in from wherever they are to indices 0 and 1, or created (a tile
// layer sized to the map). A moved layer that declared its own z hands it
// over to its group, so it stays on the same Z Level. Nothing is deleted, no
// tile or object is touched, and other children of a group stay after the
// canonical two. The whole run is one undo step.
//
// Validate Map mirrors the loader (`src/third_party/tiled.rs`,
// `src/plugins/tiling/parse.rs` and `classes.rs`): an [error] means the game
// will not load the map, a [warning] that it loads it off-convention. Keep
// these checks in sync when the loader's rules change. Point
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

// Legacy "front" layers end in this (`Tile Layer 1.5`): deprecated.
const LEGACY_SUFFIX = '.5';

// Make Z Levels refuses a wider range: each Z Level is a group and two
// layers, and a mistyped range should not freeze the editor.
const MAX_RANGE = 200;

// Beyond this many validation issues, the rest are only counted.
const MAX_ISSUES = 500;

const KIND_PREFIX = { group: 'Layer ', tile: 'Tile Layer ', object: 'Object Layer ' };

function canonicalName(kind, z) {
    return KIND_PREFIX[kind] + z;
}

// The kind and z of a canonical layer name, or null for any other name
// (`Tile Layer 1.5` is not one: Z Levels are whole).
function parseCanonicalName(name) {
    const match = /^(Tile Layer|Object Layer|Layer) (-?\d+)$/.exec(name);
    if (!match)
        return null;
    const kind = match[1] === 'Tile Layer' ? 'tile' : (match[1] === 'Object Layer' ? 'object' : 'group');
    return { kind: kind, z: parseInt(match[2], 10) };
}

// Whether `layer` is of the kind its canonical name implies.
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
// LayerType, as the game reads it — or, for a group without a class whose
// name is canonical (`Layer 1` that lost its class, which the game reads at
// z 0 until Make Z Levels repairs it), the z in its name. `undefined` for
// any other layer, and `null` for a Z Level group whose z property the game
// cannot read.
function zLevelZ(layer) {
    if (!layer.isGroupLayer || layer.parentLayer !== null)
        return undefined;
    if (layer.className === LAYER_TYPE_CLASS) {
        const read = readLayerZ(layer);
        return read.z !== undefined ? read.z : null;
    }
    if (layer.className !== '')
        return undefined;
    const canonical = parseCanonicalName(layer.name);
    return canonical !== null && canonical.kind === 'group' ? canonical.z : undefined;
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

// What the map holds that Make Z Levels works with: the Z Level groups by z
// (the first in document order when two share a z), the canonical tile and
// object layers by z wherever they are, and the Z Level groups whose z
// property the game cannot read.
function inventory(map) {
    const groups = new Map();
    const tileLayers = new Map();
    const objectLayers = new Map();
    const unreadableGroups = [];

    walkLayers(map.layers, null, (layer, parent) => {
        const groupZ = zLevelZ(layer);
        if (groupZ !== undefined) {
            if (groupZ === null)
                unreadableGroups.push(layer);
            else if (!groups.has(groupZ))
                groups.set(groupZ, layer);
            return;
        }

        const canonical = parseCanonicalName(layer.name);
        if (canonical === null || !isOfKind(layer, canonical.kind))
            return;
        const target = canonical.kind === 'tile' ? tileLayers
                      : canonical.kind === 'object' ? objectLayers : null;
        if (target !== null && !target.has(canonical.z))
            target.set(canonical.z, layer);
    });

    return {
        groups: groups,
        tileLayers: tileLayers,
        objectLayers: objectLayers,
        unreadableGroups: unreadableGroups,
    };
}

// Brings the Z Level group `group` in line for z `z`: class, z property (a
// float, as the LayerType class declares the member), offsets and name.
// Records what changed, unless the group was just created (it is then only
// listed as created).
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
    const name = canonicalName('group', z);
    if (group.name !== name) {
        const old = group.name;
        group.name = name;
        summary.fixed.push('group "' + old + '" renamed to "' + name + '"');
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

// Hands the z a canonical child declared itself over to its Z Level group,
// which now carries it: without this, a top-level `Tile Layer -1` of class
// LayerType moved into `Layer -1` would stack to z -2. Its tiles and objects
// are not touched.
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

        let tileLayer = found.tileLayers.get(z);
        if (tileLayer === undefined) {
            tileLayer = new TileLayer(canonicalName('tile', z));
            // A tile layer added to a group is not sized to the map, unlike
            // one added to the map itself (EditableMap::insertLayerAt).
            tileLayer.size = Qt.size(map.width, map.height);
            summary.created.push(describe(tileLayer) + ' (' + map.width + 'x' + map.height + ')');
        } else {
            moveToGroupZ(tileLayer, summary);
        }
        let objectLayer = found.objectLayers.get(z);
        if (objectLayer === undefined) {
            objectLayer = new ObjectGroup(canonicalName('object', z));
            summary.created.push(describe(objectLayer));
        } else {
            moveToGroupZ(objectLayer, summary);
        }
        placeInGroup(group, tileLayer, 0, summary);
        placeInGroup(group, objectLayer, 1, summary);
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

// The layer named `name` of kind `kind`: among the children of the Z Level
// group of that z when there is one, else anywhere in the map.
function findCanonical(map, kind, z) {
    const name = canonicalName(kind, z);
    const group = inventory(map).groups.get(z);
    if (group !== undefined) {
        for (const layer of group.layers) {
            if (layer.name === name && isOfKind(layer, kind))
                return layer;
        }
    }
    let found = null;
    walkLayers(map.layers, null, (layer) => {
        if (found === null && layer.name === name && isOfKind(layer, kind))
            found = layer;
    });
    return found;
}

// Selects the tile or object layer of the Z Level `delta` away from the
// current one, when the current layer is a canonical `Tile Layer {z}` or
// `Object Layer {z}` and the target exists; logs and does nothing otherwise.
function stepZLevel(map, delta) {
    const current = map.currentLayer;
    if (current === null) {
        tiled.log('jms: Select a "Tile Layer {z}" or "Object Layer {z}" to step through Z Levels.');
        return;
    }
    const here = parseCanonicalName(current.name);
    if (here === null || here.kind === 'group' || !isOfKind(current, here.kind)) {
        tiled.log('jms: ' + describeIn(current) + ' is not a "Tile Layer {z}" or "Object Layer {z}"; nothing to step from.');
        return;
    }

    const target = findCanonical(map, here.kind, here.z + delta);
    if (target === null) {
        tiled.log('jms: There is no "' + canonicalName(here.kind, here.z + delta) + '" in this map.');
        return;
    }
    map.currentLayer = target;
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

// The tiles of a tile layer: none rotated, and every tileset tile they use
// either without a class or a TileType whose read members are of the class
// the game expects (parse.rs `add_tiles`, classes.rs `TileType::parse`).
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

                const tile = layer.tileAt(x, y);
                if (tile === null)
                    continue;
                if (tile.className !== '' && tile.className !== TILE_TYPE_CLASS) {
                    issues.add(errorIssue(at + ': its tileset tile ' + tile.id + ' has class "' + tile.className
                                          + '", which is not supported; it must have no class or "' + TILE_TYPE_CLASS + '"'));
                    continue;
                }
                if (tile.className === TILE_TYPE_CLASS)
                    checkTileTypeMembers(tile, at, issues);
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
            issues.add(errorIssue(at + ': its tileset tile ' + tile.id + ' has property "' + member + '" of '
                                  + (found === undefined ? 'no class' : 'class "' + found + '"')
                                  + ', expected "' + expected + '"'));
    }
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
        // Every canonical tile/object layer, by name.
        canonical: new Map(),
    };
}

// The warnings on one layer's place in the layout (the map still loads).
function checkConventions(map, layer, parent, state, issues) {
    const where = describeIn(layer);
    const classed = layer.className === LAYER_TYPE_CLASS;
    const legacy = layer.name.slice(-LEGACY_SUFFIX.length) === LEGACY_SUFFIX;
    // 0 when the z is unreadable: that error is already reported.
    const ownZ = readLayerZ(layer).z;
    const z = ownZ === undefined ? 0 : ownZ;

    if (legacy)
        issues.add(warningIssue(where + ': a legacy front layer, which is deprecated; draw on the next Z Level\'s tile layer instead'));

    // A Z Level group is itself a top-level LayerType layer: that is the
    // layout. Any other one belongs in a group.
    if (parent === null && classed && !layer.isGroupLayer)
        issues.add(warningIssue(where + ': a LayerType layer outside any group; Make Z Levels for '
                                + z + ' moves it into "' + canonicalName('group', z) + '"'));

    if (parent === null && layer.isGroupLayer && layer.className === '' && isZLevelGroup(layer))
        issues.add(warningIssue(where + ': named as a Z Level group but without the class, so the game reads it at z 0; Make Z Levels repairs it'));

    if (parent === null && (layer.isTileLayer || layer.isObjectLayer) && layer.className === '') {
        const canonical = parseCanonicalName(layer.name);
        const belongsTo = canonical !== null && isOfKind(layer, canonical.kind) ? canonical.z : null;
        issues.add(warningIssue(where + ': outside any Z Level group, so the game reads it at z 0'
                                + (belongsTo !== null ? '; Make Z Levels for ' + belongsTo + ' moves it into "' + canonicalName('group', belongsTo) + '"'
                                                      : '; name it "' + canonicalName(layer.isTileLayer ? 'tile' : 'object', 0) + '" and run Make Z Levels')));
    }

    if (parent !== null && (layer.className !== '' || layer.property('z') !== undefined
                            || layer.offset.x !== 0 || layer.offset.y !== 0))
        issues.add(warningIssue(where + ': a child layer carrying its own class, z or offset; the game stacks that onto its group\'s z,'
                                + ' but only Z Level groups should carry one'));

    if (parent !== null && isZLevelGroup(parent) && !legacy) {
        const parentZOwn = readLayerZ(parent).z;
        const parentZ = parentZOwn === undefined ? 0 : parentZOwn;
        const canonical = parseCanonicalName(layer.name);
        if (canonical === null || canonical.kind === 'group' || !isOfKind(layer, canonical.kind) || canonical.z !== parentZ)
            issues.add(warningIssue(where + ': not a canonical child of its Z Level group; expected "'
                                    + canonicalName('tile', parentZ) + '" or "' + canonicalName('object', parentZ) + '"'));
    }

    if (classed && parent === null && layer.isGroupLayer && ownZ !== undefined)
        state.zGroups.push({ layer: layer, z: ownZ });

    const canonical = parseCanonicalName(layer.name);
    if (canonical !== null && canonical.kind !== 'group' && isOfKind(layer, canonical.kind)) {
        const layers = state.canonical.get(layer.name) || [];
        layers.push(layer);
        state.canonical.set(layer.name, layers);
    }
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
// of order, groups missing a canonical child, and canonical names used by
// more than one layer.
function checkStructure(state, issues) {
    const byZ = new Map();
    for (const entry of state.zGroups) {
        const other = byZ.get(entry.z);
        if (other !== undefined)
            issues.add(warningIssue(describe(entry.layer) + ': shares z ' + entry.z + ' with "' + other.name
                                    + '"; Make Z Levels merges their layers into one'));
        else
            byZ.set(entry.z, entry.layer);

        for (const kind of ['tile', 'object']) {
            const name = canonicalName(kind, entry.z);
            const present = entry.layer.layers.some((child) => child.name === name && isOfKind(child, kind));
            if (!present)
                issues.add(warningIssue(describe(entry.layer) + ': has no "' + name + '"; Make Z Levels creates it'));
        }
    }

    const ascending = state.zGroups.every((entry, i) => i === 0 || state.zGroups[i - 1].z <= entry.z);
    if (!ascending)
        issues.add(warningIssue('Z Level groups are not in ascending z order, bottom to top: '
                                + state.zGroups.map((entry) => entry.layer.name).join(', ')
                                + '; Make Z Levels reorders them'));

    for (const entry of state.canonical) {
        const name = entry[0];
        const layers = entry[1];
        if (layers.length > 1)
            issues.add(warningIssue('"' + name + '" is the name of ' + layers.length + ' layers: '
                                    + layers.map(describeIn).join(', ')));
    }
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
