#!/bin/sh
# State for the second case validation on an installed FeralOS (root, dinit, btrfs root, niri session of skea999).
#   fixture.sh base | reset <module> | prepare <module> <action> <args-json>
# Nothing here fakes a service or a tool: what FeralOS lacks stays missing. It only creates the target state a
# real system would have (snapshots at their real names, users, profiles, loop devices standing in for disks).
set -u
STASH=/root/fixture-orig
LOOPS=/var/tmp/loops
DU=skea999
g() { printf '%s' "$ARGS" | jq -r "(.$1 // empty) | if type == \"array\" then .[0] else . end" 2>/dev/null; }
ensure_user() { getent passwd "$1" >/dev/null || useradd -u "$1" -m "fx$1"; }
svc_exists() { dinitctl --quiet list 2>/dev/null | grep -q "\] $1\( \|$\)"; }
snap() { # snap <dir> <name> <source>: read-only btrfs snapshot, the way btrbk makes one
  mkdir -p "$1"; [ -d "$1/$2" ] || btrfs subvolume snapshot -r "$3" "$1/$2" >/dev/null
}
snaps() { for t in 20260915T0300 20261015T0300 20261020T0300 20261101T0300 20261108T0300; do snap /btrbk/snapshots "ROOT.$t" /; done; }
profile_file() { mkdir -p "$(dirname "$1")"; [ -f "$1" ] || printf '#include <tunables/global>\n%s {\n  #include <abstractions/base>\n}\n' "$(basename "$1" | sed 's/^usr\./\/usr\//; s/\./\//g; s/^bin\//\/bin\//')" > "$1"; }
ensure_profile() { [ "$2" != wireguard ] && nmcli -g NAME con show 2>/dev/null | grep -qxF "$1" && return 0; case "$2" in wifi) nmcli con add type wifi con-name "$1" ifname '*' ssid "$1" >/dev/null ;; wireguard) nmcli con delete "$1" >/dev/null 2>&1; nmcli con add type wireguard con-name "$1" ifname "wg$(printf %s "$1" | cksum | cut -c1-5)" autoconnect no wireguard.private-key "$(wg genkey)" ipv4.method manual ipv4.addresses "10.99.$(printf %s "$1" | cksum | cut -c1-2).2/32" >/dev/null ;; *) nmcli con add type ethernet con-name "$1" ifname eth0 >/dev/null ;; esac; }

# disks: loop devices stand for sdb.. (see device-map.json); never a real disk
nodes() { for sd in /sys/block/"$1"/"$1"p*; do [ -e "$sd" ] || continue; nn=$(basename "$sd"); [ -e "/dev/$nn" ] || mknod "/dev/$nn" b $(sed 's/:/ /' "$sd/dev"); done; }
disk() { dl=/dev/loop$1; dimg=$LOOPS/disk$1.img; umount "${dl}"p* 2>/dev/null; losetup -d "$dl" 2>/dev/null; rm -f "$dimg" /dev/loop$1p*
  mkdir -p $LOOPS; truncate -s 130G "$dimg"; losetup -P "$dl" "$dimg" || return 1; parted -s "$dl" mklabel gpt || return 1
  di=0; ds=1; while [ "$di" -lt "$2" ]; do parted -s "$dl" mkpart primary "${ds}MiB" "$((ds + 600))MiB"; ds=$((ds + 600)); di=$((di + 1)); done
  partprobe "$dl" 2>/dev/null; dw=0; while [ "$2" -gt 0 ] && [ "$(cat /sys/block/loop$1/loop$1p$2/size 2>/dev/null || echo 0)" = 0 ] && [ $dw -lt 100 ]; do sleep 0.1; dw=$((dw + 1)); done; nodes "loop$1"; }
loopof() { basename "$1" | sed -n 's/^loop\([0-9]*\).*/\1/p'; }
disk_parts() { case "$1" in 1) echo 3 ;; 2) echo 1 ;; 3) echo 2 ;; 4) echo 2 ;; 5) echo 3 ;; esac; }
disk_fresh() { fn=$(loopof "$1"); [ -n "$fn" ] && disk "$fn" "$(disk_parts "$fn")"; }

keep_ssh() { # a firewall call may take ssh out of a zone; the validation is driven over ssh
  for z in $(firewall-cmd --get-zones); do firewall-cmd --permanent --zone="$z" --add-service=ssh >/dev/null 2>&1; done
  firewall-cmd --panic-off >/dev/null 2>&1; firewall-cmd --permanent --set-default-zone=public >/dev/null 2>&1; firewall-cmd --reload >/dev/null 2>&1
}
restore_net() { # a network call may give the wired profile a static address; the validation is driven over it
  [ "$(nmcli -g ipv4.method con show "Wired connection 1" 2>/dev/null)" = auto ] && return 0
  nmcli con modify "Wired connection 1" ipv4.method auto ipv4.addresses "" ipv4.gateway "" ipv4.dns "" >/dev/null 2>&1; nmcli con up "Wired connection 1" >/dev/null 2>&1
}
base() {
  [ -e /run/fixture.base ] && return 0
  mkdir -p "$STASH"
  [ -f "$STASH/btrbk.conf" ] || cp /etc/btrbk/btrbk.conf "$STASH/btrbk.conf"
  [ -f "$STASH/booster.yaml" ] || cp /etc/booster.yaml "$STASH/booster.yaml"
  for f in 1001 1002 1003 1004 1005 1007 1008 1009 1011; do ensure_user "$f"; done
  snaps; mkdir -p /mnt/restore-test /mnt/check /mnt/restore-check
  if command -v apparmor_parser >/dev/null; then
    for p in usr.bin.mpv usr.sbin.cupsd usr.bin.firefox usr.bin.tmux usr.bin.ncdu bin.ping usr.bin.man usr.bin.htop usr.bin.jq local/usr.bin.mpv; do profile_file "/etc/apparmor.d/$p"; done
  fi
  for i in 1 2 3 4 5; do disk_fresh "/dev/loop$i"; done
  mkdir -p /etc/ursine; rm -f /etc/ursine/config.toml; ursinectl-0.48.0 --json config init >/dev/null 2>&1
  sed -i 's/^# disks_format = false.*/disks_format = true/' /etc/ursine/config.toml
  cp /etc/ursine/config.toml "$STASH/config.base"
  touch /run/fixture.base
}

