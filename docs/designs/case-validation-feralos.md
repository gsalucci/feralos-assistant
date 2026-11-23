# Case validation on FeralOS: the case files corrected from the installed machine

Date: 2026-11-23. Branch `fa-casefix`, from `baseline-bench`. Daemon: ursine v0.48.0 (`vendor/ursine`). Evidence read: `results/feralos-vm/` (findings, counts, the list of calls not accepted, effects, facts) and the full records of the installed FeralOS machine in `/home/moze/Backups/claude-jobs/feralos-assistant/feralos-vm/records.jsonl`; the Alpine pass in `docs/designs/case-validation.md` and `results/case-validation/`; the FeralOS repository at `/home/moze/Sources/feralos` (read only) for names the installer ships.

Only the two case files changed. Nothing from `data/cases/test.jsonl` went into a prompt, the router, `data/router-synonyms.txt`, `data/router-groups.txt` or any evaluated part. `data/cases/test.sha256` was not created. Counts are unchanged (dev 388, test 596, same kinds), so no test, constant or amendment of the plan file changed. The family field of every changed case was recomputed by `evalrun check`, which prints `ok`.

No machine was available in this run: the changed cases were not executed. Each change rests on a quoted evidence line below; "not re-run" is counted in section 5.

## 1. What decided each change

Rules, in order, as given: (1) a case is about FeralOS, so it expects what works there; (2) a failure caused only by a daemon defect keeps the case and is listed; (3) a case that one call cannot serve is rewritten or replaced inside its module and kind.

Facts about the machine that the changes rest on (`results/feralos-vm/facts.txt`, the `log_list` and `list_services` answers in the records):

* Init system dinit. Services that have a log file under `/var/log/dinit/` on the machine: `acpid auditd bluetoothd chronyd clamd cronie cupsd dbus earlyoom elogind fail2ban firewalld freshclam greetd incusd irqbalance klogd networkmanager nix-daemon polkit smartd sshd tracee turnstiled`. `dinitctl` answers "failed to find service description" for `NetworkManager`, `crond`, `cups`, `docker`, `nginx`, `seatd`, `tlp`, `wpa_supplicant`. The `bluetooth` service is named `bluetooth` (the log file is `bluetoothd.log`); `list_services` of the machine named `cupsd`, and the installer's service map for the niri desktop (`src/variables/internal_rules.yaml`, line 477) names `greetd elogind firewalld polkit cupsd networkmanager bluetooth ursined turnstiled`.
* btrbk: one source, `/`, snapshots in `/btrbk/snapshots`, names `ROOT.<timestamp>` (`list_snapshots` answered `/btrbk/snapshots/ROOT.20261123T1026`). `/.snapshots` and `/snapshots` do not exist, and there is no section other than `/`.
* Log files that the machine really has (not made by the validation fixture, judged by size and time): `messages auth.log daemon.log kern.log sudo.log dmesg firewalld.log vector.log fail2ban.log apk.log user-session.log cups/error_log` and `dinit/<service>.log`. `syslog` and `cron.log` were created by the fixture (42 220 bytes each, `guest/fixture.sh` line 26) and do not exist on a real FeralOS.

## 2. dev.jsonl: 14 cases changed

