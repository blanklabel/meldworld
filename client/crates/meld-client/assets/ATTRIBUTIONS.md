# Asset attributions

The overworld follows the **HD-2D** split: 2D pixel sprites for the actors, real 3D
geometry for the world.

## `fx/*_tiles.png`, `fx/wild/`, `fx/delve/`, `fx/contraptions.png`, `fx/props.png`, `ground/atlas/`  (our own)

What the world, the town, the delves and everything standing in them are cut from, drawn by the
`client/scripts/make_*.py` scripts.

## `monsters/` — creature billboards  (public domain)

Pixel-art tiles from **Dungeon Crawl Stone Soup** (`rltiles`), which is **public
domain**: the tiles derive from the public-domain **RLTiles** set
(`crawl-ref/source/rltiles/license.txt`), with DCSS's own originals released **CC0**
(`crawl-ref/docs/license/cc0.txt`). Creatures stay 2D sprites (the HD-2D convention).

- Source repo: https://github.com/crawl/crawl (`crawl-ref/source/rltiles/mon/`)
- License: Public Domain (RLTiles) / CC0 (DCSS-original tiles)

## `ground/grass_full.png` — tiled ground texture  (public domain)

DCSS/RLTiles grass floor tile (same license as above), repeated across the ground
plane and tinted per biome.

## `fx/torch/`, `fx/grime/` — delve torches, webs, cracks, bones and growth  (our own)

Drawn by `client/scripts/make_torch_flame.py` and `client/scripts/make_delve_grime.py`.

## `fx/portal_arch.png` — extraction portal  (public domain)

DCSS/RLTiles gateway tile (same license as above), billboarded as the exit portal.

## `characters/` — per-class hero sprites  (AI-generated, PixelLab)

AI-generated for MELDWORLD with **PixelLab** (https://pixellab.ai). One folder per
class (`hunter`, `psyker`, `resonant`, `shifter`, `phoenix_guard`); each has 8-directional
`rotations/` plus animation clips (`walk`, `attack`, and one per special ability),
generated in PixelLab "v3 custom" mode so weapons/appearance are preserved. The
generation prompt is recorded in each folder's `metadata.json`. Not third-party art.
(The older `PSYKER_Male/` set it replaces has been removed.)

## `props/` — world prop & item billboards  (AI-generated, PixelLab)

AI-generated for MELDWORLD with **PixelLab**: 8-directional pixel-art objects,
billboarded in the HD-2D overworld. Covers per-biome obstacles (`obstacle_*`),
harvestable nodes (`resource_*`), connectors (`connector_ladder/rope/ramp`),
loot/chests (`item_*`), and the battle target-select marker (`marker_target_marker`).
These replace the Kenney 3D props for these entities so the world matches the
hand-drawn sprite style.

## `ground/tile_*.png` — per-biome ground tiles  (AI-generated, PixelLab)

Seamless per-biome ground tiles extracted from PixelLab top-down Wang tilesets
(`tileset_*.png` kept alongside), tiled across the ground plane by the `GroundBiome`
shader.

## `landscape/` — REMOVED

Pre-existing rendered tree billboards, replaced by the 3D Nature Kit trees and kept
around unused afterwards. 370 files, 83 MB on disk — and because
`bevy_embedded_assets` bakes the whole assets folder into the binary, every one of
them shipped inside it. Nothing ever loaded them, so they cost binary size rather
than VRAM; deleted rather than left as a trap for whoever next measures the build.
