# Nothing marks which actions change nothing

Kind: enhancement. ursine tag: v0.48.0.

`ursinectl` knows which actions are destructive (`is_destructive`, [`src/ursinectl/src/cli.rs:339`](https://github.com/skea999/ursine/blob/v0.48.0/src/ursinectl/src/cli.rs#L339)), but no list says which actions are pure reads. A client that wants to run reads freely and gate writes has to decide that by reading 142 handlers (51 turned out to be reads at v0.48.0).

**Proposal:** an `is_read_only` beside `is_destructive`, placed in `ursine-api` so every client shares it.
