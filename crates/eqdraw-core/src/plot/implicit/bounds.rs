use super::Field;
use crate::{ExprKind, NodeId, builtin};

#[derive(Clone, Copy)]
pub(super) struct Tile {
    pub x0: u32,
    pub x1: u32,
    pub y0: u32,
    pub y1: u32,
}

#[derive(Clone, Copy)]
struct Range(f64, f64);

impl Range {
    fn scalar(v: f64) -> Self {
        Self(v, v)
    }

    fn abs(self) -> Self {
        let high = self.0.abs().max(self.1.abs());
        Self(self.0.max(-self.1).max(0.0), high)
    }
}

impl Field<'_> {
    pub(super) fn may_cross(&self, tile: Tile) -> Option<bool> {
        let p = self.projection;
        let x = |col| p.vp.x_min + f64::from(col) * p.x_per_dot;
        let y = |row| p.vp.y_max - f64::from(row) * p.y_per_dot;
        let xs = Range(x(tile.x0), x(tile.x1));
        let ys = Range(y(tile.y1), y(tile.y0));
        let Range(lo, hi) = self.range(self.compiled.ast.root(), xs, ys)?;
        Some(lo <= 0.0 && hi >= 0.0)
    }

    fn range(&self, id: NodeId, x: Range, y: Range) -> Option<Range> {
        let child = |id| self.range(id, x, y);
        let result = match &self.compiled.ast.node(id)?.kind {
            ExprKind::Num(v) => Range::scalar(*v),
            ExprKind::Var { slot, .. } if *slot == self.compiled.x_slot => x,
            ExprKind::Var { slot, .. } if *slot == self.y_slot => y,
            ExprKind::Var { slot, .. } => Range::scalar(self.frame.get(*slot)),
            ExprKind::Neg(a) => {
                let a = child(*a)?;
                Range(-a.1, -a.0)
            }
            ExprKind::Add(a, b) => {
                let (a, b) = (child(*a)?, child(*b)?);
                Range(a.0 + b.0, a.1 + b.1)
            }
            ExprKind::Sub(a, b) => {
                let (a, b) = (child(*a)?, child(*b)?);
                Range(a.0 - b.1, a.1 - b.0)
            }
            ExprKind::Mul(a, b) => {
                let (a, b) = (child(*a)?, child(*b)?);
                let (v, w, u, z) = (a.0 * b.0, a.0 * b.1, a.1 * b.0, a.1 * b.1);
                Range(v.min(w).min(u).min(z), v.max(w).max(u).max(z))
            }
            ExprKind::Div(a, b) => {
                let b = child(*b)?;
                if b.0 != b.1 || b.0 == 0.0 {
                    return None;
                }
                let a = child(*a)?;
                let (lo, hi) = (a.0 / b.0, a.1 / b.0);
                Range(lo.min(hi), lo.max(hi))
            }
            ExprKind::Pow(a, b) => {
                let b = child(*b)?;
                if b.0 != 2.0 || b.1 != 2.0 {
                    return None;
                }
                let a = child(*a)?.abs();
                Range(a.0 * a.0, a.1 * a.1)
            }
            ExprKind::Call { id, args } => {
                let f = builtin::get(*id)?;
                if f.name == "abs" {
                    return Some(child(*args.first()?)?.abs());
                }
                let mut values = [0.0; 4];
                let values = values.get_mut(..args.len())?;
                for (slot, arg) in values.iter_mut().zip(args.iter()) {
                    let a = child(*arg)?;
                    if a.0 != a.1 {
                        return None;
                    }
                    *slot = a.0;
                }
                Range::scalar(self.frame.call(f, values))
            }
            _ => return None,
        };
        (result.0.is_finite() && result.1.is_finite()).then_some(result)
    }
}
