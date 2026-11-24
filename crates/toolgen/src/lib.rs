//! `toolgen`: reads the ursine checkout and writes the tool list and the answer schemas.
//!
//! Contract: see `docs/designs/stage-0-1-baseline.md`, part 1. Names and shapes are read with
//! `syn` only where the types cannot say them (doc comments, field order, which module serves a
//! variant); every example call is then put through
//! `ursine_api::Action`, so a wrong name or shape is an error here, never a silent guess.

mod read;
mod ty;

use std::collections::BTreeSet;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use ursine_api::catalogue::{Effect, Gate, ACTIONS};
use ursine_api::{Action, ModuleId};

use read::Defs;
use ty::object_schema;

/// One parameter of one action, in the field order of the `ursine_api::Action` variant.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Param {
    pub name: String,
    /// The Rust type as written in `action.rs`, whitespace removed, `crate::` paths reduced to
    /// their last name (`Option<String>`, `u32`, `ServiceOp`, `LogCursor`).
    #[serde(rename = "type")]
    pub ty: String,
    /// True when `ursine_api::Action` fails to deserialize without this field.
    pub required: bool,
    pub doc: String,
    /// A JSON value that deserializes for this parameter (an addition to the plan: without it an
    /// example call cannot be built from an entry for enum and struct typed parameters).
    pub example: Value,
    /// The JSON schema of the parameter's value, as strict as the Rust type (an addition to the
    /// plan: the answer schemas are assembled from it). `null` in lists that predate it.
    #[serde(default)]
    pub schema: Value,
}

/// One entry of `data/tools.json`: one action of one module.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Tool {
    /// Wire name of `ursine_api::ModuleId` (`packages_nix`).
    pub module: String,
    /// The serde tag of the variant (`service_action`).
    pub action: String,
    /// The doc comment of the variant (see [`DESCRIPTIONS`] for the ones that are replaced).
    pub description: String,
    pub params: Vec<Param>,
    /// Name of the first required parameter in `params` order, a group of `exactly_one` counting
    /// as required through its first member; absent without one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub identifying: Option<String>,
    /// True when ursine marks the action destructive for some arguments (`Gate` is not `Never` in
    /// `ursine_api::catalogue`). The owner's additions are not here: `data/destructive-additions.json`.
    pub destructive: bool,
    /// True when ursine classifies the action as reading only (`Effect::ReadOnly`).
    pub read_only: bool,
    /// Parameters of which a call names exactly one (`uid` or `name`): ursine rejects both and
    /// neither. Empty for most actions.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub exactly_one: Vec<String>,
}

/// The whole tool list, in the order `data/tools.json` stores it.
pub type ToolList = Vec<Tool>;

/// Variants of `ursine_api::Action` that the daemon does not serve, left out of the tool list.
/// Each has the source line that proves it. `generate` fails when an entry here is served or when
/// an unserved variant is not listed here.
pub const EXCLUDED: &[(&str, &str)] = &[];

/// Actions whose call names exactly one of several parameters. ursine's catalogue marks every
/// member optional and its handler (`resolve_uid`) rejects both and neither, so neither the types
/// nor the catalogue say it. The doc comment of the first member does (`not both`), and `generate`
/// fails when it stops saying so.
const EXACTLY_ONE: &[(&str, &[&str])] = &[
    ("delete_user", &["uid", "name"]),
    ("set_password", &["uid", "name"]),
    ("set_groups", &["uid", "name"]),
];

