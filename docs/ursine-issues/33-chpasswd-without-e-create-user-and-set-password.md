# `chpasswd` is called without `-e`: `create_user` sets the password "!" and `set_password` sets one nobody can type

Kind: security defect. first seen at v0.48.0, still present at 5c26e48.

Status: open, not filed, to be reported privately at 5c26e48 (2026-11-23), `replace_password_field` still passes no arguments to `chpasswd`, so no release up to and including 0.49.0 plus four commits has the fix; not re-run.

**Report this one privately to ursine's owner, not as a public issue**: every account created through `create_user` has the known password `!`, and with `admin=true` that account is an administrator. Use https://github.com/skea999/ursine/security/advisories/new or contact the owner directly.

Both actions write the shadow password field through `replace_password_field`. Its comment says it uses `chpasswd -e` (the password is already hashed), but it passes no arguments (`&[]`, [`src/ursine-core/src/modules/users/accounts.rs:162`](https://github.com/skea999/ursine/blob/5c26e48cd408a30eac87a6d9c2900219cb58f029/src/ursine-core/src/modules/users/accounts.rs#L162)), so `chpasswd` takes the given text as a plain password and hashes it again.

1. `create_user` wants a locked account: it calls `lock_password`, which sends the text `!` ([`src/ursine-core/src/modules/users/accounts.rs:183`](https://github.com/skea999/ursine/blob/5c26e48cd408a30eac87a6d9c2900219cb58f029/src/ursine-core/src/modules/users/accounts.rs#L183)). The account ends up with the real password `!`, and can be logged into by anyone who guesses it. With `admin=true` the same account is in `wheel`.
2. `set_password` sends the `$6$...` hash it computed ([`src/ursine-core/src/modules/users/accounts.rs:177`](https://github.com/skea999/ursine/blob/5c26e48cd408a30eac87a6d9c2900219cb58f029/src/ursine-core/src/modules/users/accounts.rs#L177)), which is hashed once more. The password the caller typed does not log in.

The action documentation says only "Create a user; `admin` adds wheel membership" ([`src/ursine-api/src/action.rs:546`](https://github.com/skea999/ursine/blob/5c26e48cd408a30eac87a6d9c2900219cb58f029/src/ursine-api/src/action.rs#L546)); a locked account is what the comment above the call intends ([`src/ursine-core/src/modules/users/mod.rs:43`](https://github.com/skea999/ursine/blob/5c26e48cd408a30eac87a6d9c2900219cb58f029/src/ursine-core/src/modules/users/mod.rs#L43)).

**Observed** on FeralOS (shadow 4.18, `chpasswd` from the shadow package), ursine v0.48.0:

```
$ ursinectl-0.48.0 --json --yes users create_user name=zed 'fullname=Zed Test' admin=false
{"created":"zed"}
$ passwd -S zed
zed P 2026-11-23 -1 -1 -1 -1
$ openssl passwd -6 -salt <the salt of the shadow field> '!'    # the same hash as the field
$ printf '!\n' | su skea999 -s /bin/sh -c 'su zed -s /bin/sh -c "id"'
Password:
uid=1001(zed) gid=1002(zed) groups=1002(zed)
$ printf 'S3cret-pw-1\n' | ursinectl-0.48.0 --json --yes users set_password uid=1001 new_password=-
{"password_set":1001}
$ printf 'S3cret-pw-1\n' | su skea999 -s /bin/sh -c 'su zed -s /bin/sh -c "id"'
Password:
su: incorrect password
```

`passwd -S` says `P` (a usable password). Giving `chpasswd` the same name and password as plain text by hand makes the login work.

**Expected:** `chpasswd -e` as the comment says: `create_user` leaves the field `!` (locked), `set_password` stores the hash it computed.
