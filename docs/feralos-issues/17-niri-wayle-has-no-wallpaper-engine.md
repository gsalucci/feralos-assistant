# The niri and Wayle desktop installs no wallpaper engine, so no wallpaper can be set and the desktop stays grey

Kind: defect. FeralOS source: `skea999/feralos` at `develop` commit `ff9bbe6`, desktop `niriWayle`.
Status: seen on 2026-11-28 on a fresh install (FeralOS `develop` installed by the desktop test harness, Alpine 3.24.4 base, dinit, niri, Wayle 0.7.0, session of `skea999`). Not filed yet.

The niri and Wayle desktop says that Wayle provides the wallpaper ([`docs/guides/niriwayle.md:3`](https://github.com/skea999/feralos/blob/ff9bbe6c7593a124046e90c001f69736ace3799a/docs/guides/niriwayle.md#L3), "bar, notifications, OSD, wallpaper built in"), and ships two default pictures in `/usr/share/wallpapers/` (same file, line 9). But Wayle 0.7.0 does not draw the wallpaper itself: `wayle wallpaper set` hands the picture to an external daemon, `awww` or `swww`. Neither is in the package list of the desktop ([`src/variables/internal_rules.yaml:503`](https://github.com/skea999/feralos/blob/ff9bbe6c7593a124046e90c001f69736ace3799a/src/variables/internal_rules.yaml#L503)), and a search of `develop` for `swww` or `awww` finds nothing. So the desktop starts grey, the shipped pictures are never shown, and any attempt to set a wallpaper fails. The colour palette cannot come from a wallpaper either: the desktop ships `matugen` (same package list), the "dynamic wallpaper theming backend" ([`src/variables/internal_rules.yaml:495`](https://github.com/skea999/feralos/blob/ff9bbe6c7593a124046e90c001f69736ace3799a/src/variables/internal_rules.yaml#L495)), and ursine's theme reading answers "wayle matugen palette not generated yet" with the advice to set a wallpaper once.

**Observed** (commands run as `skea999` in the running session):

```
$ wayle wallpaper set /usr/share/wallpapers/feralos-default.png
Error: Failed to set wallpaper: neither awww nor swww found in PATH

# after: apk add swww   (Alpine has swww-0.11.2-r0)
$ wayle wallpaper set /usr/share/wallpapers/feralos-default.png
Error: Failed to set wallpaper: wallpaper daemon is not running - start awww-daemon or swww-daemon

# after starting swww-daemon in the session
$ wayle wallpaper set /usr/share/wallpapers/feralos-default.png
Wallpaper set to /usr/share/wallpapers/feralos-default.png
```

The picture then showed on screen at once, with no restart. Two more things seen at that point: `wayle wallpaper info` still printed `Current: (none)`, and `~/.cache/wayle/matugen-colors.json` was not rewritten by the successful call (it had been written once, at the first, failed call).

**Expected:** a fresh niri and Wayle desktop shows the FeralOS wallpaper, and `wayle wallpaper set <picture>` works. One way: add `swww` to the `niriWayle` package list and start `swww-daemon` with the session (a user service next to `wayle.user`, or in the `wayle-session` script), then set `/usr/share/wallpapers/feralos-default.png` once at first login. Also worth a check in the desktop harness: after login, `wayle wallpaper set` of the shipped picture answers success.

Not checked: whether Wayle starts the daemon itself when it is installed but not running at session start (here it did not), and whether `awww` (the newer name of the project) is packaged for Alpine.

How the test machine was changed meanwhile: `apk add swww` and `swww-daemon` started by hand in the session (gone at the next login).
