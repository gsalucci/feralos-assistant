//! Reading the ursine sources with `syn`: only what the types themselves cannot tell (doc
//! comments, field order, which module serves a variant, the `is_destructive` list). Whether a
//! name or a shape is valid is decided by `ursine_api` in `lib.rs`, never here.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use serde_json::json;
use syn::visit::Visit;
use syn::{
    Attribute, Expr, Fields, GenericArgument, Item, ItemEnum, ItemStruct, Pat, PathArguments, Type,
};

use crate::ty::{Field, Ty};

pub(crate) fn parse(path: &Path) -> Result<syn::File, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    syn::parse_file(&text).map_err(|e| format!("{}: {e}", path.display()))
}

/// The doc comment lines joined with one space.
pub(crate) fn doc(attrs: &[Attribute]) -> String {
    let lines: Vec<String> = attrs
        .iter()
        .filter(|a| a.path().is_ident("doc"))
        .filter_map(|a| match &a.meta {
            syn::Meta::NameValue(nv) => match &nv.value {
                Expr::Lit(syn::ExprLit {
                    lit: syn::Lit::Str(s),
                    ..
                }) => Some(s.value()),
                _ => None,
            },
            _ => None,
        })
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .collect();
    lines.join(" ")
}

/// `#[serde(key = "value")]` and bare `#[serde(key)]` items, as `(key, value)`.
fn serde_items(attrs: &[Attribute]) -> Vec<(String, Option<String>)> {
    let mut out = Vec::new();
    for a in attrs.iter().filter(|a| a.path().is_ident("serde")) {
        // A malformed attribute is the compiler's to report; ursine-api builds.
        let _ = a.parse_nested_meta(|meta| {
            let key = meta
                .path
                .get_ident()
                .map(ToString::to_string)
                .unwrap_or_default();
            let value = if meta.input.peek(syn::Token![=]) {
                Some(meta.value()?.parse::<syn::LitStr>()?.value())
            } else {
                None
            };
            out.push((key, value));
            Ok(())
        });
    }
    out
}

fn serde_value(attrs: &[Attribute], key: &str) -> Option<String> {
    serde_items(attrs)
        .into_iter()
        .find(|(k, _)| k == key)
        .and_then(|(_, v)| v)
}

fn serde_has(attrs: &[Attribute], key: &str) -> bool {
    serde_items(attrs).iter().any(|(k, _)| k == key)
}

pub(crate) fn snake(camel: &str) -> String {
    let mut out = String::new();
    for (i, c) in camel.chars().enumerate() {
        if c.is_ascii_uppercase() && i > 0 {
            out.push('_');
        }
        out.push(c.to_ascii_lowercase());
    }
    out
}

/// The wire name of an enum variant under the enum's `rename_all`.
pub(crate) fn wire_name(
    enum_attrs: &[Attribute],
    variant: &syn::Variant,
) -> Result<String, String> {
    if let Some(r) = serde_value(&variant.attrs, "rename") {
        return Ok(r);
    }
    match serde_value(enum_attrs, "rename_all").as_deref() {
        Some("snake_case") => Ok(snake(&variant.ident.to_string())),
        None => Ok(variant.ident.to_string()),
        Some(other) => Err(format!("unsupported rename_all {other}")),
    }
}

/// Every enum and struct of `ursine-api`, by name.
pub(crate) struct Defs {
    enums: HashMap<String, ItemEnum>,
    structs: HashMap<String, ItemStruct>,
}

impl Defs {
    pub fn load(api_src: &Path) -> Result<Self, String> {
        let mut defs = Defs {
            enums: HashMap::new(),
            structs: HashMap::new(),
        };
        let entries =
            std::fs::read_dir(api_src).map_err(|e| format!("{}: {e}", api_src.display()))?;
        for entry in entries {
            let path = entry.map_err(|e| e.to_string())?.path();
            if path.extension().is_some_and(|x| x == "rs") {
                let items = parse(&path)?.items;
                let items = [items.clone(), expand_booster(&items)?].concat();
                for item in items {
                    match item {
                        Item::Enum(e) => {
                            defs.enums.insert(e.ident.to_string(), e);
                        }
                        Item::Struct(s) => {
                            defs.structs.insert(s.ident.to_string(), s);
                        }
                        _ => {}
                    }
                }
            }
        }
        Ok(defs)
    }

    pub fn enum_named(&self, name: &str) -> Result<&ItemEnum, String> {
        self.enums
            .get(name)
            .ok_or_else(|| format!("no enum {name} in ursine-api"))
    }

