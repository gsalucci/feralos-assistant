# Some action names are shared across modules

Kind: enhancement. First seen at v0.48.0, still present at 5c26e48.
Status: closed but still present at 5c26e48 (2026-11-23), issue 1 on skea999/ursine is closed but the names are unchanged (the owner moved it to a backlog).

The nix module uses bare names (`ListInstalled` [`src/ursine-api/src/action.rs:51`](https://github.com/skea999/ursine/blob/5c26e48cd408a30eac87a6d9c2900219cb58f029/src/ursine-api/src/action.rs#L51), `Search` [`src/ursine-api/src/action.rs:53`](https://github.com/skea999/ursine/blob/5c26e48cd408a30eac87a6d9c2900219cb58f029/src/ursine-api/src/action.rs#L53), `Install` [`src/ursine-api/src/action.rs:89`](https://github.com/skea999/ursine/blob/5c26e48cd408a30eac87a6d9c2900219cb58f029/src/ursine-api/src/action.rs#L89), `Remove` [`src/ursine-api/src/action.rs:93`](https://github.com/skea999/ursine/blob/5c26e48cd408a30eac87a6d9c2900219cb58f029/src/ursine-api/src/action.rs#L93), `Upgrade` [`src/ursine-api/src/action.rs:105`](https://github.com/skea999/ursine/blob/5c26e48cd408a30eac87a6d9c2900219cb58f029/src/ursine-api/src/action.rs#L105)) while apk and flatpak use suffixed ones (`remove_apk`, `remove_flatpak`). In logs, and for any client that sees actions without their module, `remove` is ambiguous. The new catalogue carries the module next to each name, which helps a client but not a log line.

**Proposal:** `install_nix`, `remove_nix` and so on, keeping the old names as serde aliases.
