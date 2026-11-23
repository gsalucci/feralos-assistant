# Nothing marks which actions change nothing

Kind: enhancement. ursine tag: v0.48.0.
Status: fixed at 5c26e48 (2026-11-23), issue 1 is closed and the code shows the fix.
Fixed by commit 0dd09e5 (0.49.0): `Action::is_read_only`, `is_mutating` and `is_destructive` live in `ursine-api` (`src/ursine-api/src/catalogue.rs:1642`), and `ursinectl`'s `is_destructive` now delegates to it (`src/ursinectl/src/cli.rs:354`). A dry run counts as read-only per request (`catalogue.rs:1634`).

`ursinectl` knows which actions are destructive (`is_destructive`, [`src/ursinectl/src/cli.rs:339`](https://github.com/skea999/ursine/blob/v0.48.0/src/ursinectl/src/cli.rs#L339)), but no list says which actions are pure reads. A client that wants to run reads freely and gate writes has to decide that by reading 142 handlers (51 turned out to be reads at v0.48.0).

**Proposal:** an `is_read_only` beside `is_destructive`, placed in `ursine-api` so every client shares it.