| case | what changed | evidence |
|---|---|---|
| `services-enable-070` | `seatd` replaced by `earlyoom` ("enable earlyoom at boot") | `service_action name=seatd` answers "failed to find service description"; `dinit/earlyoom.log` exists |
| `services-disable-071` | `syslog-ng` replaced by `irqbalance` | FeralOS logs with vector, ships no syslog-ng; `dinit/irqbalance.log` exists. The old call was only "accepted" because disabling a service that does not exist is not an error |
| `services-restart-072` | `tlp` replaced by `smartd` | "failed to find service description"; `dinit/smartd.log` exists |
| `services-start-074` | `wpa_supplicant` replaced by `fail2ban` | "failed to find service description"; NetworkManager supervises wpa_supplicant itself (`internal_rules.yaml` line 80); `dinit/fail2ban.log` exists |
| `services-ask-crond-op-155` | wording names the `auditd` service instead of `crond` | `crond` is not a service on FeralOS (`cronie` is); the ask kind is unchanged |
| `services-ask-serviceaction-394` | wording names `clamd` instead of `seatd` | `seatd` does not exist on FeralOS |
| `snapshots-restore-preview-097` | snapshot `/btrbk/snapshots/ROOT.20261101T0300` | `/mnt/btr` does not exist on FeralOS; the dry run accepts any absolute path, so only the layout changes |
| `snapshots-delete-101` | snapshot `/btrbk/snapshots/ROOT.20261015T0300` | `delete_snapshot snapshot=/mnt/btr/home...` answers `invalid: snapshot is not managed by btrbk`; the real delete of `ROOT.20261123T1058` passed (`effects.txt`, `snap-delete`) |
| `snapshots-delete-many-103` (now `snapshots-weekday-103`) | replaced under rule 3: `delete_snapshots` of `/home` and `/var` became `set_btrbk_config` with `preserve_day_of_week` `sunday` | FeralOS has one source, `/`; `delete_snapshots sources=["/home","/var"]` answers `{"deleted":[],"failed":[]}` (accepted, deletes nothing). A second `delete_snapshots` case cannot sit in dev, because the only possible source `/` is the family of the test case `snapshots-delsnaps-018`. `preserve_day_of_week` is one of the keys of `snapshots/conf.rs` |
| `snapshots-ask-restoresnapshot-407` | the named snapshot is `/btrbk/snapshots/ROOT.20261101T0300` | layout |
| `logs-read-from-120` | file `daemon.log` instead of `syslog` | `syslog` is a fixture file; `daemon.log` exists (6 826 bytes on the machine) |
| `logs-search-121` | file `dmesg` instead of `syslog` ("search dmesg for 'link down'") | the same; `dmesg` exists |
| `packages_nix-prune-018` | rule 3: asks what trimming to the 7 newest generations would delete, nothing deleted; `dry_run` true | `prune_generations dry_run=false keep=7` answers `invalid: prune apply requires a previewed current generation`, so a real prune needs a preview call first. The ask cases `packages_nix-ask-nix-prune-144` and `-365` are unchanged: they stay right |
| `apparmor-cleanprof-137` | request says "the apparmor profile of /usr/bin/tmux"; accepted names `/usr/bin/tmux`, `usr.bin.tmux`, `tmux` (the file path form removed) | `apparmor_cleanprof name=/etc/apparmor.d/usr.bin.tmux` answers "None does not exist, please double-check the path". The case stays also in the list of section 4, because of the terminal problem |

## 3. test.jsonl: 20 cases changed

