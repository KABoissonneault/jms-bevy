//! Tiled maps as Bevy assets, parsed with the `tiled` crate (rs-tiled). A
//! `.tmx` file under `assets/` loads into a [`TiledMap`]: its external
//! tilesets (`.tsx`) are read through the asset server and tracked as
//! dependencies, and so is each tileset's image, so the map only reports
//! loaded once everything it needs is ready — and reloads when any of them
//! changes. `tiled` types stay behind the asset: game plugins only read what
//! [`TiledMap`] and the parsed map expose.

use std::{
    cell::RefCell,
    collections::HashMap,
    io::{self, Cursor},
    path::{Component, Path, PathBuf},
};

use bevy::{
    asset::{AssetLoader, AssetPath, LoadContext, io::Reader},
    prelude::*,
    tasks::ConditionalSendFuture,
};
use tiled::{Loader, Orientation, StaggerAxis, StaggerIndex};

use crate::projection::{HEX_HEIGHT_PX, HEX_WIDTH_PX};

/// A Tiled map (`.tmx`) loaded through the asset server, with the image of
/// each of its tilesets.
///
/// Only maps laid out like the game's hex grid are accepted (see
/// [`check_layout`]), and so are only maps the game can spawn: the rules of
/// `Tiled Editor.md` that need the whole map are checked by the tiling plugin's
/// parse (see [`validate_map`](crate::plugins::tiling::validate_map)), so a map
/// breaking one fails to load here rather than half-spawning.
#[derive(Asset, TypePath)]
pub struct TiledMap {
    map: tiled::Map,
    /// Image of each tileset of [`TiledMap::map`], in the same order.
    tileset_images: Vec<Handle<Image>>,
}

impl TiledMap {
    /// The parsed map.
    pub fn map(&self) -> &tiled::Map {
        &self.map
    }

    /// The image holding the tiles of the tileset at `index` in
    /// `self.map().tilesets()`, where each tile is a cell of the tileset's
    /// grid.
    pub fn tileset_image(&self, index: usize) -> &Handle<Image> {
        &self.tileset_images[index]
    }
}

/// Loads `.tmx` files as [`TiledMap`] assets.
#[derive(Default, TypePath)]
pub struct TiledMapLoader;

impl AssetLoader for TiledMapLoader {
    type Asset = TiledMap;
    type Settings = ();
    type Error = tiled::Error;

    async fn load(
        &self,
        reader: &mut dyn Reader,
        _: &(),
        context: &mut LoadContext<'_>,
    ) -> Result<TiledMap, tiled::Error> {
        let map_path = context.path().path().to_path_buf();

        let mut bytes = Vec::new();
        reader
            .read_to_end(&mut bytes)
            .await
            .map_err(|err| loading_error(&map_path, err))?;
        let mut sources = HashMap::from([(map_path.clone(), bytes)]);

        // `tiled` reads external tilesets through a synchronous reader while
        // the asset server is asynchronous: parse, note every file the parse
        // reached for, fetch the ones not in hand, and parse again. Every
        // round loads at least one more file or returns, so this ends.
        let map = loop {
            let (result, requested) = parse_map(&map_path, &sources);
            let missing: Vec<PathBuf> = requested
                .iter()
                .filter(|path| !sources.contains_key(*path))
                .cloned()
                .collect();
            if missing.is_empty() {
                break result?;
            }
            for path in missing {
                let bytes = context
                    .read_asset_bytes(asset_path(&path))
                    .await
                    .map_err(|err| loading_error(&path, err))?;
                sources.insert(path, bytes);
            }
        };
        check_map(&map)?;

        let tileset_images = map
            .tilesets()
            .iter()
            .map(|tileset| {
                let image = tileset.image.as_ref().ok_or_else(|| {
                    tiled::Error::MalformedAttributes(format!(
                        "tileset {} has no image; image collection tilesets are not supported",
                        tileset.name
                    ))
                })?;
                Ok(context.load::<Image>(asset_path(&image.source)))
            })
            .collect::<Result<_, tiled::Error>>()?;

        Ok(TiledMap {
            map,
            tileset_images,
        })
    }

