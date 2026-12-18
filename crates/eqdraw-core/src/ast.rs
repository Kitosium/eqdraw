//! flat syntax tree arena

use crate::builtin::BuiltinId;
use crate::span::Span;

/// index of a node inside [`Ast::nodes`].
pub type NodeId = u32;

/// sentinel for "this node has no id".
pub const NO_NODE: NodeId = u32::MAX;

/// slot value meaning "this variable is not bound".
pub const UNBOUND: u16 = u16::MAX;

/// comparison operator.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CmpOp {
    /// `=`
    Eq,
    /// `!=`
    Ne,
    /// `<`
    Lt,
    /// `<=`
    Le,
    /// `>`
    Gt,
    /// `>=`
    Ge,
}

impl CmpOp {
    /// applies the comparison, returning `1.0` or `0.0`.
    #[must_use]
    pub fn apply(self, lhs: f64, rhs: f64) -> f64 {
        let ok = match self {
            Self::Eq => lhs == rhs,
            Self::Ne => lhs != rhs,
            Self::Lt => lhs < rhs,
            Self::Le => lhs <= rhs,
            Self::Gt => lhs > rhs,
            Self::Ge => lhs >= rhs,
        };
        f64::from(u8::from(ok))
    }
}

/// closed input interval for a single-variable function.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Domain {
    /// inclusive lower endpoint.
    pub min: f64,
    /// inclusive upper endpoint.
    pub max: f64,
}

/// one AST node.
#[derive(Clone, Debug, PartialEq)]
pub enum ExprKind {
    /// numeric literal.
    Num(f64),
    /// variable reference; `slot` is filled in by [`Ast::bind`].
    Var {
        /// interned symbol id.
        sym: u32,
        /// frame slot, or [`UNBOUND`].
        slot: u16,
    },
    /// unary minus.
    Neg(NodeId),
    /// `+`
    Add(NodeId, NodeId),
    /// `-`
    Sub(NodeId, NodeId),
    /// `*`
    Mul(NodeId, NodeId),
    /// `/`
    Div(NodeId, NodeId),
    /// `^`
    Pow(NodeId, NodeId),
    /// builtin call.
    Call {
        /// which builtin.
        id: BuiltinId,
        /// argument nodes.
        args: Box<[NodeId]>,
    },
    /// the body is undefined when the argument is outside the interval.
    Restricted {
        /// function argument, which may itself be an expression.
        input: NodeId,
        /// result to evaluate inside the domain.
        body: NodeId,
        /// inclusive bounds on the argument.
        domain: Domain,
    },
    /// comparison.
    Cmp(CmpOp, NodeId, NodeId),
    /// logical and, evaluated as `min(lhs, rhs)`.
    And(NodeId, NodeId),
    /// logical or, evaluated as `max(lhs, rhs)`.
    Or(NodeId, NodeId),
}

/// a node plus its source span.
#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    /// payload.
    pub kind: ExprKind,
    /// byte range in the original source.
    pub span: Span,
}

/// parsed expression arena.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ast {
    nodes: Vec<Node>,
    root: NodeId,
    symbols: Vec<String>,
    vars: Vec<u32>,
}

