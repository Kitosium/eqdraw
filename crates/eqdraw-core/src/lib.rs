//! expression parsing, evaluation, plotting and documents; no unsafe code

#![forbid(unsafe_code)]
#![deny(missing_docs)]
#![deny(clippy::all)]

pub mod ast;
pub mod builtin;
pub mod error;
pub mod eval;
pub mod io;
pub mod lexer;
pub mod model;
pub mod parser;
pub mod plot;
pub mod span;
pub mod token;

pub use ast::{Ast, CmpOp, ExprKind, NodeId};
pub use error::{ParseError, ParseErrorKind};
pub use eval::{Frame, eval};
pub use model::{
    AngleMode, ColorDepth, Document, Expression, ExpressionKind, Flavour, History, Rgb, Settings,
};
pub use parser::{Parsed, parse};
pub use span::Span;
