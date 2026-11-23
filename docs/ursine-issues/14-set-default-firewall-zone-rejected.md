# `set_default_firewall_zone` fails: `--set-default-zone` is combined with `--permanent`

Kind: defect. ursine tag: v0.48.0.

The handler runs `firewall-cmd --set-default-zone=<zone> --permanent` ([`src/ursine-core/src/modules/firewall/mod.rs:36`](https://github.com/skea999/ursine/blob/v0.48.0/src/ursine-core/src/modules/firewall/mod.rs#L36)). `--set-default-zone` is a stand-alone option of `firewall-cmd` (it changes the runtime and the permanent configuration by itself) and cannot be combined with `--permanent`.

**Observed** on Alpine edge with firewalld 2.5.2 and ursine v0.48.0: the call fails with `Can't use stand-alone options with other options`.

**Expected:** `--set-default-zone=<zone>` alone.
