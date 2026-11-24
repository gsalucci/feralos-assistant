//! The shape of a parameter type, and the JSON schema and example value built from it.
//!
//! The schemas are as strict as the ursine types: closed enums, required fields, no extra
//! fields, integers with the bounds of their Rust type (except the upper bound of `u64`, see
//! `Ty::schema`). Only the subset of JSON schema that
//! llama.cpp turns into a grammar is used (object, properties, required, enum, const, oneOf,
//! anyOf, array, string, integer, boolean, null).

use serde_json::{json, Map, Value};

#[derive(Debug, Clone)]
pub(crate) enum Ty {
    Str,
    Bool,
    U32,
    U64,
    /// `serde_json::Value`: any JSON value.
    Any,
    Opt(Box<Ty>),
    List(Box<Ty>),
    /// A closed set of wire values.
    Enum(Vec<Value>),
    /// An enum with an internal tag: `{"<tag>": "<variant>", <fields>}`.
    Tagged {
        tag: String,
        variants: Vec<(String, Vec<Field>)>,
    },
    Object(Vec<Field>),
}

#[derive(Debug, Clone)]
pub(crate) struct Field {
    pub name: String,
    pub ty: Ty,
    /// False for `Option<_>` and `#[serde(default)]` fields.
    pub required: bool,
}

impl Ty {
    pub fn schema(&self) -> Value {
        match self {
            Ty::Str => json!({"type": "string"}),
            Ty::Bool => json!({"type": "boolean"}),
            Ty::U32 => json!({"type": "integer", "minimum": 0, "maximum": u32::MAX}),
            // No "maximum": llama.cpp reads bounds as signed 64-bit integers, so `u64::MAX` became
            // -1 and the grammar allowed one digit only. ursine checks the upper bound on read.
            Ty::U64 => json!({"type": "integer", "minimum": 0}),
            Ty::Any => json!({}),
            Ty::Opt(t) => json!({"anyOf": [t.schema(), {"type": "null"}]}),
            Ty::List(t) => json!({"type": "array", "items": t.schema()}),
            Ty::Enum(values) => json!({"enum": values}),
            Ty::Tagged { tag, variants } => {
                let branches: Vec<Value> = variants
                    .iter()
                    .map(|(name, fields)| object_schema(Some((tag, name)), field_props(fields)))
                    .collect();
                json!({"oneOf": branches})
            }
            Ty::Object(fields) => object_schema(None, field_props(fields)),
        }
    }

    /// A value that deserializes for this type (the first variant for enums).
    pub fn example(&self) -> Value {
        match self {
            Ty::Str => json!("example"),
            Ty::Bool => json!(true),
            Ty::U32 | Ty::U64 => json!(1),
            Ty::Any => json!({}),
            Ty::Opt(t) => t.example(),
            Ty::List(_) => json!([]),
            Ty::Enum(values) => values[0].clone(),
            Ty::Tagged { tag, variants } => {
                let (name, fields) = &variants[0];
                let mut m = Map::new();
                m.insert(tag.clone(), json!(name));
                for f in fields.iter().filter(|f| f.required) {
                    m.insert(f.name.clone(), f.ty.example());
                }
                Value::Object(m)
            }
            Ty::Object(fields) => {
                let m = fields
                    .iter()
                    .filter(|f| f.required)
                    .map(|f| (f.name.clone(), f.ty.example()));
                Value::Object(m.collect())
            }
        }
    }
}

/// A closed object: the tag (if any) as a constant first, then the fields in order.
pub(crate) fn object_schema(
    tag: Option<(&str, &str)>,
    props: impl IntoIterator<Item = (String, Value, bool)>,
) -> Value {
    let mut properties = Map::new();
    let mut required = Vec::new();
    if let Some((key, value)) = tag {
        properties.insert(key.to_string(), json!({"const": value}));
        required.push(json!(key));
    }
    for (name, schema, is_required) in props {
        if is_required {
            required.push(json!(name));
        }
        properties.insert(name, schema);
    }
    let mut obj = Map::new();
    obj.insert("type".into(), json!("object"));
    obj.insert("properties".into(), Value::Object(properties));
    if !required.is_empty() {
        obj.insert("required".into(), Value::Array(required));
    }
    obj.insert("additionalProperties".into(), json!(false));
    Value::Object(obj)
}

pub(crate) fn field_props(fields: &[Field]) -> impl Iterator<Item = (String, Value, bool)> + '_ {
    fields
        .iter()
        .map(|f| (f.name.clone(), f.ty.schema(), f.required))
}
