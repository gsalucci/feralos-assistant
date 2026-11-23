# FeralOS packages 0.35.0 while the latest release is v0.49.0

Kind: packaging. First seen at v0.48.0, still present at 5c26e48 (checked on 2026-11-23).
Status: closed but still present at 5c26e48 (2026-11-23), issue 1 on skea999/ursine is closed ("lives in `feralos-aports`") but `feralos-aports` still has `pkgver=0.35.0`.

`feralos-aports` `src/ursine/APKBUILD` has `pkgver=0.35.0` and `pkgrel=0` (line 53); the latest release is v0.49.0 (published 2026-11-23). The APKBUILD still describes "PAM auth" (line 2), builds with `--features pam` (lines 6, 85) and installs `/etc/pam.d/ursine`; upstream authenticates with shadow (`src/ursine-core/src/auth/shadow.rs`). Anything built against the current action interface does not match the daemon a FeralOS install runs.

(This one belongs in `skea999/feralos-aports`.)
