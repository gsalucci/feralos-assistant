# With hardening on, AppArmor is enabled in the kernel but its tools are not installed, and the verification reports a missing boot link

Kind: defect. FeralOS source: branch `develop`, commit 8a5c900.

With `enableHardening` the installer asks for the package `hardening-config`, which by its own comment pulls "the apparmor stack" in as dependencies (`src/chrootPhase/features/hardening.go:14`), and the package rules enable the `apparmor` service at boot through it (`src/variables/internal_rules.yaml:683`). The verification run after the install checks for the link in `boot.d` (`tests/harness/internal/service/verify_builders.go:215`). On the machine below the kernel part is there and the userspace part is not.

**Observed** on a fresh FeralOS install (hardening on, dinit):

```
kernel: Y, boot line has apparmor=1 security=apparmor
installer verification of this install said: config_packages_hardening FAIL: apparmor boot.d link missing
dinit services named apparmor in boot.d: 1; is it started: no
sh: aa-status: not found
```

The administration daemon `ursine` agrees: in its AppArmor module (stock machine, 43 well-formed calls recorded) every call answered `unavailable`, `apparmor tools are not installed`. After `apk add apparmor apparmor-utils apparmor-profiles` the module works.

Cause not traced: the saved evidence does not say whether `hardening-config` was installed, and "boot.d link missing" (verification) next to "1" (the later count) is not explained.

**Expected:** a hardened install that has AppArmor's tools and a started `apparmor` service, and a verification that agrees with the machine.