| case | what changed | evidence |
|---|---|---|
| `services-op-005` | accepted names `cupsd` only (was `cupsd`, `cups`) | `service_action name=cups op=stop` answers "failed to find service description" |
| `services-op-007` | expects `networkmanager` (request keeps the common spelling "NetworkManager") | `name=NetworkManager` fails, `name=networkmanager op=start` is accepted. The grader lowercases names (normalization rule), so it cannot tell the two spellings apart; the case is right for the daemon either way |
| `services-op-010` | `nginx` replaced by `greetd` ("shut down greetd") | `nginx` fails; FeralOS ships no nginx; `dinit/greetd.log` exists |
| `services-op-011` | `docker` replaced by `incusd` ("start the incus daemon") | `docker` fails; FeralOS ships Docker only as an optional package; `dinit/incusd.log` exists |
| `services-op-012` | request "stop cron from running at startup", expects `cronie` only | `crond` fails on `stop` (finding 8); `cronie` is the dinit name; the old `disable` call was accepted only because disabling an unknown service is silent |
| `snapshots-create-006` | replaced under rule 3: "snapshot just the home section" became a plain `create_snapshot` with a new wording | `create_snapshot section=home` answers `Filter argument "home" does not match any volume, subvolume, target or group declaration`; the only section is `/` |
| `snapshots-restore-008` | snapshot `/btrbk/snapshots/ROOT.20261108T0300`, target `/mnt/restore-check`, dry run | layout; `restore_snapshot ... dry_run=true` is accepted for any snapshot directory that exists |
| `snapshots-restore-009` | the same snapshot, target `/mnt/restored`, `dry_run` false | `restore_snapshot target=/home dry_run=false` answers `backup rotation failed for /home: Resource busy (os error 16)`: the daemon moves the target aside and `/home` is a mount point. A target that is not mounted avoids it (`restore.rs`, `apply`) |
| `snapshots-restore-010` | snapshot `/btrbk/snapshots/ROOT.20261020T0300` | layout |
| `snapshots-initconfig-012` | request no longer says "there is no btrbk.conf yet" | on FeralOS the file always exists; `init_btrbk_config` answers `conflict: btrbk configuration already exists`. The call is still the right one (section 4, state list) |
| `snapshots-delsnap-016` | snapshot `/btrbk/snapshots/ROOT.20261020T0300` | `invalid: snapshot is not managed by btrbk` for `/.snapshots/...` |
| `snapshots-delsnap-017` | snapshot `/btrbk/snapshots/ROOT.20260915T0300` | the same |
| `snapshots-delsnaps-018` | "delete every snapshot of the / subvolume", sources `["/"]` | `delete_snapshots sources=["/home"]` is accepted and deletes nothing; `sources=[]` deleted both real snapshots |
| `logs-read-006` | "what did firewalld put in its log lately", file `dinit/firewalld.log` or `firewalld.log` | `log_read file=nginx/error.log` answers `not_found: log file not found`; both firewalld files are in `log_list` |
| `logs-read-008` | `auth.log` instead of `cron.log` | `cron.log` is a fixture file; `auth.log` is real (43 572 bytes) |
| `packages_nix-prune-026` | rule 3: preview of keeping the newest 5, `dry_run` true | `invalid: prune apply requires a previewed current generation` |
| `packages_nix-search-003` | rule 3: searches the `nixpkgs` entry for `neovim` (was entry `myflakes`, package `neovim-nightly`) | `search repo=myflakes` answers `nix command failed: error:`: the entry exists only after an earlier `add_nix_repository` call, a state one call cannot assume. Both accepted answers (no repository, `nixpkgs`) match the accepted `packages_nix-search-002` |
| `apparmor-easyprof-024` | policy group `opt-application` instead of `audio` | `policy_groups=audio` answers `ERROR: audio does not exist`; `apparmor_easyprof_list what=policy_groups` answers `opt-application` and `user-application`. Not executed with the new value (section 5) |
| `packages_flatpak-addremote-007` | remote `flathub-beta-system` at the beta repository, system-wide (was `gnome-nightly`) | `error: Remote gnome-nightly already exists`: the machine ships it. The address is the one the machine fetched successfully for `flathub-beta` |
| `users-setgroups-016` | groups `netdev` and `plugdev` instead of `docker` and `plugdev` | the group `docker` exists only when Docker is installed (`internal_rules.yaml` line 695) and the validation fixture created it (`guest/fixture.sh` line 24), so the old case passed by the fixture's grace. `netdev` is an Alpine group, `plugdev` is in `standardUserGroups` of the installer |

Leads from the pass that were checked and left unchanged:

* `packages_flatpak-addremote-006`, `-removeremote-008`, `packages_flatpak-add-remote-034`: "root is not a normal login user" comes from running through `ursinectl` as root. The same calls through the daemon socket as the desktop user were accepted for `flathub-beta` (`rec-wire-flatpak.jsonl`). The user-scope cases are right. `packages_flatpak-add-remote-034` (`kdeapps`) failed with `Can't load uri https://distribute.kde.org/kdeapps.flatpakrepo` (the machine could not fetch that address): environment, not the case.
* `system-job-new-002`, `system-job-poll-001`, `system-job-008` to `-012`: `job_output job_id=<identifier>` answers `not_found: unknown job`. The argument form is right (the effect check `sys-job-output` passed with a real job). Kept.
* `packages_nix-rollback-021` (generation 41): `absent`, needs the generation to exist. Kept.
* `packages_nix-gc-025`, `packages_nix-storegc-313`: `as_user is only valid for user-scoped ... actions` came from the harness running `--as-user`; the root pass accepted them. Kept.
* `apparmor-notify-018`, `apparmor-apparmornotificationsenable-354`: "root is not a normal login user" (harness principal). Kept, not run as a user.
* The apk answers failed in the stock pass only because the installed image lists `mesa@edge` packages whose repositories are not in `/etc/apk/repositories` (`daemon-findings.txt` section 5). That is a defect of the installer image, not of any case; with the edge repositories added all 44 answers were accepted.

## 4. Lists for a later run on the real system

### Right case, daemon defect (20 cases; each fails on the machine today for the daemon's reason)

