//! coordinate transforms, sampling, rasterisation and layered composition

pub mod implicit;
pub mod nice;
pub mod raster;
pub mod sample;
pub mod scene;
pub mod viewport;

pub use implicit::Contours;
pub use nice::{format_tick, nice_step, ticks};
pub use raster::{CellCover, DotBuffer, EMPTY};
pub use sample::{OVERSAMPLE, SampleStats, sample_explicit};
pub use scene::{Glyph, Grid, GridInfo, GridOptions, Ink, Scene, compose_dots, draw_graph_paper};
pub use viewport::{Projection, Viewport};
