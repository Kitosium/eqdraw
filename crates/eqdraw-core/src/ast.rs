use crate::builtin::BuiltinId;
use crate::span::Span;

pub type NodeId = u32;

pub const NO_NODE: NodeId = u32::MAX;

pub const UNBOUND: u16 = u16::MAX;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CmpOp {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

impl CmpOp {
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

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Domain {
    pub min: f64,
    pub max: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ExprKind {
    Num(f64),
    Var {
        sym: u32,
        slot: u16,
    },
    Neg(NodeId),
    Add(NodeId, NodeId),
    Sub(NodeId, NodeId),
    Mul(NodeId, NodeId),
    Div(NodeId, NodeId),
    Pow(NodeId, NodeId),
    Call {
        id: BuiltinId,
        args: Box<[NodeId]>,
    },
    Restricted {
        input: NodeId,
        body: NodeId,
        domain: Domain,
    },
    Cmp(CmpOp, NodeId, NodeId),
    And(NodeId, NodeId),
    Or(NodeId, NodeId),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    pub kind: ExprKind,
    pub span: Span,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ast {
    nodes: Vec<Node>,
    root: NodeId,
    symbols: Vec<String>,
    vars: Vec<u32>,
}

impl Ast {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            nodes: Vec::new(),
            root: NO_NODE,
            symbols: Vec::new(),
            vars: Vec::new(),
        }
    }

    pub fn push(&mut self, kind: ExprKind, span: Span, max_nodes: usize) -> Option<NodeId> {
        if self.nodes.len() >= max_nodes {
            return None;
        }
        let id = u32::try_from(self.nodes.len()).ok()?;
        self.nodes.push(Node { kind, span });
        Some(id)
    }

    #[must_use]
    pub fn node(&self, id: NodeId) -> Option<&Node> {
        self.nodes.get(usize::try_from(id).ok()?)
    }

    pub fn node_mut(&mut self, id: NodeId) -> Option<&mut Node> {
        self.nodes.get_mut(usize::try_from(id).ok()?)
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    #[must_use]
    pub const fn root(&self) -> NodeId {
        self.root
    }

    pub const fn set_root(&mut self, root: NodeId) {
        self.root = root;
    }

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
