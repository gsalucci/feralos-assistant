# Predictable errors of the underlying tools come back as `internal`

Kind: enhancement. First seen at v0.48.0, still present at 5c26e48 (only partly).
Status: partly (issue closed, part still present) at 5c26e48 (2026-11-23), issue 7 on skea999/ursine is closed and the firewalld mapping is done; `ursinectl` still prints no error code.

Fixed in 0.49.0 (commit 0ac129e): `typed_error` in the firewall module maps `NAME_CONFLICT` and `BUILTIN_SERVICE` to `Conflict` and `INVALID_ZONE` to `NotFound`, each with a `fix` ([`src/ursine-core/src/modules/firewall/mod.rs:312`](https://github.com/skea999/ursine/blob/5c26e48cd408a30eac87a6d9c2900219cb58f029/src/ursine-core/src/modules/firewall/mod.rs#L312)). Other tools in other modules still answer `Internal` with their raw output; the owner's closing comment says so too. Not re-run.

Original report:

```
$ ursinectl --json --yes firewall create_firewall_service service=minecraft ports=["25565/tcp"]
code: Internal
error: command failed: Error: NAME_CONFLICT: new_service(): 'minecraft'
$ ursinectl --json --yes firewall delete_firewall_service service=minecraft
code: Internal
error: command failed: Error: BUILTIN_SERVICE: 'minecraft' is built-in service
```

Still present: `ursinectl` prints the message and the `fix` but not the wire error code ([`src/ursinectl/src/main.rs:146`](https://github.com/skea999/ursine/blob/5c26e48cd408a30eac87a6d9c2900219cb58f029/src/ursinectl/src/main.rs#L146): `eprintln!("error: {}", error.message);`), so a script cannot see the code at all; printing it (or including it in `--json` output) would help.
