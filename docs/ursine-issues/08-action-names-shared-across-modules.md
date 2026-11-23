# Some action names are shared across modules

Kind: enhancement. ursine tag: v0.48.0.

The nix module uses bare names (`ListInstalled` [`src/ursine-api/src/action.rs:51`](https://github.com/skea999/ursine/blob/v0.48.0/src/ursine-api/src/action.rs#L51), `Search` [`src/ursine-api/src/action.rs:53`](https://github.com/skea999/ursine/blob/v0.48.0/src/ursine-api/src/action.rs#L53), `Install` [`src/ursine-api/src/action.rs:89`](https://github.com/skea999/ursine/blob/v0.48.0/src/ursine-api/src/action.rs#L89), `Remove` [`src/ursine-api/src/action.rs:93`](https://github.com/skea999/ursine/blob/v0.48.0/src/ursine-api/src/action.rs#L93), `Upgrade` [`src/ursine-api/src/action.rs:105`](https://github.com/skea999/ursine/blob/v0.48.0/src/ursine-api/src/action.rs#L105)) while apk and flatpak use suffixed ones (`remove_apk`, `remove_flatpak`). In logs, and for any client that sees actions without their module, `remove` is ambiguous.

**Proposal:** `install_nix`, `remove_nix` and so on, keeping the old names as serde aliases.
