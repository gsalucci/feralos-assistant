# `apparmor_easyprof` with `policy_groups` fails because the policy uses a variable it cannot declare

Kind: defect. ursine tag: v0.48.0.

Status: fixed at 5c26e48 (2026-11-23), issue 16 is closed and the code shows the fix; not re-run.

Fixed by commit 51a470b (released in 0.49.0): `Action::ApparmorEasyprof` has the new optional field `template_vars` (`src/ursine-api/src/action.rs`, a list of `@{NAME}=VALUE`), passed as `--template-var` after `validate_template_var` (`src/ursine-core/src/modules/apparmor.rs:236-240`, `validate_template_var` at 498).

The handler builds `aa-easyprof [-t template] [-p groups] <binary>` and nothing else ([`src/ursine-core/src/modules/apparmor.rs:210`](https://github.com/skea999/ursine/blob/v0.48.0/src/ursine-core/src/modules/apparmor.rs#L210), [`src/ursine-core/src/modules/apparmor.rs:219`](https://github.com/skea999/ursine/blob/v0.48.0/src/ursine-core/src/modules/apparmor.rs#L219)). The action has three fields, `binary`, `template` and `policy_groups` ([`src/ursine-api/src/action.rs:689`](https://github.com/skea999/ursine/blob/v0.48.0/src/ursine-api/src/action.rs#L689)), so a client has no way to pass `--template-var`, the option `aa-easyprof` has to declare a variable. The policy group `opt-application` writes the variable `@{APPNAME}` into the policy. `aa-easyprof` then verifies the policy, finds a variable that is never declared, and refuses with `ERROR: Invalid policy`. The daemon returns that as `Internal`, so every call that names a group that uses a variable ends the same way. Without `policy_groups` the action works.

**Observed** on FeralOS (AppArmor tools installed, ursine v0.48.0):

```
$ ursinectl --json --yes apparmor apparmor_easyprof binary=/opt/tools/scanner-app policy_groups=opt-application
code: Internal
error: command failed: ERROR: Invalid policy
$ aa-easyprof -p opt-application /opt/tools/scanner-app >/tmp/p.txt 2>/tmp/e.txt; tail -1 /tmp/e.txt; apparmor_parser -QTK /tmp/p.txt 2>&1 | head -3
ERROR: Invalid policy
Found reference to variable APPNAME, but is never declared
$ aa-easyprof --no-verify -p opt-application /opt/tools/scanner-app | grep -n 'APPNAME' | head -3
18:  /opt/@{APPNAME}/ r,
19:  /opt/@{APPNAME}/** mrk,
$ aa-easyprof --help | grep -i -A1 'template-var\|variable' | head -6
  --template-var=@{VARIABLE}=VALUE
                        Declare AppArmor variable
```

`policy_groups=user-application` for `/usr/bin/ffmpeg` fails with the same message; which variable it needs was not checked.

**Expected:** the action accepts template variables (an optional `template_vars` field passed as `--template-var`), or answers with a typed error that names the undeclared variable, not `Internal` with `Invalid policy`.
