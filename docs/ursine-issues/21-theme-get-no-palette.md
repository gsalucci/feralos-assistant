# `theme_get` and `theme_apply` fail with `wayle [styling] has no palette` on a fresh desktop

Kind: behaviour. ursine tag: v0.48.0.

The wayle reader requires a `[styling].palette` table and answers `Internal` when it is absent ([`src/ursine-core/src/modules/theming/wayle.rs:20`](https://github.com/skea999/ursine/blob/v0.48.0/src/ursine-core/src/modules/theming/wayle.rs#L20)). Its own header says why it expects one: a dynamic provider (matugen, pywal, wallust) injects the palette when it runs ([`src/ursine-core/src/modules/theming/wayle.rs:3`](https://github.com/skea999/ursine/blob/v0.48.0/src/ursine-core/src/modules/theming/wayle.rs#L3)). A configuration that names a provider but has not been through it yet has no palette, so the read fails although nothing is wrong.

**Observed** on a fresh FeralOS desktop (ursine v0.48.0), run as the desktop user:

```
$ ursinectl --json --yes --as-user skea999 theming theme_get
code: Internal
error: wayle [styling] has no palette
wayle [styling] in the user's config:
[styling]
theme-provider = "matugen"
rounding = "lg"
```

`theme_apply` (with `{}`, with `show_minimize` true and false) fails with the same message. After a `[styling.palette]` table was added to that file, `theme_get` returned the palette background and `theme_apply` wrote the GTK 3 and GTK 4 colour files and the environment file.

**Expected:** a typed answer with a `fix` (for example `unavailable`: the theme provider has not produced a palette yet), not `Internal`, or a way to read the colours the provider will use.
