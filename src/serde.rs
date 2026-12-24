//! Reading and writing with serde.

use crate::{Compiler, Error, Expr, Value, Variables};
use serde::de::{self, DeserializeSeed, Deserializer, MapAccess, SeqAccess, Visitor};
use serde::ser::{self, Serialize, SerializeMap, Serializer};
use serde::Deserialize;
use std::fmt;

/// Most lists inside each other that are written. Writing takes stack for each.
const MOST: usize = 256;

/// A value is written as what it is: a number, a string, a boolean, a list, or nothing.
impl Serialize for Value<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Value::String(text) => serializer.serialize_str(text),
            Value::Float(float) => serializer.serialize_f64(*float),
            Value::Int(int) => serializer.serialize_i64(*int),
            Value::Boolean(boolean) => serializer.serialize_bool(*boolean),
            Value::Empty => serializer.serialize_unit(),
            Value::Tuple(list) if crate::value::nests(list, MOST) => {
                Err(ser::Error::custom(format_args!("more than {MOST} lists inside each other")))
            }
            Value::Tuple(list) => list.serialize(serializer),
        }
    }
}

/// An integer that does not fit becomes a float. A map is no value.
impl<'de> Deserialize<'de> for Value<'static> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        match Data::deserialize(deserializer)?.into_value() {
            Ok(value) => Ok(value),
            Err(_) => Err(de::Error::invalid_type(de::Unexpected::Map, &"a number, a string, a boolean, a list or nothing")),
        }
    }
}

/// The text of the expression. One that was compiled from [`Part`](crate::Part)s with slots has none, and is an
/// error.
impl Serialize for Expr {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self.0.slots.is_empty() {
            true => serializer.serialize_str(self.text()),
            false => Err(ser::Error::custom("an expression with slots cannot be written")),
        }
    }
}

/// Compiled from a string, with [`Compiler::new`]. For other settings see the implementation of
/// `DeserializeSeed` for [`Compiler`].
impl<'de> Deserialize<'de> for Expr {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Compiler::new().deserialize(deserializer)
    }
}

/// Reads a string and compiles it with these settings.
///
/// ```
/// use quickexpr::{Compiler, Expr};
/// use serde::{de::DeserializeSeed, Deserialize, Deserializer};
///
/// #[derive(Deserialize)]
/// struct Discount {
///     #[serde(deserialize_with = "condition")]
///     when: Expr,
///     percent: f64,
/// }
///
/// fn condition<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Expr, D::Error> {
///     Compiler::new().names(&["total", "plan"]).read_only().strict().deserialize(deserializer)
/// }
///
/// let discount: Discount = serde_json::from_str(r#"{ "when": "total > 100 && plan == \"pro\"", "percent": 5 }"#)?;
/// assert!(discount.when.eval_bool(&[120.into(), "pro".into()])?);
///
/// let error = serde_json::from_str::<Discount>(r#"{ "when": "totl > 100", "percent": 5 }"#).err().unwrap();
/// assert!(error.to_string().contains("totl"));
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
impl<'de> DeserializeSeed<'de> for Compiler<'_> {
    type Value = Expr;
    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Expr, D::Error> {
        struct Text<'n>(Compiler<'n>);
        impl Visitor<'_> for Text<'_> {
            type Value = Expr;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("an expression")
            }
            fn visit_str<E: de::Error>(self, text: &str) -> Result<Expr, E> {
                self.0.compile(text).map_err(E::custom)
            }
        }
        deserializer.deserialize_str(Text(self))
    }
}

/// A map from the names to the values.
impl Serialize for Variables {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(Some(self.len()))?;
        for (name, value) in self {
            map.serialize_entry(name, value)?;
        }
        map.end()
    }
}

/// From a map. What is in a map inside it gets both names, with a dot between: `{"order": {"price": 5}}` has
/// `order.price`. See [`Variables::from_serialize`].
impl<'de> Deserialize<'de> for Variables {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        match Data::deserialize(deserializer)? {
            Data::Map(map) => Ok(Data::Map(map).into_variables()),
            _ => Err(de::Error::custom("variables are read from a map")),
        }
    }
}

