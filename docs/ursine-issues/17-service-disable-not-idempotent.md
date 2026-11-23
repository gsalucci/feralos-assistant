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

**Under dinit** (FeralOS, ursine v0.48.0) this failure does not occur. The disable branch of `dinit_action` returns success without calling `dinitctl` when no link exists under `boot.d` ([`src/ursine-core/src/modules/services/mod.rs:247`](https://github.com/skea999/ursine/blob/v0.48.0/src/ursine-core/src/modules/services/mod.rs#L247)); run for `acpid`, which exists but is neither enabled nor running, `op=disable` answered success and changed nothing. The states of the other cases, read with `dinitctl status acpid` and `ls -l /etc/dinit.d/boot.d/acpid` before and after each call:

- `op=enable`, service stopped and not enabled: the link was made and the service was started (`State: STARTED`, `Activation: start due to dependent(s)`, a new process number).
- `op=enable`, link already there and service stopped: success, and the service stayed `STOPPED` (the branch returns before `dinitctl` at line 242).
- `op=disable`, service running and enabled: the link was removed and the service stayed `STARTED`.

So on dinit `enable` also starts a stopped service (only when it was not enabled yet) and `disable` does not stop a running one; the OpenRC branch only runs `rc-update`, and the documentation of `service_action` ("Start/stop/restart/enable/disable one service") says nothing about it. The related problem there is a service that does not exist at all, which also answers success (brief 26).
