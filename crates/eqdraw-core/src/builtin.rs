//! builtin function registry

use core::f64::consts::{E, PI, TAU};

/// index into [`BUILTINS`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BuiltinId(pub u8);

/// a builtin entry.
#[derive(Clone, Copy, Debug)]
pub struct Builtin {
    /// name as typed by the user.
    pub name: &'static str,
    /// exact argument count.
    pub arity: u8,
    /// implementation.
    pub func: fn(&[f64]) -> f64,
}

/// the registry. Order is stable and is part of the on-disk format only
/// through names, never through ids.
pub static BUILTINS: &[Builtin] = &[
    Builtin {
        name: "sqrt",
        arity: 1,
        func: |a| a[0].sqrt(),
    },
    Builtin {
        name: "cbrt",
        arity: 1,
        func: |a| a[0].cbrt(),
    },
    Builtin {
        name: "root",
        arity: 2,
        func: |a| root(a[0], a[1]),
    },
    Builtin {
        name: "abs",
        arity: 1,
        func: |a| a[0].abs(),
    },
    Builtin {
        name: "exp",
        arity: 1,
        func: |a| a[0].exp(),
    },
    Builtin {
        name: "ln",
        arity: 1,
        func: |a| a[0].ln(),
    },
    Builtin {
        name: "log",
        arity: 1,
        func: |a| a[0].log10(),
    },
    Builtin {
        name: "log2",
        arity: 1,
        func: |a| a[0].log2(),
    },
    Builtin {
        name: "logb",
        arity: 2,
        func: |a| a[0].log(a[1]),
    },
    Builtin {
        name: "sin",
        arity: 1,
        func: |a| a[0].sin(),
    },
    Builtin {
        name: "cos",
        arity: 1,
        func: |a| a[0].cos(),
    },
    Builtin {
        name: "tan",
        arity: 1,
        func: |a| a[0].tan(),
    },
    Builtin {
        name: "cot",
        arity: 1,
        func: |a| 1.0 / a[0].tan(),
    },
    Builtin {
        name: "sec",
        arity: 1,
        func: |a| 1.0 / a[0].cos(),
    },
    Builtin {
        name: "csc",
        arity: 1,
        func: |a| 1.0 / a[0].sin(),
    },
    Builtin {
        name: "asin",
        arity: 1,
        func: |a| a[0].asin(),
    },
    Builtin {
        name: "acos",
        arity: 1,
        func: |a| a[0].acos(),
    },
    Builtin {
        name: "atan",
        arity: 1,
        func: |a| a[0].atan(),
    },
    Builtin {
        name: "acot",
        arity: 1,
        func: |a| PI / 2.0 - a[0].atan(),
    },
    Builtin {
        name: "asec",
        arity: 1,
        func: |a| (1.0 / a[0]).acos(),
    },
    Builtin {
        name: "acsc",
        arity: 1,
        func: |a| (1.0 / a[0]).asin(),
    },
    Builtin {
        name: "sinh",
        arity: 1,
        func: |a| a[0].sinh(),
    },
    Builtin {
        name: "cosh",
        arity: 1,
        func: |a| a[0].cosh(),
    },
    Builtin {
        name: "tanh",
        arity: 1,
        func: |a| a[0].tanh(),
    },
    Builtin {
        name: "coth",
        arity: 1,
        func: |a| 1.0 / a[0].tanh(),
    },
    Builtin {
        name: "sech",
        arity: 1,
        func: |a| 1.0 / a[0].cosh(),
    },
    Builtin {
        name: "csch",
        arity: 1,
        func: |a| 1.0 / a[0].sinh(),
    },
    Builtin {
        name: "asinh",
        arity: 1,
        func: |a| a[0].asinh(),
    },
    Builtin {
        name: "acosh",
        arity: 1,
        func: |a| a[0].acosh(),
    },
    Builtin {
        name: "atanh",
        arity: 1,
        func: |a| a[0].atanh(),
    },
    Builtin {
        name: "acoth",
        arity: 1,
        func: |a| (1.0 / a[0]).atanh(),
    },
    Builtin {
        name: "asech",
        arity: 1,
        func: |a| (1.0 / a[0]).acosh(),
    },
    Builtin {
        name: "acsch",
        arity: 1,
        func: |a| (1.0 / a[0]).asinh(),
    },
    Builtin {
        name: "floor",
        arity: 1,
        func: |a| a[0].floor(),
    },
    Builtin {
        name: "ceil",
        arity: 1,
        func: |a| a[0].ceil(),
    },
    Builtin {
        name: "round",
        arity: 1,
        func: |a| a[0].round(),
    },
    Builtin {
        name: "trunc",
        arity: 1,
        func: |a| a[0].trunc(),
    },
    Builtin {
        name: "sign",
        arity: 1,
        func: |a| a[0].signum(),
    },
    Builtin {
        name: "mod",
        arity: 2,
        func: |a| mod_floor(a[0], a[1]),
    },
    Builtin {
        name: "min",
        arity: 2,
        func: |a| a[0].min(a[1]),
    },
    Builtin {
        name: "max",
        arity: 2,
        func: |a| a[0].max(a[1]),
    },
    Builtin {
        name: "gcd",
        arity: 2,
        func: |a| gcd(a[0], a[1]),
    },
    Builtin {
        name: "lcm",
        arity: 2,
        func: |a| lcm(a[0], a[1]),
    },
    Builtin {
        name: "ncr",
        arity: 2,
        func: |a| ncr(a[0], a[1]),
    },
    Builtin {
        name: "npr",
        arity: 2,
        func: |a| npr(a[0], a[1]),
    },
    Builtin {
        name: "fact",
        arity: 1,
        func: |a| factorial(a[0]),
    },
    Builtin {
        name: "pi",
        arity: 0,
        func: |_| PI,
    },
    Builtin {
        name: "e",
        arity: 0,
        func: |_| E,
    },
    Builtin {
        name: "tau",
        arity: 0,
        func: |_| TAU,
    },
    Builtin {
        name: "phi",
        arity: 0,
        func: |_| (1.0 + 5.0_f64.sqrt()) / 2.0,
    },
    Builtin {
        name: "inf",
        arity: 0,
        func: |_| f64::INFINITY,
    },
];

