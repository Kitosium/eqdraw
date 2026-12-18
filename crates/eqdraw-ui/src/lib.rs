//! terminal interface for `eqdraw`

#![forbid(unsafe_code)]
#![deny(missing_docs)]
#![deny(clippy::all)]

pub mod action;
mod animation;
pub mod app;
pub mod chrome;
pub mod graph;
pub mod layout;
pub mod theme;
pub mod widgets;

pub use action::Action;
pub use app::{App, Focus};
pub use chrome::ToastKind;
pub use layout::{Breakpoint, Layout, Rect};
pub use theme::{Theme, Token};
pub use widgets::Painter;