/// Descriptions that replace the doc comment: the comment is missing, belongs to another variant,
/// or speaks about the user interface. Each text only restates what the handler or the rest of
/// the comment says.
const DESCRIPTIONS: &[(&str, &str)] = &[
    // No doc comment; written from the handler, which answers `version`, `protocol_version`, `auth`.
    ("status", "Report the daemon version, the protocol version and the authentication method."),
    // Doc comment mentions the interface ("UI shows progress").
    ("search", "Search a registry flake for packages (default `nixpkgs`; slow)."),
    // The comment starts with the one of `reload_firewall`, which has none of its own.
    (
        "set_firewall_enabled",
        "Turn filtering on the default zone off or on: `enabled=false` sets the target to `ACCEPT` \
         (traffic passes), `enabled=true` restores `REJECT`. firewalld has no global on/off switch, \
         so the toggle is the default zone's target.",
    ),
    ("reload_firewall", "Reload firewalld."),
    // Comment speaks about the command line tool.
    (
        "format_disk",
        "Format a block device. Requires `disks_format = true` in the daemon configuration and \
         `confirm_device` equal to `device`, typed exactly.",
    ),
    // Comment speaks about an install confirmation screen.
    (
        "get_flatpak_info",
        "Resolve one ref on a remote: name, version and download and installed size.",
    ),
    // Comment says the frontend enforces the confirmation.
    ("delete_user", "Delete a user."),
    // Comment speaks about form values.
    ("set_niri_section", "Apply the values of one section of the user's niri configuration."),
    // Comment speaks about the editor.
    ("apparmor_profile_get", "Raw content of one profile file."),
    ("crontab_get", "Current crontab of the session user, or none when there is none."),
    ("log_list", "Discover log files under `/var/log` (a fresh scan, so new files show up)."),
    (
        "apparmor_easyprof",
        "Generate a profile from templates and policy groups; the result is printed and nothing is \
         written (`--output-directory` is never passed).",
    ),
];

/// Read `data/tools.json` (a JSON array of [`Tool`]).
pub fn load_tools(path: &Path) -> Result<ToolList, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))
}

/// Read the ursine checkout at `ursine_root` (`vendor/ursine`) and build the tool list: variants
/// and fields from `ursine-api/src/action.rs`, modules from the dispatch, the marks from ursine's catalogue.
pub fn generate(ursine_root: &Path) -> Result<ToolList, String> {
    let src = ursine_root.join("src");
    let defs = Defs::load(&src.join("ursine-api/src"))?;

    let module_enum = defs.enum_named("ModuleId")?;
    let mut modules = Vec::new();
    for v in &module_enum.variants {
        let name = read::wire_name(&module_enum.attrs, v)?;
        serde_json::from_value::<ModuleId>(json!(name))
            .map_err(|e| format!("module {name} is not a ModuleId: {e}"))?;
        modules.push(name);
    }

    let action_enum = read::parse(&src.join("ursine-api/src/action.rs"))?
        .items
        .into_iter()
        .find_map(|i| match i {
            syn::Item::Enum(e) if e.ident == "Action" => Some(e),
            _ => None,
        })
        .ok_or("no enum Action in action.rs")?;
    let idents: BTreeSet<String> = action_enum
        .variants
        .iter()
        .map(|v| v.ident.to_string())
        .collect();
    let served = read::served(&src.join("ursine-core/src"), &modules, &idents)?;

    let mut by_module: Vec<(usize, Tool)> = Vec::new();
    let mut excluded = BTreeSet::new();
    for v in &action_enum.variants {
        let ident = v.ident.to_string();
        let action = read::wire_name(&action_enum.attrs, v)?;
        let listed = EXCLUDED.iter().any(|(a, _)| *a == action);
        let Some(module) = served.get(&ident) else {
            if !listed {
                return Err(format!(
                    "{action} is served by no module and is not in EXCLUDED"
                ));
            }
            excluded.insert(action);
            continue;
        };
        if listed {
            return Err(format!(
                "{action} is in EXCLUDED but module {module} serves it"
            ));
        }
        let spec = ACTIONS
            .iter()
            .find(|s| s.name == action)
            .ok_or_else(|| format!("{action} has no row in ursine's catalogue"))?;
        let fields = defs.fields(&v.fields)?;
        let syn_fields = match &v.fields {
            syn::Fields::Named(n) => n.named.iter().collect(),
            _ => Vec::new(),
        };
        let params: Vec<Param> = syn_fields
            .into_iter()
            .zip(&fields)
            .map(|(syn_field, f)| Param {
                name: f.name.clone(),
                ty: read::render(&syn_field.ty),
                required: true,
                doc: read::doc(&syn_field.attrs),
                example: f.ty.example(),
                schema: f.ty.schema(),
            })
            .collect();
        let tool = Tool {
            module: module.clone(),
            action,
            description: read::doc(&v.attrs),
            params,
            identifying: None,
            destructive: spec.gate != Gate::Never,
            read_only: spec.effect == Effect::ReadOnly,
            exactly_one: Vec::new(),
        };
        by_module.push((rank(&modules, module)?, tool));
    }
    for (a, _) in EXCLUDED {
        if !excluded.contains(*a) {
            return Err(format!("{a} is in EXCLUDED but is not a variant of Action"));
        }
    }
    by_module.sort_by_key(|(rank, _)| *rank); // stable: source order inside a module
    let mut tools: ToolList = by_module.into_iter().map(|(_, t)| t).collect();

    for t in &mut tools {
        measure(t)?;
    }
    apply_overrides(&mut tools)?;
    for t in &tools {
        if t.destructive && t.read_only {
            return Err(format!("{} is both read only and destructive", t.action));
        }
    }
    for (action, group) in EXACTLY_ONE {
        let t = tools
            .iter_mut()
            .find(|t| t.action == *action)
            .ok_or_else(|| format!("EXACTLY_ONE names {action}, which is not in the tool list"))?;
        for name in *group {
            match t.params.iter().find(|p| p.name == *name) {
                Some(p) if !p.required => {}
                _ => return Err(format!("{action}.{name} is not an optional parameter")),
            }
        }
        if !t
            .params
            .iter()
            .any(|p| p.name == group[0] && p.doc.contains("not both"))
        {
            return Err(format!(
                "{action}.{}: the doc comment no longer says \"not both\"",
                group[0]
            ));
        }
        t.exactly_one = group.iter().map(|s| s.to_string()).collect();
        t.identifying = t
            .params
            .iter()
            .find(|p| p.required || p.name == group[0])
            .map(|p| p.name.clone());
    }
    Ok(tools)
}

