# FeralOS issues

Checked on 2026-11-24 against `develop` at commit `c73d76d` (full: `c73d76db5e4dbb42d97ca7d3047459962bf8e0bf`), and `skea999/feralos-aports` at `e05c36e`. The briefs were written on 2026-11-23 at `e2ecda9`. Issue states are those of 2026-11-24.

## Still to open

- [16](16-boot-permissions-break-the-lock-screen.md): the boot permission script strips the set-group-id bit of `unix_chkpwd`, so the lock screen refuses every password after a reboot (seen 2026-11-28, `feralos-aports` at `07e38f3`).
- [17](17-niri-wayle-has-no-wallpaper-engine.md): the niri and Wayle desktop installs no wallpaper engine (`swww` or `awww`), so `wayle wallpaper set` fails and the desktop stays grey (seen 2026-11-28, `feralos` `develop` at `ff9bbe6`).

Briefs 1 to 15: every brief is filed (checked 2026-11-24 00:52; upstream `develop` has moved on to `36225ac`, two commits after the re-check below, both about the dconf database, not re-read).

## Filed

| Brief | Issue | State | What the re-check at c73d76d adds |
|---|---|---|---|
| [1](01-apk-world-has-edge-tags-without-edge-repositories.md) | [feralos #2](https://github.com/skea999/feralos/issues/2) | closed | Closed as worked around. Nothing new: the commit does not touch the code it cites. |
| [2](02-hardening-without-apparmor-userspace.md) | [feralos #3](https://github.com/skea999/feralos/issues/3) | open | Nothing new from the commit; it still needs a new install to confirm that the packaging change fixed it. |
| [3](03-wayle-configuration-has-no-palette.md) | [feralos #4](https://github.com/skea999/feralos/issues/4) | closed | Still present at c73d76d: the installer still writes the table without a palette (`niri_wayle.go:307`), and `wayle-config` 0.1.2 carries no wayle user configuration. The issue links point at lines that moved (332, 361 and 334 are now 278, 307 and 280 at c73d76d); the links still work because they name the old commit. |
| [4](04-tracee-log-grows-messages-quickly.md) | [feralos #5](https://github.com/skea999/feralos/issues/5) | open | Nothing new from the commit. |
| [5](05-no-ext4-or-xfs-formatting-tools.md) | [feralos #6](https://github.com/skea999/feralos/issues/6) | closed | Closed by decision: the tools will not be shipped, and ursine must not offer those file systems when the tools are missing. Still true at c73d76d. Issue 13 is a closed duplicate. |
| [6](06-install-hangs-when-a-coupled-package-fails-to-install.md) | [feralos #7](https://github.com/skea999/feralos/issues/7) | open | Nothing new; the rule it cites is on the same line at c73d76d. |
| [7](07-empty-kernel-command-line-when-assembly-fails.md) | [feralos #10](https://github.com/skea999/feralos/issues/10) | open | Nothing new from the commit. |
| [8](08-security-switches-default-to-off-when-the-key-is-missing.md) | [feralos #8](https://github.com/skea999/feralos/issues/8) | open | Nothing new from the commit. |
| [9](09-signing-tools-read-a-static-kernel-command-line.md) | [feralos #9](https://github.com/skea999/feralos/issues/9) | open | Nothing new from the commit. |
| [10](10-audit-watches-are-inserted-again-on-every-run.md) | [feralos-aports #2](https://github.com/skea999/feralos-aports/issues/2) | open | Nothing new; the newest aports commit (e05c36e) does not touch this package. |
| [11](11-command-line-triggers-name-a-file-not-a-directory.md) | [feralos-aports #1](https://github.com/skea999/feralos-aports/issues/1) | open | Nothing new; the newest aports commit (e05c36e) does not touch these packages. |
| [12](12-harness-verify-and-run-install-leave-the-security-switches-off.md) | [feralos #11](https://github.com/skea999/feralos/issues/11) | open | Nothing new: c73d76d edits `verify_builders.go` only after line 381 and adds no switch handling. |
| [13](13-no-test-covers-the-three-security-switches.md) | [feralos #12](https://github.com/skea999/feralos/issues/12) | open | Nothing new from the commit. |
| [14](14-stale-documents-after-the-security-split-and-the-package-moves.md) | [feralos #14](https://github.com/skea999/feralos/issues/14) | open | All six statements remain at c73d76d. To add as a comment: item 1 is now at `package-configs.md` line 27, and that row also says `wayle-config 0.1.1-r0` while the package and the row at line 22 say 0.1.2-r0. The commit fixed one more stale line (`INSTALLER.md:56`, `branding.go`), which the issue does not list. |
| [15](15-first-apk-change-removes-the-disk-unlock-tools.md) | [feralos #15](https://github.com/skea999/feralos/issues/15) | closed | Closed by the reporter as intended behaviour: "This is intended behavior. There is an helper in case binding is needed again." Not a defect; the observation stands as a description of what the first `apk` change does. |
