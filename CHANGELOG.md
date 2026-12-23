# Changelog

## 0.1.0 (2026-12-23)

The first version: evalexpr 11.3.1's language, compiled once, with values in typed slots and limits on
size, stack and memory. Regular expressions and random numbers are features, off by default.

Settings, also off by default: functions written in Rust, division that gives floats, `&&`, `||` and `if`
that evaluate only what they need, square brackets for lists, variables that change type, mistakes found
when an expression is compiled, errors that say where they are, and other limits.

`min` and `max` differ from evalexpr 11.3.1 for floats too large for an integer, where it gives an integer
that is not in the list.
