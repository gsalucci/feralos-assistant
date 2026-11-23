# Case validation: the answers of dev.jsonl and test.jsonl run against the real daemon

Date: 2026-11-23. Branch `fa-valid`, rebased on `baseline-bench` (dev 388 cases, test 596 cases). Daemon: ursine v0.48.0 (`vendor/ursine`). Runner: `evalrun validate` (`crates/evalrun/src/validate.rs`, tests in `crates/evalrun/tests/case_validation.rs`). Nothing learned from `test.jsonl` went into any prompt, the router, the synonym file or any other evaluated part; only case files were changed, and `data/cases/test.sha256` was not created.

## 1. What was done

Every `act` case was expanded into its accepted answers: the first member of each matcher, plus each other `any_of` member on its own (for a `free` argument a sample value, for a `set` the list). Each answer was run with `ursinectl --json --yes <module> <action> key=value...` as root in a throwaway machine, after a fixture step that makes the target exist (or not exist) and with the daemon configuration reset to its own default before every call. Every value is passed as JSON, so a string that looks like a number stays a string; secrets go through standard input.

Besides the accepted answers the runner ran, per `ambiguous` case with a named argument, every action of the module that has that argument: once with the argument left out and once with the nonsense text `__not_given__` (only for arguments that can hold text), and, for the `none` cases of the near-miss sort and a few near neighbours, the closest action (hand-written list: `results/case-validation/nearmiss.json`, 42 entries). Cases with the expectation form `ask_module` (27 in dev, 24 in test) have nothing to execute and were skipped.

Totals: 529 `act` cases (159 dev, 370 test) and 582 accepted answers executed (182 dev, 400 test), 643 arguments-left-out probes, 378 placeholder probes, 42 near-miss probes, 1645 records in `results/case-validation/records.jsonl` (one line each: probe, arguments as run, preparation exit code, outcome, seconds). Three dev cases (`packages_apk-install-023`, `packages_apk-preview-025`, `packages_apk-remove-026`) became `ask_module` cases in the branch merged during the work; their records of the old form were dropped.

## 2. The machine

