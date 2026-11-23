# Under dinit, disabling a service that does not exist answers success

Kind: behaviour. ursine tag: v0.48.0.

Status: fixed at 5c26e48 (2026-11-23), issue 15 is closed and the code shows the fix; not re-run.

Fixed by commit e4fcb7e (released in 0.49.0): `src/ursine-core/src/modules/services/mod.rs` `dinit_action` now answers `ErrorCode::NotFound` ("service {name} does not exist") for `disable` and `enable` when `dinit_service_exists` finds no unit file. That check looks only in `/etc/dinit.d` and `/lib/dinit.d` (lines 171 to 175), so a unit kept in another dinit service directory would now answer `not_found` too.

For `op=disable` the dinit branch returns success before it calls `dinitctl` whenever no boot link exists ([`src/ursine-core/src/modules/services/mod.rs:247`](https://github.com/skea999/ursine/blob/v0.48.0/src/ursine-core/src/modules/services/mod.rs#L247)). The link test only looks in four `boot.d` directories ([`src/ursine-core/src/modules/services/mod.rs:164`](https://github.com/skea999/ursine/blob/v0.48.0/src/ursine-core/src/modules/services/mod.rs#L164)); it cannot tell "not enabled" from "no such service". The handler then answers with the service list ([`src/ursine-core/src/modules/services/mod.rs:63`](https://github.com/skea999/ursine/blob/v0.48.0/src/ursine-core/src/modules/services/mod.rs#L63)), so a misspelt name looks like a success and nothing changed. The other operations do not have this problem, because they run `dinitctl`, which checks the name.

**Observed** on FeralOS (ursine v0.48.0), with a name that has no service file anywhere:

```
$ ls /etc/dinit.d/nosuchservice /etc/dinit.d/boot.d/nosuchservice
ls: cannot access '/etc/dinit.d/nosuchservice': No such file or directory
ls: cannot access '/etc/dinit.d/boot.d/nosuchservice': No such file or directory
$ ursinectl-0.48.0 --json --yes services service_action name=nosuchservice op=disable
{"services":[{"name":"system","state":"started","enabled":true,"init":"dinit"},...
[exit 0]
$ dinitctl disable nosuchservice
dinitctl: failed to find service description.
dinitctl: check service description file exists / service name spelling.
[exit 1]
$ ursinectl-0.48.0 --json --yes services service_action name=nosuchservice op=enable
code: Internal
error: command failed: dinitctl: failed to find service description.
dinitctl: check service description file exists / service name spelling.
[exit 1]
```

`op=enable` and `op=start` fail for the same name; only `op=disable` answers success. On FeralOS the service names are lower case, and a wrong case fails the other operations the same way (`name=NetworkManager op=start` answers `Internal` with the same `dinitctl` text; `networkmanager` works). See also brief 17 (the OpenRC side of the same question).

**Expected:** `op=disable` on a name that is no service answers `not_found`, like the other operations fail for it.
