#!/bin/sh
# The state of the case validation machine (Alpine edge, root, own kernel). Run inside it only.
#   fixture.sh base                       once: daemons, loop devices, users, services, files
#   fixture.sh reset <module>             back to the base state of one module
#   fixture.sh prepare <module> <action> <args-json>
#                                         make the target of one call exist (or not exist) first
# Every step is idempotent and quiet; a failing step prints on standard error and the caller
# records the exit code. Nothing here touches a case file.
set -u
LOOPS=/tmp/loops  # not /job: its limit counts the apparent size of a sparse file
SVCS="NetworkManager acpid bluetooth chronyd crond cupsd cups docker firewalld nginx seatd sshd ssh syslog-ng tlp wpa_supplicant dbus dcron"

g() { printf '%s' "$ARGS" | jq -r "(.$1 // empty) | if type == \"array\" then .[0] else . end" 2>/dev/null; }

# --- disks: a sparse image per fake disk, a table and partitions made by parted ---------------
# Names: loop1..loop5 stand for sdb, sdc, sdd, sda and nvme1n1 (the kernel names block devices
# after their driver, so a loop device cannot be called sdb; the runner maps the device names).
# The variables of these functions have names of their own: POSIX shell has no local scope, and a
# loop variable called d here once overwrote the device name of the caller.
nodes() { # make the partition nodes of a loop device appear
  for sd in /sys/block/"$1"/"$1"p*; do
    [ -e "$sd" ] || continue
    nn=$(basename "$sd"); [ -e "/dev/$nn" ] || mknod "/dev/$nn" b $(sed 's/:/ /' "$sd/dev")
  done
}
disk() { # disk <loop number> <partitions>: a fresh gpt with that many 600 MiB partitions
  dl=/dev/loop$1; dimg=$LOOPS/disk$1.img
  umount "${dl}"p* 2>/dev/null; losetup -d "$dl" 2>/dev/null
  rm -f "$dimg" /dev/loop$1p*   # a node left from an earlier attach has the wrong device number
  truncate -s 130G "$dimg"; losetup -P "$dl" "$dimg" || return 1
  parted -s "$dl" mklabel gpt || return 1
  di=0; ds=1
  while [ "$di" -lt "$2" ]; do
    parted -s "$dl" mkpart primary "${ds}MiB" "$((ds + 600))MiB"; ds=$((ds + 600)); di=$((di + 1))
  done
  partprobe "$dl" 2>/dev/null
  dw=0; while [ "$2" -gt 0 ] && [ "$(cat /sys/block/loop$1/loop$1p$2/size 2>/dev/null || echo 0)" = 0 ] && [ $dw -lt 100 ]; do sleep 0.1; dw=$((dw + 1)); done
  nodes "loop$1"
}
loopof() { # /dev/loop3p1 or /dev/loop3 -> 3
  basename "$1" | sed -n 's/^loop\([0-9]*\).*/\1/p'
}
retry_mkfs() { rn=0; until mkfs.ext4 -q -F "$1" 2>/dev/null || [ $rn -ge 20 ]; do sleep 0.3; rn=$((rn + 1)); done; }   # the partition reports size 0 for a moment after it appears
disk_parts() { case "$1" in 1) echo 3 ;; 2) echo 1 ;; 3) echo 2 ;; 4) echo 2 ;; 5) echo 3 ;; esac; }
disk_fresh() { fn=$(loopof "$1"); [ -n "$fn" ] && disk "$fn" "$(disk_parts "$fn")"; }

