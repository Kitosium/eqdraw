//! allocation-free evaluation; undefined values become gaps via `NaN`

use crate::ast::{Ast, ExprKind, NodeId, UNBOUND};
use crate::builtin;
use crate::model::AngleMode;

#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    slots: Box<[f64]>,
    pub angle: AngleMode,
}

impl Frame {
    #[must_use]
    pub fn new(slots: usize) -> Self {
        Self {
            slots: vec![f64::NAN; slots].into_boxed_slice(),
            angle: AngleMode::Radians,
        }
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.slots.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.slots.is_empty()
    }

    pub fn set(&mut self, slot: u16, value: f64) {
        if let Some(cell) = self.slots.get_mut(usize::from(slot)) {
            *cell = value;
        }
    }

    /// reads a slot, returning NaN when unbound or out of range.
    #[must_use]
    pub fn get(&self, slot: u16) -> f64 {
        if slot == UNBOUND {
            return f64::NAN;
        }
        self.slots
            .get(usize::from(slot))
            .copied()
            .unwrap_or(f64::NAN)
    }

    pub fn clear(&mut self) {
        self.slots.fill(f64::NAN);
    }

    pub(crate) fn call(&self, f: &builtin::Builtin, args: &mut [f64]) -> f64 {
        if self.angle == AngleMode::Degrees {
            match f.name {
                "sin" | "cos" | "tan" | "cot" | "sec" | "csc" => args[0] = args[0].to_radians(),
                "asin" | "acos" | "atan" | "acot" | "asec" | "acsc" => {
                    return (f.func)(args).to_degrees();
                }
                _ => {}
            }
        }
        (f.func)(args)
    }
}

#[must_use]
pub fn eval(ast: &Ast, frame: &Frame) -> f64 {
    eval_node(ast, ast.root(), frame)
}

#[must_use]
pub fn eval_with(mut ast: Ast, slots: &[(u32, u16)], frame: &Frame) -> f64 {
    ast.bind(slots);
    eval(&ast, frame)
}

pub(crate) fn eval_node(ast: &Ast, id: NodeId, frame: &Frame) -> f64 {
    let Some(node) = ast.node(id) else {
        return f64::NAN;
    };
    match &node.kind {
        ExprKind::Num(value) => *value,
        ExprKind::Var { slot, .. } => frame.get(*slot),
        ExprKind::Neg(inner) => -eval_node(ast, *inner, frame),
        ExprKind::Add(lhs, rhs) => eval_node(ast, *lhs, frame) + eval_node(ast, *rhs, frame),
        ExprKind::Sub(lhs, rhs) => eval_node(ast, *lhs, frame) - eval_node(ast, *rhs, frame),
        ExprKind::Mul(lhs, rhs) => eval_node(ast, *lhs, frame) * eval_node(ast, *rhs, frame),
        ExprKind::Div(lhs, rhs) => {
            let denom = eval_node(ast, *rhs, frame);
            if denom == 0.0 {
                f64::NAN
            } else {
                eval_node(ast, *lhs, frame) / denom
            }
        }
        ExprKind::Pow(base, exponent) => {
            let value = eval_node(ast, *base, frame);
            let power = eval_node(ast, *exponent, frame);
            if power == 2.0 {
                value * value
            } else {
                value.powf(power)
            }
        }
        ExprKind::Call { id, args } => {
            let mut buffer = [f64::NAN; 4];
            if args.len() > buffer.len() {
                return f64::NAN;
            }
            for (slot, arg) in buffer.iter_mut().zip(args.iter()) {
                *slot = eval_node(ast, *arg, frame);
            }
            builtin::get(*id).map_or(f64::NAN, |f| frame.call(f, &mut buffer[..args.len()]))
        }
        ExprKind::Restricted {
            input,
            body,
            domain,
        } => {
            let value = eval_node(ast, *input, frame);
            if (domain.min..=domain.max).contains(&value) {
                eval_node(ast, *body, frame)
            } else {
                f64::NAN
            }
        }
        ExprKind::Cmp(op, lhs, rhs) => {
            op.apply(eval_node(ast, *lhs, frame), eval_node(ast, *rhs, frame))
        }
        ExprKind::And(lhs, rhs) => {
            let l = eval_node(ast, *lhs, frame);
            let r = eval_node(ast, *rhs, frame);
            l.min(r)
        }
        ExprKind::Or(lhs, rhs) => {
            let l = eval_node(ast, *lhs, frame);
            let r = eval_node(ast, *rhs, frame);
            l.max(r)
        }
    }
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::{Frame, eval, eval_with};
    use crate::parser::parse;

    fn value(src: &str, x: f64) -> f64 {
        let parsed = parse(src).expect("parses");
        let ast = parsed.ast;
        let mut frame = Frame::new(1);
        frame.set(0, x);
        eval_with(ast, &[(0, 0)], &frame)
    }

    #[test]
    fn degrees_convert_only_circular_functions() {
        let mut frame = Frame::new(0);
        frame.angle = crate::model::AngleMode::Degrees;
        for (src, expected) in [
            ("sin(30)", 0.5),
            ("acos(0)", 90.0),
            ("sinh(1)", 1_f64.sinh()),
        ] {
            assert!((eval(&parse(src).unwrap().ast, &frame) - expected).abs() < 1e-10);
        }
    }

    #[test]
    fn division_by_zero_is_undefined_not_infinite() {
        assert!(value("1/0", 0.0).is_nan());
        assert!(value("0/0", 0.0).is_nan());
    }

    #[test]
    fn out_of_domain_builtins_produce_nan() {
        assert!(value("sqrt(-1)", 0.0).is_nan());
        assert!(value("ln(0)", 0.0).is_infinite());
        assert!(value("asin(2)", 0.0).is_nan());
    }

    #[test]
    fn unbound_variables_are_nan() {
        let parsed = parse("a+1").expect("parses");
        let ast = parsed.ast;
        let frame = Frame::new(1);
        assert!(eval(&ast, &frame).is_nan());
    }

    #[test]
    fn comparisons_reduce_to_zero_or_one() {
        assert_eq!(value("2<3", 0.0), 1.0);
        assert_eq!(value("2>3", 0.0), 0.0);
    }

    #[test]
    fn and_or_use_min_and_max() {
        assert_eq!(value("1 and 0", 0.0), 0.0);
        assert_eq!(value("1 or 0", 0.0), 1.0);
    }
}
