# The expression language

Every example in the tables is evaluated by `tests/docs.rs`, so what is written here is what the
crate does. A result with a decimal point is a float.

This is the language without [settings](#settings). The program that evaluates an expression can add names,
constants and functions of its own, leave functions out, and switch on the settings at the end of this page.

## Values

| Type | Written | |
|---|---|---|
| Integer | `42`, `0xff` | 64 bits, signed. A larger number is a float. |
| Float | `1.5`, `.5`, `1e-3`, `inf`, `nan` | 64 bits |
| Boolean | `true`, `false` | |
| String | `"pro"` | Double quotes. `\"` and `\\` are the only escapes. |
| List | `(1, "a", true)` | Any types, and lists inside lists |
| Nothing | `()` | What an assignment gives |

A name is any run of characters without spaces, operators, quotes, commas, semicolons or round brackets,
so `user.age` and `order::total` are names.

`// a comment` runs to the end of its line, and `/* a comment */` to its end.

## Operators

From the tightest to the loosest. Operators of one row are applied from left to right.

| Operators | |
|---|---|
| `f x`, `f(x)` | a function call |
| `^` | power, always a float |
| `-a`, `!a` | negative, not |
| `*` `/` `%` | multiply, divide, remainder |
| `+` `-` | add or join strings, subtract |
| `==` `!=` `<` `>` `<=` `>=` | compare |
| `&&` | and |
| `\|\|` | or |
| `=` `+=` `-=` `*=` `/=` `%=` `^=` `&&=` `\|\|=` | assign |
| `,` | list |
| `;` | one expression after another; the last is the result |

### Arithmetic

Two integers give an integer, and an integer with a float gives a float. An integer that does not fit
is an error. It never wraps around.

| Expression | Result |
|---|---|
| `2 + 3 * 4` | `14` |
| `(2 + 3) * 4` | `20` |
| `7 / 2` | `3` |
| `7 / 2.0` | `3.5` |
| `-7 % 3` | `-1` |
| `3 ^ 2` | `9.0` |
| `2 ^ 3 ^ 2` | `64.0` |
| `-3 ^ 2` | `-9.0` |
| `(-3) ^ 2` | `9.0` |
| `"quick" + "expr"` | `"quickexpr"` |
| `1 / 0` | error: `Error dividing 1 / 0` |
| `1.0 / 0` | `inf` |
| `9223372036854775807 + 1` | error: `Error adding 9223372036854775807 + 1` |
| `"5" * 2` | error: `Expected a Value::Float or Value::Int, but got String("5").` |

### Comparison

`==` and `!=` compare the type as well as the value. `<`, `>`, `<=` and `>=` compare numbers with
numbers and strings with strings.

| Expression | Result |
|---|---|
| `3 > 2.5` | `true` |
| `1 == 1.0` | `false` |
| `1 >= 1.0` | `true` |
| `"10" == 10` | `false` |
| `"apple" < "banana"` | `true` |
| `"10" < "9"` | `true` |
| `(1, 2) == (1, 2)` | `true` |
| `"a" > 1` | error: `Expected a Value::Float or Value::Int, but got String("a").` |

### Logic

Both sides are always evaluated, so an error on either side is an error of the whole, unless the setting
[`short_circuit`](#short_circuit) is on.

| Expression | Result |
|---|---|
| `true \|\| false && false` | `true` |
| `(true \|\| false) && false` | `false` |
| `!(1 > 2)` | `true` |
| `1 && true` | error: `Expected a Value::Boolean, but got Int(1).` |
| `true \|\| 1 / 0 == 0` | error: `Error dividing 1 / 0` |

### Assignment and sequences

A name can be assigned and then read. It keeps the type it was first given, unless the setting
[`untyped_variables`](#untyped_variables) is on. Assignments are gone when the evaluation ends, unless the
program keeps them: `Expr::eval_mut` does. `Compiler::read_only` refuses them.

| Expression | Result |
|---|---|
| `a = 5; a * 2` | `10` |
| `a = 1; b = a + 1; (a, b)` | `(1, 2)` |
| `total = 10; total += 5; total` | `15` |
| `a = 5` | `()` |
| `1; 2; 3` | `3` |
| `a = 5; a = "five"` | error: `Expected a Value::Int, but got String("five").` |

## Functions

A function takes one value or a list. The brackets are only needed for a list: `len "abc"` is
`len("abc")`. A name followed by a value or an opening bracket is a call.

### Choosing and searching

All arguments of `if` are evaluated, unless [`short_circuit`](#short_circuit) is on. `contains` and
`contains_any` compare as `==` does.

| Function | | Example | Result |
|---|---|---|---|
| `if(test, yes, no)` | one of two values | `if(3 > 2, "yes", "no")` | `"yes"` |
| `contains(list, value)` | whether the value is in the list | `contains(("free", "pro"), "pro")` | `true` |
| `contains_any(list, values)` | whether any of the values is | `contains_any((1, 2, 3), (3, 4))` | `true` |
| `len(value)` | bytes in a string, or values in a list | `len((1, 2, 3))` | `3` |
| `typeof(value)` | the name of its type | `typeof(1.5)` | `"float"` |
| `min(...)` | the smallest number | `min(3, 1.5, 2)` | `1.5` |
| `max(...)` | the largest number | `max(3, 1.5, 2)` | `3` |

`min` and `max` pass over a `nan` if there is any other number.

### Strings

| Function | | Example | Result |
|---|---|---|---|
| `str::to_lowercase(text)` | | `str::to_lowercase("Ada")` | `"ada"` |
| `str::to_uppercase(text)` | | `str::to_uppercase("Ada")` | `"ADA"` |
| `str::trim(text)` | without spaces at either end | `str::trim("  Ada ")` | `"Ada"` |
| `str::from(value)` | any value as text | `str::from(42) + "!"` | `"42!"` |
| `str::substring(text, start)` | from a byte to the end | `str::substring("quickexpr", 5)` | `"expr"` |
| `str::substring(text, start, end)` | from a byte up to another | `str::substring("quickexpr", 0, 5)` | `"quick"` |

A substring that cuts a character in half, or that is not inside the string, is an error:

| Expression | Result |
|---|---|
| `str::substring("é", 0, 1)` | error: `Tried to access a tuple or string at an invalid index` |

### Regular expressions

With the crate's `regex` feature. The syntax is that of the
[regex crate](https://docs.rs/regex/latest/regex/#syntax). In a string, `\\` stands for one `\`.

| Function | | Example | Result |
|---|---|---|---|
| `str::regex_matches(text, pattern)` | whether the pattern is found | `str::regex_matches("order 1042", "[0-9]{4}")` | `true` |
| `str::regex_replace(text, pattern, with)` | each match replaced | `str::regex_replace("order 1042", "[0-9]", "#")` | `"order ####"` |

`$1` or `$name` in a replacement is what that group matched, `${1}` is the same next to a letter or a
digit, and `$$` is a dollar.

| Expression | Result |
|---|---|
| `str::regex_matches("Ada", "^ada$")` | `false` |
| `str::regex_matches("Ada", "(?i)^ada$")` | `true` |
| `str::regex_matches("a-1", "\\w-\\d")` | `true` |
| `str::regex_replace("Ada Lovelace", "(\\w+) (\\w+)", "$2, $1")` | `"Lovelace, Ada"` |
| `str::regex_replace("9.50", "^", "$$")` | `"$9.50"` |

A pattern written in the expression is compiled with it, once. A pattern that comes from a value is
compiled at each evaluation, which takes far longer than using it. Matching takes time in proportion to
the length of the pattern times that of the text. A pattern may take 10 MiB of memory once it is compiled.

### Rounding

These give a float, for an integer too.

| Function | | Example | Result |
|---|---|---|---|
| `round(x)` | to the nearest, halves away from zero | `round(2.5)` | `3.0` |
| `floor(x)` | down | `floor(-1.5)` | `-2.0` |
| `ceil(x)` | up | `ceil(1.2)` | `2.0` |

### Mathematics

Angles are in radians. All but `math::abs` and the four `math::is_` functions give a float. They use
Rust's own mathematics, so the last digit can differ from one platform to another.

| Function | | Example | Result |
|---|---|---|---|
| `math::abs(x)` | without its sign, in its own type | `math::abs(-5)` | `5` |
| `math::sqrt(x)` | square root | `math::sqrt(16)` | `4.0` |
| `math::cbrt(x)` | cube root | `math::cbrt(27)` | `3.0` |
| `math::pow(x, y)` | x to the power y | `math::pow(2, 10)` | `1024.0` |
| `math::hypot(x, y)` | length of the diagonal | `math::hypot(3, 4)` | `5.0` |
| `math::exp(x)` | e to the power x | `math::exp(0)` | `1.0` |
| `math::exp2(x)` | 2 to the power x | `math::exp2(3)` | `8.0` |
| `math::ln(x)` | natural logarithm | `math::ln(1)` | `0.0` |
| `math::log(x, base)` | logarithm in any base | `math::log(9, 3)` | `2.0` |
| `math::log2(x)` | logarithm in base 2 | `math::log2(8)` | `3.0` |
| `math::log10(x)` | logarithm in base 10 | `math::log10(1000)` | `3.0` |
| `math::sin(x)` | sine | `math::sin(0)` | `0.0` |
| `math::cos(x)` | cosine | `math::cos(0)` | `1.0` |
| `math::tan(x)` | tangent | `math::tan(0)` | `0.0` |
| `math::asin(x)` | inverse sine | `math::asin(0)` | `0.0` |
| `math::acos(x)` | inverse cosine | `math::acos(1)` | `0.0` |
| `math::atan(x)` | inverse tangent | `math::atan(0)` | `0.0` |
| `math::atan2(y, x)` | angle of the point (x, y) | `math::atan2(0, 1)` | `0.0` |
| `math::sinh(x)` | hyperbolic sine | `math::sinh(0)` | `0.0` |
| `math::cosh(x)` | hyperbolic cosine | `math::cosh(0)` | `1.0` |
| `math::tanh(x)` | hyperbolic tangent | `math::tanh(0)` | `0.0` |
| `math::asinh(x)` | inverse hyperbolic sine | `math::asinh(0)` | `0.0` |
| `math::acosh(x)` | inverse hyperbolic cosine | `math::acosh(1)` | `0.0` |
| `math::atanh(x)` | inverse hyperbolic tangent | `math::atanh(0)` | `0.0` |
| `math::is_nan(x)` | not a number | `math::is_nan(nan)` | `true` |
| `math::is_finite(x)` | neither infinite nor `nan` | `math::is_finite(1.5)` | `true` |
| `math::is_infinite(x)` | infinite | `math::is_infinite(1.0 / 0)` | `true` |
| `math::is_normal(x)` | not zero, subnormal, infinite or `nan` | `math::is_normal(0)` | `false` |

### Random numbers

With the crate's `rand` feature.

| Function | | Example | Result |
|---|---|---|---|
| `random()` | a new float each time, from 0 up to but not including 1 | `random() < 1` | `true` |

### Bits

These take integers. A shift uses the low six bits of its count.

| Function | | Example | Result |
|---|---|---|---|
| `bitand(a, b)` | and | `bitand(6, 3)` | `2` |
| `bitor(a, b)` | or | `bitor(6, 3)` | `7` |
| `bitxor(a, b)` | exclusive or | `bitxor(6, 3)` | `5` |
| `bitnot(a)` | not | `bitnot(0)` | `-1` |
| `shl(a, n)` | left by n bits | `shl(1, 4)` | `16` |
| `shr(a, n)` | right by n bits, keeping the sign | `shr(-8, 1)` | `-4` |

## Settings

Each of these is a method of `Compiler`, off by default. The examples in each table have that setting on.

### `float_division`

Dividing always gives a float. `%` stays as it is.

| Expression | Result |
|---|---|
| `1 / 16` | `0.0625` |
| `6 / 3` | `2.0` |
| `1 / 0` | `inf` |
| `7 % 4` | `3` |

### `short_circuit`

The right of `&&` is evaluated only after a true left, the right of `||` only after a false one, and of
the two values of `if` only the chosen one. What is not evaluated cannot fail and assigns nothing. What is
evaluated must still be a boolean.

| Expression | Result |
|---|---|
| `true \|\| 1 / 0 == 0` | `true` |
| `false && unknown` | `false` |
| `n = 0; if(n == 0, 0, 10 / n)` | `0` |
| `a = 1; false && (a = 2) == (); a` | `1` |
| `ready = true; ready \|\|= unknown; ready` | `true` |
| `true && 1` | error: `Expected a Value::Boolean, but got Int(1).` |

### `square_brackets`

After a value, square brackets read one member of a list, counted from 0. They hold tighter than any
operator. Anywhere else they are a list, of any length. Without this setting they are part of names.

| Expression | Result |
|---|---|
| `a = (10, 20, 30); a[1]` | `20` |
| `a = [[1, 2], [3, 4]]; a[1][0]` | `3` |
| `a = [1, 2]; -a[0] + a[a[0]]` | `1` |
| `if(true, [5, 6], [])[1]` | `6` |
| `len([1])` | `1` |
| `len([])` | `0` |
| `[1, 2,] == (1, 2)` | `true` |
| `[1, 2][2]` | error: `Tried to access a tuple or string at an invalid index` |
| `[1, 2][-1]` | error: `Tried to access a tuple or string at an invalid index` |
| `a = [1]; a[0] = 2` | error: `Cannot assign to a member of a list.` |

`f x[0]` calls `f` with a member of `x`. `f(x)[0]` is a member of what `f` gives. A name before a square
bracket is always a list, so a function that takes a list in square brackets needs round ones too:
`len([1, 2])`.

### `decimal`

`+`, `-`, `*`, `/`, `%`, and `^` with an integer, calculate with floats as with the decimal numbers that are
written. That is exact for numbers of up to 15 digits, of them up to 22 after the point. A result with more digits
is rounded.

| Expression | Result |
|---|---|
| `0.1 + 0.2` | `0.3` |
| `0.1 + 0.2 == 0.3` | `true` |
| `1.005 * 100` | `100.5` |
| `1.1 ^ 2` | `1.21` |
| `1.0 / 3` | `0.3333333333333333` |
| `1 / 4` | `0` |

### `join_values`

`+` joins a string with a value of any other type, written as `str::from` writes it.

| Expression | Result |
|---|---|
| `"order " + 7` | `"order 7"` |
| `0.5 + "%"` | `"0.5%"` |
| `1 + 2 + " items"` | `"3 items"` |
| `"ready: " + (1 < 2)` | `"ready: true"` |

### `characters`

`len` and `str::substring` count characters, not bytes.

| Expression | Result |
|---|---|
| `len("naïve")` | `5` |
| `str::substring("naïve", 2, 4)` | `"ïv"` |
| `str::substring("é", 0, 1)` | `"é"` |
| `str::substring("é", 0, 2)` | error: `Tried to access a tuple or string at an invalid index` |

### `short_names`

A function whose name starts with `math::` or `str::` can be called without that too.

| Expression | Result |
|---|---|
| `sqrt(16)` | `4.0` |
| `math::sqrt(16)` | `4.0` |
| `to_uppercase(trim(" Ada "))` | `"ADA"` |

### `rust_numbers`

Numbers as Rust writes them: `_` between digits, and integers in base 2 and 8, as well as 16. Without this
setting these are names.

| Expression | Result |
|---|---|
| `1_000 * 2` | `2000` |
| `1_000.5` | `1000.5` |
| `0b1010` | `10` |
| `0o17` | `15` |
| `0xff_ff` | `65535` |

### `untyped_variables`

An assignment can give a variable a value of another type.

| Expression | Result |
|---|---|
| `a = 5; a = "five"; a` | `"five"` |
| `n = 1; n += 0.5; n` | `1.5` |

### `strict`

An expression that no values can make work does not compile. Without this setting these are errors of the
evaluation, if it gets there.

| Expression | Result |
|---|---|
| `1 > 2 \|\| pirce > 10` | error: `Variable identifier is not bound to anything by context: "pirce".` |
| `if(true, 1, tax(2))` | error: `Function identifier is not bound to anything by context: "tax".` |
| `total = 1_000` | error: `Not a number: "1_000".` |
| `2 *` | error: `An operator expected 2 arguments, but got 1.` |
| `a + 1; a = 2` | error: `Variable identifier is not bound to anything by context: "a".` |

### `locate_errors`

An error says where it is, in bytes from the start of the text. For an evaluation that is the smallest part
of the expression that fails by itself.

| Expression | Result |
|---|---|
| `2 * (1 / 0)` | error: `Error dividing 1 / 0 (at 5..10)` |
| `2 * (1 + 3` | error: `Found an unmatched opening parenthesis '('. (at 4..5)` |

### `integer_min_max`

The smallest and the largest integer take part in `max` and `min`, as in evalexpr. That only shows with floats
beyond them, and with a list that is empty.

| Expression | Result |
|---|---|
| `max(-1.0e30, -2.0e30)` | `-9223372036854775808` |
| `min(3, 1.5, 2)` | `1.5` |
