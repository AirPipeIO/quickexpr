# Changelog

## 0.2.1 (unreleased)

- With `short_circuit`, a list chosen by an `if` whose test is known, `len(if(true, (1, 2), 0))`, was given to the
  function as separate arguments, and `if(true, a[0], 0)[1]` read the wrong item. Both are one value now, as without the
  setting.
- With `short_circuit`, `yes && if(yes, 5, a || b)` gave `5`, and is the error now that `yes && 5` is.

## 0.2.0 (2026-12-24)

Everything that 0.1.0 has works as before. Only the limit for patterns is another one, see below.

Values:

- `Expr::eval_with` looks names up in a `Source`: `Variables`, a map, a list of pairs, a closure or a type of your
  own. `Expr::eval_mut` keeps what the expression assigns. `eval`, `eval_with` and `eval_mut` do it in one call.
- `ToValue` and `FromValue` convert from and to the types of Rust, and `Function::typed` takes a function with typed
  arguments. `Value::to_text` is a value as text.
- `Expr::eval_floats` evaluates floats to a float, and `Expr::eval_columns` whole columns of them.
- The feature `serde` reads and writes `Expr`, `Value` and `Variables`, and makes `Variables` of any struct.

Expressions:

- `Compiler::evalexpr_11` gives the answers of evalexpr 11 where the defaults differ. `MIGRATING.md` shows how to
  change over from it.
- New settings: `constants`, `builtins`, `short_names`, `late_names`, `decimal`, `join_values`, `characters`,
  `rust_numbers`, `integer_min_max`, `max_nesting` and `max_held_bytes`.
- `Compiler::check` finds mistakes from the types that the variables have, before there are any values, and says which
  types the result can have.
- `Expr::identifiers` lists the names in an expression, `Compiler::rename` changes them, and `Expr::syntax` gives its
  terms as a tree. `Expr::text` is the text it was compiled from.
- `Error::show` underlines the part of the text that an error is about.
- A pattern is limited by the memory it takes once it is compiled, no longer by its length. If one that comes from a
  value takes too much, the error is `Error::TooLarge`, where 0.1.0 had `Error::InvalidRegex`.
- `math::asinh(0)` is `0` on Windows too, where it was `-0`.

Speed: compiling and evaluating take less time and memory, and both take time in proportion to the length of the
expression, however long it is. `contains` takes as long for a thousand members as for sixteen, if the expression writes
the list.

## 0.1.0 (2026-12-23)

The first version: evalexpr 11.3.1's language, compiled once, with values in typed slots and limits on
size, stack and memory. Regular expressions and random numbers are features, off by default.

Settings, also off by default: functions written in Rust, division that gives floats, `&&`, `||` and `if`
that evaluate only what they need, square brackets for lists, variables that change type, mistakes found
when an expression is compiled, errors that say where they are, and other limits.

`min` and `max` differ from evalexpr 11.3.1 for floats too large for an integer, where it gives an integer
that is not in the list.
