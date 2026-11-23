# `apparmor_cleanprof` ends in a Python traceback because the tool asks a question and gets no input

Kind: defect. ursine tag: v0.48.0.

Status: fixed at 5c26e48 (2026-11-23), issue 12 is closed and the code shows the fix; not re-run.

Fixed by commit e4fcb7e (released in 0.49.0): `src/ursine-core/src/modules/apparmor.rs:183-195` passes `&["-s", "--no-reload"]` to `aa-cleanprof`. The whole-directory backup before the run (`rotate_profiles_dir`, line 280) is unchanged.

`apparmor_cleanprof` runs `aa-cleanprof <name>` through the shared profile-tool path ([`src/ursine-core/src/modules/apparmor.rs:183`](https://github.com/skea999/ursine/blob/v0.48.0/src/ursine-core/src/modules/apparmor.rs#L183), [`src/ursine-core/src/modules/apparmor.rs:253`](https://github.com/skea999/ursine/blob/v0.48.0/src/ursine-core/src/modules/apparmor.rs#L253)). The child process gets no input at all: its standard input is null when ursine passes none ([`src/ursine-core/src/modules/packages_nix/exec.rs:262`](https://github.com/skea999/ursine/blob/v0.48.0/src/ursine-core/src/modules/packages_nix/exec.rs#L262)). `aa-cleanprof` reaches a place where it asks the user what to do, tries to read a key, and fails. The path also copies the whole profile directory into a backup before it runs ([`src/ursine-core/src/modules/apparmor.rs:262`](https://github.com/skea999/ursine/blob/v0.48.0/src/ursine-core/src/modules/apparmor.rs#L262)), so every failed call still leaves a backup.

**Observed** on FeralOS (AppArmor tools installed, ursine v0.48.0), with `name=tmux` and with `name=/usr/bin/tmux` (identical result):

```
$ ursinectl --json --yes apparmor apparmor_cleanprof name=tmux
code: Internal
error: command failed: Traceback (most recent call last):
  File "/usr/bin/aa-cleanprof", line 34, in <module>
    clean.cleanprof_act()
  ...
  File "/usr/lib/python3.12/site-packages/apparmor/ui.py", line 401, in promptUser
    cmd, arg = self.Text_PromptUser()
  File "/usr/lib/python3.12/site-packages/apparmor/ui.py", line 530, in Text_PromptUser
    ans = getkey().lower()
  File "/usr/lib/python3.12/site-packages/apparmor/ui.py", line 98, in getkey
    key = readkey()
```

(The end of the traceback was cut in the saved output.)

`aa-cleanprof` has a silent flag, `-s`, and the daemon never passes it: the only argument is the profile name ([`src/ursine-core/src/modules/apparmor.rs:263`](https://github.com/skea999/ursine/blob/v0.48.0/src/ursine-core/src/modules/apparmor.rs#L263)). Run by hand with the flag and no input, the tool finishes:

```
$ aa-cleanprof -s /usr/bin/tmux </dev/null | head -3

Deleted 0 rules.
Writing updated profile for /usr/bin/tmux.
```

**Expected:** the action runs `aa-cleanprof -s`, so it never asks, or answers with a typed error that says the tool needs a terminal, not `Internal` with a traceback.