/// looks a builtin up by name.
#[must_use]
pub fn lookup(name: &str) -> Option<(BuiltinId, u8)> {
    BUILTINS
        .iter()
        .enumerate()
        .find(|(_, b)| b.name == name)
        .and_then(|(i, b)| u8::try_from(i).ok().map(|id| (BuiltinId(id), b.arity)))
}

/// returns the entry for an id.
#[must_use]
pub fn get(id: BuiltinId) -> Option<&'static Builtin> {
    BUILTINS.get(usize::from(id.0))
}

/// real `n`-th root, defined for odd roots of negative numbers.
#[must_use]
pub fn root(x: f64, n: f64) -> f64 {
    if x < 0.0 {
        let is_odd_integer = n.fract() == 0.0 && n.abs() % 2.0 == 1.0;
        if is_odd_integer {
            return -(-x).powf(1.0 / n);
        }
        return f64::NAN;
    }
    x.powf(1.0 / n)
}

fn mod_floor(a: f64, b: f64) -> f64 {
    if b == 0.0 {
        return f64::NAN;
    }
    a - b * (a / b).floor()
}

fn gcd(a: f64, b: f64) -> f64 {
    if !(a.is_finite() && b.is_finite()) {
        return f64::NAN;
    }
    let (mut a, mut b) = (a.abs().trunc(), b.abs().trunc());
    while b > 0.0 {
        let t = b;
        b = a % b;
        a = t;
    }
    a
}

fn lcm(a: f64, b: f64) -> f64 {
    let g = gcd(a, b);
    if g == 0.0 { 0.0 } else { (a * b).abs() / g }
}

fn npr(n: f64, r: f64) -> f64 {
    if !(n.is_finite() && r.is_finite()) || n < 0.0 || r < 0.0 || r > n {
        return f64::NAN;
    }
    let n = n.trunc();
    let r = r.trunc();
    let mut acc = 1.0;
    let mut k = 0.0;
    while k < r {
        acc *= n - k;
        k += 1.0;
    }
    acc
}

fn ncr(n: f64, r: f64) -> f64 {
    if !(n.is_finite() && r.is_finite()) || n < 0.0 || r < 0.0 || r > n {
        return f64::NAN;
    }
    let r = r.trunc().min(n.trunc() - r.trunc());
    let mut acc = 1.0;
    let mut k = 0.0;
    while k < r {
        acc = acc * (n - k) / (k + 1.0);
        k += 1.0;
    }
    acc.round()
}

fn factorial(x: f64) -> f64 {
    if !x.is_finite() || x < 0.0 || x.fract() != 0.0 || x > 170.0 {
        return f64::NAN;
    }
    let mut acc = 1.0;
    let mut k = 2.0;
    while k <= x {
        acc *= k;
        k += 1.0;
    }
    acc
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::{BUILTINS, get, lookup, root};

    #[test]
    fn registry_names_are_unique_and_ids_are_stable() {
        let mut names: Vec<&str> = BUILTINS.iter().map(|b| b.name).collect();
        names.sort_unstable();
        let before = names.len();
        names.dedup();
        assert_eq!(before, names.len());
        let (id, arity) = lookup("sin").expect("sin exists");
        assert_eq!(get(id).map(|b| b.name), Some("sin"));
        assert_eq!(arity, 1);
    }

    #[test]
    fn odd_roots_of_negative_numbers_are_real() {
        assert!((root(-8.0, 3.0) + 2.0).abs() < 1e-12);
        assert!(root(-8.0, 2.0).is_nan());
    }

    #[test]
    fn constants_have_zero_arity() {
        let (id, arity) = lookup("pi").expect("pi exists");
        let f = get(id).expect("entry").func;
        assert_eq!(arity, 0);
        assert!((f(&[]) - core::f64::consts::PI).abs() < f64::EPSILON);
    }

    #[test]
    fn factorial_rejects_non_integers_and_negatives() {
        let f = get(lookup("fact").expect("fact").0).expect("entry").func;
        assert_eq!(f(&[5.0]), 120.0);
        assert!(f(&[2.5]).is_nan());
        assert!(f(&[-1.0]).is_nan());
    }
}
