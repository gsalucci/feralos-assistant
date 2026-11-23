# Changing the scanner configuration rewrites `airscan.conf` and drops its comments and every other option

Kind: defect. first seen at v0.48.0, still present at 5c26e48.

Status: open, not filed at 5c26e48 (2026-11-23), the file is still rewritten from the parsed devices and discovery flag only; not re-run.

`set_scanner_device`, `remove_scanner_device` and `set_scanner_discovery` read the file into a list of devices and one discovery flag ([`src/ursine-core/src/modules/scanners/mod.rs:127`](https://github.com/skea999/ursine/blob/5c26e48cd408a30eac87a6d9c2900219cb58f029/src/ursine-core/src/modules/scanners/mod.rs#L127)) and write the file back from only those ([`src/ursine-core/src/modules/scanners/mod.rs:164`](https://github.com/skea999/ursine/blob/5c26e48cd408a30eac87a6d9c2900219cb58f029/src/ursine-core/src/modules/scanners/mod.rs#L164), [`src/ursine-core/src/modules/scanners/mod.rs:190`](https://github.com/skea999/ursine/blob/5c26e48cd408a30eac87a6d9c2900219cb58f029/src/ursine-core/src/modules/scanners/mod.rs#L190)). Comments, the `[blacklist]` section and every other option in `[options]` are lost. The previous file is kept once as `airscan.conf.ursine-backup`, and the next write moves it one slot older, so after the configured number of writes it is gone too. Nothing in the documentation of the actions ("Enable or disable airscan discovery") says the file is regenerated.

**Observed** on FeralOS (ursine v0.48.0), `/etc/sane.d/airscan.conf` with comments, a blacklist and a second option; one call changes only discovery:

```
$ cat /etc/sane.d/airscan.conf
# airscan.conf written by the administrator, with comments
# manual devices
[devices]
"Office" = http://192.168.1.50/eSCL, ESCL
; a second one, commented out
#"Garage" = http://192.168.1.51/eSCL, ESCL

[options]
# keep discovery for now
discovery = enable
; timeout in seconds
model-dns-sd = disable
[blacklist]
#model = "Xerox*"
ip = 10.0.0.0/8
$ ursinectl-0.48.0 --json --yes scanners set_scanner_discovery enabled=false
{"path":"/etc/sane.d/airscan.conf","exists":true,"discovery_disabled":true,...}
$ cat /etc/sane.d/airscan.conf
[devices]
"Office" = http://192.168.1.50/eSCL, ESCL

[options]
discovery = disable
```

The `model-dns-sd = disable` option and the `ip = 10.0.0.0/8` blacklist entry are gone, and the answer does not say so.

**Expected:** the call changes only the lines it owns and keeps the rest of the file, or it refuses a file that has content it cannot keep, with a typed error and a `fix`.
