# A fresh desktop's wayle configuration has no palette, so tools that read it fail

Kind: behaviour. FeralOS source: branch `develop`, commit c73d76d (first written at e2ecda9; line numbers below are the c73d76d ones, the commit removed 54 lines above the seed). Package source: `skea999/feralos-aports`, commit e05c36e.
Status: still present at c73d76d (2026-11-24, re-checked): the installer still seeds `[styling]` with `theme-provider = "matugen"` and no palette, and the package `wayle-config` 0.1.2 does not carry a wayle user configuration at all. Filed as issue 4 on `skea999/feralos`, CLOSED by the owner on 2026-11-23 ("this issue is related to ursine project and not on feralos. I think that i have already resolved this issue but we need to check better and if it doesn't work we need to open a issue in ursine"). No commit on `develop` since then changes the seeded table, so the fix, if any, is on the ursine side; a fresh desktop and the `theme_get` command above would settle it.

The installer writes the wayle configuration with `theme-provider = "matugen"` and no palette on purpose: "the palette is generated from the wallpaper by matugen (installed); no static palette seeded" ([`src/chrootPhase/desktops/niri_wayle.go:278`](https://github.com/skea999/feralos/blob/c73d76db5e4dbb42d97ca7d3047459962bf8e0bf/src/chrootPhase/desktops/niri_wayle.go#L278), the table itself at [`:307`](https://github.com/skea999/feralos/blob/c73d76db5e4dbb42d97ca7d3047459962bf8e0bf/src/chrootPhase/desktops/niri_wayle.go#L307)). Until matugen has produced a palette (it needs a wallpaper; without one the palette falls back to wayle defaults, [`niri_wayle.go:280`](https://github.com/skea999/feralos/blob/c73d76db5e4dbb42d97ca7d3047459962bf8e0bf/src/chrootPhase/desktops/niri_wayle.go#L280)), the `[styling]` table has no `palette` entry. The administration daemon `ursine` requires that entry (its side: ursine brief 21) and fails. No other file in the source or the package `wayle-config` seeds a palette (searched `src` and `docs` at e2ecda9; at c73d76d the five files of `wayle-config` 0.1.2 at aports e05c36e, `APKBUILD`, `greeter.sh`, `feralos-reboot`, `pam-passwd`, `niri-base.kdl` and `niri-portals.conf`, contain no "palette"). Where the configuration comes from at c73d76d: the template `wayleConf` ([`niri_wayle.go:299`](https://github.com/skea999/feralos/blob/c73d76db5e4dbb42d97ca7d3047459962bf8e0bf/src/chrootPhase/desktops/niri_wayle.go#L299)) is written to `~/.config/wayle/config.toml` by the installer ([`:381`](https://github.com/skea999/feralos/blob/c73d76db5e4dbb42d97ca7d3047459962bf8e0bf/src/chrootPhase/desktops/niri_wayle.go#L381)); a comment ([`:291` to `:297`](https://github.com/skea999/feralos/blob/c73d76db5e4dbb42d97ca7d3047459962bf8e0bf/src/chrootPhase/desktops/niri_wayle.go#L291)) says it stays installer-written on purpose (owner decision 2026-11-23: files under `/home` are installer-owned and user-editable). `wayle-config` 0.1.2 adds only `/usr/share/feralos/wayle/niri/base.kdl` and `/etc/xdg-desktop-portal/niri-portals.conf`, both for niri.

**Observed** on a fresh FeralOS desktop, as the desktop user:

```
$ ursinectl-0.48.0 --json --yes --as-user skea999 theming theme_get
code: Internal
error: wayle [styling] has no palette
wayle [styling] in the user's config:
[styling]
theme-provider = "matugen"
rounding = "lg"
```

After a `[styling.palette]` table was added by hand, `theme_get` and `theme_apply` worked.

**Expected:** either the first login leaves a palette (a seeded default that matugen replaces), or ursine reads the configuration without one; the two issues are the two halves of the same gap.
