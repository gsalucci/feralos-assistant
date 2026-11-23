# `prune_generations` answers `invalid` on a profile that does not exist yet, where an empty preview would serve

Kind: behaviour. ursine tag: v0.48.0.

Status: fixed at 5c26e48 (2026-11-23), issue 18 is closed and the code shows the fix; not re-run.

Fixed by commit e4fcb7e (released in 0.49.0): `src/ursine-core/src/modules/packages_nix/mod.rs:1257-1272` answers `{"dry_run":true,"would_delete":[],"kept":0}` for a missing profile link on a dry run, and an empty apply payload otherwise; a link that exists but cannot be read keeps the `invalid` error. I did not check the second read of the link that the brief names near the real deletion (the old line 908).

Before it does anything else the handler reads the profile symlink and maps every failure to `Invalid` ([`src/ursine-core/src/modules/packages_nix/mod.rs:1258`](https://github.com/skea999/ursine/blob/v0.48.0/src/ursine-core/src/modules/packages_nix/mod.rs#L1258)). The check that runs again before the real deletion uses the same message ([`src/ursine-core/src/modules/packages_nix/mod.rs:908`](https://github.com/skea999/ursine/blob/v0.48.0/src/ursine-core/src/modules/packages_nix/mod.rs#L908)). A user who never installed anything with nix has no profile link, so the call fails although nothing is wrong and nothing is to delete. A client asking "what would trimming delete" gets an error it has to tell apart from a real one by reading the message.

**Observed** on a fresh FeralOS machine with no nix profile yet (root, ursine v0.48.0); the same call is accepted after one install:

```
$ ursinectl --json --yes packages_nix prune_generations dry_run=true keep=7
code: Invalid
error: cannot read profile link: No such file or directory (os error 2)
```

The same code path serves every user name; only root was run.

**Expected:** with no profile link, a dry run answers an empty list of generations to delete and a real run answers success with nothing deleted. A link that exists but cannot be read keeps its error.