    /// The shape of a type as written in a field.
    pub fn resolve(&self, ty: &Type) -> Result<Ty, String> {
        let Type::Path(p) = ty else {
            return Err(format!("unsupported type {}", render(ty)));
        };
        let seg = p.path.segments.last().ok_or("empty type path")?;
        let name = seg.ident.to_string();
        let arg = || -> Result<Ty, String> {
            let PathArguments::AngleBracketed(a) = &seg.arguments else {
                return Err(format!("{name} without a type argument"));
            };
            match a.args.first() {
                Some(GenericArgument::Type(t)) => self.resolve(t),
                _ => Err(format!("{name} without a type argument")),
            }
        };
        Ok(match name.as_str() {
            "String" => Ty::Str,
            "bool" => Ty::Bool,
            "u32" => Ty::U32,
            "u64" => Ty::U64,
            "Value" => Ty::Any,
            "Option" => Ty::Opt(Box::new(arg()?)),
            "Vec" => Ty::List(Box::new(arg()?)),
            "Box" => arg()?,
            _ => self.named(&name)?,
        })
    }

    fn named(&self, name: &str) -> Result<Ty, String> {
        if let Some(e) = self.enums.get(name) {
            // shortcut: TriState has hand-written serde, so its wire values are not in the source
            // as variants; the differential test in tests/ catches a change. Upgrade: never.
            if !derives(&e.attrs, "Serialize") {
                return match name {
                    "TriState" => Ok(Ty::Enum(vec![json!("auto"), json!(true), json!(false)])),
                    _ => Err(format!(
                        "{name} has hand-written serde and no entry in toolgen"
                    )),
                };
            }
            if let Some(tag) = serde_value(&e.attrs, "tag") {
                let mut variants = Vec::new();
                for v in &e.variants {
                    variants.push((wire_name(&e.attrs, v)?, self.fields(&v.fields)?));
                }
                return Ok(Ty::Tagged { tag, variants });
            }
            let mut values = Vec::new();
            for v in &e.variants {
                if !matches!(v.fields, Fields::Unit) {
                    return Err(format!("{name}::{} has fields and no tag", v.ident));
                }
                values.push(json!(wire_name(&e.attrs, v)?));
            }
            return Ok(Ty::Enum(values));
        }
        if let Some(s) = self.structs.get(name) {
            return Ok(Ty::Object(self.fields(&s.fields)?));
        }
        Err(format!("unknown type {name}"))
    }

    /// The named fields in source order. `required` here follows serde's derive rule; for the
    /// action variants the real value is measured with the crate in `lib.rs`.
    pub fn fields(&self, fields: &Fields) -> Result<Vec<Field>, String> {
        let Fields::Named(named) = fields else {
            return Ok(Vec::new());
        };
        named
            .named
            .iter()
            .map(|f| {
                let ident = f.ident.as_ref().ok_or("unnamed field")?.to_string();
                let ty = self.resolve(&f.ty)?;
                let optional = serde_has(&f.attrs, "default") || matches!(ty, Ty::Opt(_));
                Ok(Field {
                    name: serde_value(&f.attrs, "rename").unwrap_or(ident),
                    ty,
                    required: !optional,
                })
            })
            .collect()
    }
}

fn derives(attrs: &[Attribute], name: &str) -> bool {
    attrs
        .iter()
        .filter(|a| a.path().is_ident("derive"))
        .any(|a| {
            let mut found = false;
            let _ = a.parse_nested_meta(|m| {
                found |= m.path.is_ident(name);
                Ok(())
            });
            found
        })
}

/// A type as written, whitespace removed. Paths into `crate::` are reduced to their last name:
/// `crate::logs::LogCursor` is `LogCursor`; `serde_json::Value` stays as it is.
pub(crate) fn render(ty: &Type) -> String {
    let Type::Path(p) = ty else {
        return "?".into();
    };
    let segs = &p.path.segments;
    let from_crate = segs.first().is_some_and(|s| s.ident == "crate");
    let kept: Vec<&syn::PathSegment> = if from_crate {
        segs.iter().next_back().into_iter().collect()
    } else {
        segs.iter().collect()
    };
    kept.iter()
        .map(|s| match &s.arguments {
            PathArguments::AngleBracketed(a) => {
                let args: Vec<String> = a
                    .args
                    .iter()
                    .map(|g| match g {
                        GenericArgument::Type(t) => render(t),
                        _ => "?".into(),
                    })
                    .collect();
                format!("{}<{}>", s.ident, args.join(","))
            }
            _ => s.ident.to_string(),
        })
        .collect::<Vec<_>>()
        .join("::")
}

// -- which module serves a variant ------------------------------------------------------------

