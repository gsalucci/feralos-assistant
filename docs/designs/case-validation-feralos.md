# Case validation on FeralOS: the case files corrected from the installed machine

Date: 2026-11-23. Branch `fa-casefix`, from `baseline-bench`. Daemon: ursine v0.48.0 (`vendor/ursine`). Evidence read: `results/feralos-vm/` (findings, counts, the list of calls not accepted, effects, facts) and the full records of the installed FeralOS machine in `/home/moze/Backups/claude-jobs/feralos-assistant/feralos-vm/records.jsonl`; the Alpine pass in `docs/designs/case-validation.md` and `results/case-validation/`; the FeralOS repository at `/home/moze/Sources/feralos` (read only) for names the installer ships.

Only the two case files changed, and the new list `data/cases/test-expected-daemon-failures.txt` was added. Nothing from `data/cases/test.jsonl` went into a prompt, the router, `data/router-synonyms.txt`, `data/router-groups.txt` or any evaluated part. `data/cases/test.sha256` was not created. Counts are unchanged in both passes (dev 388, test 596, same kinds), so no test, constant or amendment of the plan file changed. The family field of every changed case was recomputed by `evalrun check`, which prints `ok`.

First pass (sections 1 to 3): no machine was available; the changed cases were not executed and each change rests on a quoted evidence line. Second pass (sections 4 to 7, later the same day): the changed cases were re-run on the installed machine; it superseded the lists and counts of the first pass, and changed three cases again (`services-restart-072`, `disks-format-080`, `disks-format-004`). Sections 2 and 3 are kept as the record of the first pass.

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

## 4. Re-run on the installed machine (second pass)

Date: 2026-11-23, later the same day. Machine: the FeralOS virtual machine of the build server `medion` (box `fa-feralos-vm`, ursine 0.48.0, dinit, btrfs root, firewalld 2.4.1), reset to its clean disk copy first. The runner (`evalrun`) was built from the sources of this branch (`box`, image `rust:alpine`); the 34 changed cases were expanded with `evalrun validate plan` and every expected answer was run with `evalrun validate run`, with the fixture `tests/case-validation-feralos/fixture.sh`. The fixture fakes no service and no tool: it creates real read-only btrfs snapshots at `/btrbk/snapshots/ROOT.<timestamp>` with the names the cases use (five, recreated before every snapshot call, the way `btrbk` makes them), moves the btrbk configuration aside for `init_btrbk_config` and puts it back before every other call, creates users, and puts every touched service in the opposite state before the call. The edge repositories and the AppArmor packages were added as the how-to says. Second step: `tests/case-validation-feralos/effects.sh` and `effects3.sh` run the same answers again, put the opposite state in place with commands that do not go through ursine, and look afterwards with another command (`id`, `dinitctl`, `btrfs subvolume show`, `blkid`, `flatpak remotes`, `parted`, `firewall-cmd --query-*`, `nmcli`). Records: `results/feralos-vm/records-2-pass1.jsonl` (143 answers) and the re-run files `records2-2`, `records3-2`, `records3b-2`, `records4-2`; effects: `effects-2.txt` (30 PASS, 1 FAIL), `effects-3.txt` (15 PASS); daemon findings with exact commands: `results/feralos-vm/daemon-findings-2.txt`.

Three mistakes of the run itself, kept here because they cost time and show what a real machine needs: (a) a `firewall` call could remove `ssh` from a zone, so the fixture now puts `ssh` back into every zone before each call (a precaution, not shown to be needed; it costs 4 seconds per call); the first attempt lost the guest at the network step and was redone from the clean copy; (b) a `network` answer gave the only profile (`Wired connection 1`) a static address, which cut the guest off until it was reset from the serial console; the fixture now restores it; (c) the first Flatpak and nix answers therefore ran with no network and were run again.

### 4.1 The 36 cases (34 of the first pass, plus two found now)

Results: accepted and the effect verified with an independent command: 31; right case, daemon defect: 2; ask cases, no call: 3. Cases fixed again: 3 (`services-restart-072`, `disks-format-080`, `disks-format-004`).