case "${1:-}" in
  base) base ;;
  reset) base
    case "${2:-}" in
      config) cp "$STASH/config.base" /etc/ursine/config.toml ;;
      firewall) keep_ssh ;;
      network) restore_net ;;
    esac ;;
  prepare)
    base
    MOD=${2:-}; ACT=${3:-}; ARGS=${4:-"{}"}
    cp "$STASH/config.base" /etc/ursine/config.toml; cp "$STASH/btrbk.conf" /etc/btrbk/btrbk.conf
    keep_ssh; restore_net
    case "$ACT" in
      delete_user|set_password|set_groups) u=$(g uid); [ -n "$u" ] && ensure_user "$u" ;;
      create_user) n=$(g name); [ -n "$n" ] && userdel -r "$n" 2>/dev/null ;;
      service_action)
        n=$(g name); op=$(g op)
        if [ -n "$n" ] && svc_exists "$n"; then
          case "$op" in
            start) dinitctl stop "$n" >/dev/null 2>&1 ;;
            stop|restart) dinitctl start "$n" >/dev/null 2>&1 ;;
            enable) dinitctl disable "$n" >/dev/null 2>&1 ;;
            disable) dinitctl enable "$n" >/dev/null 2>&1 ;;
          esac
        fi ;;
      delete_snapshot|delete_snapshots|restore_snapshot) snaps; [ "$ACT" = restore_snapshot ] && { t=$(g target); [ "$(g dry_run)" = true ] && mkdir -p "$t"; } ;;
      init_btrbk_config) rm -f /etc/btrbk/btrbk.conf ;;
      remove_firewall_port) [ -n "$(g zone)" ] && [ -n "$(g port)" ] && firewall-cmd --permanent --zone="$(g zone)" --add-port="$(g port)" >/dev/null 2>&1 ;;
      remove_firewall_service) [ -n "$(g zone)" ] && [ -n "$(g service)" ] && firewall-cmd --permanent --zone="$(g zone)" --add-service="$(g service)" >/dev/null 2>&1 ;;
      delete_firewall_service) [ -n "$(g service)" ] && printf '<?xml version="1.0" encoding="utf-8"?>\n<service><short>%s</short><port protocol="tcp" port="25565"/></service>\n' "$(g service)" > "/etc/firewalld/services/$(g service).xml"; firewall-cmd --reload >/dev/null 2>&1 ;;
      create_firewall_service) [ -n "$(g service)" ] && rm -f "/etc/firewalld/services/$(g service).xml"; firewall-cmd --reload >/dev/null 2>&1 ;;
      forget_network) n=$(g connection); ensure_profile "$n" ethernet ;;
      set_network_connection|set_network_ipv4) n=$(g connection); case "$n" in *vpn*|wg*) ensure_profile "$n" wireguard ;; *Wi-Fi*) ensure_profile "$n" wifi ;; *) ensure_profile "$n" ethernet ;; esac; [ "$ACT" = set_network_connection ] && [ "$(printf '%s' "$ARGS" | jq -r '.up')" = false ] && nmcli con up "$n" >/dev/null 2>&1 ;;
      format_disk|mount_disk|unmount_disk|partition_create|partition_delete)
        d=$(g device); l=$(loopof "$d")
        if [ -n "$l" ]; then
          case "$ACT" in
            partition_create) disk "$l" 0 ;;
            partition_delete) disk "$l" 3 ;;
            *) disk_fresh "$d"; case "$d" in *p[0-9]) mkfs.vfat -F32 "$d" >/dev/null 2>&1; [ "$ACT" = unmount_disk ] && { mkdir -p "/media/ursine/$(basename "$d")"; mount "$d" "/media/ursine/$(basename "$d")"; } ;; esac ;;
          esac
        fi ;;
      prune_generations) [ -e /nix/var/nix/profiles/per-user/root/profile ] || ursinectl-0.48.0 --json --yes packages_nix install package=hello >/dev/null 2>&1 ;;
$1|apk_remove_regex|upgrade_apk_package) p=$(g package); [ -n "$p" ] && apk add -q "$p" >/dev/null 2>&1 ;;
      apparmor_easyprof) mkdir -p /opt/tools; [ -x /opt/tools/scanner-app ] || printf '#!/bin/sh\n' > /opt/tools/scanner-app; chmod 755 /opt/tools/scanner-app ;;
    esac
    exit 0 ;;
  *) echo "usage: fixture.sh base | reset <module> | prepare <module> <action> <args-json>" >&2; exit 2 ;;
esac