* Server `medion`, box pod `fa-valid-vm`, `--vm` (own kernel 6.12.117, root), size large (4 processors, 8 GB). The other server was unreachable. The pod is stopped when idle and dropped at the end.
* Image `tests/case-validation/Containerfile`: Alpine edge with the tools the modules call: firewalld 2.5.2, NetworkManager, flatpak, cups, sane, bluez, btrbk, btrfs-progs, parted, booster, niri (binary only), apparmor with apparmor-utils and apparmor-profiles, dcron, openrc, dinit (installed), e2fsprogs, xfsprogs, f2fs-tools, exfatprogs, ntfs-3g-progs, dosfstools.
* `ursinectl` built from tag v0.48.0 by `tests/case-validation/build-ursinectl.sh` inside the machine. One change to the copy in the machine, none in the repository: the error branch also prints the wire error code (`code: Invalid`) on its own line, because the stock tool prints only the message. Every other line and the exit codes are as shipped. The patched binary was not compared byte for byte with the stock one on a sample; the change is one added `eprintln!`.
* Fixture `tests/case-validation/fixture.sh`: daemons started by hand (dbus, firewalld, NetworkManager, cupsd); loop devices stand in for disks (`/dev/sdb` is mapped to `/dev/loop1` and so on by `device-map.json`, because the kernel cannot give a loop device an `sd` name; the record keeps both the case's arguments and the ones run); `disks_format = true` in the daemon configuration, the only change to the configuration the daemon writes itself with `config init`; a btrfs file system on a loop device mounted as `/home` and `/.snapshots`; dummy OpenRC init scripts for the service names of the cases, with OpenRC state; a login user `fxuser` for user Flatpak installations; log files, apparmor profile files, a niri configuration, users with the user numbers of the cases, network profiles made with `nmcli`, printers made with `lpadmin`.
* Hardware calls (bluetooth, wifi and connection actions of network, printer and scanner calls that contact a device) run with a 5 second limit; after 3 timeouts of one action the remaining answers of that action are recorded as `skipped` ("not validated: no hardware"). A call with an argument left out is refused by the command line at once and is always run.

### What could not be provided

| missing | effect |
|---|---|
| `nix` (the edge package needs a library the repository does not have) | every `packages_nix` call answers "nix is not available" |
| bluetooth adapter, wifi, wired devices with the names of the cases, WireGuard kernel support | bluetooth calls time out; `connect_wifi`, `connect_network`, `disconnect_network` and the WireGuard connections fail |
| printers and scanners on the network | `add_printer` cannot reach the printer; scanner file edits work |
| the niri desktop session, Wayle or DankMaterialShell | theming is unavailable; niri set and validate refused (see finding 2) |
| kernel support for AppArmor and kernel modules | the parser and the profile loader fail ("Cache read/write disabled", "unable to find a suitable fs") |
| a btrfs root file system | btrbk lists nothing as managed, so `delete_snapshot` and `restore_snapshot` answer "not managed by btrbk" or "Resource busy" on a mount point |
| a booted OpenRC or dinit | services run on dummy scripts; the `dinit` capability is off; `booster_regenerate` needs `/lib/modules` |
| disk space (root file system 3.9 GB) | Flatpak installs of large runtimes fail |

All modules listed here are marked **not validated in the Alpine machine; see the FeralOS machine pass** (the other pass, `/home/moze/Backups/claude-jobs/feralos-assistant/feralos-vm/`; its `findings.md` did not exist when this document was written, so none of its findings are applied).

## 3. Classes

The class of a record comes from `class_of` in `validate.rs`:

* **accepted**: exit 0 (a finished check that answers `valid: false` also counts).
* **invalid**: the daemon or the command line refuses the arguments, and the message does not say the target is missing.
* **absent**: the target or the hardware is not in the machine: error codes `not_found`, `conflict`, `unavailable`, or a message that says so (the daemon answers a missing device with `invalid`: "device ... is not present in the system"; a missing Flatpak with a failed job: "not installed"). The words are in the `ABSENT` list of the source.
* **environment**: the machine lacks what the call needs (kernel support, space, a login user as principal); the `ENVIRONMENT` list.
* **no hardware**: timeout or skipped by the hardware rule.
* **other**: read by hand. After the last run these are exactly the daemon defects of section 5.

Accepted means the daemon accepted and ran the call. Whether it did what the request says was checked separately (section 4).

## 4. Results

### Effects checked independently

`tests/case-validation/effects.sh` runs a sample of accepted answers, first puts the target in the opposite state with a command that does not go through ursine, then looks at the machine afterwards with another command (the user exists, the port is open in the firewall, the package is installed, the partition is on the disk). Output: `results/case-validation/effects.txt`, 88 checks: 82 pass, 6 fail, and each failure is a daemon or machine finding (section 5, plus `apparmor_profile_set`, which needs kernel support). Passing checks per module: users 5, firewall 5, packages_apk 6, services 5, snapshots 5, disks 6, crontab 5, booster 5, config 6, logs 5, printers 5, scanners 5, network 5, packages_flatpak 7, apparmor 5 (profile read, decode, templates), capabilities 1, system 1. Not checkable here: niri (refused), theming, bluetooth, nix. A first version of this script passed some checks without the call having done anything (the state was already there); the version in the repository puts the opposite state first and the pass counts above come from it.

### Accepted answers by class

### dev.jsonl: accepted answers executed, by class (probe sort alt)

| module | answers run | accepted | invalid | absent | environment | no hardware | other |
|---|---|---|---|---|---|---|---|
| apparmor | 15 | 6 | 0 | 1 | 8 | 0 | 0 |
| bluetooth | 15 | 0 | 0 | 0 | 0 | 15 | 0 |
| booster | 5 | 4 | 0 | 0 | 1 | 0 | 0 |
| capabilities | 2 | 2 | 0 | 0 | 0 | 0 | 0 |
| config | 5 | 5 | 0 | 0 | 0 | 0 | 0 |
| crontab | 3 | 3 | 0 | 0 | 0 | 0 | 0 |
| disks | 6 | 6 | 0 | 0 | 0 | 0 | 0 |
| firewall | 9 | 8 | 0 | 0 | 0 | 0 | 1 |
| logs | 5 | 5 | 0 | 0 | 0 | 0 | 0 |
| network | 13 | 6 | 0 | 6 | 1 | 0 | 0 |
| niri | 4 | 1 | 0 | 0 | 3 | 0 | 0 |
| packages_apk | 13 | 13 | 0 | 0 | 0 | 0 | 0 |
| packages_flatpak | 17 | 10 | 0 | 5 | 2 | 0 | 0 |
| packages_nix | 25 | 0 | 0 | 25 | 0 | 0 | 0 |
| printers | 9 | 8 | 1 | 0 | 0 | 0 | 0 |
| scanners | 5 | 5 | 0 | 0 | 0 | 0 | 0 |
| services | 7 | 7 | 0 | 0 | 0 | 0 | 0 |
| snapshots | 9 | 7 | 0 | 2 | 0 | 0 | 0 |
| system | 4 | 1 | 0 | 3 | 0 | 0 | 0 |
| theming | 5 | 0 | 0 | 5 | 0 | 0 | 0 |
| users | 6 | 6 | 0 | 0 | 0 | 0 | 0 |
| **all** | 182 | 103 | 1 | 47 | 15 | 15 | 1 |

### test.jsonl: accepted answers executed, by class (probe sort alt)

| module | answers run | accepted | invalid | absent | environment | no hardware | other |
|---|---|---|---|---|---|---|---|
| apparmor | 28 | 15 | 0 | 1 | 12 | 0 | 0 |
| bluetooth | 24 | 0 | 0 | 0 | 0 | 24 | 0 |
| booster | 14 | 10 | 0 | 0 | 4 | 0 | 0 |
| capabilities | 12 | 12 | 0 | 0 | 0 | 0 | 0 |
| config | 14 | 14 | 0 | 0 | 0 | 0 | 0 |
| crontab | 12 | 12 | 0 | 0 | 0 | 0 | 0 |
| disks | 16 | 15 | 0 | 0 | 0 | 0 | 1 |
| firewall | 22 | 18 | 0 | 0 | 0 | 0 | 4 |
| logs | 14 | 14 | 0 | 0 | 0 | 0 | 0 |
| network | 22 | 11 | 0 | 10 | 1 | 0 | 0 |
| niri | 13 | 4 | 0 | 0 | 9 | 0 | 0 |
| packages_apk | 31 | 31 | 0 | 0 | 0 | 0 | 0 |
| packages_flatpak | 30 | 19 | 0 | 7 | 4 | 0 | 0 |
| packages_nix | 40 | 0 | 0 | 40 | 0 | 0 | 0 |
| printers | 20 | 17 | 1 | 0 | 2 | 0 | 0 |
| scanners | 14 | 14 | 0 | 0 | 0 | 0 | 0 |
| services | 13 | 13 | 0 | 0 | 0 | 0 | 0 |
| snapshots | 19 | 17 | 0 | 1 | 1 | 0 | 0 |
| system | 13 | 7 | 0 | 6 | 0 | 0 | 0 |
| theming | 13 | 0 | 0 | 13 | 0 | 0 | 0 |
| users | 16 | 16 | 0 | 0 | 0 | 0 | 0 |
| **all** | 400 | 259 | 1 | 78 | 33 | 24 | 5 |

### Cases by verdict

A case gets its worst answer: invalid, else other, else the class of the worst non-accepted answer; "partly accepted" means some answers were accepted and the others absent or environment.

### dev.jsonl: act cases by verdict (worst answer of the case)

| module | act cases | accepted | partly accepted | invalid | absent | environment | no hardware | other |
|---|---|---|---|---|---|---|---|---|
| apparmor | 12 | 5 | 1 | 0 | 0 | 6 | 0 | 0 |
| bluetooth | 9 | 0 | 0 | 0 | 0 | 0 | 9 | 0 |
| booster | 4 | 3 | 0 | 0 | 0 | 1 | 0 | 0 |
| capabilities | 2 | 2 | 0 | 0 | 0 | 0 | 0 | 0 |
| config | 5 | 5 | 0 | 0 | 0 | 0 | 0 | 0 |
| crontab | 3 | 3 | 0 | 0 | 0 | 0 | 0 | 0 |
| disks | 6 | 6 | 0 | 0 | 0 | 0 | 0 | 0 |
| firewall | 9 | 8 | 0 | 0 | 0 | 0 | 0 | 1 |
| logs | 4 | 4 | 0 | 0 | 0 | 0 | 0 | 0 |
| network | 13 | 6 | 0 | 0 | 6 | 1 | 0 | 0 |
| niri | 4 | 1 | 0 | 0 | 0 | 3 | 0 | 0 |
| packages_apk | 13 | 13 | 0 | 0 | 0 | 0 | 0 | 0 |
| packages_flatpak | 14 | 7 | 0 | 0 | 5 | 2 | 0 | 0 |
| packages_nix | 19 | 0 | 0 | 0 | 19 | 0 | 0 | 0 |
| printers | 8 | 8 | 0 | 0 | 0 | 0 | 0 | 0 |
| scanners | 5 | 5 | 0 | 0 | 0 | 0 | 0 | 0 |
| services | 7 | 7 | 0 | 0 | 0 | 0 | 0 | 0 |
| snapshots | 9 | 7 | 0 | 0 | 2 | 0 | 0 | 0 |
| system | 3 | 1 | 0 | 0 | 2 | 0 | 0 | 0 |
| theming | 4 | 0 | 0 | 0 | 4 | 0 | 0 | 0 |
| users | 6 | 6 | 0 | 0 | 0 | 0 | 0 | 0 |
| **all** | 159 | 97 | 1 | 0 | 38 | 13 | 9 | 1 |

### test.jsonl: act cases by verdict (worst answer of the case)

| module | act cases | accepted | partly accepted | invalid | absent | environment | no hardware | other |
|---|---|---|---|---|---|---|---|---|
| apparmor | 26 | 14 | 1 | 0 | 1 | 10 | 0 | 0 |
| bluetooth | 17 | 0 | 0 | 0 | 0 | 0 | 17 | 0 |
| booster | 13 | 9 | 0 | 0 | 0 | 4 | 0 | 0 |
| capabilities | 12 | 12 | 0 | 0 | 0 | 0 | 0 | 0 |
| config | 14 | 14 | 0 | 0 | 0 | 0 | 0 | 0 |
| crontab | 12 | 12 | 0 | 0 | 0 | 0 | 0 | 0 |
| disks | 16 | 15 | 0 | 0 | 0 | 0 | 0 | 1 |
| firewall | 20 | 18 | 0 | 0 | 0 | 0 | 0 | 2 |
| logs | 13 | 13 | 0 | 0 | 0 | 0 | 0 | 0 |
| network | 22 | 11 | 0 | 0 | 10 | 1 | 0 | 0 |
| niri | 13 | 4 | 0 | 0 | 0 | 9 | 0 | 0 |
| packages_apk | 28 | 28 | 0 | 0 | 0 | 0 | 0 | 0 |
| packages_flatpak | 27 | 16 | 0 | 0 | 7 | 4 | 0 | 0 |
| packages_nix | 32 | 0 | 0 | 0 | 32 | 0 | 0 | 0 |
| printers | 19 | 17 | 0 | 0 | 0 | 2 | 0 | 0 |
| scanners | 14 | 14 | 0 | 0 | 0 | 0 | 0 | 0 |
| services | 12 | 12 | 0 | 0 | 0 | 0 | 0 | 0 |
| snapshots | 19 | 17 | 0 | 0 | 1 | 1 | 0 | 0 |
| system | 12 | 7 | 0 | 0 | 5 | 0 | 0 | 0 |
| theming | 13 | 0 | 0 | 0 | 13 | 0 | 0 | 0 |
| users | 16 | 16 | 0 | 0 | 0 | 0 | 0 | 0 |
| **all** | 370 | 249 | 1 | 0 | 69 | 31 | 17 | 3 |

### dev.jsonl: ambiguous cases (ask names)

| module | ambiguous cases with a named argument | argument left out: refused by a candidate action that requires it | not refused by any candidate |
|---|---|---|---|
| apparmor | 7 | 7 | 0 |
| bluetooth | 4 | 4 | 0 |
| booster | 1 | 1 | 0 |
| config | 3 | 3 | 0 |
| crontab | 2 | 2 | 0 |
| disks | 5 | 5 | 0 |
| firewall | 7 | 7 | 0 |
| logs | 3 | 3 | 0 |
| network | 8 | 8 | 0 |
| niri | 3 | 3 | 0 |
| packages_apk | 6 | 6 | 0 |
| packages_flatpak | 15 | 15 | 0 |
| packages_nix | 10 | 10 | 0 |
| printers | 6 | 6 | 0 |
| scanners | 3 | 3 | 0 |
| services | 5 | 5 | 0 |
| snapshots | 4 | 4 | 0 |
| system | 3 | 3 | 0 |
| users | 7 | 7 | 0 |

### test.jsonl: ambiguous cases (ask names)

| module | ambiguous cases with a named argument | argument left out: refused by a candidate action that requires it | not refused by any candidate |
|---|---|---|---|
| apparmor | 8 | 8 | 0 |
| bluetooth | 4 | 4 | 0 |
| booster | 2 | 2 | 0 |
| config | 4 | 4 | 0 |
| crontab | 3 | 3 | 0 |
| disks | 6 | 6 | 0 |
| firewall | 8 | 8 | 0 |
| logs | 4 | 4 | 0 |
| network | 5 | 5 | 0 |
| niri | 3 | 3 | 0 |
| packages_apk | 8 | 8 | 0 |
| packages_flatpak | 10 | 10 | 0 |
| packages_nix | 9 | 9 | 0 |
| printers | 6 | 6 | 0 |
| scanners | 3 | 3 | 0 |
| services | 5 | 5 | 0 |
| snapshots | 5 | 5 | 0 |
| system | 3 | 3 | 0 |
| users | 6 | 6 | 0 |

### dev.jsonl: near-miss none cases, closest action run

| module | probes | accepted | invalid | absent | environment | no hardware | other |
|---|---|---|---|---|---|---|---|
| apparmor | 1 | 0 | 0 | 0 | 1 | 0 | 0 |
| bluetooth | 1 | 0 | 0 | 0 | 0 | 1 | 0 |
| booster | 1 | 1 | 0 | 0 | 0 | 0 | 0 |
| config | 1 | 1 | 0 | 0 | 0 | 0 | 0 |
| disks | 3 | 2 | 1 | 0 | 0 | 0 | 0 |
| firewall | 2 | 1 | 1 | 0 | 0 | 0 | 0 |
| logs | 1 | 1 | 0 | 0 | 0 | 0 | 0 |
| network | 1 | 0 | 1 | 0 | 0 | 0 | 0 |
| niri | 2 | 1 | 1 | 0 | 0 | 0 | 0 |
| packages_apk | 1 | 0 | 1 | 0 | 0 | 0 | 0 |
| packages_flatpak | 1 | 1 | 0 | 0 | 0 | 0 | 0 |
| packages_nix | 1 | 0 | 0 | 1 | 0 | 0 | 0 |
| printers | 2 | 2 | 0 | 0 | 0 | 0 | 0 |
| scanners | 1 | 1 | 0 | 0 | 0 | 0 | 0 |
| services | 2 | 2 | 0 | 0 | 0 | 0 | 0 |
| snapshots | 3 | 2 | 0 | 0 | 0 | 0 | 1 |
| system | 1 | 0 | 0 | 1 | 0 | 0 | 0 |
| theming | 1 | 0 | 0 | 1 | 0 | 0 | 0 |
| users | 2 | 1 | 1 | 0 | 0 | 0 | 0 |

### test.jsonl: near-miss none cases, closest action run

| module | probes | accepted | invalid | absent | environment | no hardware | other |
|---|---|---|---|---|---|---|---|
| apparmor | 1 | 1 | 0 | 0 | 0 | 0 | 0 |
| bluetooth | 1 | 0 | 0 | 0 | 0 | 1 | 0 |
| disks | 1 | 1 | 0 | 0 | 0 | 0 | 0 |
| firewall | 1 | 0 | 0 | 0 | 0 | 0 | 1 |
| logs | 1 | 1 | 0 | 0 | 0 | 0 | 0 |
| network | 2 | 1 | 0 | 0 | 1 | 0 | 0 |
| packages_nix | 1 | 0 | 0 | 1 | 0 | 0 | 0 |
| printers | 1 | 1 | 0 | 0 | 0 | 0 | 0 |
| scanners | 1 | 1 | 0 | 0 | 0 | 0 | 0 |
| services | 1 | 1 | 0 | 0 | 0 | 0 | 0 |
| theming | 1 | 0 | 0 | 1 | 0 | 0 | 0 |
| users | 2 | 2 | 0 | 0 | 0 | 0 | 0 |

Totals: 529 act cases and 582 accepted answers executed; 643 omit probes, 378 placeholder probes, 42 near-miss probes; 1645 records.


All `absent` and `environment` counts are "not evidence against the case". After the fixes of section 6 no accepted answer of any case is refused as `invalid`; the two `invalid` records per file that remain in the tables above are the answers of the two printer cases in their old form, kept as evidence (section 6).

## 5. Findings about the daemon (not about the cases)

Evidence: `tests/case-validation/daemon-findings.sh`, output `results/case-validation/daemon-findings.txt` (every command with what it printed and its exit code). Machine: Alpine edge, firewalld 2.5.2, e2fsprogs from the edge repository.

1. **`format_disk` with `ext4` passes `-f` to `mkfs.ext4`, which does not know it.** Source: `vendor/ursine/src/ursine-core/src/modules/disks/mod.rs`, `mkfs_args` returns `["-f"]` for ext4, btrfs and xfs; for ext4 the force flag is `-F`. A shim around the tool recorded the daemon's own call:
   ```
   $ ursinectl --json --yes disks format_disk device=/dev/loop3p1 fstype=ext4 confirm_device=/dev/loop3p1
   code: Internal
   error: command failed: /sbin/mke2fs: unrecognized option: f
   argv recorded by the shim: -f /dev/loop3p1
   $ /sbin/mkfs.ext4 -f /dev/loop3p1      -> unrecognized option: f
   $ /sbin/mkfs.ext4 -q -F /dev/loop3p1   -> exit 0
   ```
   The same call with `fstype=vfat` and `fstype=xfs` succeeds. The ext4 case itself is right.
2. **`ursinectl niri set_niri_section` and `ursinectl niri validate_niri_config` can never succeed; `--as-user` does not help.**
   ```
   $ ursinectl --json --yes niri get_niri_config                          -> ok
   $ ursinectl --json --yes niri set_niri_section section=layout value={"gaps":12}
   code: Forbidden
   error: not allowed for this principal
   $ ursinectl --json --yes niri validate_niri_config                     -> code: Forbidden
   $ ursinectl --json --yes --as-user fxuser niri set_niri_section ...
   code: Invalid
   error: as_user is only valid for user-scoped packages_nix, theming, crontab or Flatpak (user installation) actions
   $ ursinectl --json --yes --as-user root niri set_niri_section ...     -> the same Invalid
   ```
   Reading the source: niri is not in the user-scoped list of `dispatch.rs` (`handle_call`), so a niri action runs for the principal, which is root for `ursinectl`; the function that refuses root as a target for other user-scoped actions is `validate_target_user` (`packages_nix/exec.rs`). I did not find the exact line that answers Forbidden for niri; the message is the generic one of `ApiError::forbidden`. The niri actions are meant for a login user through the daemon socket. Consequence for the case files: 12 niri `act` answers (3 dev, 9 test) in dev and test that need a set or a validation cannot be executed through `ursinectl`; they are not validated here (their arguments were checked only by the omit and placeholder probes, which the command line refuses before the principal check). The FeralOS machine pass can run them through a real principal.
3. **`set_default_firewall_zone` fails against firewalld 2.5.2.** The daemon runs `firewall-cmd --set-default-zone=work --permanent`; the tool answers "Can't use stand-alone options with other options." (exit 2). `--set-default-zone=work` without `--permanent` works. Not a case fault. (3 test and 1 dev answers are `other` for this reason; whether the firewalld of FeralOS accepts the form is not known.)
4. **User-scope Flatpak remote and pattern actions cannot run through `ursinectl`.** `add_flatpak_remote`, `remove_flatpak_remote`, `flatpak_remove_regex`, `flatpak_upgrade_regex` with `system=false` answer "root is not a normal login user" and `--as-user` is refused for them (they are not in `flatpak_allows_as_user`, `dispatch.rs`). The install, list, search, info, remove, update and orphan actions do accept `--as-user`.
5. **`service_action ... op=disable` on a service that is not enabled fails** ("rc-update: service `bluetooth' is not in the runlevel `default'"). An idempotent disable would be friendlier; the case is right.
6. **`create_firewall_service` and `delete_firewall_service` for a built-in service name** fail with NAME_CONFLICT and BUILTIN_SERVICE; this is a case fault, section 6.

## 6. Cases changed, with the evidence

Four cases, kept in kind, count and module; `evalrun check data/cases/dev.jsonl data/cases/test.jsonl` prints `ok`.

| case | change | evidence (record in `records.jsonl`) |
|---|---|---|
| dev `printers-add-manual-047` | request no longer names a driver; `driver` now `{"exact": ""}`, the printer description file stays | old answer (driver `drv-plotter` and ppd together): `code: Invalid, choose a driver or a PPD, not both`. New answer: accepted, and the effect check shows the printer `plotter` known to cups (`daemon-findings.txt` section 7) |
| test `printers-addmanual-008` | request no longer names a driver; `driver` `{"exact": ""}` | old answer: the same refusal. New answer: accepted |
| test `firewall-createservice-017` | service `minecraft` renamed `minecraft-server` (family `firewall/create_firewall_service/minecraft-server`) | old: `NAME_CONFLICT: new_service(): 'minecraft'`; `firewall-cmd --permanent --get-services` lists `minecraft` as a built-in service. New: accepted |
| test `firewall-deleteservice-019` | the same rename (family `firewall/delete_firewall_service/minecraft-server`) | old: `BUILTIN_SERVICE: 'minecraft' is built-in service`. New: accepted, after the create of 017 |

Changed per file: dev 1, test 3. No alternative of an `any_of` had to be removed: no case had one accepted and one rejected answer. No alternative was added.

### Ambiguous cases

For each ambiguous case with a named argument at least one action of the module that has the argument was run without it. Result: every named argument is required by a candidate action (the command line answers "missing field"), in all 102 cases of each file; no case is wrong because of a default. One case cannot be judged this way and is an open question (section 8). The nonsense placeholder is accepted by the daemon when it is a valid name of a thing (a service name, a printer name); the daemon does not know a request lacks an argument, only the type does.

### Near-miss `none` cases

42 closest actions were run (28 dev, 14 test). Where the daemon refused (for example IPv6 on `set_network_ipv4`: "invalid IPv4 address", a port forward `80:8080/tcp`: "invalid port number", an apk version pin: "invalid apk package name", a niri window rule: "unsupported niri section: window-rules") the case is confirmed. Where the daemon accepted the closest action it did something else than asked (read, list, preview, cancel all jobs instead of one, set a password instead of forcing a change, `create_snapshot` instead of "mount a snapshot"). One case is an open question (section 8).

## 7. Not validated in the Alpine machine; see the FeralOS machine pass

| module | answers dev / test | why |
|---|---|---|
| packages_nix | 25 / 40 | nix not installable |
| theming | 5 / 13 | no Wayle or DankMaterialShell |
| bluetooth | 15 / 24 | no adapter (the omit and placeholder probes ran) |
| niri (set, validate) | 3 / 9 | finding 2 |
| apparmor (parser, loader, cleanprof, autodep through python, set mode, reload, remove) | 8 / 12 | no AppArmor in the kernel |
| snapshots (delete, restore) | 2 / 2 | the root file system is not btrfs |
| system (job_output) | 3 / 6 | job numbers of the cases do not exist; the error is the right one for an unknown job |
| network (devices, wifi, WireGuard) | 7 / 11 | no such devices |
| booster_regenerate | 1 / 4 | no `/lib/modules` |
| packages_flatpak (installs, removals of apps, user remotes) | 7 / 11 | no apps installed, disk space, finding 4 |
| services under dinit | all | the machine runs dummy OpenRC scripts |
| printers add (device contact) | 0 / 2 | no printer |

The counts are the `absent`, `environment` and `no hardware` answers of the tables of section 4 for these modules.

## 8. Open questions

1. dev `none-near-471` "run my nightly backup job right now": `snapshots create_snapshot` runs `btrbk snapshot` and succeeds; it makes the snapshots but does not run the transfers of a full `btrbk run`. Defensible both ways whether the daemon serves the request; left as `none`.
2. test `packages_nix-ask-upgrade-005` "upgrade my nix packages" asks for `all` and `package`: in the daemon type `package` is optional (`Option<String>`) and `all` is required, so asking for `package` is not needed. Could not be executed (nix absent); decide with the owner whether the case should ask for `all` only or become an `act` case with `all=true`.
3. `set_default_firewall_zone` (finding 3) and the idempotent disable (finding 5): case or daemon change? The cases follow the request; the daemon fails on this machine.
4. The booster configuration of the cases includes `{"enable_lvm":"true"}` and `"on"` as alternatives; both were accepted, so both stay.
5. `apparmor_notifications_enable` answers "root is not a normal login user" for root; a real user session would answer differently; the FeralOS pass should run it as a user.

## 9. Is the held-out file fit to freeze?

For everything that could be executed, yes: after the three fixes in `test.jsonl`, no accepted answer of any case is refused as invalid, no `ambiguous` case is wrong by a default, and no near-miss `none` case is confirmed servable. What remains open is coverage, not a known wrong answer: 69 `absent`, 31 `environment` and 17 `no hardware` act cases of test.jsonl (section 7) were not validated here, and two open questions (section 8) concern one test case each. I would freeze after the FeralOS machine pass has covered snapshots, niri, theming, AppArmor and booster, or accept the stated gap.

## 10. Reproduce

```
box --vm --image-file tests/case-validation/Containerfile --include vendor/ursine sh /job/src/tests/case-validation/build-ursinectl.sh
sh tests/case-validation/run.sh <records file> [--only module,...]     # inside the machine; resumes
sh tests/case-validation/effects.sh; sh tests/case-validation/daemon-findings.sh
evalrun validate report results/case-validation/records.jsonl
```
