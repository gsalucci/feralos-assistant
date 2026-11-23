# Disabling a service that is not enabled is an internal error

Kind: behaviour. First seen at v0.48.0, still present at 5c26e48 (only partly).
Status: partly (issue closed, part still present) at 5c26e48 (2026-11-23), issue 6 on skea999/ursine is closed and the failure is fixed; what the dinit branch does besides is still undocumented.

Fixed in 0.49.0 (commit e4fcb7e): `ServiceOp::Disable` under OpenRC treats `is not in the runlevel` as success ([`src/ursine-core/src/modules/services/mod.rs:235`](https://github.com/skea999/ursine/blob/5c26e48cd408a30eac87a6d9c2900219cb58f029/src/ursine-core/src/modules/services/mod.rs#L235)), and under dinit a missing unit now answers `NotFound` instead of success ([`mod.rs:262`](https://github.com/skea999/ursine/blob/5c26e48cd408a30eac87a6d9c2900219cb58f029/src/ursine-core/src/modules/services/mod.rs#L262), [`mod.rs:273`](https://github.com/skea999/ursine/blob/5c26e48cd408a30eac87a6d9c2900219cb58f029/src/ursine-core/src/modules/services/mod.rs#L273); the point of brief 26). Not re-run on Alpine or FeralOS.

The original report:

```
$ ursinectl --json --yes services service_action name=bluetooth op=disable
code: Internal
error: command failed: * rc-update: service `bluetooth' is not in the runlevel `default'
```

Still present: the dinit `enable` branch returns before `dinitctl` when the link already exists ([`mod.rs:268`](https://github.com/skea999/ursine/blob/5c26e48cd408a30eac87a6d9c2900219cb58f029/src/ursine-core/src/modules/services/mod.rs#L268)) and otherwise runs `dinitctl enable`, which also starts a stopped service; `disable` removes the link and does not stop a running one. The documentation of `service_action` ("Start/stop/restart/enable/disable one service", [`src/ursine-api/src/action.rs:457`](https://github.com/skea999/ursine/blob/5c26e48cd408a30eac87a6d9c2900219cb58f029/src/ursine-api/src/action.rs#L457)) says nothing about it. Measured on FeralOS with `acpid` at v0.48.0:

- `op=enable`, service stopped and not enabled: the link was made and the service was started (`State: STARTED`, `Activation: start due to dependent(s)`, a new process number).
- `op=enable`, link already there and service stopped: success, and the service stayed `STOPPED`.
- `op=disable`, service running and enabled: the link was removed and the service stayed `STARTED`.

**Expected:** the documentation of `service_action` states this, or `enable` and `disable` stop touching the running state.
