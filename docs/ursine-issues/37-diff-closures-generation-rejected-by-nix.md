# `diff_closures` with a generation number builds a command that nix rejects

Kind: defect. first seen at v0.48.0, still present at 5c26e48.

Status: open, not filed at 5c26e48 (2026-11-23), `DiffClosures` still pushes `--to` to `nix profile diff-closures`; not re-run.

`diff_closures generation=N` runs `nix profile diff-closures --to N` ([`src/ursine-core/src/modules/packages_nix/mod.rs:1226`](https://github.com/skea999/ursine/blob/5c26e48cd408a30eac87a6d9c2900219cb58f029/src/ursine-core/src/modules/packages_nix/mod.rs#L1226)). `nix profile diff-closures` has no `--to` flag; the flag belongs to `nix profile rollback`. The call fails with code `Internal` whenever a generation is given.

**Observed** on FeralOS (nix 2.31.5, ursine v0.48.0), a root profile with two generations (`hello`, then `cowsay`):

```
$ ursinectl-0.48.0 --json --yes nix diff_closures generation=2
code: Internal
error: nix command failed: error: unrecognised flag '--to'
Try 'nix --help' for more information.
[exit 1]
$ nix profile diff-closures --to 2
error: unrecognised flag '--to'
[exit 1]
$ nix profile diff-closures
Version 1 -> 2:
  acl: ∅ → 2.4.0, +134.4 KiB
  ...
[exit 0]
$ nix profile rollback --help | grep -- --to
  · --to version
```

Without a generation the call works.

**Expected:** the `generation` argument is dropped, or the daemon runs the plain command and keeps only the block that belongs to the requested generation, and the documentation ("Show what changed between generations") says which.