btrfs_base() {
  mountpoint -q /home && return 0
  [ -e "$LOOPS/btr.img" ] || { truncate -s 4G "$LOOPS/btr.img"; losetup /dev/loop7 "$LOOPS/btr.img"; mkfs.btrfs -q -f /dev/loop7; }
  losetup /dev/loop7 >/dev/null 2>&1 || losetup /dev/loop7 "$LOOPS/btr.img"
  mkdir -p /mnt/pool /home /.snapshots
  mountpoint -q /mnt/pool || mount /dev/loop7 /mnt/pool
  [ -d /mnt/pool/home ] || btrfs subvolume create /mnt/pool/home >/dev/null
  [ -d /mnt/pool/snaps ] || btrfs subvolume create /mnt/pool/snaps >/dev/null
  mount -o subvol=home /dev/loop7 /home; mount -o subvol=snaps /dev/loop7 /.snapshots
}
snap() { # snap <name under /.snapshots>: a read-only snapshot of /home
  btrfs_base; [ -d "/.snapshots/$1" ] || btrfs subvolume snapshot -r /home "/.snapshots/$1" >/dev/null
}

# --- services -------------------------------------------------------------------------------------
dummy_service() {
  [ -f "/etc/init.d/$1" ] && grep -q "case validation dummy" "/etc/init.d/$1" && return 0
  [ -f "/etc/init.d/$1" ] && mv "/etc/init.d/$1" "/root/orig-init-$1"
  printf '#!/sbin/openrc-run\n# case validation dummy\ndepend() { :; }\nstart() { return 0; }\nstop() { return 0; }\n' > "/etc/init.d/$1"
  chmod 755 "/etc/init.d/$1"
}

# --- the rest --------------------------------------------------------------------------------------
ensure_user() { # uid
  getent passwd "$1" >/dev/null || useradd -u "$1" -m "fx$1"
}
ensure_printer() { lpstat -p "$1" >/dev/null 2>&1 || lpadmin -p "$1" -E -v file:/dev/null -m drv:///sample.drv/generic.ppd 2>/dev/null; }
ensure_profile() { # name type
  nmcli -g NAME con show 2>/dev/null | grep -qxF "$1" && return 0
  case "$2" in
    wifi) nmcli con add type wifi con-name "$1" ifname '*' ssid "$1" >/dev/null ;;
    wireguard) nmcli con add type wireguard con-name "$1" ifname "wg$$" >/dev/null ;;
    *) nmcli con add type ethernet con-name "$1" ifname eth0 >/dev/null ;;
  esac
}
log_file() { mkdir -p "$(dirname "/var/log/$1")"; [ -s "/var/log/$1" ] || { i=0; while [ $i -lt 400 ]; do echo "Nov 23 08:00:$((i % 60)) host kernel: sample line $i oom usb disconnect link down segfault denied failed password"; i=$((i + 1)); done > "/var/log/$1"; }; }
profile_file() { mkdir -p "$(dirname "$1")"; [ -f "$1" ] || printf '#include <tunables/global>\n%s {\n  #include <abstractions/base>\n}\n' "$(basename "$1" | sed 's/^usr\./\/usr\//; s/\./\//g; s/^bin\//\/bin\//')" > "$1"; }