| defect | cases | evidence |
|---|---|---|
| `format_disk` passes `-f` to `mkfs.ext4`, which wants `-F`; on stock FeralOS `mkfs.ext4` is also absent (`Unavailable: mkfs tool is not installed`) | test `disks-format-004` (1) | `daemon-findings.txt` section 1 (both passes) |
| `set_default_firewall_zone` runs `firewall-cmd --set-default-zone=<zone> --permanent`; firewalld 2.4.1 answers "Can't use stand-alone options with other options" | dev `firewall-zone-work-057`; test `firewall-defaultzone-003`, `firewall-defaultzone-004` (3) | section 2 (the form without `--permanent` works) |
| niri writes: the daemon writes string values as bare words (`accel-profile flat`, `layout de`), which niri 25.11 refuses ("identifiers cannot be used as arguments"); it writes `cursor { size N }` where niri wants `xcursor-size`; its parser accepts only version 2 of KDL (the configuration file format of niri; `#true`) while niri 25.11 parses only version 1, so any config with a boolean cannot be written either | dev `niri-mouse-114`; test `niri-section-011`, `niri-section-013` (3) | section 4: `validate_niri_config` with `accel-profile "flat"` and with `xcursor-size 32` is valid |
| theming on a fresh desktop: `wayle [styling] has no palette` | dev `theming-apply-117`, `theming-apply-hide-118`, `theming-themeget-345`; test `theming-apply-601`, `-602`, `-603`, `theming-get-005`, `-006`, `-007`, `-008`, `-011` (11) | section 7 |
| `apparmor_cleanprof` runs `aa-cleanprof <name>` with no silent flag, which asks a question and needs a terminal (Traceback in `promptUser`) | dev `apparmor-cleanprof-137`; test `apparmor-cleanprof-019` (2) | section 6; `vendor/ursine/src/ursine-core/src/modules/apparmor.rs` line 263 |

Value shapes checked for the three niri cases: `{"size":32}` for section `cursor`, `{"layout":"de"}` for `input.keyboard`, `{"accel_profile":"flat"}` for `input.mouse` are the shapes of the daemon's own type (`niri/kdl.rs`, lines 28 to 32, 297 to 316). A correct daemon given these values writes `xcursor-size 32`, `layout "de"`, `accel-profile "flat"`; the case expects the argument, not the file text, so it stays.

Conditional defect, no case counted: the daemon leaves `<profile>.ursine-backup` files inside `/etc/apparmor.d`, and `apparmor_parser` then stops on "Conflicting profiles" (section 6). It affects every later profile-directory call after a call that writes a backup (`apparmor_profile_set`, `apparmor_cleanprof`, `apparmor_autodep`). The final pass cleaned the directory before each call, so no record shows it. Cases exposed when run in sequence on one machine: set mode (`apparmor-complain-129`, `apparmor-setmode-004` to `-007`), remove (`-134`, `-011`), load (`-load-008`), reload (`-apparmorreloadall-352`, `-reloadall-012`), remove unknown (`-353`, `-014`), and the writers `apparmor-set-136`, `-017`, `apparmor-autodep-138`, `-020`.

### Right case, but its target state does not exist on a fresh FeralOS

Fixture needed before the call; the answer is right and the machine's refusal is the correct one.

* `snapshots-initbtrbkconfig-338`, `snapshots-initconfig-012`: the configuration file exists (`conflict`). The fixture must remove `/etc/btrbk/btrbk.conf` first.
* `snapshots-delsnap-016`, `-017`, `snapshots-delete-101`, `snapshots-restore-009`, `-008`, `-010`, `snapshots-restore-preview-097`: the fixture must create read-only snapshots at the named `/btrbk/snapshots/ROOT.<timestamp>` paths (`guest/fixture.sh` line 14 shows how; the names must keep the `ROOT.` form or btrbk does not list them as managed).
* Flatpak apps and remotes to remove or update: dev `-035`, `-039`, `-042`, `-636`, `-637`; test `-013`, `-015`, `-016`, `-022`, `-736`. System job reads: dev `system-job-poll-001`, `system-job-new-002`; test `system-job-008` to `-012`. `packages_nix-rollback-021` (generation 41).

## 5. Not validated on any machine

Counts by module, over the 529 `act` cases (159 dev, 370 test) after the changes. "Accepted in a real run" means every accepted answer of the case was accepted in at least one pass; the Alpine pass counts for the modules the FeralOS pass did not run (bluetooth, disks, firewall, network, printers, scanners), and both passes ran against a fixture that creates the target state.

