# `upgrade_apk_package` does not upgrade an installed package

Kind: defect. first seen at v0.48.0, still present at 5c26e48.

Status: open, not filed at 5c26e48 (2026-11-23), still `apk add` without `--upgrade`; not re-run.

The handler runs `apk add <package>` ([`src/ursine-core/src/modules/packages_apk/mod.rs:91`](https://github.com/skea999/ursine/blob/5c26e48cd408a30eac87a6d9c2900219cb58f029/src/ursine-core/src/modules/packages_apk/mod.rs#L91)); the action is documented as "Upgrade one installed APK package". `apk add` on a package that is already installed keeps the installed version unless it is given `--upgrade`, so the call answers success and changes nothing. Given a package that is not installed, the same call installs it, which the name and the documentation do not suggest either.

**Observed** on FeralOS (ursine v0.48.0; the `@edge` repository lines were added first, because on the stock install the world file names `@edge` packages and `/etc/apk/repositories` has no `@edge` line). `networkmanager-bluetooth` is installed at 1.52.2 and the index offers 1.54.3:

```
$ ursinectl-0.48.0 --json --yes packages_apk upgrade_apk_package package=networkmanager-bluetooth
(1/9) Purging clevis (23-r0)
...
OK: 3544.9 MiB in 1220 packages
[exit 0]
$ apk version -l '<'
networkmanager-bluetooth-1.52.2-r0      < 1.54.3-r0
[exit 0]
$ apk add --simulate --upgrade networkmanager-bluetooth
(13/17) Upgrading networkmanager-bluetooth (1.52.2-r0 -> 1.54.3-r0)
$ ursinectl-0.48.0 --json --yes packages_apk upgrade_apk_package package=tree
(1/1) Installing tree (2.2.1-r0)
```

The nine "Purging" lines are apk's own clean-up of packages that are installed but not in the world file (a plain `apk add --simulate networkmanager-bluetooth` prints the same nine). It is not caused by ursine, but it means an `apk add` based call can remove unrelated packages, which the documentation of an upgrade does not hint at.

**Expected:** `apk add --upgrade <package>`, and `not_found` (or a typed error with a `fix`) when the package is not installed.
