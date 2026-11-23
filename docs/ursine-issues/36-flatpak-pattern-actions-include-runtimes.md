# The flatpak pattern actions also match runtimes, and their preview answers bare ids

Kind: behaviour. first seen at v0.48.0, still present at 5c26e48.

Status: open, not filed at 5c26e48 (2026-11-23), the regex still matches runtimes and the preview still answers bare ids; not re-run.

`flatpak_remove_regex` and `flatpak_upgrade_regex` are documented as "Preview/apply removing (updating) installed Flatpaks matching a regex" ([`src/ursine-api/src/action.rs:262`](https://github.com/skea999/ursine/blob/5c26e48cd408a30eac87a6d9c2900219cb58f029/src/ursine-api/src/action.rs#L262)). They match against the same list as `list_flatpak`, which holds applications and runtimes ([`src/ursine-core/src/modules/packages_flatpak/mod.rs:220`](https://github.com/skea999/ursine/blob/5c26e48cd408a30eac87a6d9c2900219cb58f029/src/ursine-core/src/modules/packages_flatpak/mod.rs#L220)), on the application id or the display name ([`src/ursine-core/src/modules/packages_flatpak/mod.rs:211`](https://github.com/skea999/ursine/blob/5c26e48cd408a30eac87a6d9c2900219cb58f029/src/ursine-core/src/modules/packages_flatpak/mod.rs#L211)). Only the ids go on ([`src/ursine-core/src/modules/packages_flatpak/mod.rs:204`](https://github.com/skea999/ursine/blob/5c26e48cd408a30eac87a6d9c2900219cb58f029/src/ursine-core/src/modules/packages_flatpak/mod.rs#L204)), so the preview shows neither the kind (application or runtime) nor the branch, and an id that is installed on several branches appears once per branch. A short pattern such as `Platform` selects runtimes, and nothing in the documentation warns of it. (`list_flatpak` is documented as "Installed Flatpak applications" and lists runtimes too; it at least has a `kind` field.)

**Observed** on FeralOS (system installation with four applications and nine runtime entries), ursine v0.48.0:

```
$ ursinectl-0.48.0 --json --yes flatpak flatpak_remove_regex pattern=Mesa system=true dry_run=true
{"dry_run":true,"would_change":["org.freedesktop.Platform.GL.default","org.freedesktop.Platform.GL.default","org.freedesktop.Platform.GL.default","org.freedesktop.Platform.GL.default"]}
$ ursinectl-0.48.0 --json --yes flatpak flatpak_remove_regex pattern=^org.gnome.Platform system=true dry_run=true
{"dry_run":true,"would_change":["org.gnome.Platform","org.gnome.Platform"]}
```

None of the matches is an application. A real run was not made.

**Expected:** the documentation says that runtimes match too, and the preview answers the same fields as `list_flatpak` (id, kind, branch), so the caller can see what would go.
