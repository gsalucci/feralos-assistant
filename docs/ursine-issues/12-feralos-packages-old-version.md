# FeralOS packages 0.35.0 while the latest release is v0.48.0

Kind: packaging. ursine tag: v0.48.0.

`feralos-aports` `src/ursine/APKBUILD` has `pkgver=0.35.0`; the latest release here is v0.48.0. The APKBUILD comments still mention PAM, which this repository replaced with shadow authentication. Anything built against the current action interface does not match the daemon a FeralOS install runs.

(This one may belong in `skea999/feralos-aports`.)
