# The niri write actions cannot be run from `ursinectl`

Kind: defect. ursine tag: v0.48.0.

`ursinectl niri get_niri_config` works, but `validate_niri_config` and `set_niri_section` fail with Forbidden (`not allowed for this principal`). `ursinectl` always acts as root, the niri actions resolve their target user to the calling principal, and root is refused as a target (`validate_target_user`, [`src/ursine-core/src/modules/packages_nix/exec.rs:200`](https://github.com/skea999/ursine/blob/v0.48.0/src/ursine-core/src/modules/packages_nix/exec.rs#L200)). `--as-user <user>` does not help: dispatch accepts `as_user` only for nix, theming, crontab and flatpak user-scope actions ([`src/ursine-core/src/dispatch.rs:404`](https://github.com/skea999/ursine/blob/v0.48.0/src/ursine-core/src/dispatch.rs#L404)).

**Observed** on Alpine edge with ursine v0.48.0, with and without `--as-user`.

**Expected:** niri counted among the user-scoped modules for `as_user`, so the root command line can edit a named user's niri configuration, as it can for theming and crontab.
