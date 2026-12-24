//! The built-in functions.

/// How a function takes its argument, and what it is.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Builtin {
    /// A number to a float.
    Float(fn(f64) -> f64),
    /// Two numbers to a float.
    Floats(fn(f64, f64) -> f64),
    /// A number to a yes or no.
    Test(fn(f64) -> bool),
    /// Two integers to an integer.
    Ints(fn(i64, i64) -> i64),
    BitNot,
    Abs,
    TypeOf,
    Min,
    Max,
    /// As evalexpr has them: see [`Compiler::integer_min_max`](crate::Compiler::integer_min_max).
    IntegerMin,
    IntegerMax,
    If,
    Contains,
    ContainsAny,
    Len,
    Lowercase,
    Uppercase,
    Trim,
    Text,
    Substring,
    #[cfg(feature = "regex")]
    RegexMatches,
    #[cfg(feature = "regex")]
    RegexReplace,
    #[cfg(feature = "rand")]
    Random,
}

impl Builtin {
    pub(crate) fn by_name(name: &str) -> Option<Self> {
        use Builtin::*;
        Some(match name {
            "math::ln" => Float(f64::ln),
            "math::log" => Floats(f64::log),
            "math::log2" => Float(f64::log2),
            "math::log10" => Float(f64::log10),
            "math::exp" => Float(f64::exp),
            "math::exp2" => Float(f64::exp2),
            "math::pow" => Floats(f64::powf),
            "math::cos" => Float(f64::cos),
            "math::acos" => Float(f64::acos),
            "math::cosh" => Float(f64::cosh),
            "math::acosh" => Float(f64::acosh),
            "math::sin" => Float(f64::sin),
            "math::asin" => Float(f64::asin),
            "math::sinh" => Float(f64::sinh),
            "math::asinh" => Float(f64::asinh),
            "math::tan" => Float(f64::tan),
            "math::atan" => Float(f64::atan),
            "math::tanh" => Float(f64::tanh),
            "math::atanh" => Float(f64::atanh),
            "math::atan2" => Floats(f64::atan2),
            "math::sqrt" => Float(f64::sqrt),
            "math::cbrt" => Float(f64::cbrt),
            "math::hypot" => Floats(f64::hypot),
            "floor" => Float(f64::floor),
            "round" => Float(f64::round),
            "ceil" => Float(f64::ceil),
            "math::is_nan" => Test(f64::is_nan),
            "math::is_finite" => Test(f64::is_finite),
            "math::is_infinite" => Test(f64::is_infinite),
            "math::is_normal" => Test(f64::is_normal),
            "math::abs" => Abs,
            "typeof" => TypeOf,
            "min" => Min,
            "max" => Max,
            "if" => If,
            "contains" => Contains,
            "contains_any" => ContainsAny,
            "len" => Len,
            "str::to_lowercase" => Lowercase,
            "str::to_uppercase" => Uppercase,
            "str::trim" => Trim,
            "str::from" => Text,
            "str::substring" => Substring,
            #[cfg(feature = "regex")]
            "str::regex_matches" => RegexMatches,
            #[cfg(feature = "regex")]
            "str::regex_replace" => RegexReplace,
            #[cfg(feature = "rand")]
            "random" => Random,
            "bitand" => Ints(|a, b| a & b),
            "bitor" => Ints(|a, b| a | b),
            "bitxor" => Ints(|a, b| a ^ b),
            "bitnot" => BitNot,
            // The low six bits of the count, whatever the build.
            "shl" => Ints(|a, b| a.wrapping_shl(b as u32)),
            "shr" => Ints(|a, b| a.wrapping_shr(b as u32)),
            _ => return None,
        })
    }

    /// Whether a call with constants is worked out when it is compiled. A random number is a new one
    /// each time, and a pattern is compiled then but not used.
    pub(crate) fn folds(self) -> bool {
        match self {
            #[cfg(feature = "regex")]
            Builtin::RegexMatches | Builtin::RegexReplace => false,
            #[cfg(feature = "rand")]
            Builtin::Random => false,
            _ => true,
        }
    }
}
