# User actions accept a numeric id only

Kind: enhancement. ursine tag: v0.48.0.
Status: fixed at 5c26e48 (2026-11-23), issue 1 is closed and the code shows the fix.
Fixed by commit 0ff908c (0.49.0): `DeleteUser`, `SetPassword` and `SetGroups` take `uid: Option<u32>` or `name: Option<String>` (`src/ursine-api/src/action.rs:553`, `564`, `576`).

`DeleteUser`, `SetPassword` and `SetGroups` take `uid: u32` ([`src/ursine-api/src/action.rs:550`](https://github.com/skea999/ursine/blob/v0.48.0/src/ursine-api/src/action.rs#L550), [`src/ursine-api/src/action.rs:555`](https://github.com/skea999/ursine/blob/v0.48.0/src/ursine-api/src/action.rs#L555), [`src/ursine-api/src/action.rs:562`](https://github.com/skea999/ursine/blob/v0.48.0/src/ursine-api/src/action.rs#L562)). A request that names a user ("reset bob's password") needs a `list_users` call first to find the number.

**Proposal:** accept a name as an alternative to the number.
