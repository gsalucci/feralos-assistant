# Disabling a service that is not enabled is an internal error

Kind: behaviour. ursine tag: v0.48.0.

`service_action name=<service> op=disable` on a service that is not in the runlevel fails with code `Internal`:

```
$ ursinectl --json --yes services service_action name=bluetooth op=disable
code: Internal
error: command failed: * rc-update: service `bluetooth' is not in the runlevel `default'
```

The desired state already holds, so a client cannot tell this from a real failure without parsing the message.

**Expected:** success when the service is already disabled (and likewise for enabling an enabled one), or a typed `conflict` with a `fix`.

**Observed** on Alpine edge with OpenRC and ursine v0.48.0.

**Under dinit** (FeralOS, ursine v0.48.0) this failure should not occur (read in the source; the call was run only for an enabled service). The disable branch of `dinit_action` returns success without calling `dinitctl` when no link exists under `boot.d` ([`src/ursine-core/src/modules/services/mod.rs:247`](https://github.com/skea999/ursine/blob/v0.48.0/src/ursine-core/src/modules/services/mod.rs#L247)). For a service that is enabled the call works: with cupsd, `op=disable` removed the link in `/etc/dinit.d/boot.d` and `op=enable` brought it back. The related problem there is a service that does not exist at all, which also answers success (brief 26).
