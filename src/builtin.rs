//! The built-in functions.

/// How a function takes its argument, and what it is.
#[derive(Clone, Copy)]
pub(crate) enum Kind {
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
    /// The two that count bytes, in characters: see [`Compiler::characters`](crate::Compiler::characters).
    LenOfCharacters,
    SubstringOfCharacters,
    #[cfg(feature = "regex")]
    RegexMatches,
    #[cfg(feature = "regex")]
    RegexReplace,
    #[cfg(feature = "rand")]
    Random,
}

macro_rules! builtins {
    ($($(#[$feature:meta])? $function:ident $name:literal $kind:expr,)*) => {
        /// A built-in function, in one byte.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        #[repr(u8)]
        pub(crate) enum Builtin {
            $($(#[$feature])? $function,)*
        }

        impl Builtin {
            /// The functions, in the order of their numbers.
            const KINDS: &'static [Kind] = {
                use Kind::*;
                &[$($(#[$feature])? $kind,)*]
            };

            pub(crate) fn by_name(name: &str) -> Option<Self> {
                match name {
                    $($(#[$feature])? $name => Some(Builtin::$function),)*
                    _ => None,
                }
            }
        }
    };
}

builtins! {
    Ln "math::ln" Float(f64::ln),
    Log "math::log" Floats(f64::log),
    Log2 "math::log2" Float(f64::log2),
    Log10 "math::log10" Float(f64::log10),
    Exp "math::exp" Float(f64::exp),
    Exp2 "math::exp2" Float(f64::exp2),
    Pow "math::pow" Floats(f64::powf),
    Cos "math::cos" Float(f64::cos),
    Acos "math::acos" Float(f64::acos),
    Cosh "math::cosh" Float(f64::cosh),
    Acosh "math::acosh" Float(f64::acosh),
    Sin "math::sin" Float(f64::sin),
    Asin "math::asin" Float(f64::asin),
    Sinh "math::sinh" Float(f64::sinh),
    // Rust gives -0.0 for 0.0 on x86_64-pc-windows-gnu
    Asinh "math::asinh" Float(|x| if x == 0.0 { x } else { x.asinh() }),
    Tan "math::tan" Float(f64::tan),
    Atan "math::atan" Float(f64::atan),
    Tanh "math::tanh" Float(f64::tanh),
    Atanh "math::atanh" Float(f64::atanh),
    Atan2 "math::atan2" Floats(f64::atan2),
    Sqrt "math::sqrt" Float(f64::sqrt),
    Cbrt "math::cbrt" Float(f64::cbrt),
    Hypot "math::hypot" Floats(f64::hypot),
    Floor "floor" Float(f64::floor),
    Round "round" Float(f64::round),
    Ceil "ceil" Float(f64::ceil),
    IsNan "math::is_nan" Test(f64::is_nan),
    IsFinite "math::is_finite" Test(f64::is_finite),
    IsInfinite "math::is_infinite" Test(f64::is_infinite),
    IsNormal "math::is_normal" Test(f64::is_normal),
    Abs "math::abs" Abs,
    TypeOf "typeof" TypeOf,
    Min "min" Min,
    Max "max" Max,
    If "if" If,
    Contains "contains" Contains,
    ContainsAny "contains_any" ContainsAny,
    Len "len" Len,
    Lowercase "str::to_lowercase" Lowercase,
    Uppercase "str::to_uppercase" Uppercase,
    Trim "str::trim" Trim,
    Text "str::from" Text,
    Substring "str::substring" Substring,
    // No expression can write these names: settings put the functions in the place of others.
    IntegerMin "min of integers" IntegerMin,
    IntegerMax "max of integers" IntegerMax,
    LenOfCharacters "len of characters" LenOfCharacters,
    SubstringOfCharacters "substring of characters" SubstringOfCharacters,
    #[cfg(feature = "regex")] RegexMatches "str::regex_matches" RegexMatches,
    #[cfg(feature = "regex")] RegexReplace "str::regex_replace" RegexReplace,
    #[cfg(feature = "rand")] Random "random" Random,
    BitAnd "bitand" Ints(|a, b| a & b),
    BitOr "bitor" Ints(|a, b| a | b),
    BitXor "bitxor" Ints(|a, b| a ^ b),
    BitNot "bitnot" BitNot,
    // The low six bits of the count, whatever the build.
    Shl "shl" Ints(|a, b| a.wrapping_shl(b as u32)),
    Shr "shr" Ints(|a, b| a.wrapping_shr(b as u32)),
}

impl Builtin {
    #[inline(always)]
    pub(crate) fn kind(self) -> Kind {
        Self::KINDS[self as usize]
    }

    /// Whether it takes two values, so that a call with two needs no list of them.
    pub(crate) fn takes_two(self) -> bool {
        match self.kind() {
            Kind::Floats(_) | Kind::Ints(_) | Kind::Contains | Kind::ContainsAny => true,
            Kind::Substring | Kind::SubstringOfCharacters => true,
            Kind::Min | Kind::Max | Kind::IntegerMin | Kind::IntegerMax => true,
            #[cfg(feature = "regex")]
            Kind::RegexMatches => true,
            _ => false,
        }
    }

    /// Whether a call with one value always makes a string, or a random number.
    pub(crate) fn makes(self) -> bool {
        match self.kind() {
            Kind::TypeOf | Kind::Lowercase | Kind::Uppercase | Kind::Trim | Kind::Text => true,
            #[cfg(feature = "rand")]
            Kind::Random => true,
            _ => false,
        }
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
