# `list_scanners` is declared and advertised but the daemon rejects it

Kind: defect. ursine tag: v0.48.0.
Status: fixed at 5c26e48 (2026-11-23), issue 1 on skea999/ursine is closed and the code shows the fix (not re-run).
Fixed by commit e4fcb7e (released in 0.49.0): `src/ursine-core/src/modules/scanners/mod.rs:22` now has `Action::ListScanners => Ok(json!({"scanners": detect(ctx.as_user).await?})),`.

`Action::ListScanners` exists ([`src/ursine-api/src/action.rs:336`](https://github.com/skea999/ursine/blob/v0.48.0/src/ursine-api/src/action.rs#L336)) and `ursinectl` lists it under `scanners` in its usage text ([`src/ursinectl/src/cli.rs:75`](https://github.com/skea999/ursine/blob/v0.48.0/src/ursinectl/src/cli.rs#L75)), but the scanners handler has no arm for it and falls through to `action is not valid for module scanners` ([`src/ursine-core/src/modules/scanners/mod.rs:54`](https://github.com/skea999/ursine/blob/v0.48.0/src/ursine-core/src/modules/scanners/mod.rs#L54)).

**Expected:** the action lists SANE devices, or it is removed from the enum and the usage text.

**How found:** generating a tool list from the `Action` enum and checking each variant against its module handler; verified by reading the source at tag v0.48.0.