impl Variables {
    /// The fields of a struct, or of anything else that serde writes as a map.
    ///
    /// A field of a field gets both names, with a dot between. A list is a list, unless there are maps in it:
    /// then what is in it is found by its number.
    ///
    /// ```
    /// use quickexpr::Variables;
    /// use serde::Serialize;
    ///
    /// #[derive(Serialize)]
    /// struct Order {
    ///     customer: Customer,
    ///     items: Vec<Item>,
    ///     tags: Vec<String>,
    /// }
    /// #[derive(Serialize)]
    /// struct Customer {
    ///     country: String,
    /// }
    /// #[derive(Serialize)]
    /// struct Item {
    ///     price: f64,
    /// }
    ///
    /// let order = Order {
    ///     customer: Customer { country: "NL".into() },
    ///     items: vec![Item { price: 12.5 }, Item { price: 3.0 }],
    ///     tags: vec!["gift".into(), "express".into()],
    /// };
    /// let variables = Variables::from_serialize(&order)?;
    /// let rule = "customer.country == \"NL\" && items.0.price > 10 && contains(tags, \"gift\")";
    /// assert!(quickexpr::eval_with(rule, &variables)?.as_bool()?);
    /// # Ok::<(), quickexpr::Error>(())
    /// ```
    pub fn from_serialize<T: Serialize + ?Sized>(data: &T) -> Result<Self, Error> {
        match data.serialize(Writer) {
            Ok(data @ Data::Map(_)) => Ok(data.into_variables()),
            Ok(_) => Err("variables are made from a struct or a map".into()),
            Err(Failure(message)) => Err(message.into()),
        }
    }
}

/// What serde reads or writes: values, and maps of them.
enum Data {
    Value(Value<'static>),
    List(Vec<Data>),
    Map(Vec<(String, Data)>),
}

impl Data {
    /// The value, if there is no map in it.
    fn into_value(self) -> Result<Value<'static>, Self> {
        match self {
            Data::Value(value) => Ok(value),
            Data::List(list) if list.iter().all(Data::is_value) => {
                Ok(Value::Tuple(list.into_iter().filter_map(|data| data.into_value().ok()).collect()))
            }
            other => Err(other),
        }
    }

    fn is_value(&self) -> bool {
        match self {
            Data::Value(_) => true,
            Data::List(list) => list.iter().all(Data::is_value),
            Data::Map(_) => false,
        }
    }

    fn into_variables(self) -> Variables {
        let mut variables = Variables::new();
        self.add_to(&mut variables, &mut String::new());
        variables
    }

    /// Add what is in this to the variables, each with its name after `name`.
    fn add_to(self, variables: &mut Variables, name: &mut String) {
        let mut add = |part: &str, data: Data| {
            let before = name.len();
            if before > 0 {
                name.push('.');
            }
            name.push_str(part);
            data.add_to(variables, name);
            name.truncate(before);
        };
        match self.into_value() {
            Ok(value) => drop(variables.insert(name.as_str(), value)),
            Err(Data::Map(map)) => map.into_iter().for_each(|(part, data)| add(&part, data)),
            Err(Data::List(list)) => list.into_iter().enumerate().for_each(|(at, data)| add(&at.to_string(), data)),
            Err(Data::Value(_)) => {}
        }
    }
}

