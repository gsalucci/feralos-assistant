# `validate_niri_config` is marked read-only but writes a temporary file and may create a folder

Kind: behaviour (a read-only marking on an action that writes). Severity: low.

Status: open at b0cfd73 (2026-11-24), not filed. Read in the source, not observed.

The action `validate_niri_config` is classed `Effect::ReadOnly` in its catalogue entry ([`src/ursine-api/src/catalogue.rs:1056`](https://github.com/skea999/ursine/blob/b0cfd73a81608fb8d82ff4dca75ecb404dca86ad/src/ursine-api/src/catalogue.rs#L1056)), with the comment "checks a proposal with `niri validate`; nothing is written" ([line 1055](https://github.com/skea999/ursine/blob/b0cfd73a81608fb8d82ff4dca75ecb404dca86ad/src/ursine-api/src/catalogue.rs#L1055)). `Effect::ReadOnly` is defined as "Reads only: no file, profile, service or policy is changed" ([`catalogue.rs:35`](https://github.com/skea999/ursine/blob/b0cfd73a81608fb8d82ff4dca75ecb404dca86ad/src/ursine-api/src/catalogue.rs#L35)), and `is_read_only` is `effect() == Effect::ReadOnly` ([`catalogue.rs:1653`](https://github.com/skea999/ursine/blob/b0cfd73a81608fb8d82ff4dca75ecb404dca86ad/src/ursine-api/src/catalogue.rs#L1653)). The action's own documentation says "Run `niri validate` against a proposed config (no write)" ([`src/ursine-api/src/action.rs:595`](https://github.com/skea999/ursine/blob/b0cfd73a81608fb8d82ff4dca75ecb404dca86ad/src/ursine-api/src/action.rs#L595)).

The handler calls `run_as_user_validate` ([`src/ursine-core/src/modules/niri/mod.rs:45`](https://github.com/skea999/ursine/blob/b0cfd73a81608fb8d82ff4dca75ecb404dca86ad/src/ursine-core/src/modules/niri/mod.rs#L45)). That function is documented as validating "using a temporary file in the user's config directory" ([`src/ursine-core/src/modules/packages_nix/exec.rs:630`](https://github.com/skea999/ursine/blob/b0cfd73a81608fb8d82ff4dca75ecb404dca86ad/src/ursine-core/src/modules/packages_nix/exec.rs#L630)). Its script, run as the target user, reads ([`exec.rs:642-651`](https://github.com/skea999/ursine/blob/b0cfd73a81608fb8d82ff4dca75ecb404dca86ad/src/ursine-core/src/modules/packages_nix/exec.rs#L642-L651)):

```
umask 077
dir=${1%/*}
mkdir -p -- "$dir"
tmp=$(mktemp "$dir/.niri-validate.XXXXXX")
trap 'rm -f -- "$tmp"' EXIT
cat > "$tmp"
"$2" validate -c "$tmp"
```

What the code does, stated exactly:

- A hidden file `.niri-validate.XXXXXX` is written in the folder of the niri configuration file (by default `~/.config/niri`, from `config_path`, [`niri/mod.rs:192`](https://github.com/skea999/ursine/blob/b0cfd73a81608fb8d82ff4dca75ecb404dca86ad/src/ursine-core/src/modules/niri/mod.rs#L192)) and removed when the script exits.
- If that folder does not exist, `mkdir -p` creates it, and nothing removes it afterwards. Under `umask 077` a folder created this way is readable and writable by the user only.
- If the script is killed between `mktemp` and the `trap` taking effect, or the shell dies without running its exit trap (for example when it is killed with a signal the shell cannot catch), the hidden file stays. Nothing in the source looks for old `.niri-validate.*` files (a search of `src` finds the name only in the script and in test text).
- The same script is used whether the proposal is given or taken from the current file ([`niri/mod.rs:41-44`](https://github.com/skea999/ursine/blob/b0cfd73a81608fb8d82ff4dca75ecb404dca86ad/src/ursine-core/src/modules/niri/mod.rs#L41-L44)), so a call with no `proposed` argument writes too.

Why the file is inside the configuration folder: the code does not say. The only comment is the one quoted above ("using a temporary file in the user's config directory") and it gives no reason. The write script, `niri_write_script`, uses the same folder ([`exec.rs:707`](https://github.com/skea999/ursine/blob/b0cfd73a81608fb8d82ff4dca75ecb404dca86ad/src/ursine-core/src/modules/packages_nix/exec.rs#L707)), where the file is later moved into place, but `niri_write_script` documents no reason for validation either. Whether niri needs the file beside other files it reads was not checked.

**Observed:** nothing. This was read, not run.

**Expected:** either (a) validate from a temporary folder outside the configuration folder, for example one made with `mktemp -d` under the runtime or temporary directory and removed on exit, unless niri needs the file beside its other files (if so, say it in the comment); or (b) change the catalogue entry, its comment and the action documentation so they say that a temporary file is written in the configuration folder and that the folder may be created, so that a client that runs read-only actions unattended knows. Severity is low: the file is user-only, short-lived and in the user's own folder.
