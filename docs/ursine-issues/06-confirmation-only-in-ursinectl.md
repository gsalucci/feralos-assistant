# Confirmation and dry run exist only at the edges

Kind: enhancement. ursine tag: v0.48.0.

The `--yes` gate for destructive actions lives in `ursinectl` ([`src/ursinectl/src/cli.rs:339`](https://github.com/skea999/ursine/blob/v0.48.0/src/ursinectl/src/cli.rs#L339)); a client on the socket gets no gate at all. Dry run exists only on the regex actions, `restore_snapshot` and a few previews; services, firewall, users, disks and network mutations have none.

**Proposal:** a protocol-level `confirm` or `dry_run` field honoured by the daemon for every action that `is_destructive` names, so every client gets the same safety.