fn rank(modules: &[String], module: &str) -> Result<usize, String> {
    modules
        .iter()
        .position(|m| m == module)
        .ok_or_else(|| format!("unknown module {module}"))
}

/// Ask the crate: the example call must deserialize into the same variant, and a parameter is
/// required exactly when the call fails without it.
fn measure(t: &mut Tool) -> Result<(), String> {
    let full = example_call(t);
    let parsed: Action = serde_json::from_value(full.clone()).map_err(|e| {
        format!(
            "{}: example call {full} does not deserialize: {e}",
            t.action
        )
    })?;
    let tag = serde_json::to_value(&parsed).map_err(|e| e.to_string())?;
    if tag["action"] != t.action.as_str() {
        return Err(format!(
            "{}: the crate reads it as {}",
            t.action, tag["action"]
        ));
    }
    for i in 0..t.params.len() {
        let mut cut = full.clone();
        if let Some(obj) = cut.as_object_mut() {
            obj.remove(&t.params[i].name);
        }
        t.params[i].required = serde_json::from_value::<Action>(cut).is_err();
    }
    t.identifying = t.params.iter().find(|p| p.required).map(|p| p.name.clone());
    Ok(())
}

fn apply_overrides(tools: &mut ToolList) -> Result<(), String> {
    for (action, text) in DESCRIPTIONS {
        let t = tools
            .iter_mut()
            .find(|t| t.action == *action)
            .ok_or_else(|| format!("DESCRIPTIONS names {action}, which is not in the tool list"))?;
        t.description = (*text).to_string();
    }
    match tools.iter().find(|t| t.description.is_empty()) {
        Some(t) => Err(format!("{} has no description", t.action)),
        None => Ok(()),
    }
}

/// Write `<out>/tools.json`, `<out>/schemas/modules.json` and `<out>/schemas/<module>.json`.
pub fn write_outputs(tools: &ToolList, out: &Path) -> Result<(), String> {
    let schemas = out.join("schemas");
    std::fs::create_dir_all(&schemas).map_err(|e| format!("{}: {e}", schemas.display()))?;
    let write = |path: std::path::PathBuf, value: &Value| -> Result<(), String> {
        let mut text = serde_json::to_string_pretty(value).map_err(|e| e.to_string())?;
        text.push('\n');
        std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))
    };
    write(
        out.join("tools.json"),
        &serde_json::to_value(tools).map_err(|e| e.to_string())?,
    )?;
    write(schemas.join("modules.json"), &modules_schema(tools))?;
    for m in module_names(tools) {
        write(schemas.join(format!("{m}.json")), &module_schema(tools, &m))?;
    }
    Ok(())
}