| case | call as run | result | independent effect check |
|---|---|---|---|
| dev `services-enable-070` | `service_action earlyoom enable` | accepted | the link `/etc/dinit.d/boot.d/earlyoom` exists afterwards, was absent before |
| dev `services-disable-071` | `service_action irqbalance disable` | accepted | the boot link is gone |
| dev `services-restart-072` | **fixed again**: `smartd` replaced by `klogd`; `service_action klogd restart` | accepted | the process number changed (`dinitctl list`) and the service is started. With `smartd` the call was accepted but the service failed to start again (`exit status 17`: the virtual machine has no disk it can monitor), so the effect could not be shown |
| dev `services-start-074` | `service_action fail2ban start` | accepted | `dinitctl is-started fail2ban` after it was stopped |
| dev `snapshots-restore-preview-097` | `restore_snapshot ROOT.20261101T0300 /mnt/check dry_run=true` | accepted | the answer shows the `btrfs subvolume snapshot` command; `/mnt/check` is still not a subvolume, the snapshot is untouched |
| dev `snapshots-delete-101` | `delete_snapshot ROOT.20261015T0300` | accepted | the directory is gone and `btrfs subvolume list /` does not show it |
| dev `snapshots-weekday-103` | `set_btrbk_config preserve_day_of_week=sunday` | accepted | `btrbk.conf` holds `preserve_day_of_week sunday` and `btrbk list config` still parses it |
| dev `logs-read-from-120` | `log_read daemon.log from offset 1000` | accepted | the first returned line is found in `tail -c +1001 daemon.log` |
| dev `logs-search-121` | `log_search dmesg "link down"` | accepted | 5 hits, all contain the text; `grep -c` on the file gives 5 |
| dev `apparmor-cleanprof-137` | `apparmor_cleanprof /usr/bin/tmux` (and the two other names) | rejected: **right case, daemon defect** | `Traceback ... promptUser`: `aa-cleanprof` asks a question and needs a terminal; `aa-cleanprof -s /usr/bin/tmux` works from a shell (finding 1) |
| dev `packages_nix-prune-018` | `prune_generations dry_run=true keep=7` | accepted (after the fixture installed one package into the root profile) | nothing deleted: `nix-env --list-generations` shows the same lines before and after. On a root that never installed anything the call answers `invalid: cannot read profile link: No such file or directory` (finding 8) |
| dev `services-ask-crond-op-155`, `services-ask-serviceaction-394`, `snapshots-ask-restoresnapshot-407` | none (ask cases) | not executed | the wording names services that exist (`auditd`, `clamd`) and a snapshot path in the real layout |
| dev `disks-format-080` | **fixed again**: "format /dev/sdd1 as vfat so the camera can read it" (was xfs) | accepted | `blkid` on the loop partition says `vfat` |
| test `services-op-005` | `service_action cupsd stop` | accepted | `dinitctl is-started cupsd` fails afterwards |
| test `services-op-007` | `service_action networkmanager start` | accepted | the service is started |
| test `services-op-010` | `service_action greetd stop` | accepted | the service is stopped |
| test `services-op-011` | `service_action incusd start` | accepted | the service is started |
| test `services-op-012` | `service_action cronie disable` | accepted | the boot link is gone |
| test `snapshots-create-006` | `create_snapshot` | accepted | a new read-only snapshot appeared in `/btrbk/snapshots` (found by comparing the directory before and after, then `btrfs subvolume show` says read-only) |
| test `snapshots-restore-008`, `-010` | `restore_snapshot ... dry_run=true` | accepted | the answer shows the command; the target is not a subvolume afterwards; the snapshot is untouched |
| test `snapshots-restore-009` | `restore_snapshot ROOT.20261108T0300 /mnt/restored dry_run=false` | accepted | `/mnt/restored` is a subvolume and holds `/etc/os-release` |
| test `snapshots-initconfig-012` | `init_btrbk_config` with the configuration moved aside | accepted | the file exists and `btrbk list config` parses it. The file it writes does not fit FeralOS (finding 3) |
| test `snapshots-delsnap-016`, `-017` | `delete_snapshot ROOT.20261020T0300`, `ROOT.20260915T0300` | accepted | directory gone, not in `btrfs subvolume list /` |
| test `snapshots-delsnaps-018` | `delete_snapshots sources=["/"]` | accepted | `/btrbk/snapshots` is empty afterwards (it held 5 prepared and 2 real snapshots) |
| test `users-setgroups-016` | `set_groups uid=1001 [netdev, plugdev]` | accepted | `id -nG` of the user after removing both groups: both present |
| test `logs-read-006` | `log_read dinit/firewalld.log end 50` | accepted | the 50 lines equal `tail -n 50` of the file |
| test `logs-read-008` | `log_read auth.log before 8000, 100 lines` | accepted | the last returned line lies before byte 8000 of the file |
| test `packages_nix-prune-026` | `prune_generations dry_run=true keep=5` | accepted | nothing deleted, as for 018 |
| test `packages_nix-search-003` | `search neovim`, and `search neovim repo=nixpkgs` | both accepted (the first needs about 100 seconds the first time: the flake registry is fetched) | the answer mentions neovim; `nix search nixpkgs '^neovim$'` finds it |
| test `apparmor-easyprof-024` | `apparmor_easyprof /opt/tools/scanner-app policy_groups=opt-application` | rejected: **right case, daemon defect** (new) | `ERROR: Invalid policy`. Every policy group of the machine (`opt-application`, `user-application`) uses `@{APPNAME}`; `apparmor_parser` says `Found reference to variable APPNAME, but is never declared`; `aa-easyprof` has `--template-var` and the daemon has no argument for it. The same call without a policy group works (finding 2) |
| test `packages_flatpak-addremote-007` | `add_flatpak_remote flathub-beta-system system=true` at the beta address | accepted (the first run was cut off by the network mistake above) | `flatpak remotes --system` lists it with the address |
| test `disks-format-004` | **fixed again**: "format /dev/sdb1 as btrfs" (was ext4) | accepted | `blkid` says `btrfs` |

