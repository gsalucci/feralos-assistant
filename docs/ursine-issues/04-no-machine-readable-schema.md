# No machine-readable description of the actions

Kind: enhancement. ursine tag: v0.48.0.

The `Action` enum is the only schema. There is no JSON Schema or similar export, so a client other than the bundled ones has to parse the Rust source; the booster settings struct is even produced by a macro ([`src/ursine-api/src/booster.rs:14`](https://github.com/skea999/ursine/blob/v0.48.0/src/ursine-api/src/booster.rs#L14)).

**Proposal:** generate a JSON Schema of `Action` (for example with `schemars`) and ship it with each release, or expose it through an action. The types are strict enough for this to work: a schema derived outside this repository agreed with `serde` deserialization on about 4,000 generated probe values.