base() {
  [ -e /run/fixture.base ] && return 0
  mkdir -p /etc/ursine /run/openrc /run/dbus /run/cups /tmp/loops /var/log/nginx
  echo default > /run/openrc/softlevel   # the runlevel OpenRC believes it is in
  getent passwd fxuser >/dev/null || useradd -m -u 1500 fxuser
  rm -f /etc/firewalld/services/.xml /etc/firewalld/services/__not_given__.xml*
  mkdir -p /usr/share/ppd
  [ -f /usr/share/ppd/plotter.ppd ] || printf '*PPD-Adobe: "4.3"\n*FormatVersion: "4.3"\n*FileVersion: "1.0"\n*LanguageVersion: English\n*LanguageEncoding: ISOLatin1\n*PCFileName: "x.ppd"\n*Manufacturer: "X"\n*Product: "(X)"\n*ModelName: "X"\n*ShortNickName: "X"\n*NickName: "X"\n*PSVersion: "(3010.000) 0"\n*LanguageLevel: "3"\n*ColorDevice: False\n*DefaultColorSpace: Gray\n*FileSystem: False\n*Throughput: "1"\n*LandscapeOrientation: Plus90\n*TTRasterizer: Type42\n*cupsVersion: 2.4\n*cupsModelNumber: 0\n*cupsManualCopies: True\n*cupsFilter: "application/vnd.cups-raster 0 -"\n*DefaultPageSize: A4\n*PageSize A4/A4: "<</PageSize[595 842]>>setpagedevice"\n*DefaultPageRegion: A4\n*PageRegion A4/A4: "<</PageRegion[595 842]>>setpagedevice"\n*DefaultImageableArea: A4\n*ImageableArea A4/A4: "0 0 595 842"\n*DefaultPaperDimension: A4\n*PaperDimension A4/A4: "595 842"\n' > /usr/share/ppd/plotter.ppd
  [ -f /usr/share/ppd/zebra.ppd ] || cp /usr/share/ppd/plotter.ppd /usr/share/ppd/zebra.ppd
  ensure_printer fixture-printer
  grep -q fixture-printer /etc/cups/printers.conf 2>/dev/null; lpadmin -d fixture-printer 2>/dev/null
  flatpak remote-add --system --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo 2>/dev/null
  su fxuser -c 'flatpak remote-add --user --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo' 2>/dev/null
  for gr in docker plugdev wheel audio video users; do getent group $gr >/dev/null || addgroup $gr; done
  addgroup root lpadmin 2>/dev/null
  dbus-uuidgen --ensure; pgrep -x dbus-daemon >/dev/null || dbus-daemon --system --fork
  pgrep -f 'firewalld --nofork' >/dev/null || setsid firewalld --nofork --nopid >/tmp/firewalld.log 2>&1 &
  pgrep -x NetworkManager >/dev/null || setsid NetworkManager --no-daemon >/tmp/nm.log 2>&1 &
  pgrep -x cupsd >/dev/null || setsid cupsd -f >/tmp/cups.log 2>&1 &
  for s in $SVCS; do dummy_service "$s"; done
  for i in 1 2 3 4 5; do disk_fresh "/dev/loop$i"; done
  btrfs_base
  for f in messages syslog auth.log kern.log cron.log dmesg nginx/error.log; do log_file "$f"; done
  for p in usr.bin.mpv usr.sbin.cupsd usr.bin.firefox usr.bin.tmux usr.bin.ncdu bin.ping usr.bin.man usr.bin.htop usr.bin.jq local/usr.bin.mpv; do profile_file "/etc/apparmor.d/$p"; done
  mkdir -p /root/.config/niri; [ -f /root/.config/niri/config.kdl ] || printf 'input {\n}\n' > /root/.config/niri/config.kdl
  for f in 1001 1002 1003 1004 1005 1007 1008 1009 1011; do ensure_user "$f"; done
  sleep 4
  # The configuration the daemon writes itself (config init), with the one key the disk actions need.
  rm -f /etc/ursine/config.toml; ursinectl --json config init >/dev/null 2>&1
  sed -i 's/^# disks_format = false.*/disks_format = true/' /etc/ursine/config.toml
  cp /etc/ursine/config.toml /etc/ursine/config.base
  touch /run/fixture.base
}
config_base() { cp /etc/ursine/config.base /etc/ursine/config.toml; }

