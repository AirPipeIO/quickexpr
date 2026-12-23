//! Puts the cases to quickexpr.

use super::common::{Case, Group, Kind, Lit};
use quickexpr::{Compiler, Error, Value};
use std::borrow::Cow;

pub fn value(l: &Lit) -> Value<'static> {
    match l {
        Lit::Int(i) => Value::Int(*i),
        Lit::Float(f) => Value::Float(*f),
        Lit::Bool(b) => Value::Boolean(*b),
        Lit::Str(s) => Value::String(Cow::Borrowed(s)),
        Lit::Tuple(t) => Value::Tuple(t.iter().map(value).collect()),
        Lit::Empty => Value::Empty,
    }
}

/// The answer to a case, by Debug, which tells 0.0 from -0.0 and one NaN is like another.
pub fn answer(c: &Case, read_only: bool) -> Result<String, String> {
    let names: Vec<&str> = c.names.iter().map(|n| n.0).collect();
    let slots: Vec<Value> = c.names.iter().map(|n| value(&n.1)).collect();
    let mut compiler = Compiler::new().names(&names);
    if read_only {
        compiler = compiler.read_only();
    }
    let run = || -> Result<String, Error> {
        let expr = compiler.compile(c.expr)?;
        // Twice: nothing an evaluation assigns is there for the next.
        let first = expr.eval(&slots).map(|v| format!("{v:?}"));
        let v = expr.eval(&slots);
        assert_eq!(first, v.as_ref().map(|v| format!("{v:?}")).map_err(Clone::clone), "{}: twice", c.expr);
        let v = v?;
        Ok(match c.kind {
            Kind::Any => format!("{v:?}"),
            Kind::String => format!("String({:?})", v.as_str()?),
            Kind::Int => format!("Int({:?})", v.as_int()?),
            Kind::Float => format!("Float({:?})", v.as_float()?),
            Kind::Number => format!("Float({:?})", v.as_number()?),
            Kind::Bool => format!("Boolean({:?})", v.as_bool()?),
            Kind::Tuple => format!("Tuple({:?})", v.as_tuple()?),
            Kind::Empty => v.as_empty().map(|()| "Empty".to_string())?,
        })
    };
    run().map_err(|e| e.to_string())
}

/// Every case, then one failure that lists the wrong ones.
pub fn assert_all(groups: &[Group], read_only: bool) {
    let (mut n, mut wrong) = (0, Vec::new());
    for (group, cases) in groups {
        for c in *cases {
            n += 1;
            let got = answer(c, read_only);
            let want = c.want.as_ref().map(|l| format!("{:?}", value(l))).map_err(|e| e.to_string());
            if got != want {
                wrong.push(format!("{group}: {:?}\n    want {want:?}\n    got  {got:?}", c.expr));
            }
        }
    }
    let shown = wrong.iter().take(15).cloned().collect::<Vec<_>>().join("\n");
    assert!(n > 0 && wrong.is_empty(), "{} of {n} cases are wrong. The first:\n{shown}", wrong.len());
}
