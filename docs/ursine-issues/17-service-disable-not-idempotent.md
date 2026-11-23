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

**Observed** on Alpine edge with OpenRC and ursine v0.48.0; not yet checked under dinit.