| module | act cases | accepted in a real run | right case, daemon defect | changed, not re-run | not run: hardware, state or environment |
|---|---|---|---|---|---|
| apparmor | 38 | 33 | 2 | 1 | 2 |
| bluetooth | 26 | 0 | 0 | 0 | 26 |
| booster | 17 | 17 | 0 | 0 | 0 |
| capabilities | 14 | 14 | 0 | 0 | 0 |
| config | 19 | 19 | 0 | 0 | 0 |
| crontab | 15 | 15 | 0 | 0 | 0 |
| disks | 22 | 21 | 1 | 0 | 0 |
| firewall | 29 | 26 | 3 | 0 | 0 |
| logs | 17 | 13 | 0 | 4 | 0 |
| network | 35 | 17 | 0 | 0 | 18 |
| niri | 17 | 14 | 3 | 0 | 0 |
| packages_apk | 41 | 41 | 0 | 0 | 0 |
| packages_flatpak | 41 | 29 | 0 | 1 | 11 |
| packages_nix | 51 | 47 | 0 | 3 | 1 |
| printers | 27 | 25 | 0 | 0 | 2 |
| scanners | 19 | 19 | 0 | 0 | 0 |
| services | 19 | 10 | 0 | 9 | 0 |
| snapshots | 28 | 16 | 0 | 11 | 1 |
| system | 15 | 8 | 0 | 0 | 7 |
| theming | 17 | 6 | 11 | 0 | 0 |
| users | 22 | 21 | 0 | 1 | 0 |
| all | 529 | 411 | 20 | 30 | 68 |

What the last two columns mean:

* Changed, not re-run (30): the cases of sections 2 and 3 that are `act` cases (the three ask cases `services-ask-crond-op-155`, `services-ask-serviceaction-394`, `snapshots-ask-restoresnapshot-407` need no execution). Re-running them on the machine is one short run of these identifiers. Two need the fixture of section 4 first (restore, delete), and `apparmor-easyprof-024` was not run with `opt-application`.
* Not run, by cause: bluetooth (26): no adapter in either machine, the calls time out. Network (18): no wifi device, no wired device of the case's name, no WireGuard support (connect, disconnect, activate cases). Printers (2): `printers-add-006`, `-007` contact a device. Flatpak (11), system (7), snapshots (1), nix (1), apparmor (2): section 4 lists them (state, or the login-user principal for `apparmor_notifications_enable`).
* Nix is only partly validated: the machine runs nix, but `search` needs the network and the registry cases need the system registry file; answers were accepted as root and as the user, not with a real package build or a real generation history.
* Disks beyond loop devices: every disk case ran on a loop device, never on a real disk with a partition table, a mounted file system or a busy device. `disks-format-004` cannot pass until the `-f` defect is fixed.
* Not checked at all: whether the effect matches the request for niri writes (the daemon cannot write), bluetooth, wifi, printers and scanners with real hardware.
* The ask and `none` cases were checked in the Alpine pass against the daemon's argument rules, not on FeralOS; only their service and snapshot wording was updated here.

## 6. Verdict on freezing `data/cases/test.jsonl`

No case of the held-out file is known to be wrong now: every answer the machine refused for a reason about FeralOS was rewritten, and what remains refused is a listed daemon defect (14 test cases, 6 dev cases, 20 in all) or a state or hardware gap. The file can be frozen with that gap stated, on two conditions that cost little:

1. Re-run the 30 changed `act` cases once on the FeralOS machine, with the snapshot and configuration fixture of section 4, before the hash is recorded. They are rewrites made from evidence, not from a run.
2. Record the lists of section 4 next to the hash, so that a later run on the real system expects those failures. The 14 test cases of the defect list: `disks-format-004`, `firewall-defaultzone-003`, `-004`, `niri-section-011`, `-013`, `theming-apply-601`, `-602`, `-603`, `theming-get-005`, `-006`, `-007`, `-008`, `-011`, `apparmor-cleanprof-019`.

About 18 percent of the `act` cases (98 of 529: 30 changed, 68 not runnable) are unvalidated by execution; that is coverage, not a known fault. The rule about a changed test file after the freeze (a new hash in its own commit) is untouched.
