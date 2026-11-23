# No credential or audit identity for a non-human client

Kind: enhancement. First seen at v0.48.0, still present at 5c26e48.
Status: closed but still present at 5c26e48 (2026-11-23), issue 1 on skea999/ursine is closed but nothing changed (the owner moved it to a backlog).

The socket needs a wheel user's password; `ursinectl` needs root. There is no scoped or read-only credential, and the audit record (`AuditEntry`, [`src/ursine-core/src/audit.rs:19`](https://github.com/skea999/ursine/blob/5c26e48cd408a30eac87a6d9c2900219cb58f029/src/ursine-core/src/audit.rs#L19)) has a principal ([line 22](https://github.com/skea999/ursine/blob/5c26e48cd408a30eac87a6d9c2900219cb58f029/src/ursine-core/src/audit.rs#L22)) and an origin but no field for "on behalf of", and does not record the action's parameters. `audit.rs` is unchanged since v0.48.0.

**Proposal:** a service identity limited to a declared set of modules or to reads, and an `on_behalf_of` field in the audit line. The new read-only classification (`Action::is_read_only`) would make a read-only credential easy to enforce.
