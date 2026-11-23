# `set_default_firewall_zone` fails: `--set-default-zone` is combined with `--permanent`

Kind: defect. ursine tag: v0.48.0.
Status: fixed at 5c26e48 (2026-11-23), issue 3 is closed and the code shows the fix (not re-run).
Fixed by commit e4fcb7e (0.49.0): `src/ursine-core/src/modules/firewall/mod.rs:39` is now `run(&[&format!("--set-default-zone={zone}")]).await?;`, without `--permanent`.

The handler runs `firewall-cmd --set-default-zone=<zone> --permanent` ([`src/ursine-core/src/modules/firewall/mod.rs:36`](https://github.com/skea999/ursine/blob/v0.48.0/src/ursine-core/src/modules/firewall/mod.rs#L36)). `--set-default-zone` is a stand-alone option of `firewall-cmd` (it changes the runtime and the permanent configuration by itself) and cannot be combined with `--permanent`.

**Observed** on Alpine edge with firewalld 2.5.2 and ursine v0.48.0: the call fails with `Can't use stand-alone options with other options`.

**Expected:** `--set-default-zone=<zone>` alone.

**Also on FeralOS** (dinit) with firewalld 2.4.1 and ursine v0.48.0, the same failure:

```
$ ursinectl-0.48.0 --json --yes firewall set_default_firewall_zone zone=work
code: Internal
error: command failed: usage: 'firewall-cmd --help' for usage information or see firewall-cmd(1) man page
Can't use stand-alone options with other options.
```

The call `firewall-cmd` received was `firewall-cmd --set-default-zone=work --permanent`. Run by hand, `firewall-cmd --set-default-zone=work --permanent` fails the same way (exit 2), and `firewall-cmd --set-default-zone=work` alone prints `success` and `--get-default-zone` then answers `work`. So the failure is the same in firewalld 2.4.1 and 2.5.2.
