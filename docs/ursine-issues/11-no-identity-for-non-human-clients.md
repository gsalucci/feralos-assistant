# No credential or audit identity for a non-human client

Kind: enhancement. ursine tag: v0.48.0.

The socket needs a wheel user's password; `ursinectl` needs root. There is no scoped or read-only credential, and the audit record ([`src/ursine-core/src/audit.rs:22`](https://github.com/skea999/ursine/blob/v0.48.0/src/ursine-core/src/audit.rs#L22)) has a principal and an origin but no field for "on behalf of", and does not record the action's parameters.

**Proposal:** a service identity limited to a declared set of modules or to reads, and an `on_behalf_of` field in the audit line.