fn is_cfg_test(attrs: &[Attribute]) -> bool {
    attrs.iter().any(|a| {
        a.path().is_ident("test")
            || (a.path().is_ident("cfg") && a.meta.to_token_string().contains("test"))
    })
}

trait ToTokenString {
    fn to_token_string(&self) -> String;
}

impl ToTokenString for syn::Meta {
    fn to_token_string(&self) -> String {
        match self {
            syn::Meta::List(l) => l.tokens.to_string(),
            syn::Meta::Path(p) => p.get_ident().map(ToString::to_string).unwrap_or_default(),
            syn::Meta::NameValue(_) => String::new(),
        }
    }
}

/// Variant names a pattern mentions: `A`, `X::A`, `A { .. }`, `A(..)`, alternatives.
fn pat_names(pat: &Pat, out: &mut Vec<String>) {
    match pat {
        Pat::Or(o) => o.cases.iter().for_each(|c| pat_names(c, out)),
        Pat::Paren(p) => pat_names(&p.pat, out),
        Pat::Reference(r) => pat_names(&r.pat, out),
        Pat::Ident(i) => out.push(i.ident.to_string()),
        Pat::Path(p) => out.extend(p.path.segments.last().map(|s| s.ident.to_string())),
        Pat::Struct(s) => out.extend(s.path.segments.last().map(|s| s.ident.to_string())),
        Pat::TupleStruct(s) => out.extend(s.path.segments.last().map(|s| s.ident.to_string())),
        Pat::Tuple(t) => t.elems.iter().for_each(|e| pat_names(e, out)),
        _ => {}
    }
}

/// Collects, from the non-test match arms of a file, the action variants each arm names, and for
/// arms of the form `(ModuleId::M, <variants>)` the module `M`.
#[derive(Default)]
struct Arms {
    /// `(module, variant)` pairs from `(ModuleId::M, Action::V)` arms.
    routed: Vec<(String, String)>,
    /// Every variant named in any arm.
    named: Vec<String>,
}

impl<'ast> Visit<'ast> for Arms {
    fn visit_item_mod(&mut self, m: &'ast syn::ItemMod) {
        if !is_cfg_test(&m.attrs) {
            syn::visit::visit_item_mod(self, m);
        }
    }

    fn visit_item_fn(&mut self, f: &'ast syn::ItemFn) {
        if !is_cfg_test(&f.attrs) {
            syn::visit::visit_item_fn(self, f);
        }
    }

    fn visit_arm(&mut self, arm: &'ast syn::Arm) {
        let mut names = Vec::new();
        pat_names(&arm.pat, &mut names);
        if let Pat::Tuple(t) = &arm.pat {
            if let (Some(Pat::Path(first)), Some(second)) = (t.elems.first(), t.elems.iter().nth(1))
            {
                let is_module =
                    first.path.segments.len() == 2 && first.path.segments[0].ident == "ModuleId";
                if is_module {
                    let module = first.path.segments[1].ident.to_string();
                    let mut vs = Vec::new();
                    pat_names(second, &mut vs);
                    self.routed
                        .extend(vs.into_iter().map(|v| (module.clone(), v)));
                }
            }
        }
        self.named.extend(names);
        syn::visit::visit_arm(self, arm);
    }
}

fn rust_files(path: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    if path.is_dir() {
        let entries = std::fs::read_dir(path).map_err(|e| format!("{}: {e}", path.display()))?;
        for e in entries {
            rust_files(&e.map_err(|e| e.to_string())?.path(), out)?;
        }
    } else if path.extension().is_some_and(|x| x == "rs") {
        out.push(path.to_path_buf());
    }
    Ok(())
}

fn scan(paths: &[PathBuf]) -> Result<Arms, String> {
    let mut arms = Arms::default();
    for p in paths {
        arms.visit_file(&parse(p)?);
    }
    Ok(arms)
}

/// The module that serves each variant (Rust identifier to wire name of the module): the
/// `(ModuleId::M, Action::V)` arms of the daemon's `handle` and of the configuration dispatch,
/// and the arms of each other module's handler (`modules/<wire name>` directory or `.rs` file).
/// A variant named by two modules is an error; a variant named by none is absent from the map.
pub(crate) fn served(
    core: &Path,
    modules: &[String],
    variants: &BTreeSet<String>,
) -> Result<HashMap<String, String>, String> {
    let mut map: HashMap<String, String> = HashMap::new();
    let mut claim = |variant: &str, module: &str| -> Result<(), String> {
        if !variants.contains(variant) {
            return Ok(());
        }
        match map.insert(variant.to_string(), module.to_string()) {
            Some(prev) if prev != module => {
                Err(format!("{variant} is served by {prev} and {module}"))
            }
            _ => Ok(()),
        }
    };
    let routed = scan(&[core.join("modules/mod.rs"), core.join("dispatch.rs")])?;
    for (module, variant) in &routed.routed {
        claim(variant, &snake(module))?;
    }
    for module in modules {
        let dir = core.join("modules").join(module);
        let file = core.join("modules").join(format!("{module}.rs"));
        let mut paths = Vec::new();
        if dir.is_dir() {
            rust_files(&dir, &mut paths)?;
        } else if file.is_file() {
            paths.push(file);
        } else {
            continue; // system, config and capabilities have no handler of their own
        }
        for variant in scan(&paths)?.named {
            claim(&variant, module)?;
        }
    }
    Ok(map)
}

