# apk cannot change anything on an installed machine: the world file has `@edge` packages and the repositories have no `@edge` line

Kind: defect. FeralOS source: branch `develop`, commit e2ecda9.
Status: open at e2ecda9 (2026-11-23), the installer still adds, uses and comments out the `@edge` repositories the same way. Filed as issue 2 on `skea999/feralos`: the owner first answered that it is cosmetic and that the `@edge` packages leave `variables.yaml` before the first release, then the reporter closed it on 2026-11-23 with the comment "Worked aroud. Closing" (sic). The brief stays as the record. c73d76d does not touch the code this brief cites.

The installer appends the `@edge` repositories, installs the `extraPackagesEdge` packages from them (they are recorded in `/etc/apk/world` with the `@edge` tag), and then comments the `@edge` repositories out again ([`src/chrootPhase/features/edgerepos.go:51`](https://github.com/skea999/feralos/blob/e2ecda95247be3400918f141b6f2593ac4ee7bb0/src/chrootPhase/features/edgerepos.go#L51) adds, [`:58`](https://github.com/skea999/feralos/blob/e2ecda95247be3400918f141b6f2593ac4ee7bb0/src/chrootPhase/features/edgerepos.go#L58) installs, [`:63`](https://github.com/skea999/feralos/blob/e2ecda95247be3400918f141b6f2593ac4ee7bb0/src/chrootPhase/features/edgerepos.go#L63) comments out). The installer's own comment names the consequence: "a world holding mesa@edge with disabled repos hard-fails every subsequent apk add" ([`src/chrootPhase/chroot_phase.go:150`](https://github.com/skea999/feralos/blob/e2ecda95247be3400918f141b6f2593ac4ee7bb0/src/chrootPhase/chroot_phase.go#L150)). The packages come from the list [`extraPackagesEdge` in `src/variables/variables.yaml:62`](https://github.com/skea999/feralos/blob/e2ecda95247be3400918f141b6f2593ac4ee7bb0/src/variables/variables.yaml#L62). On the installed machine every `apk add` and `apk del` then stops before it changes anything. The repository file the sed command edits has no `@edge` line at all on this machine, not even a commented one; why it differs from what `edgerepos.go:63` leaves behind was not traced.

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

## Workaround in use

On our test machine (FeralOS installed 2026-11-23 on build server xps9700, apk-tools 3.0.9, Alpine 3.24.4 base with the 3.23 repositories) the tag `@edge` points at an empty local repository with a locally signed index. Commands, as root (the script is `feralos-vm/guest/apk-edge-workaround.sh`, run twice adds no second line):

```
openssl genrsa -out /root/empty-edge.rsa 2048
openssl rsa -in /root/empty-edge.rsa -pubout -out /etc/apk/keys/empty-edge.rsa.pub
mkdir -p /var/lib/empty-edge/x86_64 && T=$(mktemp -d)
apk index --allow-untrusted -o $T/u.tgz
openssl dgst -sha1 -sign /root/empty-edge.rsa -out $T/.SIGN.RSA.empty-edge.rsa.pub $T/u.tgz
(cd $T && tar --format=ustar -b1 -cf - .SIGN.RSA.empty-edge.rsa.pub | head -c 1024 | gzip -n > sig.tgz)
cat $T/sig.tgz $T/u.tgz > /var/lib/empty-edge/x86_64/APKINDEX.tar.gz
grep -qxF '@edge /var/lib/empty-edge' /etc/apk/repositories || echo '@edge /var/lib/empty-edge' >> /etc/apk/repositories
apk update
```

Observed:
- Before: `apk add -s figlet` and `apk add figlet` ended `ERROR: Not committing changes due to missing repository tags.` (exit 99); `ursinectl-0.48.0 packages_apk install_apk package=figlet` and `remove_apk` printed the same error. `list_apk_updates` already worked.
- Unsigned empty index, plain `apk`: `apk update` printed `UNTRUSTED signature` and `apk add figlet` still stopped with the same error for every `@edge` world entry (the tag stays missing), so the unsigned index does not work without `--allow-untrusted`, which the daemon does not pass.
- Signed index (above), plain `apk`: `apk update` clean, `apk add figlet`, `apk del figlet` and `apk upgrade -s` succeed; the seven `mesa*` packages keep version 26.3.1-r0 and are not in the upgrade list; through `ursinectl-0.48.0` `install_apk package=figlet` installed, `remove_apk package=figlet` purged, `list_apk_updates` answered. `/etc/apk/world` is byte-identical afterwards (sha256 fd01bff3...964b before and after); no reboot needed.
- Side effect: the first apk change purges packages that no world entry needs (nine on this machine: clevis, cracklib, cracklib-words, jose, libjose, libpwquality, libpwquality-lang, luksmeta, udisks2-libs). Any first apk transaction on the real machine would do the same once apk can commit.

Signing answer: `abuild-sign` is absent; `openssl` is present. `apk index` has no signing option and `apk mkndx --sign-key` writes a v3 `packages.adb` that apk does not read from a directory repository (`ADB block error` when named directly with an empty index), so the smallest working fix is a local key from `openssl` plus a hand-made signature member in front of the `apk index` output, with the public key in `/etc/apk/keys`.

Undo: `sed -i '\#^@edge /var/lib/empty-edge$#d' /etc/apk/repositories; rm -rf /var/lib/empty-edge /etc/apk/keys/empty-edge.rsa.pub /root/empty-edge.rsa`.
