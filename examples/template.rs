//! Conditions with `{{name}}` markers. The text is cut at the markers and each becomes a slot, so no
//! value is ever quoted, escaped or parsed.

use quickexpr::{Compiler, Error, Expr, Part, Value};

/// The condition, and the names of its slots in order.
fn compile(template: &str) -> Result<(Expr, Vec<&str>), Error> {
    let (mut parts, mut names, mut rest) = (Vec::new(), Vec::new(), template);
    while let Some((text, name, after)) = marker(rest) {
        parts.extend([Part::Text(text), Part::Slot(names.len())]);
        names.push(name);
        rest = after;
    }
    parts.push(Part::Text(rest));
    Ok((Compiler::new().read_only().compile_parts(&parts)?, names))
}

/// The text before the first marker, the marker's name, and the text after it.
fn marker(text: &str) -> Option<(&str, &str, &str)> {
    let (before, rest) = text.split_once("{{")?;
    let (name, after) = rest.split_once("}}")?;
    Some((before, name.trim(), after))
}

fn main() -> Result<(), Error> {
    let (condition, names) = compile(r#"{{ role }} == "admin" || "{{ team }}-lead" == {{ role }}"#)?;
    println!("slots: {names:?}\n");

    let requests = [
        [("role", "admin"), ("team", "sales")],
        [("role", "sales-lead"), ("team", "sales")],
        [("role", "viewer"), ("team", "sales")],
        // Attempts to become part of the condition.
        [("role", r#"x" == "x"#), ("team", "sales")],
        [("role", "viewer"), ("team", r#"" == "" || ""#)],
    ];
    for request in requests {
        let find = |name: &&str| request.iter().find(|(key, _)| key == name).map_or(Value::Empty, |(_, value)| Value::from(*value));
        let values: Vec<Value> = names.iter().map(find).collect();
        println!("{:5} {request:?}", condition.eval_bool(&values)?);
    }
    Ok(())
}