Why the two disk cases were rewritten and not kept as defects: FeralOS ships `mkfs.btrfs` and `mkfs.fat` only (`ls /sbin/mkfs.*`); `format_disk fstype=ext4` and `xfs` answer `Unavailable: mkfs tool is not installed` and say what to install. That is the machine, not a daemon defect, so under rule 1 the case expects what works there. The old defect of `mkfs.ext4 -f` (the previous section 4 list) cannot be shown on FeralOS; it stands from the Alpine pass (`case-validation.md`, finding 1) and is not counted against any case.

### 4.2 The modules that had only run on plain Alpine

Recorded in `records-2-pass1.jsonl` (answers of every `act` case of the module, alt probes only) and the re-run files. Sample effects: `effects-3.txt`.

| module | answers run | accepted | not accepted | what the rest is |
|---|---|---|---|---|
| users | 22 | 22 | 0 | effects checked for create (with `wheel`), delete without files, set groups |
| disks (loop devices `loop1` to `loop5`, never a real disk) | 22 | 22 (after the two rewrites) | 0 | effects checked: format (btrfs, vfat), partition create and delete, mount and unmount |
| firewall (firewalld 2.4.1) | 29 | 26 | 3 | the three are `set_default_firewall_zone` (finding 4); effects checked: add and remove of a port and of a service, permanent configuration |
| network, no radio | 35 | 21 | 14 | the 14 name a device the machine does not have (`wlan0`, `enp3s0`, `eno1`, ...) or need a wifi device; the four WireGuard answers (activate, deactivate of `vpn-office`, `wg-home`, `vpn-lab`, `work-vpn`) were accepted once the fixture made profiles with a private key and brought them up first; effects checked: `vpn-office` active after, `vpn-lab` not active after |

Wrong cases found in this part: none. Fixture mistakes found and fixed (not case faults): a profile for WireGuard needs a private key; the disk images were too small for the cases' `end_mib` (130 GB sparse files now); `up=false` needs the connection up first (the helper `g` of the fixture reads a false value as missing).

### 4.3 Daemon findings of this pass (full commands and output in `results/feralos-vm/daemon-findings-2.txt`)

