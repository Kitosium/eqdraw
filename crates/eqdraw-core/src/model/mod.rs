//! document, settings and undo history

pub mod document;
pub mod history;
pub mod settings;
pub mod slider;

pub use document::{
    Compiled, DEFAULT_SLIDER_MAX, DEFAULT_SLIDER_MIN, DEFAULT_SLIDER_STEP, DocId, Document, ExprId,
    Expression, ExpressionKind, MAX_EXPRESSIONS, MAX_SOURCE_LEN, Rgb, compile_explicit,
};
pub use history::{History, MAX_BYTES, MAX_ENTRIES};
pub use settings::{AngleMode, ColorDepth, Flavour, LineWidth, Settings};
pub use slider::SliderRange;
