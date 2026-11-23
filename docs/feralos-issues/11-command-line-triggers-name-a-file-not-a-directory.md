# The `cmdline.d` triggers of `base-security-config` and `hardening-config` name a file, and an apk trigger on a file path does not fire

Kind: defect. Package source: `skea999/feralos-aports`, commit a92ed69 (found while reviewing FeralOS e2ecda9).
Status: open at a92ed69 (2026-11-23). Settled by an experiment with apk-tools 2.14.13 (Alpine 3.22); not tested with apk-tools 3. Filed as issue 1 on `skea999/feralos-aports` (open, no comment).

`base-security-config` declares `triggers="$pkgname.trigger=/etc/kernel/cmdline.d/40-apparmor.conf"` ([`base-security-config/APKBUILD:25`](https://github.com/skea999/feralos-aports/blob/a92ed698ddf27d565c877160c49f5aa2b4c7006d/src/base-security-config/APKBUILD#L25)) and `hardening-config` declares the same with `/etc/kernel/cmdline.d/50-hardening.conf` ([`hardening-config/APKBUILD:35`](https://github.com/skea999/feralos-aports/blob/a92ed698ddf27d565c877160c49f5aa2b4c7006d/src/hardening-config/APKBUILD#L35)). The trigger script says it "watches /etc/kernel/cmdline.d" ([`base-security-config.trigger:4`](https://github.com/skea999/feralos-aports/blob/a92ed698ddf27d565c877160c49f5aa2b4c7006d/src/base-security-config/base-security-config.trigger#L4)). An apk trigger path is compared with the directories that a transaction changed, not with file names.

**Observed**, in `alpine:3.22` (apk-tools 2.14.13) with two small packages built by `abuild`: a package `trig` with `triggers="trig.trigger=/etc/kfile/40.conf:/etc/kdir"`, a package `frag1` installing the file `/etc/kfile/40.conf`, and a package `frag2` installing `/etc/kdir/40.conf`. The trigger script appends its arguments to a log.

```
apk add frag1   (file /etc/kfile/40.conf, the trigger names exactly this file)  -> trigger did not fire
apk add frag2   (file /etc/kdir/40.conf, the trigger names the directory /etc/kdir) -> "Executing trig-1-r0.trigger", log: "trigger fired for: /etc/kdir"
```

So a fragment shipped or upgraded under `/etc/kernel/cmdline.d` does not run the trigger as declared. The effect: after an upgrade of either package the installed command line is not rebuilt by the trigger (see also brief 9).

**How verified:** the experiment above, in a throw-away container that was removed afterwards. Not tested: apk-tools 3 (the version that has `apk mkpkg`, which the installer uses). If apk-tools 3 treats file paths differently, the finding is limited to apk-tools 2.

**Expected:** name the directory. Smallest fix: `triggers="$pkgname.trigger=/etc/kernel/cmdline.d"` in both packages (bump `pkgrel`). The trigger script already guards itself and is generic.
