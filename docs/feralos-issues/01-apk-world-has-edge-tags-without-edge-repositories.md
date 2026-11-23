# apk cannot change anything on an installed machine: the world file has `@edge` packages and the repositories have no `@edge` line

Kind: defect. FeralOS source: branch `develop`, commit 8a5c900.

The installer appends the `@edge` repositories, installs the `extraPackagesEdge` packages from them (they are recorded in `/etc/apk/world` with the `@edge` tag), and then comments the `@edge` repositories out again (`src/chrootPhase/features/edgerepos.go:51` adds, `:58` installs, `:63` comments out). The installer's own comment names the consequence: "a world holding mesa@edge with disabled repos hard-fails every subsequent apk add" (`src/chrootPhase/chroot_phase.go:145`). On the installed machine every `apk add` and `apk del` then stops before it changes anything. The repository file the sed command edits has no `@edge` line at all on this machine, not even a commented one; why it differs from what `edgerepos.go:63` leaves behind was not traced.

**Observed** on a fresh FeralOS install (hardening on, dinit, btrfs root, niri desktop), as root:

```
$ cat /etc/apk/repositories
https://dl-cdn.alpinelinux.org/alpine/v3.23/main
https://dl-cdn.alpinelinux.org/alpine/v3.23/community

$ grep @ /etc/apk/world
mesa@edge
mesa-dri-gallium@edge
mesa-egl@edge
mesa-gbm@edge
mesa-gl@edge
mesa-gles@edge
mesa-vulkan-virtio@edge

$ apk add tree
WARNING: The repository tag for world dependency 'mesa@edge' does not exist
...
ERROR: Not committing changes due to missing repository tags.
[exit 99]
```

The package manager actions of the administration daemon `ursine` fail the same way: `install_apk package=tree` and `preview_apk_install package=tree` end in `Not committing changes due to missing repository tags.`, and `remove_apk package=jq` answers `World updated, but the following packages are not removed due to:` followed by the same error. After the two `@edge` repository lines were added to `/etc/apk/repositories` by hand, `apk add tree` and `apk del tree` worked (through ursine: install and remove both passed).

**Expected:** an installed machine whose `apk add` and `apk del` work: the `@edge` repositories stay enabled, or the `@edge` entries in the world file are retagged, so the repository list and the world file agree.
