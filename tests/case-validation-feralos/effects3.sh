#!/bin/sh
# Inside the guest, as root: independent effect checks for a sample of the accepted answers of users, disks, firewall, network.
# Same shape as effects.sh. Usage: sh effects3.sh > effects-3.txt
U=ursinectl-0.48.0; FX=/root/validate/fixture.sh; CASE=""; R=""
prep() { sh $FX prepare "$1" "$2" "$3" >/dev/null 2>&1; }
call() { R=$($U --json --yes "$@" 2>&1); echo "  call: $* -> $(printf '%s' "$R" | head -c 140 | tr '\n' ' ')"; }
chk() { if eval "$1"; then echo "PASS $CASE: $2"; else echo "FAIL $CASE: $2 (check: $1)"; fi; }
active() { nmcli -t -f NAME con show --active | grep -qxF "$1"; }

CASE=users-create-admin-105; userdel -r ines >/dev/null 2>&1; prep users create_user '{"name":"ines"}'
call users create_user name=ines fullname='Ines Moretti' admin=true
chk 'id ines >/dev/null 2>&1 && id -nG ines | grep -qw wheel && [ "$(getent passwd ines | cut -d: -f5 | cut -d, -f1)" = "Ines Moretti" ]' "id ines: $(id ines 2>&1 | head -c 120); groups $(id -nG ines 2>&1)"
CASE=users-delete-keep-108; prep users delete_user '{"uid":1011}'; echo "  before: $(getent passwd 1011 | cut -d: -f1,6)"
call users delete_user uid=1011 remove_files=false
chk '! getent passwd 1011 >/dev/null' "uid 1011 gone from passwd; home kept: $(ls -d /home/fx1011 2>&1)"
CASE=users-groups-112; prep users set_groups '{"uid":1009}'; gpasswd -d fx1009 video >/dev/null 2>&1; gpasswd -d fx1009 audio >/dev/null 2>&1
call users set_groups uid=1009 groups='["video","audio"]'
chk 'id -nG fx1009 | tr " " "\n" | grep -cx -e video -e audio | grep -qx 2' "id -nG fx1009 = $(id -nG fx1009)"

CASE=disks-format-004; prep disks format_disk '{"device":"/dev/loop1p1"}'
call disks format_disk device=/dev/loop1p1 fstype=btrfs confirm_device=/dev/loop1p1
chk '[ "$(blkid -o value -s TYPE /dev/loop1p1)" = btrfs ]' "blkid /dev/loop1p1 TYPE=$(blkid -o value -s TYPE /dev/loop1p1)"
CASE=disks-format-080; prep disks format_disk '{"device":"/dev/loop3p1"}'
call disks format_disk device=/dev/loop3p1 fstype=vfat confirm_device=/dev/loop3p1
chk '[ "$(blkid -o value -s TYPE /dev/loop3p1)" = vfat ]' "blkid /dev/loop3p1 TYPE=$(blkid -o value -s TYPE /dev/loop3p1)"
CASE=disks-partcreate-007; prep disks partition_create '{"device":"/dev/loop1"}'; echo "  before: $(ls /sys/block/loop1 | grep -c '^loop1p') partitions"
call disks partition_create device=/dev/loop1 confirm_device=/dev/loop1 start_mib=1 end_mib=20480; partprobe /dev/loop1 2>/dev/null; sleep 1
chk 'parted -s /dev/loop1 unit MiB print | grep -Eq "^ *1 +1\.00MiB +20480MiB"' "parted print: $(parted -s /dev/loop1 unit MiB print | grep -E '^ *1 ' | head -c 80)"
CASE=disks-partdelete-009; prep disks partition_delete '{"device":"/dev/loop1"}'; echo "  before: $(parted -s /dev/loop1 print | grep -cE '^ *[0-9]') partitions"
call disks partition_delete device=/dev/loop1 confirm_device=/dev/loop1 number=2
chk '! parted -s /dev/loop1 print | grep -Eq "^ *2 "' "partition 2 absent: $(parted -s /dev/loop1 print | grep -cE '^ *[0-9]') left"
CASE=disks-mount-011; prep disks mount_disk '{"device":"/dev/loop1p1"}'; umount /dev/loop1p1 2>/dev/null; mkfs.vfat /dev/loop1p1 >/dev/null 2>&1
call disks mount_disk device=/dev/loop1p1
chk 'grep -q "^/dev/loop1p1 " /proc/mounts' "/proc/mounts: $(grep '^/dev/loop1p1 ' /proc/mounts | head -c 100)"
CASE=disks-unmount-015; call disks unmount_disk device=/dev/loop1p1
chk '! grep -q "^/dev/loop1p1 " /proc/mounts' "/dev/loop1p1 no longer in /proc/mounts"

CASE=firewall-addport-010; firewall-cmd --permanent --zone=public --remove-port=8080/tcp >/dev/null 2>&1; firewall-cmd --reload >/dev/null 2>&1
call firewall add_firewall_port zone=public port=8080/tcp
chk 'firewall-cmd --permanent --zone=public --query-port=8080/tcp >/dev/null' "firewall-cmd --permanent --query-port=8080/tcp in public"
CASE=firewall-removeport-014; firewall-cmd --permanent --zone=public --add-port=5353/udp >/dev/null 2>&1; firewall-cmd --reload >/dev/null 2>&1
call firewall remove_firewall_port zone=public port=5353/udp
chk '! firewall-cmd --permanent --zone=public --query-port=5353/udp >/dev/null' "5353/udp no longer in public (permanent)"
CASE=firewall-addservice-006; firewall-cmd --permanent --zone=home --remove-service=samba >/dev/null 2>&1; firewall-cmd --reload >/dev/null 2>&1
call firewall add_firewall_service zone=home service=samba
chk 'firewall-cmd --permanent --zone=home --query-service=samba >/dev/null' "samba in home (permanent)"
CASE=firewall-removeservice-008; firewall-cmd --permanent --zone=public --add-service=http >/dev/null 2>&1; firewall-cmd --reload >/dev/null 2>&1
call firewall remove_firewall_service zone=public service=http
chk '! firewall-cmd --permanent --zone=public --query-service=http >/dev/null' "http no longer in public (permanent)"
sh $FX reset firewall

CASE=network-activate-093; prep network set_network_connection '{"connection":"vpn-office","up":true}'; nmcli con down vpn-office >/dev/null 2>&1
call network set_network_connection connection=vpn-office up=true
chk 'active vpn-office' "vpn-office active: $(nmcli -t -f NAME,DEVICE con show --active | grep vpn-office)"
CASE=network-cue-638; prep network set_network_connection '{"connection":"vpn-lab","up":false}'; echo "  before: active=$(active vpn-lab && echo yes || echo no)"
call network set_network_connection connection=vpn-lab up=false
chk '! active vpn-lab' "vpn-lab not active"
sh $FX reset network