    fn extensions(&self) -> &[&str] {
        &["tmx"]
    }
}

/// Parses the map at `map_path` out of `sources` (file path to contents), and
/// lists every file the parse reached for, whether or not it was in `sources`.
/// Reading a map from memory, it is also how tests parse inline Tiled data.
pub(crate) fn parse_map(
    map_path: &Path,
    sources: &HashMap<PathBuf, Vec<u8>>,
) -> (tiled::Result<tiled::Map>, Vec<PathBuf>) {
    let requested = RefCell::new(Vec::new());
    let read = |path: &Path| -> io::Result<Cursor<&[u8]>> {
        requested.borrow_mut().push(path.to_path_buf());
        sources
            .get(path)
            .map(|bytes| Cursor::new(bytes.as_slice()))
            .ok_or_else(|| io::ErrorKind::NotFound.into())
    };
    let result = Loader::with_reader(read).load_tmx_map(map_path);
    (result, requested.into_inner())
}

/// Checks that `map` is one the game can load: laid out as its hex grid,
/// then one the tiling plugin can spawn. Either failing fails the map's
/// load.
fn check_map(map: &tiled::Map) -> tiled::Result<()> {
    check_layout(map)?;
    crate::plugins::tiling::validate_map(map)
}

/// Rejects every map layout but the game's hex grid (`Tiled Editor.md` §Map):
/// a Tiled 1.11 map of flat-top hexagons with odd columns offset by half a hex,
/// finite so it has a size and bounds, whose 32x20 tiles leave 16 px sides.
/// The first property that strays is named, with the value found instead.
fn check_layout(map: &tiled::Map) -> tiled::Result<()> {
    let malformed = |message: String| tiled::Error::MalformedAttributes(message);
    let source = map.source.display();
    if map.version() != "1.11" {
        return Err(malformed(format!(
            "{source}: map version must be \"1.11\", not {:?}",
            map.version()
        )));
    }
    if map.orientation != Orientation::Hexagonal {
        return Err(malformed(format!(
            "{source}: orientation must be hexagonal, not {:?}",
            map.orientation
        )));
    }
    if map.stagger_axis != StaggerAxis::X {
        return Err(malformed(format!(
            "{source}: staggeraxis must be x, not {:?}",
            map.stagger_axis
        )));
    }
    if map.stagger_index != StaggerIndex::Odd {
        return Err(malformed(format!(
            "{source}: staggerindex must be odd, not {:?}",
            map.stagger_index
        )));
    }
    if map.tile_width != HEX_WIDTH_PX {
        return Err(malformed(format!(
            "{source}: tilewidth must be {} px, not {} px",
            HEX_WIDTH_PX, map.tile_width
        )));
    }
    if map.tile_height != HEX_HEIGHT_PX {
        return Err(malformed(format!(
            "{source}: tileheight must be {} px, not {} px",
            HEX_HEIGHT_PX, map.tile_height
        )));
    }

    const SIDE_LENGTH: i32 = (HEX_WIDTH_PX / 2) as i32;
    match map.hex_side_length {
        None | Some(SIDE_LENGTH) => {}
        Some(other_length) => {
            return Err(malformed(format!(
                "{source}: hexsidelength must be {} px, not {}",
                SIDE_LENGTH, other_length
            )));
        }
    }
    if map.infinite() {
        return Err(malformed(format!(
            "{source}: infinite maps are not supported"
        )));
    }
    Ok(())
}

/// Turns a file reference from a map or tileset, which is relative to the
/// file naming it, into an asset path. `..` segments are collapsed here,
/// since the asset server refuses paths that leave its root through them.
fn asset_path(path: &Path) -> AssetPath<'static> {
    let mut resolved = PathBuf::new();
    for component in path.components() {
        match component {
            Component::ParentDir => {
                resolved.pop();
            }
            Component::CurDir => {}
            component => resolved.push(component),
        }
    }
    AssetPath::from_path_buf(resolved)
}

/// Wraps a failure to read `path` as the error `tiled` reports for files it
/// cannot open.
fn loading_error(path: &Path, err: impl std::error::Error + Send + Sync + 'static) -> tiled::Error {
    tiled::Error::ResourceLoadingError {
        path: path.to_path_buf(),
        err: Box::new(err),
    }
}

