# With hardening on, AppArmor is enabled in the kernel but its tools are not installed, and the verification reports a missing boot link

Kind: defect. FeralOS source: branch `develop`, commit e2ecda9.
Status: not re-run at e2ecda9 (2026-11-23), the packaging this brief described was replaced by commit a590a75 (AppArmor now ships in `base-security-config`), so the failure needs a new install to confirm. Filed as issue 3 on `skea999/feralos` (open, no comment). c73d76d does not touch the packaging; the `verify_builders.go:223` link was re-verified at c73d76d (the commit added lines after line 381 only).

When this was observed, the installer asked for the package `hardening-config` under `enableHardening`, which by its own comment pulled "the apparmor stack" in as dependencies, and the package rules enabled the `apparmor` service at boot through it. That is no longer how the source works. Since the security split of 2026-11-22 (commit a590a75), `hardening-config` no longer carries AppArmor ([`src/chrootPhase/features/hardening.go:14`](https://github.com/skea999/feralos/blob/e2ecda95247be3400918f141b6f2593ac4ee7bb0/src/chrootPhase/features/hardening.go#L14)); AppArmor rides the package `base-security-config` under the separate switch `enableBaseSecurity` (default `true`, [`src/variables/variables.yaml:45`](https://github.com/skea999/feralos/blob/e2ecda95247be3400918f141b6f2593ac4ee7bb0/src/variables/variables.yaml#L45); [`src/chrootPhase/features/basesecurity.go:21`](https://github.com/skea999/feralos/blob/e2ecda95247be3400918f141b6f2593ac4ee7bb0/src/chrootPhase/features/basesecurity.go#L21)). The package depends on `apparmor apparmor-profiles libapparmor apparmor-utils` ([`feralos-aports src/base-security-config/APKBUILD:21`](https://github.com/skea999/feralos-aports/blob/a92ed698ddf27d565c877160c49f5aa2b4c7006d/src/base-security-config/APKBUILD#L21)), and the service rule is [`base-security-config: services: {"apparmor": "boot"}` in `src/variables/internal_rules.yaml:669`](https://github.com/skea999/feralos/blob/c73d76db5e4dbb42d97ca7d3047459962bf8e0bf/src/variables/internal_rules.yaml#L669). The verification check for the boot link moved to the base security group ([`tests/harness/internal/service/verify_builders.go:223`](https://github.com/skea999/feralos/blob/c73d76db5e4dbb42d97ca7d3047459962bf8e0bf/tests/harness/internal/service/verify_builders.go#L223)).

On the machine below the kernel part was there and the userspace part was not.

**Observed** on a fresh FeralOS install (hardening on, dinit) made from the code before that change:

```
kernel: Y, boot line has apparmor=1 security=apparmor
installer verification of this install said: config_packages_hardening FAIL: apparmor boot.d link missing
dinit services named apparmor in boot.d: 1; is it started: no
sh: aa-status: not found
```

The administration daemon `ursine` agrees: in its AppArmor module (stock machine, 43 well-formed calls recorded) every call answered `unavailable`, `apparmor tools are not installed`. After `apk add apparmor apparmor-utils apparmor-profiles` the module works.

Cause not traced: the saved evidence does not say whether `hardening-config` was installed, and "boot.d link missing" (verification) next to "1" (the later count) is not explained. The current source looks consistent with a fix (the package that carries the kernel tokens is the one that depends on the tools), but no machine was built from it to check.

**Expected:** a hardened install that has AppArmor's tools and a started `apparmor` service, and a verification that agrees with the machine. Please re-check with an install from current `develop`.
