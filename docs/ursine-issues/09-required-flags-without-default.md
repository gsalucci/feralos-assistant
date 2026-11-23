# Required yes/no flags that have an obvious default

Kind: enhancement. First seen at v0.48.0, still present at 5c26e48 (only partly).
Status: partly (issue closed, part still present) at 5c26e48 (2026-11-23), issue 1 on skea999/ursine is closed but `system` on flatpak and `all` on nix `upgrade` are still required.

Fixed in 0.49.0 (commit 0ff908c): `remove_files` on `delete_user` now has `#[serde(default)]`, so it defaults to `false` ([`src/ursine-api/src/action.rs:553`](https://github.com/skea999/ursine/blob/5c26e48cd408a30eac87a6d9c2900219cb58f029/src/ursine-api/src/action.rs#L553)). Still required: `system` on the flatpak actions (`ListFlatpak` at [`action.rs:196`](https://github.com/skea999/ursine/blob/5c26e48cd408a30eac87a6d9c2900219cb58f029/src/ursine-api/src/action.rs#L196) and ten more, up to [`action.rs:288`](https://github.com/skea999/ursine/blob/5c26e48cd408a30eac87a6d9c2900219cb58f029/src/ursine-api/src/action.rs#L288); only `ListFlatpakRemotes` takes an optional one) and `all` on nix `upgrade` ([`action.rs:107`](https://github.com/skea999/ursine/blob/5c26e48cd408a30eac87a6d9c2900219cb58f029/src/ursine-api/src/action.rs#L107)). People rarely say them ("install the gimp flatpak"), so a client must either ask every time or guess. `wipe_history` also requires `dry_run` ([`action.rs:138`](https://github.com/skea999/ursine/blob/5c26e48cd408a30eac87a6d9c2900219cb58f029/src/ursine-api/src/action.rs#L138)).

**Proposal:** `#[serde(default)]` with a documented default where one is safe (user scope for flatpak), leaving the flag required only where no default is safe.
