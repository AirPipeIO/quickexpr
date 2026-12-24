//! The examples in LANGUAGE.md, evaluated, and its list of functions, compared with the crate's.

use quickexpr::{Compiler, Value};
use std::collections::BTreeSet;

const LANGUAGE: &str = include_str!("../LANGUAGE.md");

/// The cells of a table's row, with `\|` as the `|` it stands for.
fn cells(line: &str) -> Option<Vec<String>> {
    let inner = line.trim().strip_prefix('|')?.strip_suffix('|')?;
    Some(inner.replace("\\|", "\0").split('|').map(|cell| cell.trim().replace('\0', "|")).collect())
}

fn code(cell: &str) -> &str {
    cell.strip_prefix('`').and_then(|c| c.strip_suffix('`')).unwrap_or_else(|| panic!("not code: {cell}"))
}

/// A value as the document writes it: as the language does, and a float always with its point.
fn written(value: &Value<'_>) -> String {
    match value {
        Value::Float(f) => format!("{f:?}"),
        v => v.to_string(),
    }
}

/// Whether two floats differ in the last digit or two at most, as platforms do in `math::` functions.
fn nearly(got: &str, want: &str) -> bool {
    match (got.parse::<f64>(), want.parse::<f64>()) {
        (Ok(got), Ok(want)) => (got - want).abs() <= 4.0 * f64::EPSILON * want.abs().max(1.0),
        _ => false,
    }
}

/// The compiler that the examples under a heading are for: a setting has a heading of its own.
fn compiler(heading: &str) -> Compiler<'static> {
    let plain = Compiler::new();
    match heading.trim_matches('`') {
        "float_division" => plain.float_division(),
        "short_circuit" => plain.short_circuit(),
        "square_brackets" => plain.square_brackets(),
        "decimal" => plain.decimal(),
        "join_values" => plain.join_values(),
        "characters" => plain.characters(),
        "rust_numbers" => plain.rust_numbers(),
        "short_names" => plain.short_names(),
        "integer_min_max" => plain.integer_min_max(),
        "untyped_variables" => plain.untyped_variables(),
        "strict" => plain.strict(),
        "locate_errors" => plain.locate_errors(),
        _ if heading.contains('`') => panic!("no such setting: {heading}"),
        _ => plain,
    }
}

#[test]
fn every_example_gives_what_it_says() {
    let (mut columns, mut checked) = (None, 0);
    let mut with = Compiler::new();
    for line in LANGUAGE.lines() {
        if let Some(heading) = line.strip_prefix("### ") {
            with = compiler(heading);
        }
        let Some(row) = cells(line) else {
            columns = None;
            continue;
        };
        let at = |name: &str| row.iter().position(|cell| cell == name);
        if let (Some(example), Some(result)) = (at("Expression").or(at("Example")), at("Result")) {
            columns = Some((example, result));
            continue;
        }
        let Some((example, result)) = columns.filter(|_| !row[0].starts_with("---")) else { continue };
        let text = code(&row[example]);
        if text.contains("str::regex_") && !cfg!(feature = "regex") || text.contains("random") && !cfg!(feature = "rand") {
            continue;
        }
        let got = with.compile(text).and_then(|e| e.eval(&[]).map(Value::into_owned));
        let (got, want) = match row[result].strip_prefix("error: ") {
            Some(want) => (got.expect_err(text).to_string(), code(want)),
            None => (written(&got.unwrap_or_else(|e| panic!("{text}: {e}"))), code(&row[result])),
        };
        assert!(got == want || text.starts_with("math::") && nearly(&got, want), "{text}: {got}, not {want}");
        checked += 1;
    }
    assert!(checked > 135, "only {checked} examples found");
}

/// A function that is added, renamed or left out of the document fails here.
#[test]
fn every_function_is_documented() {
    let documented: BTreeSet<&str> = LANGUAGE
        .lines()
        .skip_while(|line| *line != "## Functions")
        .skip(1)
        .take_while(|line| !line.starts_with("## "))
        .filter_map(|line| line.strip_prefix("| `")?.split_once('(').map(|(name, _)| name))
        .filter(|name| name.chars().all(|c| c.is_alphanumeric() || "_:".contains(c)))
        .collect();
    // A line of the table is `Name "name" kind,`. A name with a space is none that an expression can write.
    let table = include_str!("../src/builtin.rs").split_once("\nbuiltins! {\n").unwrap().1;
    let exist: BTreeSet<&str> = table
        .lines()
        .take_while(|line| *line != "}")
        .filter_map(|line| line.trim_start().split('"').rev().nth(1))
        .filter(|name| !name.contains(' '))
        .collect();
    assert_eq!(documented, exist);
}