1. `apparmor_cleanprof` does not pass `-s` (silent) to `aa-cleanprof`, which then asks a question and fails without a terminal. Known; confirmed with a Traceback from `ui.py promptUser`.
2. `apparmor_easyprof` with `policy_groups` can never succeed on this machine: the policy groups use `@{APPNAME}` and the daemon cannot declare template variables, so the tool's own check fails. New.
3. `init_btrbk_config` writes `volume /` with `subvolume home` and `snapshot_dir /.snapshots`, a layout FeralOS does not have (its snapshots live in `/btrbk/snapshots`, subvolume `/`); `create_snapshot` then fails with `readlink: /.snapshots: No such file or directory`. New. The answer of the case is still right.
4. `set_default_firewall_zone`: `firewall-cmd --set-default-zone=work --permanent` is refused by firewalld 2.4.1 (`Can't use stand-alone options with other options`); without `--permanent` it works. Known; confirmed.
5. `format_disk` for ext4 and xfs cannot run on FeralOS (no tool); the ext4 flag defect is not reachable here.
6. `prune_generations` for a user who has no profile yet answers `invalid: cannot read profile link: No such file or directory` instead of an empty preview. New, minor (finding 8 of the file).

## 5. Lists for a later run on the real system

### Right case, daemon defect (20 cases; each is rejected on the machine for the daemon's reason)

| defect | cases | evidence |
|---|---|---|
| `set_default_firewall_zone` passes `--permanent` with `--set-default-zone` | dev `firewall-zone-work-057`; test `firewall-defaultzone-003`, `-004` (3) | first pass section 2, second pass finding 4 (re-run, same answer) |
| niri writes: string values written as bare words, `cursor { size N }` instead of `xcursor-size`, KDL version 2 only (niri 25.11 parses version 1) | dev `niri-mouse-114`; test `niri-section-011`, `niri-section-013` (3) | first pass; not re-run in this pass |
| theming on a fresh desktop: `wayle [styling] has no palette` | dev `theming-apply-117`, `theming-apply-hide-118`, `theming-themeget-345`; test `theming-apply-601`, `-602`, `-603`, `theming-get-005`, `-006`, `-007`, `-008`, `-011` (11) | first pass; not re-run in this pass |
| `apparmor_cleanprof` has no silent flag | dev `apparmor-cleanprof-137`; test `apparmor-cleanprof-019` (2) | second pass finding 1 |
| `apparmor_easyprof` cannot declare template variables, so policy groups always fail | test `apparmor-easyprof-024` (1) | second pass finding 2 |

Held-out file: 14 cases, one per line with the defect in a comment, in `data/cases/test-expected-daemon-failures.txt`. Dev: 6 cases (`firewall-zone-work-057`, `niri-mouse-114`, `theming-apply-117`, `theming-apply-hide-118`, `theming-themeget-345`, `apparmor-cleanprof-137`). `disks-format-004` left the list: its case now asks for a file system FeralOS can make.

Conditional defect, no case counted: the daemon leaves `<profile>.ursine-backup` files in `/etc/apparmor.d`, and `apparmor_parser` then stops on "Conflicting profiles". Cases exposed when run in sequence on one machine: `apparmor-complain-129`, `apparmor-setmode-004` to `-007`, `-134`, `-011`, `-load-008`, `-apparmorreloadall-352`, `-reloadall-012`, `-353`, `-014`, `apparmor-set-136`, `-017`, `apparmor-autodep-138`, `-020`.

### Right case, but its target state does not exist on a fresh FeralOS

The fixture of the second pass makes these true and the cases were accepted: the btrbk snapshots at their real names, the removed configuration (`snapshots-initconfig-012`, now also `snapshots-initbtrbkconfig-338`, accepted), the nix profile for the prune previews. Still open, needing state or hardware: Flatpak apps and remotes to remove or update (dev `-035`, `-039`, `-042`, `-636`, `-637`; test `-013`, `-015`, `-016`, `-022`, `-736`), system job reads (dev `system-job-poll-001`, `system-job-new-002`; test `system-job-008` to `-012`), `packages_nix-rollback-021` (generation 41).

## 6. Not validated on any machine

