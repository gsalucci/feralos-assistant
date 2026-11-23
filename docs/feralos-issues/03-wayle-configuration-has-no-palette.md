# A fresh desktop's wayle configuration has no palette, so tools that read it fail

Kind: behaviour. FeralOS source: branch `develop`, commit e2ecda9.
Status: open at e2ecda9 (2026-11-23), the seeded `[styling]` table still has no palette; filed as issue 4, closed by the owner the same day with no fixing commit ("related to the ursine project", fix not yet checked).

The installer writes the wayle configuration with `theme-provider = "matugen"` and no palette on purpose: "the palette is generated from the wallpaper by matugen (installed); no static palette seeded" ([`src/chrootPhase/desktops/niri_wayle.go:332`](https://github.com/skea999/feralos/blob/e2ecda95247be3400918f141b6f2593ac4ee7bb0/src/chrootPhase/desktops/niri_wayle.go#L332), the table itself at [`:361`](https://github.com/skea999/feralos/blob/e2ecda95247be3400918f141b6f2593ac4ee7bb0/src/chrootPhase/desktops/niri_wayle.go#L361)). Until matugen has produced a palette (it needs a wallpaper; without one the palette falls back to wayle defaults, [`niri_wayle.go:334`](https://github.com/skea999/feralos/blob/e2ecda95247be3400918f141b6f2593ac4ee7bb0/src/chrootPhase/desktops/niri_wayle.go#L334)), the `[styling]` table has no `palette` entry. The administration daemon `ursine` requires that entry (its side: ursine brief 21) and fails. No other file in the source or the package `wayle-config` seeds a palette (searched `src` and `docs`).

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
