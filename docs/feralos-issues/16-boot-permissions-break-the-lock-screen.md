# The boot permission script strips the password helper, so the lock screen refuses every password

Kind: defect. FeralOS source: `skea999/feralos-aports` at commit `07e38f3`, package `set-permissions` 0.1.0-r1.
Status: seen on 2026-11-28 on a fresh install (FeralOS `develop` installed by the desktop test harness, Alpine 3.24.4 base, dinit, niri session of `skea999`). Not filed yet.

The boot service `set-permissions` runs `/usr/libexec/feralos/set-permissions`, which removes every set-user-id and set-group-id bit under `/usr/sbin` ([`src/set-permissions/set-permissions:17`](https://github.com/skea999/feralos-aports/blob/07e38f31e2f34c8387f14bf21cb3fdd6261b3cac/src/set-permissions/set-permissions#L17)):

```
/bin/chmod a-st -R /usr/sbin/
```

`/usr/sbin/unix_chkpwd` is under it. Alpine's `linux-pam` ships it set-group-id `shadow` (`-rwxr-sr-x root/shadow`, read from the package archive), because `/etc/shadow` is `-rw-r----- root shadow`: the helper is how a program that does not run as root checks a password through `pam_unix`. The lock screen `veila` runs as the desktop user (its daemon `veilad` is a user service) and authenticates through `/etc/pam.d/veila` (`auth include login`, so `pam_unix`). Without the bit the helper cannot read `/etc/shadow`, and every password is refused.

**Observed:**

```
lock screen, password field showing Alpine.1 (revealed): "Authentication failed"
the same password checked against /etc/shadow with openssl passwd -6 and the stored salt: matches
ls -l /usr/sbin/unix_chkpwd   ->  -rwxr-xr-x 1 root shadow 22416 Dec 27  2025 /usr/sbin/unix_chkpwd
the linux-pam-1.7.1-r2 archive ->  -rwxr-sr-x root/shadow 22416 usr/sbin/unix_chkpwd
after chmod 2755 /usr/sbin/unix_chkpwd: the lock screen accepts the password
after the next reboot: the bit is gone again, and the lock screen refuses the password again
```

A person whose screen locks (idle, or by hand) cannot get back into the session: only a reboot through the login manager (`greetd`, which runs as root) lets them in, and anything unsaved in the session is lost.

**Expected:** the lock screen accepts the right password after every boot. One way: after the `a-st` lines, put back the helper's bit,

```
/bin/chmod 2755 /usr/sbin/unix_chkpwd
```

(the posture stays the same for everything else under `/usr/sbin`; `unix_chkpwd` only answers whether a password is right for the user who calls it). Also worth a test in the desktop harness: lock the screen and unlock it after a reboot.

The same script also clears the set-user-id bit of `/usr/bin/passwd` (lines 6 and 7), so a person cannot change their own password without `sudo`. That one looks deliberate and is not part of this defect.

How the test machine was patched meanwhile: the line above appended to `/usr/libexec/feralos/set-permissions` in the guest (a later upgrade of the package overwrites it).
