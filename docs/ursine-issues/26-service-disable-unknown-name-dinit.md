# Under dinit, disabling a service that does not exist answers success

Kind: behaviour. ursine tag: v0.48.0.

The disable call itself was not run on a machine; this is from the source. For `op=disable` the dinit branch returns success before it calls `dinitctl` whenever no boot link exists ([`src/ursine-core/src/modules/services/mod.rs:247`](https://github.com/skea999/ursine/blob/v0.48.0/src/ursine-core/src/modules/services/mod.rs#L247)). The link test only looks in four `boot.d` directories ([`src/ursine-core/src/modules/services/mod.rs:164`](https://github.com/skea999/ursine/blob/v0.48.0/src/ursine-core/src/modules/services/mod.rs#L164)); it cannot tell "not enabled" from "no such service". The handler then answers with the service list ([`src/ursine-core/src/modules/services/mod.rs:63`](https://github.com/skea999/ursine/blob/v0.48.0/src/ursine-core/src/modules/services/mod.rs#L63)), so a misspelt name looks like a success and nothing changed. The other operations do not have this problem, because they run `dinitctl`, which checks the name. On FeralOS (ursine v0.48.0) the service names are lower case, and a wrong case fails there:

```
$ ursinectl --json --yes services service_action name=NetworkManager op=start
code: Internal
error: command failed: dinitctl: failed to find service description.
dinitctl: check service description file exists / service name spelling.
```

With the right spelling (`networkmanager`) the call works. See also brief 17 (the OpenRC side of the same question).

**Expected:** `op=disable` on a name that is no service answers `not_found`, like the other operations fail for it.