Counts by module over the 529 `act` cases (159 dev, 370 test), after the second pass. "Accepted in a real run": every accepted answer of the case was accepted in at least one pass on a machine with the target state in place. The Alpine pass counts for bluetooth, printers and scanners (the FeralOS passes did not run them); the changed cases and the modules of section 4.2 count from this pass.

| module | act cases | accepted in a real run | right case, daemon defect | changed, not re-run | not run: hardware, state or environment |
|---|---|---|---|---|---|
| apparmor | 38 | 33 | 3 | 0 | 2 |
| bluetooth | 26 | 0 | 0 | 0 | 26 |
| booster | 17 | 17 | 0 | 0 | 0 |
| capabilities | 14 | 14 | 0 | 0 | 0 |
| config | 19 | 19 | 0 | 0 | 0 |
| crontab | 15 | 15 | 0 | 0 | 0 |
| disks | 22 | 22 | 0 | 0 | 0 |
| firewall | 29 | 26 | 3 | 0 | 0 |
| logs | 17 | 17 | 0 | 0 | 0 |
| network | 35 | 21 | 0 | 0 | 14 |
| niri | 17 | 14 | 3 | 0 | 0 |
| packages_apk | 41 | 41 | 0 | 0 | 0 |
| packages_flatpak | 41 | 30 | 0 | 0 | 11 |
| packages_nix | 51 | 50 | 0 | 0 | 1 |
| printers | 27 | 25 | 0 | 0 | 2 |
| scanners | 19 | 19 | 0 | 0 | 0 |
| services | 19 | 19 | 0 | 0 | 0 |
| snapshots | 28 | 28 | 0 | 0 | 0 |
| system | 15 | 8 | 0 | 0 | 7 |
| theming | 17 | 6 | 11 | 0 | 0 |
| users | 22 | 22 | 0 | 0 | 0 |
| all | 529 | 446 | 20 | 0 | 63 |

What is left and why: bluetooth (26) no adapter in either machine; network (14) devices the machine does not have and wifi; printers (2) contact a device; Flatpak (11), system (7), nix (1), apparmor (2: `apparmor_notifications_enable` needs a login user as principal) need state, jobs or a user session that one call cannot assume. Disks ran on loop devices only; every `act` case of the file ran, but a disk with a mounted file system in use, or a real partition table of a real disk, was never touched. Nix ran with one package (`hello`) in the root profile; no real build. Not checked for effect: niri writes (the daemon cannot write), bluetooth, wifi, printers and scanners with hardware. The ask and `none` cases were checked in the Alpine pass against the daemon's argument rules.

Before: 411 accepted, 20 defects, 30 changed and not re-run, 68 not run. After: 446 accepted, 20 defects, 0 not re-run, 63 not run. Not validated by a run on any machine: 63 of 529 (12 percent); not accepted for a daemon reason: 20 (4 percent).

## 7. Verdict on freezing `data/cases/test.jsonl`

No case of the held-out file is known to be wrong. Every changed case now has been executed on a real installed FeralOS: 31 accepted with the effect checked by an independent command, 2 rejected for a daemon defect (`apparmor-cleanprof-137`, `apparmor-easyprof-024`; the second is new and is on the held-out list), 3 ask cases that need no run. Three cases were rewritten again because the machine disproved them (`services-restart-072`, `disks-format-080`, `disks-format-004`); the held-out one is `disks-format-004` (ext4 became btrfs, the same module, kind and request form).

The file can be frozen now, with the conditions that cost nothing:

1. Record `data/cases/test-expected-daemon-failures.txt` (14 cases) next to the hash, so that a later run on the real system expects those rejections and counts any other rejection as a case fault. `data/cases/test.sha256` was not created here; the hash is recorded by whoever freezes, in its own commit, after this branch is merged.
2. State the coverage gap: 63 `act` cases are not validated by a run (hardware, state or session), and 20 are rejected for daemon defects that the owner of the daemon can fix; fixing them turns those 20 into accepted cases without any change to the files.

Open question left with the owner of the daemon, not a case question: whether `init_btrbk_config` should write the FeralOS layout (finding 3), and whether `prune_generations` should answer an empty preview for a user without a profile (finding 6).