impl<'de> Deserialize<'de> for Data {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Any;
        /// A number, which is a float if it does not fit into an integer.
        macro_rules! numbers {
            ($($visit:ident $type:ty,)*) => {$(
                fn $visit<E>(self, number: $type) -> Result<Data, E> {
                    Ok(Data::Value(i64::try_from(number).map_or(Value::Float(number as f64), Value::Int)))
                }
            )*};
        }
        impl<'de> Visitor<'de> for Any {
            type Value = Data;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a value")
            }
            numbers!(visit_i64 i64, visit_u64 u64, visit_i128 i128, visit_u128 u128,);
            fn visit_f64<E>(self, float: f64) -> Result<Data, E> {
                Ok(Data::Value(Value::Float(float)))
            }
            fn visit_bool<E>(self, boolean: bool) -> Result<Data, E> {
                Ok(Data::Value(Value::Boolean(boolean)))
            }
            fn visit_str<E: de::Error>(self, text: &str) -> Result<Data, E> {
                self.visit_string(text.into())
            }
            fn visit_string<E>(self, text: String) -> Result<Data, E> {
                Ok(Data::Value(text.into()))
            }
            fn visit_unit<E>(self) -> Result<Data, E> {
                Ok(Data::Value(Value::Empty))
            }
            fn visit_none<E: de::Error>(self) -> Result<Data, E> {
                self.visit_unit()
            }
            fn visit_some<D: Deserializer<'de>>(self, deserializer: D) -> Result<Data, D::Error> {
                Data::deserialize(deserializer)
            }
            fn visit_newtype_struct<D: Deserializer<'de>>(self, deserializer: D) -> Result<Data, D::Error> {
                Data::deserialize(deserializer)
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut list: A) -> Result<Data, A::Error> {
                let mut all = Vec::new();
                while let Some(data) = list.next_element()? {
                    all.push(data);
                }
                Ok(Data::List(all))
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Data, A::Error> {
                let mut all = Vec::new();
                while let Some(entry) = map.next_entry()? {
                    all.push(entry);
                }
                Ok(Data::Map(all))
            }
        }
        deserializer.deserialize_any(Any)
    }
}

/// Makes [`Data`] of anything that serde can write.
struct Writer;

/// What a type's own `Serialize` says is wrong.
#[derive(Debug)]
struct Failure(String);

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for Failure {}
impl ser::Error for Failure {
    fn custom<T: fmt::Display>(message: T) -> Self {
        Failure(message.to_string())
    }
}

/// The name for the key of a map.
fn key<T: Serialize + ?Sized>(key: &T) -> Result<String, Failure> {
    match key.serialize(Writer)? {
        Data::Value(Value::String(text)) => Ok(text.into_owned()),
        Data::Value(value) => Ok(value.to_string()),
        _ => Err(Failure("a list or a map cannot be a name".into())),
    }
}

macro_rules! write_numbers {
    ($($write:ident $type:ty,)*) => {$(
        fn $write(self, number: $type) -> Result<Data, Failure> {
            Ok(Data::Value(crate::ToValue::into_value(number)))
        }
    )*};
}

impl Serializer for Writer {
    type Ok = Data;
    type Error = Failure;
    type SerializeSeq = List;
    type SerializeTuple = List;
    type SerializeTupleStruct = List;
    type SerializeTupleVariant = List;
    type SerializeMap = Map;
    type SerializeStruct = Map;
    type SerializeStructVariant = Map;

