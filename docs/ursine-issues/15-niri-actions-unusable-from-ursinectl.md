# The niri write actions cannot be run from `ursinectl`

Kind: defect. ursine tag: v0.48.0.
Status: fixed at 5c26e48 (2026-11-23), issue 4 is closed and the code shows the fix (not re-run).
Fixed by commit 0ac129e (0.49.0): `ModuleId::Niri` is in the user-scoped list of `src/ursine-core/src/dispatch.rs:382` and the niri handler passes `ctx.as_user` to its reads and writes (`src/ursine-core/src/modules/niri/mod.rs:43`, `62`, `72`). Without `--as-user` the root target is still refused, as before.

`ursinectl niri get_niri_config` works, but `validate_niri_config` and `set_niri_section` fail with Forbidden (`not allowed for this principal`). `ursinectl` always acts as root, the niri actions resolve their target user to the calling principal, and root is refused as a target (`validate_target_user`, [`src/ursine-core/src/modules/packages_nix/exec.rs:200`](https://github.com/skea999/ursine/blob/v0.48.0/src/ursine-core/src/modules/packages_nix/exec.rs#L200)). `--as-user <user>` does not help: dispatch accepts `as_user` only for nix, theming, crontab and flatpak user-scope actions ([`src/ursine-core/src/dispatch.rs:404`](https://github.com/skea999/ursine/blob/v0.48.0/src/ursine-core/src/dispatch.rs#L404)).

**Observed** on Alpine edge with ursine v0.48.0, with and without `--as-user`.

**Expected:** niri counted among the user-scoped modules for `as_user`, so the root command line can edit a named user's niri configuration, as it can for theming and crontab.

**Also on FeralOS** (dinit, niri 25.11, ursine v0.48.0), as root: `get_niri_config` answers (for root's own, absent file); `set_niri_section` and `validate_niri_config` answer `code: Forbidden`, `error: not allowed for this principal`; with `--as-user skea999` (the desktop user) and with `--as-user root` both answer `code: Invalid`, `error: as_user is only valid for user-scoped packages_nix, theming, crontab or Flatpak (user installation) actions`. Through the daemon socket as the desktop user the actions are accepted: `validate_niri_config` answers `{"valid":true,"errors":[]}`, and on a configuration without bare `true`, `false` or `null` values the writes for `layout.gaps`, `animations`, `hotkey-overlay` and `input.touchpad` `tap` were written to the user's file and accepted by `niri validate`. What then still fails is a different problem (brief 19, brief 20).