// -- ursinectl's destructive list -------------------------------------------------------------

#[derive(Default)]
struct Destructive {
    names: Vec<String>,
}

impl<'ast> Visit<'ast> for Destructive {
    fn visit_macro(&mut self, m: &'ast syn::Macro) {
        if m.path.is_ident("matches") {
            let parsed = syn::parse::Parser::parse2(
                |input: syn::parse::ParseStream<'_>| {
                    input.parse::<Expr>()?;
                    input.parse::<syn::Token![,]>()?;
                    Pat::parse_multi_with_leading_vert(input)
                },
                m.tokens.clone(),
            );
            if let Ok(pat) = parsed {
                pat_names(&pat, &mut self.names);
            }
        }
    }

    // `if let Action::X { .. } = action { .. }`: destructive for some argument values.
    fn visit_expr_let(&mut self, l: &'ast syn::ExprLet) {
        pat_names(&l.pat, &mut self.names);
    }
}

/// The variants `ursinectl`'s `is_destructive` can answer true for.
pub(crate) fn destructive(cli: &Path) -> Result<BTreeSet<String>, String> {
    let file = parse(cli)?;
    let f = file
        .items
        .iter()
        .find_map(|i| match i {
            Item::Fn(f) if f.sig.ident == "is_destructive" => Some(f),
            _ => None,
        })
        .ok_or("no is_destructive in ursinectl")?;
    let mut d = Destructive::default();
    d.visit_item_fn(f);
    if d.names.is_empty() {
        return Err("is_destructive names no variant".into());
    }
    Ok(d.names.into_iter().collect())
}

// -- structs made by a macro ------------------------------------------------------------------

/// `booster.rs` declares `BoosterConfig` and `BoosterConfigPatch` through one `macro_rules!`
/// template. Rebuild each invocation as the plain struct it expands to, by substituting the
/// template's three holes, so the field list is read from the source and not copied here.
fn expand_booster(items: &[Item]) -> Result<Vec<Item>, String> {
    let template = items.iter().find_map(|i| match i {
        Item::Macro(m) if m.ident.as_ref().is_some_and(|n| n == "booster_struct") => Some(m),
        _ => None,
    });
    let Some(template) = template else {
        return Ok(Vec::new());
    };
    let body = template.mac.tokens.to_string();
    // The transcriber is the last `{ ... }` group of the rule: `=> { <struct> }`.
    let transcriber = body
        .split_once("=> {")
        .ok_or("no transcriber in booster_struct")?
        .1;
    let transcriber = transcriber
        .rsplit_once('}')
        .ok_or("no end of transcriber")?
        .0;
    let mut out = Vec::new();
    for item in items {
        let Item::Macro(m) = item else { continue };
        if !m.mac.path.is_ident("booster_struct") || m.ident.is_some() {
            continue;
        }
        let parsed = syn::parse::Parser::parse2(
            |input: syn::parse::ParseStream<'_>| {
                let _meta = input.call(Attribute::parse_outer)?;
                let name: syn::Ident = input.parse()?;
                let (before, after);
                let b;
                syn::braced!(b in input);
                before = b.parse::<proc_macro2::TokenStream>()?;
                let a;
                syn::braced!(a in input);
                after = a.parse::<proc_macro2::TokenStream>()?;
                Ok((name, before, after))
            },
            m.mac.tokens.clone(),
        )
        .map_err(|e| format!("booster_struct invocation: {e}"))?;
        let (name, before, after) = parsed;
        let text = transcriber
            .replace("$ (# [$ meta]) *", "")
            .replace("$ name", &name.to_string())
            .replace("$ ($ before) *", &before.to_string())
            .replace("$ ($ after) *", &after.to_string());
        let s: ItemStruct = syn::parse_str(&text).map_err(|e| format!("expanded {name}: {e}"))?;
        out.push(Item::Struct(s));
    }
    Ok(out)
}