case "${1:-}" in
  base) base ;;
  reset)
    base
    case "${2:-}" in
      config) config_base ;;
      firewall) firewall-cmd --permanent --set-default-zone=public >/dev/null 2>&1; firewall-cmd --reload >/dev/null 2>&1 ;;
    esac ;;
  prepare)
    base
    MOD=${2:-}; ACT=${3:-}; ARGS=${4:-"{}"}
    config_base   # every probe starts from the daemon's own default configuration
    [ "$ACT" = init ] && rm -f /etc/ursine/config.toml
    case "$ACT" in
      delete_user|set_password|set_groups) u=$(g uid); [ -n "$u" ] && ensure_user "$u" ;;
      create_user) n=$(g name); [ -n "$n" ] && userdel -r "$n" 2>/dev/null ;;
      remove_printer|set_default_printer|pause_printer|set_printer_options|printer_jobs|cancel_printer_jobs)
        n=$(g name); [ -n "$n" ] || n=$(g printer); [ -n "$n" ] && ensure_printer "$n" ;;
      add_printer|add_printer_manual) n=$(g name); [ -n "$n" ] && lpadmin -x "$n" 2>/dev/null ;;
      set_scanner_device) rm -f /etc/sane.d/airscan.conf ;;
      remove_scanner_device) n=$(g name); mkdir -p /etc/sane.d; printf '[devices]\n"%s" = http://192.168.1.77/eSCL, eSCL\n' "$n" > /etc/sane.d/airscan.conf ;;
      remove_firewall_port) [ -n "$(g zone)" ] && [ -n "$(g port)" ] && firewall-cmd --permanent --zone="$(g zone)" --add-port="$(g port)" >/dev/null 2>&1 ;;
      remove_firewall_service) [ -n "$(g zone)" ] && [ -n "$(g service)" ] && firewall-cmd --permanent --zone="$(g zone)" --add-service="$(g service)" >/dev/null 2>&1 ;;
      delete_firewall_service) [ -n "$(g service)" ] && printf '<?xml version="1.0" encoding="utf-8"?>\n<service><short>%s</short><port protocol="tcp" port="25565"/></service>\n' "$(g service)" > "/etc/firewalld/services/$(g service).xml"; firewall-cmd --reload >/dev/null 2>&1 ;;
      create_firewall_service) [ -n "$(g service)" ] && rm -f "/etc/firewalld/services/$(g service).xml"; firewall-cmd --reload >/dev/null 2>&1 ;;
      forget_network) n=$(g connection); ensure_profile "$n" ethernet ;;
      set_network_connection|set_network_ipv4) n=$(g connection); case "$n" in *vpn*|wg*) ensure_profile "$n" wireguard ;; *Wi-Fi*) ensure_profile "$n" wifi ;; *) ensure_profile "$n" ethernet ;; esac ;;
      service_action) n=$(g name); [ -n "$n" ] && dummy_service "$n"; [ "$(g op)" = disable ] && rc-update add "$n" default >/dev/null 2>&1 ;;
      format_disk|mount_disk|unmount_disk|partition_create|partition_delete)
        d=$(g device); l=$(loopof "$d")
        if [ -n "$l" ]; then
          case "$ACT" in
            partition_create) disk "$l" 0 ;;
            partition_delete) disk "$l" 3 ;;
            *) disk_fresh "$d"; case "$d" in *p[0-9]) retry_mkfs "$d"; [ "$ACT" = unmount_disk ] && { mkdir -p "/media/ursine/$(basename "$d")"; mount "$d" "/media/ursine/$(basename "$d")"; } ;; esac ;;
          esac
        fi ;;
      delete_snapshot|restore_snapshot) s=$(g snapshot); case "$s" in /.snapshots/*) snap "${s#/.snapshots/}" ;; *) btrfs_base ;; esac; [ "$ACT" = restore_snapshot ] && mkdir -p "$(g target)" ;;
      delete_snapshots|create_snapshot|stats|list_snapshots|get_btrbk_config|set_btrbk_config) btrfs_base; ursinectl --json --yes snapshots init_btrbk_config >/dev/null 2>&1 ;;
      init_btrbk_config) rm -f /etc/btrbk/btrbk.conf ;;
      remove_apk|apk_remove_regex) p=$(g package); [ -n "$p" ] && apk add -q "$p" >/dev/null 2>&1 ;;
      upgrade_apk_package) p=$(g package); [ -n "$p" ] && apk add -q "$p" >/dev/null 2>&1 ;;
      add_apk_repository) u=$(g url); [ -n "$u" ] && sed -i "\|$u|d" /etc/apk/repositories ;;
      remove_apk_repository) u=$(g url); [ -n "$u" ] && { grep -qF "$u" /etc/apk/repositories || echo "$u" >> /etc/apk/repositories; } ;;
      crontab_set) : ;;
    esac
    exit 0 ;;
  *) echo "usage: fixture.sh base | reset <module> | prepare <module> <action> <args-json>" >&2; exit 2 ;;
esac