pub(crate) fn plugin(app: &mut App) {
    app.init_asset::<TiledMap>()
        .init_asset_loader::<TiledMapLoader>();
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The smallest map laid out as the game's hex grid: 2x2, one empty
    /// tile layer, and `attrs` added to its element.
    fn map_xml(attrs: &str) -> String {
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<map version="1.11" orientation="hexagonal" renderorder="right-down" width="2" height="2" tilewidth="32" tileheight="20" infinite="0" hexsidelength="16" staggeraxis="x" staggerindex="odd" {attrs}>
 <layer name="floor" width="2" height="2"><data encoding="csv">0,0,0,0</data></layer>
</map>"#
        )
    }

    /// Whether the map `tmx` gets through every check a loaded map does.
    /// Its XML is malformed for `tiled` itself, it does not load either.
    fn loads(tmx: &str) -> bool {
        let path = Path::new("tiled/map.tmx");
        let sources = HashMap::from([(path.to_path_buf(), tmx.as_bytes().to_vec())]);
        parse_map(path, &sources)
            .0
            .and_then(|map| check_map(&map))
            .is_ok()
    }

    /// The message the checks reject the map `tmx` with.
    fn rejection(tmx: &str) -> String {
        let path = Path::new("tiled/map.tmx");
        let sources = HashMap::from([(path.to_path_buf(), tmx.as_bytes().to_vec())]);
        parse_map(path, &sources)
            .0
            .and_then(|map| check_map(&map))
            .unwrap_err()
            .to_string()
    }

    #[test]
    fn the_games_layout_loads() {
        assert!(loads(&map_xml("")));
        // The layout says nothing about the rest of the map.
        assert!(loads(&map_xml(
            r##"backgroundcolor="#80FF8000" nextlayerid="2""##
        )));
    }

    #[test]
    fn no_other_layout_loads() {
        // Every broken layout is rejected by a message naming its stray
        // property, and nothing else.
        for (broken, property) in [
            (
                map_xml("").replace("version=\"1.11\"", "version=\"1.10\""),
                "version",
            ),
            (
                map_xml("").replace("orientation=\"hexagonal\"", "orientation=\"orthogonal\""),
                "orientation",
            ),
            (
                map_xml("").replace("staggeraxis=\"x\"", "staggeraxis=\"y\""),
                "staggeraxis",
            ),
            (
                map_xml("").replace("staggerindex=\"odd\"", "staggerindex=\"even\""),
                "staggerindex",
            ),
            (
                map_xml("").replace("tilewidth=\"32\"", "tilewidth=\"64\""),
                "tilewidth",
            ),
            (
                map_xml("").replace("tileheight=\"20\"", "tileheight=\"32\""),
                "tileheight",
            ),
            (
                map_xml("").replace("hexsidelength=\"16\"", "hexsidelength=\"8\""),
                "hexsidelength",
            ),
            (
                map_xml("").replace("infinite=\"0\"", "infinite=\"1\""),
                "infinite",
            ),
        ] {
            let message = rejection(&broken);
            assert!(
                message.contains(property),
                "{message:?} does not name {property}"
            );
            assert!(!loads(&broken), "accepted: {broken}");
        }
    }

    /// The rules that need the whole map live in the tiling plugin's parse,
    /// but breaking one still fails the load, here.
    #[test]
    fn a_map_the_game_cannot_spawn_does_not_load() {
        let floor = r#"<layer name="floor""#;
        let offset = map_xml("").replace(floor, r#"<layer name="floor" offsety="11""#);
        assert!(!loads(&offset), "a layer off its z must not load");

        let class = map_xml("").replace(floor, r#"<layer name="floor" class="Something""#);
        assert!(!loads(&class), "a layer of an unknown class must not load");

        let point = map_xml("").replace(
            "</map>",
            r#"<objectgroup><object name="spawn" x="3" y="3"><point/></object></objectgroup></map>"#,
        );
        assert!(!loads(&point), "a point off the lattice must not load");
    }
}
