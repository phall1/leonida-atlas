//! The Leonida Atlas 2D map: a GPU renderer for Rune that draws the island (water, land,
//! landcover, coast, roads, paths), places coloured by their layer's tone, results gathered into
//! discs, routes, the selection and labels, with a pan/zoom/rotate/pitch camera and picking.
//!
//! The app owns a [`MapModel`] (scene + camera + gestures) in its state, puts [`map_view`] where
//! the map goes, and paints it with a [`MapRenderer`] from its compositor (or uses
//! [`MapCompositor`] when the map is the only GPU piece). See the README for the contract.

pub mod basemap;
#[cfg(feature = "build")]
pub mod build;
pub mod camera;
pub mod cluster;
pub mod color;
pub mod compositor;
pub mod fonts;
pub mod gpu;
pub mod labels;
pub mod layout;
pub mod model;
pub mod palette;
pub mod places;
pub mod sample;
pub mod scene;
pub mod shore;
pub mod style;
pub mod view;

pub use basemap::{Basemap, BasemapError, Buildings, Cover, LineClass, Relief};
pub use camera::{Bounds, Camera, Padding, Projector};
pub use color::Rgba;
pub use compositor::{MapCompositor, encode_map};
pub use fonts::MapFonts;
pub use gpu::{FrameStats, MapRenderer, Slot};
pub use layout::{FrameLayout, Hit};
pub use model::{MapEvent, MapModel};
pub use palette::MapPalette;
pub use scene::{MapLine, MapPoint, MapRegion, MapScene, Marker, NO_GLYPH, RegionKind};
pub use view::{SLOT_KEY, map_view};
