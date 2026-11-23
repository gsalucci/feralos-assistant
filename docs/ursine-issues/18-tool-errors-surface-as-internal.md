# Predictable errors of the underlying tools come back as `internal`

Kind: enhancement. ursine tag: v0.48.0.

Several refusals that a client could handle arrive as code `Internal` with the tool's raw output:

```
$ ursinectl --json --yes firewall create_firewall_service service=minecraft ports=["25565/tcp"]
code: Internal
error: command failed: Error: NAME_CONFLICT: new_service(): 'minecraft'
$ ursinectl --json --yes firewall delete_firewall_service service=minecraft
code: Internal
error: command failed: Error: BUILTIN_SERVICE: 'minecraft' is built-in service
```

The error enum already has `conflict` and `not_found`, and other modules use the `fix` hint well. Mapping firewalld's `NAME_CONFLICT`, `BUILTIN_SERVICE`, `INVALID_ZONE` and the like to typed codes would let a client react (offer another name, say the service is built in) without parsing text.

A related small point: `ursinectl` prints the message but not the wire error code, so a script cannot see the code at all; printing it (or including it in `--json` output) would help.

**Observed** on Alpine edge with firewalld 2.5.2 and ursine v0.48.0.
