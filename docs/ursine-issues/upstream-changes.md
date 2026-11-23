# What changed in ursine's action interface between v0.48.0 and origin/main

Compared: tag `v0.48.0` against `origin/main` at `5c26e48cd408a30eac87a6d9c2900219cb58f029` (2026-11-23, tag `v0.49.0` plus four commits that only touch continuous integration and the changelog). Sources: `git diff v0.48.0 origin/main -- src/ursine-api/src/`, the changelog entries for 0.48.1 and 0.49.0, and the daemon code each entry names. Nothing was run.

**Short answer.** The wire protocol is still version 7 (`PROTOCOL_VERSION` in `src/ursine-api/src/envelope.rs:22`, unchanged). No action was added, removed or renamed. The list of actions that `ursinectl` marks destructive is the same set (checked by a script that compared the 0.48.0 `is_destructive` list with the new catalogue; the code moved, see the last row). The error code enum (`src/ursine-api/src/error.rs`) is unchanged. What did change: three parameters on four actions, one new parameter, a new read-only client document, and several behaviours that now answer a typed error or success where they answered `Internal` before.

## Parameters

| Action | Change | Commit |
|---|---|---|
| `delete_user` | `uid` is now optional; new optional `name` (login name, resolved from `/etc/passwd`). Exactly one of the two is required, both or neither answers `invalid`. `remove_files` now has a default (`false`); it was required. A call with `uid` and `remove_files` behaves as before. | 0ff908c |
| `set_password` | `uid` is now optional; new optional `name`; same rule as above. `new_password` is unchanged and still required. | 0ff908c |
| `set_groups` | `uid` is now optional; new optional `name`; same rule as above. `groups` is unchanged. | 0ff908c |
| `apparmor_easyprof` | New optional `template_vars` (list of strings, each `@{NAME}=VALUE`), passed as `--template-var`. A malformed entry answers `invalid`. Default is an empty list, so old calls are unchanged. | 51a470b |

No parameter was removed, renamed or changed in type, and no other required flag changed.

## Behaviour of existing actions

| Action | Change | Commit |
|---|---|---|
| `set_niri_section` (section `cursor`), `get_niri_config` | Writes and reads the keys `xcursor-size` and `xcursor-theme`; the request fields `size` and `theme` are unchanged. The niri editor now writes the older dialect of the KDL language that niri 25.11 parses (kdl crate pinned to version 4). Before, every write produced a document niri rejected. | e4fcb7e, c017a9f |
| All niri actions | `as_user` is now honoured: root may retarget another user; a non-root caller may only name itself. | 0ac129e |
| `add_flatpak_remote`, `remove_flatpak_remote`, `flatpak_remove_regex`, `flatpak_upgrade_regex` | With `system=false`, `as_user` is honoured (same rule as the install and update actions). | 0ac129e |
| `theme_get`, `theme_apply` | With `theme-provider = "matugen"` they read `~/.cache/wayle/matugen-colors.json`. With no cache and no palette they answer `unavailable` with a fix, not `internal`. Other providers without a palette still answer `internal`. | dc7545e (0.48.1) |
| `format_disk` (ext4) | `mkfs.ext4` gets `-F` instead of `-f`. | e4fcb7e |
| `set_default_firewall_zone` | Runs `firewall-cmd --set-default-zone=<zone>` alone; no `--permanent`, no separate reload. | e4fcb7e |
| Firewall actions | Three firewalld refusals now map to typed errors with a fix: `NAME_CONFLICT` and `BUILTIN_SERVICE` answer `conflict`, `INVALID_ZONE` answers `not_found`. | 0ac129e |
| `service_action` `op=disable` | OpenRC: "is not in the runlevel" is success. dinit: a unit that exists but is not enabled is success; a unit that does not exist answers `not_found`. `op=enable` under dinit also answers `not_found` for a missing unit. | e4fcb7e |
| `prune_generations` | With no nix profile link: `dry_run=true` answers an empty preview, a real run answers an empty success, not `invalid`. | e4fcb7e |
| `apparmor_profile_set` | Backups go to `/var/backups/ursine/apparmor`, no longer next to the profile. | e4fcb7e |
| `apparmor_cleanprof` | Runs `aa-cleanprof -s --no-reload`. | e4fcb7e |
| `restore_snapshot` | A target that is a mount point answers `invalid` with a fix, in the preview and in the real run, before any backup rotates. | 51a470b |
| `set_btrbk_config` | Replaces the managed start marker instead of adding a new block per call. (The end marker line still accumulates, see brief 25.) | e4fcb7e, e3a3681 |
| `init_btrbk_config` | Uses an existing `/btrbk/snapshots` (or `/.snapshots`) as `snapshot_dir`, creates `/.snapshots` when neither exists, and answers `invalid` with a fix when the named subvolume is not a btrfs subvolume. | 51a470b |
| `list_scanners` | Now handled by the scanners module; it was rejected as unknown. | e4fcb7e |
| `list_apk_updates` | Documentation now says it runs `apk update` (it rewrites the package index). The catalogue classifies it as mutating. Behaviour unchanged. | e3a3681, 0dd09e5 |

## New in the client interface (not an action)

| Item | What it is | Commit |
|---|---|---|
| `ursinectl actions` and `ursinectl actions --json` | Prints the document `ursine.actions/1` (143 rows): wire name, module, effect (`read_only` or `mutating`), `destructive` (`never`, `always` or `request`), `previewable`, and parameters with a `required` flag. Needs no root and has no side effect. Types, ranges and enums are deliberately not included. | 0dd09e5 |
| `Action::spec()`, `is_read_only()`, `is_destructive()` in the `ursine-api` crate | The destructive list moved from `src/ursinectl/src/cli.rs` into `src/ursine-api/src/catalogue.rs`; `ursinectl`'s `is_destructive` now calls it. The set of destructive actions is the same as in 0.48.0. `create_snapshot` is still `never` (see brief 38). | 0dd09e5 |

## Not changed

Wire protocol version (7), error code list, action names, module names, the confirmation rule for `restore_snapshot` (only `dry_run=false`), `apparmor_set_mode` (only `mode=disable`) and `set_firewall_enabled` (only `enabled=false`).

## Not verified

The user-action name lookup (`resolve_uid`) rejects a name that fails `validate_username` with `invalid` and an unknown name with `not_found`; I read that, I did not run it. Whether the graphical frontend and the old `ursinectl` binary agree on the optional `uid` was not checked.