fn module_names(tools: &ToolList) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for t in tools {
        if !names.contains(&t.module) {
            names.push(t.module.clone());
        }
    }
    names
}

/// An example call of the tool: the tagged JSON object (`{"action": ..., <every param>: example}`).
pub fn example_call(tool: &Tool) -> Value {
    let mut call = serde_json::Map::new();
    call.insert("action".into(), json!(tool.action));
    for p in &tool.params {
        call.insert(p.name.clone(), p.example.clone());
    }
    Value::Object(call)
}

/// Schema of step one's answer: `{"module": <one of the module names or "none">}`.
pub fn modules_schema(tools: &ToolList) -> Value {
    let mut names: Vec<Value> = module_names(tools).into_iter().map(Value::from).collect();
    names.push(json!("none"));
    object_schema(None, [("module".to_string(), json!({"enum": names}), true)])
}

/// Schema of step two's answer for `module`: one of its actions with its parameters; the question
/// for a missing value, `{"action": <name>, "ask": <one of the parameter names of that action>}`
/// with the parameters the request does state after it, all optional; or the decline
/// `{"action": "none"}` (no action of the module serves the request).
pub fn module_schema(tools: &ToolList, module: &str) -> Value {
    module_schema_with(tools, module, false)
}

/// [`module_schema`] where every required parameter may also be `null`: the model's way to say
/// that the request does not state it. Generated at run time, so `data/schemas/` stays as it is.
pub fn module_schema_nullable(tools: &ToolList, module: &str) -> Value {
    module_schema_with(tools, module, true)
}

fn module_schema_with(tools: &ToolList, module: &str, nullable: bool) -> Value {
    let own: Vec<&Tool> = tools.iter().filter(|t| t.module == module).collect();
    let mut branches: Vec<Value> = own
        .iter()
        .map(|t| {
            let props = t.params.iter().map(|p| {
                let schema = if nullable && p.required {
                    json!({"anyOf": [p.schema, {"type": "null"}]})
                } else {
                    p.schema.clone()
                };
                (p.name.clone(), schema, p.required)
            });
            object_schema(Some(("action", &t.action)), props)
        })
        .collect();
    // The question names its action, so the engine can go to that action's fill-in question. An
    // empty enum is not a schema llama.cpp accepts: an action without parameters cannot ask.
    for t in own.iter().filter(|t| !t.params.is_empty()) {
        let names: Vec<&str> = t.params.iter().map(|p| p.name.as_str()).collect();
        let ask = ("ask".to_string(), json!({"enum": names}), true);
        let stated = t
            .params
            .iter()
            .map(|p| (p.name.clone(), p.schema.clone(), false));
        branches.push(object_schema(
            Some(("action", &t.action)),
            std::iter::once(ask).chain(stated),
        ));
    }
    // The decline, for every module: without it a module without parameters could only act.
    branches.push(object_schema(Some(("action", "none")), []));
    json!({"oneOf": branches})
}

/// Command line of the `toolgen` binary: `toolgen --ursine <dir> --out <dir>`.
pub fn run_cli(args: &[String]) -> Result<(), String> {
    let (mut ursine, mut out) = (None, None);
    let mut it = args.iter();
    while let Some(flag) = it.next() {
        let slot = match flag.as_str() {
            "--ursine" => &mut ursine,
            "--out" => &mut out,
            other => {
                return Err(format!(
                    "unknown argument {other}; usage: toolgen --ursine <dir> --out <dir>"
                ))
            }
        };
        *slot = Some(it.next().ok_or_else(|| format!("{flag} needs a value"))?);
    }
    let (Some(ursine), Some(out)) = (ursine, out) else {
        return Err("usage: toolgen --ursine <dir> --out <dir>".into());
    };
    write_outputs(&generate(Path::new(ursine))?, Path::new(out))
}