impl Ast {
    /// creates an empty arena.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            nodes: Vec::new(),
            root: NO_NODE,
            symbols: Vec::new(),
            vars: Vec::new(),
        }
    }

    /// adds a node and returns its id.
    pub fn push(&mut self, kind: ExprKind, span: Span, max_nodes: usize) -> Option<NodeId> {
        if self.nodes.len() >= max_nodes {
            return None;
        }
        let id = u32::try_from(self.nodes.len()).ok()?;
        self.nodes.push(Node { kind, span });
        Some(id)
    }

    /// returns a node by id.
    #[must_use]
    pub fn node(&self, id: NodeId) -> Option<&Node> {
        self.nodes.get(usize::try_from(id).ok()?)
    }

    /// returns a mutable node by id.
    pub fn node_mut(&mut self, id: NodeId) -> Option<&mut Node> {
        self.nodes.get_mut(usize::try_from(id).ok()?)
    }

    /// number of allocated nodes.
    #[must_use]
    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    /// returns `true` when the arena has no nodes.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    /// root node id.
    #[must_use]
    pub const fn root(&self) -> NodeId {
        self.root
    }

    /// sets the root node.
    pub const fn set_root(&mut self, root: NodeId) {
        self.root = root;
    }

    /// interns a symbol name and records it as a variable reference.
    pub fn intern(&mut self, name: &str) -> u32 {
        if let Some((idx, _)) = self
            .symbols
            .iter()
            .enumerate()
            .find(|(_, s)| s.as_str() == name)
        {
            let sym = u32::try_from(idx).unwrap_or(0);
            if !self.vars.contains(&sym) {
                self.vars.push(sym);
            }
            return sym;
        }
        let sym = u32::try_from(self.symbols.len()).unwrap_or(0);
        self.symbols.push(name.to_owned());
        self.vars.push(sym);
        sym
    }

    /// returns the name of an interned symbol.
    #[must_use]
    pub fn symbol_name(&self, sym: u32) -> Option<&str> {
        self.symbols
            .get(usize::try_from(sym).ok()?)
            .map(String::as_str)
    }

    /// symbols referenced by this expression, in first-use order.
    #[must_use]
    pub fn vars(&self) -> &[u32] {
        &self.vars
    }

    /// a root restriction can clip sampling only if it applies directly
    /// to the plotted coordinate, not e.g. to `x + 1` in `h(x + 1)`.
    #[must_use]
    pub fn input_domain(&self, slot: u16) -> Option<Domain> {
        let ExprKind::Restricted { input, domain, .. } = self.node(self.root)?.kind else {
            return None;
        };
        matches!(self.node(input)?.kind, ExprKind::Var { slot: bound, .. } if slot == bound)
            .then_some(domain)
    }

    pub(crate) fn check_expansion(
        &self,
        budget: usize,
        max_depth: u16,
    ) -> Result<(), crate::ParseError> {
        let mut stack = vec![(self.root, 1_u16)];
        let mut visited = 0;
        while let Some((id, depth)) = stack.pop() {
            let Some(node) = self.node(id) else {
                continue;
            };
            visited += 1;
            if visited > budget {
                return Err(crate::ParseError::new(
                    node.span,
                    crate::ParseErrorKind::TooManyNodes,
                ));
            }
            if depth > max_depth {
                return Err(crate::ParseError::new(
                    node.span,
                    crate::ParseErrorKind::TooDeep,
                ));
            }
            let mut child = |id| stack.push((id, depth + 1));
            match &node.kind {
                ExprKind::Num(_) | ExprKind::Var { .. } => {}
                ExprKind::Neg(inner) => child(*inner),
                ExprKind::Call { args, .. } => args.iter().copied().for_each(child),
                ExprKind::Add(a, b)
                | ExprKind::Sub(a, b)
                | ExprKind::Mul(a, b)
                | ExprKind::Div(a, b)
                | ExprKind::Pow(a, b)
                | ExprKind::Restricted {
                    input: a, body: b, ..
                }
                | ExprKind::Cmp(_, a, b)
                | ExprKind::And(a, b)
                | ExprKind::Or(a, b) => {
                    child(*a);
                    child(*b);
                }
            }
        }
        Ok(())
    }

    /// assigns frame slots to variables. Unlisted symbols stay [`UNBOUND`].
    pub fn bind(&mut self, slots: &[(u32, u16)]) {
        for node in &mut self.nodes {
            if let ExprKind::Var { sym, slot } = &mut node.kind {
                *slot = slots
                    .iter()
                    .find(|(s, _)| s == sym)
                    .map_or(UNBOUND, |(_, slot)| *slot);
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::{Ast, ExprKind, UNBOUND};
    use crate::span::Span;

    #[test]
    fn interning_is_stable_and_deduplicated() {
        let mut ast = Ast::new();
        let a = ast.intern("x");
        let b = ast.intern("a");
        let a2 = ast.intern("x");
        assert_eq!(a, a2);
        assert_ne!(a, b);
        assert_eq!(ast.vars(), &[a, b]);
    }

    #[test]
    fn bind_sets_slots_and_leaves_unknowns_unbound() {
        let mut ast = Ast::new();
        let x = ast.intern("x");
        let a = ast.intern("a");
        let id = ast
            .push(
                ExprKind::Var {
                    sym: x,
                    slot: UNBOUND,
                },
                Span::default(),
                16,
            )
            .expect("fits");
        ast.bind(&[(a, 3)]);
        assert!(matches!(
            ast.node(id).map(|n| &n.kind),
            Some(ExprKind::Var { slot: UNBOUND, .. })
        ));
        ast.bind(&[(x, 1)]);
        assert!(matches!(
            ast.node(id).map(|n| &n.kind),
            Some(ExprKind::Var { slot: 1, .. })
        ));
    }

    #[test]
    fn node_budget_is_enforced() {
        let mut ast = Ast::new();
        assert!(ast.push(ExprKind::Num(1.0), Span::default(), 1).is_some());
        assert!(ast.push(ExprKind::Num(2.0), Span::default(), 1).is_none());
    }
}
