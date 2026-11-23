# No machine-readable description of the actions

Kind: enhancement. First seen at v0.48.0, still present at 5c26e48 (only partly).
Status: partly (issue closed, part still present) at 5c26e48 (2026-11-23), issue 1 on skea999/ursine is closed but the JSON Schema part is still missing (the catalogue is new).

Fixed in 0.49.0 (commit 0dd09e5): `ursinectl actions --json` prints the document `ursine.actions/1` with every action's wire name, module, effect, `--yes` gate and parameter names with a `required` flag ([`src/ursine-api/src/catalogue.rs:88`](https://github.com/skea999/ursine/blob/5c26e48cd408a30eac87a6d9c2900219cb58f029/src/ursine-api/src/catalogue.rs#L88)). Still missing: parameter types and descriptions, and a JSON Schema. A parameter row is only `{ "name", "required" }` ([`catalogue.rs:131`](https://github.com/skea999/ursine/blob/5c26e48cd408a30eac87a6d9c2900219cb58f029/src/ursine-api/src/catalogue.rs#L131)), and the booster settings struct is still produced by a macro ([`src/ursine-api/src/booster.rs:14`](https://github.com/skea999/ursine/blob/5c26e48cd408a30eac87a6d9c2900219cb58f029/src/ursine-api/src/booster.rs#L14)). The owner closed the issue noting the full schema is "design-scale", recorded in `docs/planning/features-v1-v2.md`.

**Proposal:** generate a JSON Schema of `Action` (for example with `schemars`) and ship it with each release, or add types to the catalogue rows. The types are strict enough for this to work: a schema derived outside this repository agreed with `serde` deserialization on about 4,000 generated probe values.
