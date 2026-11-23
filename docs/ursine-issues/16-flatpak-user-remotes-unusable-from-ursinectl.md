# User-scope flatpak remote and pattern actions cannot be run from `ursinectl`

Kind: defect. ursine tag: v0.48.0.
Status: fixed at 5c26e48 (2026-11-23), issue 5 is closed and the code shows the fix (not re-run).
Fixed by commit 0ac129e (0.49.0): `flatpak_allows_as_user` (`src/ursine-core/src/dispatch.rs:540`) now lists `AddFlatpakRemote`, `RemoveFlatpakRemote`, `FlatpakRemoveRegex` and `FlatpakUpgradeRegex` (lines 551 to 554) and `ListFlatpakRemotes` with `system == Some(false)`.

`add_flatpak_remote`, `remove_flatpak_remote` and the two flatpak `*_regex` actions with `system=false` cannot be run by the root command line at all.

- Without `--as-user`: `error: root is not a normal login user`.
- With `--as-user <user>`: `error: as_user is only valid for user-scoped packages_nix, theming, crontab or Flatpak (user installation) actions`.

Cause: `flatpak_allows_as_user` ([`src/ursine-core/src/dispatch.rs:535`](https://github.com/skea999/ursine/blob/v0.48.0/src/ursine-core/src/dispatch.rs#L535)) lists the install, remove, update, search, info and list actions, but not the remote and pattern actions, so they fall to `_ => None` and `as_user` is refused, while the handler still refuses root as the target of a user installation.

**Observed** on Alpine edge with ursine v0.48.0:

```
$ ursinectl --json --yes packages_flatpak add_flatpak_remote name=testrepo url=https://dl.flathub.org/repo/flathub.flatpakrepo system=false
error: root is not a normal login user
$ ursinectl --json --yes --as-user fxuser packages_flatpak add_flatpak_remote name=testrepo url=... system=false
error: as_user is only valid for user-scoped packages_nix, theming, crontab or Flatpak (user installation) actions
```

`install_flatpak ... system=false` with the same `--as-user` works.

**Expected:** the remote and pattern actions added to `flatpak_allows_as_user`.

**Also on FeralOS** (dinit, ursine v0.48.0): the same two refusals for `add_flatpak_remote name=flathub-beta system=false`, and the same actions work when sent over the daemon socket as the desktop user: `add_flatpak_remote` answered the remote list with the new `flathub-beta` entry, and `remove_flatpak_remote` removed it again.
