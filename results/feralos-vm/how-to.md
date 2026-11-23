# Using the FeralOS virtual machine again

One script does it all: `vm.sh` (this folder). It needs your own worktree of the FeralOS repository (the box syncs from it); set `WT=<worktree>` if it is not `/home/moze/Sources/feralos/.claude/worktrees/fa-feralos-vm`, and `POD`/`HOST` if you use another box name or server (defaults: pod `fa-feralos-vm`, host `medion`).

    ~/Sources/feralos/.claude/worktrees/fa-feralos-vm   # make it with: cd ~/Sources/feralos && ~/.claude/scripts/agent-worktree.sh create <name> develop <task>

| What | Command |
|---|---|
| Boot (about 1 minute; installs first if the box has no installed disk: 13 minutes) | `vm.sh up` (runs `box --host medion --pod fa-feralos-vm --kvm --image-file tests/vm-desktop/Containerfile --detach sh tests/vm-desktop/start.sh`, then waits for SSH) |
| Root shell, or one command | `vm.sh shell` / `vm.sh shell 'uname -a'` (root's login shell is fish: `vm.sh sh < script.sh` runs a script with `sh`) |
| Copy a binary in | `vm.sh put /path/ursinectl-0.48.0 /usr/local/bin/ursinectl-0.48.0` (default mode 755) |
| Screenshot, input | `vm.sh shot /abs/out.png`; `vm.sh key super+t`, `vm.sh type 'text'`, `vm.sh click X Y` |
| Reset to the clean state | `vm.sh down; vm.sh reset; vm.sh up` |
| Stop cleanly | `vm.sh down` (guest poweroff, then `box stop`; the files stay, never `box drop`) |

Facts for tests:
* Guest SSH: from inside the box, `ssh -i /job/src/tests/artifacts/harness/cache/keys/id_ed25519 -p 2224 root@127.0.0.1` (port 2223 only on the very first boot, the install). `vmenv.sh` wraps this in `g 'script'`, `gi` (script on standard input), `gput file dest [mode]`.
* The desktop user is `skea999` (uid 1000); its password is in `tests/fixtures/variables/btrfs_standard_niriwayle_test.yaml` (needed after the screen locks; unlock with `vm.sh click 640 478`, `vm.sh type '<password>'`, `vm.sh key Return`).
* The clean state is a reflink copy inside the box: `/job/src/tests/artifacts/golden/pristine` (disk, firmware variables, TPM state), taken after the install and after copying `ursinectl-0.48.0`, `ursined-0.48.0` and `evalrun` into `/usr/local/bin`. It lives in the box folder on the server: it is kept by `box stop`, and lost if the server removes the box folder (idle 14 days, or disk pressure); then reinstall (`FERALOS_REINSTALL=1`).
* Files to put in the guest for a validation run (all in this folder): `guest/fixture.sh`, `guest/ctl.sh`, `guest/run-module.sh`, `guest/wire.sh` (+`build/out/uwire`), `guest/effects.sh`, `guest/daemon-findings.sh`, `build/plan.jsonl`, `build/out/kdlcheck` is not kept (rebuild: see `build/`). They go to `/root/validate/` (and `/usr/local/bin/uwire`). Run order that worked: `run-all.sh` (stock pass), `run-stage2.sh`, `run-stage3.sh`, then `effects.sh`, `daemon-findings.sh`.
* Fixes a real FeralOS needs before the apk module works: add `@edge https://dl-cdn.alpinelinux.org/alpine/edge/main` and `.../community` to `/etc/apk/repositories`; before the apparmor module: `apk add apparmor apparmor-utils apparmor-profiles`; for theming: a `[styling.palette]` table in `~skea999/.config/wayle/config.toml`; for niri writes: use the daemon socket as the user (`guest/wire.sh`) and a config without `true`/`false`/`null` values. Details and evidence in the final report of the run (the evidence files: `daemon-findings.txt`, `effects.txt`, `counts.md`, `alt-not-accepted.tsv`, `records.jsonl`).
* Rebuild the binaries: `build/build.sh` (podman, image `rust:alpine`, writes `build/out/`).