    write_numbers! {
        serialize_bool bool,
        serialize_i8 i8, serialize_i16 i16, serialize_i32 i32, serialize_i64 i64, serialize_i128 i128,
        serialize_u8 u8, serialize_u16 u16, serialize_u32 u32, serialize_u64 u64, serialize_u128 u128,
        serialize_f32 f32, serialize_f64 f64, serialize_char char,
    }
    fn serialize_str(self, text: &str) -> Result<Data, Failure> {
        Ok(Data::Value(text.to_string().into()))
    }
    fn serialize_bytes(self, bytes: &[u8]) -> Result<Data, Failure> {
        Ok(Data::Value(crate::ToValue::into_value(bytes)))
    }
    fn serialize_none(self) -> Result<Data, Failure> {
        self.serialize_unit()
    }
    fn serialize_some<T: Serialize + ?Sized>(self, value: &T) -> Result<Data, Failure> {
        value.serialize(self)
    }
    fn serialize_unit(self) -> Result<Data, Failure> {
        Ok(Data::Value(Value::Empty))
    }
    fn serialize_unit_struct(self, _: &'static str) -> Result<Data, Failure> {
        self.serialize_unit()
    }
    fn serialize_unit_variant(self, _: &'static str, _: u32, variant: &'static str) -> Result<Data, Failure> {
        self.serialize_str(variant)
    }
    fn serialize_newtype_struct<T: Serialize + ?Sized>(self, _: &'static str, value: &T) -> Result<Data, Failure> {
        value.serialize(self)
    }
    fn serialize_newtype_variant<T: Serialize + ?Sized>(
        self,
        _: &'static str,
        _: u32,
        variant: &'static str,
        value: &T,
    ) -> Result<Data, Failure> {
        Ok(Data::Map(vec![(variant.into(), value.serialize(self)?)]))
    }
    fn serialize_seq(self, _: Option<usize>) -> Result<List, Failure> {
        Ok(List { variant: None, list: Vec::new() })
    }
    fn serialize_tuple(self, _: usize) -> Result<List, Failure> {
        self.serialize_seq(None)
    }
    fn serialize_tuple_struct(self, _: &'static str, _: usize) -> Result<List, Failure> {
        self.serialize_seq(None)
    }
    fn serialize_tuple_variant(self, _: &'static str, _: u32, variant: &'static str, _: usize) -> Result<List, Failure> {
        Ok(List { variant: Some(variant), list: Vec::new() })
    }
    fn serialize_map(self, _: Option<usize>) -> Result<Map, Failure> {
        Ok(Map { variant: None, map: Vec::new(), key: String::new() })
    }
    fn serialize_struct(self, _: &'static str, _: usize) -> Result<Map, Failure> {
        self.serialize_map(None)
    }
    fn serialize_struct_variant(self, _: &'static str, _: u32, variant: &'static str, _: usize) -> Result<Map, Failure> {
        Ok(Map { variant: Some(variant), map: Vec::new(), key: String::new() })
    }
}

/// Data under the name of an enum's variant, if it is one.
fn under(variant: Option<&'static str>, data: Data) -> Data {
    match variant {
        Some(variant) => Data::Map(vec![(variant.into(), data)]),
        None => data,
    }
}

struct List {
    variant: Option<&'static str>,
    list: Vec<Data>,
}

struct Map {
    variant: Option<&'static str>,
    map: Vec<(String, Data)>,
    key: String,
}

macro_rules! write_lists {
    ($($trait:ident $write:ident,)*) => {$(
        impl ser::$trait for List {
            type Ok = Data;
            type Error = Failure;
            fn $write<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), Failure> {
                self.list.push(value.serialize(Writer)?);
                Ok(())
            }
            fn end(self) -> Result<Data, Failure> {
                Ok(under(self.variant, Data::List(self.list)))
            }
        }
    )*};
}

write_lists! {
    SerializeSeq serialize_element,
    SerializeTuple serialize_element,
    SerializeTupleStruct serialize_field,
    SerializeTupleVariant serialize_field,
}

macro_rules! write_structs {
    ($($trait:ident)*) => {$(
        impl ser::$trait for Map {
            type Ok = Data;
            type Error = Failure;
            fn serialize_field<T: Serialize + ?Sized>(&mut self, name: &'static str, value: &T) -> Result<(), Failure> {
                self.map.push((name.into(), value.serialize(Writer)?));
                Ok(())
            }
            fn end(self) -> Result<Data, Failure> {
                Ok(under(self.variant, Data::Map(self.map)))
            }
        }
    )*};
}

write_structs!(SerializeStruct SerializeStructVariant);

impl SerializeMap for Map {
    type Ok = Data;
    type Error = Failure;
    fn serialize_key<T: Serialize + ?Sized>(&mut self, name: &T) -> Result<(), Failure> {
        self.key = key(name)?;
        Ok(())
    }
    fn serialize_value<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), Failure> {
        self.map.push((std::mem::take(&mut self.key), value.serialize(Writer)?));
        Ok(())
    }
    fn end(self) -> Result<Data, Failure> {
        Ok(under(self.variant, Data::Map(self.map)))
    }
}
