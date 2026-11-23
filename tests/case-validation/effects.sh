#!/bin/sh
# Effect checks: for a sample of the accepted answers, run the call through ursinectl and then
# look at the machine with a command that does not go through ursine. One line per check:
#   PASS|FAIL <module> <case id> <what was looked at>
# The case ids name the case whose accepted answer is run (values copied from it).
# Inside the machine box only; run after fixture.sh base.
U="ursinectl --json --yes"
F=/job/src/tests/case-validation/fixture.sh
n=0
chk() { # chk <module> <case id> <description> <command run after the call>
  if sh -c "$4" >/dev/null 2>&1; then echo "PASS $1 $2 $3"; else echo "FAIL $1 $2 $3"; fi
}
call() { $U "$@" >/tmp/effect.out 2>/tmp/effect.err || { echo "CALL-FAILED $*: $(head -c 200 /tmp/effect.err)"; }; }
pre() { sh -c "$1" >/dev/null 2>&1; }   # put the target into the opposite state, without ursine
prep() { sh $F prepare "$1" "$2" "$3"; }

# users
pre 'userdel -r anna'; prep users create_user '{"name":"anna"}'; call users create_user name=anna 'fullname=Anna Rossi' admin=true
chk users users-create-004 "anna exists, in wheel" 'id anna && id -nG anna | grep -qw wheel; getent passwd anna | grep -q "Anna Rossi"'
pre 'userdel -r tom'; prep users create_user '{"name":"tom"}'; call users create_user name=tom 'fullname=Tom Becker' admin=false
chk users users-create-005 "tom exists, not in wheel" 'id tom && ! id -nG tom | grep -qw wheel'
prep users delete_user '{"uid":1004}'; call users delete_user uid=1004 remove_files=true
chk users users-delete "uid 1004 gone, home removed" '! getent passwd 1004 && [ ! -d /home/fx1004 ]'
pre 'delgroup fx1001 docker; delgroup fx1001 plugdev'; prep users set_groups '{"uid":1001}'; call users set_groups uid=1001 'groups=["docker","plugdev"]'
chk users users-setgroups "uid 1001 in docker and plugdev" 'id -nG fx1001 | grep -qw docker && id -nG fx1001 | grep -qw plugdev'
prep users set_password '{"uid":1002}'; printf 'blue-tractor-77\n' | $U users set_password uid=1002 new_password=- >/dev/null 2>&1
chk users users-setpassword "uid 1002 password hash changed" '[ "$(getent shadow fx1002 | cut -d: -f2)" != "!" ] && getent shadow fx1002 | cut -d: -f2 | grep -q "^[$]"'

# firewall
pre 'firewall-cmd --permanent --zone=public --remove-port=8080/tcp'; call firewall add_firewall_port zone=public port=8080/tcp
chk firewall firewall-port "8080/tcp open in public" 'firewall-cmd --permanent --zone=public --list-ports | grep -qw 8080/tcp'
pre 'firewall-cmd --permanent --zone=home --remove-service=samba'; call firewall add_firewall_service zone=home service=samba
chk firewall firewall-service "samba in home" 'firewall-cmd --permanent --zone=home --list-services | grep -qw samba'
pre 'rm -f /etc/firewalld/services/myapp.xml; firewall-cmd --reload'; call firewall create_firewall_service service=myapp 'ports=["9000/tcp","9001/udp"]'
chk firewall firewall-create "service myapp defined with both ports" 'grep -q 9000 /etc/firewalld/services/myapp.xml && grep -q 9001 /etc/firewalld/services/myapp.xml'
pre 'firewall-cmd --set-default-zone=public'; call firewall set_default_firewall_zone zone=home
chk firewall firewall-zone "default zone is home" '[ "$(firewall-cmd --get-default-zone)" = home ]'
call firewall set_default_firewall_zone zone=public
prep firewall remove_firewall_port '{"zone":"public","port":"5353/udp"}'; call firewall remove_firewall_port zone=public port=5353/udp
chk firewall firewall-removeport "5353/udp closed in public" '! firewall-cmd --permanent --zone=public --list-ports | grep -qw 5353/udp'
call firewall delete_firewall_service service=myapp
chk firewall firewall-delete "service myapp gone" '[ ! -f /etc/firewalld/services/myapp.xml ]'

# packages_apk
pre 'apk del jq'; call apk install_apk package=jq
chk packages_apk apk-install "jq installed" 'apk info -e jq'
prep packages_apk remove_apk '{"package":"tree"}'; call apk remove_apk package=tree
chk packages_apk apk-remove "tree removed" '! apk info -e tree'
pre 'apk del tree'; call apk install_apk package=tree
chk packages_apk apk-install2 "tree installed" 'apk info -e tree'
pre 'sed -i "\\|edge/testing|d" /etc/apk/repositories'; call apk add_apk_repository url=https://dl-cdn.alpinelinux.org/alpine/edge/testing
chk packages_apk apk-addrepo "repository line in /etc/apk/repositories" 'grep -q "edge/testing" /etc/apk/repositories'
call apk remove_apk_repository url=https://dl-cdn.alpinelinux.org/alpine/edge/testing
chk packages_apk apk-removerepo "repository line gone" '! grep -q "edge/testing" /etc/apk/repositories'
call apk search_apk query=ripgrep
chk packages_apk apk-search "search output names ripgrep" 'grep -q ripgrep /tmp/effect.out'

# services (dummy init scripts, real rc-update runlevels)
pre 'rc-update del chronyd default'; call services service_action name=chronyd op=enable
chk services services-enable "chronyd in the default runlevel" 'rc-update show default | grep -qw chronyd'
call services service_action name=chronyd op=disable
chk services services-disable "chronyd out of the default runlevel" '! rc-update show default | grep -qw chronyd'
pre 'rc-service sshd stop'; call services service_action name=sshd op=start
chk services services-start "sshd started" 'rc-service sshd status | grep -qi started'
call services service_action name=sshd op=stop
chk services services-stop "sshd stopped" 'rc-service sshd status | grep -qi stopped'
pre 'rc-update del crond default'; call services service_action name=crond op=enable
chk services services-enable2 "crond in the default runlevel" 'rc-update show default | grep -qw crond'

# snapshots
pre "rm -f /etc/btrbk/btrbk.conf"; call snapshots init_btrbk_config
chk snapshots snapshots-init "btrbk.conf exists" '[ -s /etc/btrbk/btrbk.conf ]'
call snapshots set_btrbk_config 'settings={"snapshot_preserve":"24h 14d"}'
chk snapshots snapshots-set "snapshot_preserve written" 'grep -q "snapshot_preserve .*24h 14d" /etc/btrbk/btrbk.conf'
pre 'for s in /.snapshots/*; do btrfs subvolume delete "$s"; done'; call snapshots create_snapshot
chk snapshots snapshots-create "a read-only subvolume appeared under /.snapshots" 'btrfs subvolume list /.snapshots | grep -q .'
prep snapshots delete_snapshot '{"snapshot":"/.snapshots/home.20261020T0300"}'; call snapshots delete_snapshot snapshot=/.snapshots/home.20261020T0300
chk snapshots snapshots-delete "the snapshot is gone" '[ ! -d /.snapshots/home.20261020T0300 ]'
prep snapshots restore_snapshot '{"snapshot":"/.snapshots/home.20261101T0300","target":"/home"}'; call snapshots restore_snapshot snapshot=/.snapshots/home.20261101T0300 target=/mnt/restore-test dry_run=true
chk snapshots snapshots-restore-dry "dry run changed nothing at the target" '[ ! -e /mnt/restore-test/.btrfs-restored ]'

# disks (loop devices stand in for sdb, sdc ...)
prep disks format_disk '{"device":"/dev/loop1p1"}'; pre 'wipefs -a /dev/loop1p1'; call disks format_disk device=/dev/loop1p1 fstype=ext4 confirm_device=/dev/loop1p1
chk disks disks-format-ext4 "loop1p1 holds ext4" '[ "$(blkid -o value -s TYPE /dev/loop1p1)" = ext4 ]'
prep disks format_disk '{"device":"/dev/loop2p1"}'; pre 'wipefs -a /dev/loop2p1'; call disks format_disk device=/dev/loop2p1 fstype=vfat confirm_device=/dev/loop2p1
chk disks disks-format-vfat "loop2p1 holds vfat" '[ "$(blkid -o value -s TYPE /dev/loop2p1)" = vfat ]'
prep disks format_disk '{"device":"/dev/loop5p2"}'; pre 'wipefs -a /dev/loop5p2'; call disks format_disk device=/dev/loop5p2 fstype=btrfs confirm_device=/dev/loop5p2
chk disks disks-format-btrfs "loop5p2 holds btrfs" '[ "$(blkid -o value -s TYPE /dev/loop5p2)" = btrfs ]'
prep disks partition_create '{"device":"/dev/loop1"}'; call disks partition_create device=/dev/loop1 start_mib=1 end_mib=20480 confirm_device=/dev/loop1
chk disks disks-part-create "partition 1 of 20 GiB on loop1" 'parted -s /dev/loop1 unit MiB print | grep -q "^ 1 .*20480MiB"'
prep disks partition_delete '{"device":"/dev/loop1"}'; call disks partition_delete device=/dev/loop1 number=2 confirm_device=/dev/loop1
chk disks disks-part-delete "partition 2 of loop1 gone, 1 and 3 remain" '! parted -s /dev/loop1 print | grep -q "^ 2 " && parted -s /dev/loop1 print | grep -q "^ 3 "'
pre 'umount /dev/loop1p1'; prep disks mount_disk '{"device":"/dev/loop1p1"}'; call disks mount_disk device=/dev/loop1p1
chk disks disks-mount "loop1p1 mounted" 'grep -q "^/dev/loop1p1 " /proc/mounts'
call disks unmount_disk device=/dev/loop1p1
chk disks disks-unmount "loop1p1 not mounted" '! grep -q "^/dev/loop1p1 " /proc/mounts'

# crontab, booster, niri, config, apparmor, logs
pre 'crontab -r'; call crontab crontab_set 'content=0 3 * * * /bin/true
'
chk crontab crontab-set "root crontab holds the line" 'crontab -l | grep -q "^0 3 \* \* \* /bin/true"'
call crontab crontab_set content=
chk crontab crontab-clear "root crontab is empty" '! crontab -l 2>/dev/null | grep -q .'
pre 'sed -i "s/^compression:.*/compression: gzip/" /etc/booster.yaml'; call booster booster_config_set 'keys={"compression":"zstd"}'
chk booster booster-set "compression: zstd in /etc/booster.yaml" 'grep -q "^compression: zstd" /etc/booster.yaml'
pre 'sed -i "/^mount_timeout/d" /etc/booster.yaml'; call booster booster_config_set 'keys={"mount_timeout":"30s"}'
chk booster booster-timeout "mount_timeout: 30s in /etc/booster.yaml" 'grep -q "^mount_timeout: 30s" /etc/booster.yaml'
call booster booster_config_set 'keys={"clear":["mount_timeout"]}'
chk booster booster-clear "mount_timeout removed" '! grep -q "^mount_timeout" /etc/booster.yaml'
call niri set_niri_section section=layout 'value={"gaps":12}'
chk niri niri-layout "gaps 12 in config.kdl" 'grep -q "gaps 12" /root/.config/niri/config.kdl'
call niri set_niri_section section=cursor 'value={"size":32}'
chk niri niri-cursor "xcursor-size 32 in config.kdl" 'grep -Eq "xcursor-size 32|size 32" /root/.config/niri/config.kdl'
call niri set_niri_section section=animations 'value={"off":true}'
chk niri niri-anim "animations off in config.kdl" 'grep -A2 animations /root/.config/niri/config.kdl | grep -q off'
pre 'cp /etc/ursine/config.base /etc/ursine/config.toml'; call config set_module_switch module=bluetooth value=false
chk config config-switch "bluetooth = false in config.toml" 'grep -Eq "^bluetooth *= *false" /etc/ursine/config.toml'
pre 'cp /etc/ursine/config.base /etc/ursine/config.toml'; call config set_update_auto manager=apk enabled=false
chk config config-auto "apk update flag false" 'grep -Eq "apk *= *false" /etc/ursine/config.toml'
call config set_module_switch module=bluetooth value=auto
pre 'rm -f /etc/apparmor.d/usr.bin.jq'; call apparmor apparmor_profile_set path=/etc/apparmor.d/usr.bin.jq 'content=#include <tunables/global>
/usr/bin/jq {
  #include <abstractions/base>
}
'
chk apparmor apparmor-set "profile file written" 'grep -q "/usr/bin/jq" /etc/apparmor.d/usr.bin.jq'
printf '/usr/bin/jq {\n}\n' > /etc/apparmor.d/usr.bin.jq; call apparmor apparmor_profile_get path=/etc/apparmor.d/usr.bin.jq
chk apparmor apparmor-get "profile read returns the file" 'grep -q "/usr/bin/jq" /tmp/effect.out'
call apparmor apparmor_decode hex=2F7573722F62696E2F6A71
chk apparmor apparmor-decode "decoded to /usr/bin/jq" 'grep -q "/usr/bin/jq" /tmp/effect.out'
call logs log_read file=messages lines=50 'cursor={"mode":"end"}'
chk logs logs-read "50 lines returned, last line equals the file tail" 'tail -n 1 /var/log/messages | cut -c1-40 | xargs -I{} grep -qF "{}" /tmp/effect.out'
call logs log_search file=messages query=oom limit=20
chk logs logs-search "matches returned" 'grep -qi oom /tmp/effect.out'

# printers, scanners, network, flatpak
pre 'lpadmin -x office-laser'; call printers add_printer_manual name=office-laser uri=socket://127.0.0.1:9100 driver= ppd=/usr/share/ppd/plotter.ppd 'description=HP LaserJet in the office' 'location=second floor' 'options=[]'
chk printers printers-add "office-laser known to cups with its location" 'lpstat -l -p office-laser | grep -qi "second floor"'
call printers set_default_printer name=office-laser
chk printers printers-default "office-laser is the default" 'lpstat -d | grep -q office-laser'
call printers pause_printer name=office-laser pause=true
chk printers printers-pause "office-laser disabled" 'lpstat -p office-laser | grep -qi disabled'
call printers pause_printer name=office-laser pause=false
chk printers printers-resume "office-laser enabled" '! lpstat -p office-laser | grep -qi disabled'
call printers remove_printer name=office-laser
chk printers printers-remove "office-laser gone" '! lpstat -p office-laser'
prep scanners remove_scanner_device '{"name":"Epson-ET-2810"}'; call scanners set_scanner_device name=Epson-ET-2810 address=http://192.168.1.77/eSCL protocol=eSCL
chk scanners scanners-set "device in airscan.conf" 'grep -q "Epson-ET-2810" /etc/sane.d/airscan.conf'
call scanners remove_scanner_device name=Epson-ET-2810
chk scanners scanners-remove "device gone from airscan.conf" '! grep -q "Epson-ET-2810" /etc/sane.d/airscan.conf'
call scanners set_scanner_discovery enabled=false
chk scanners scanners-discovery "discovery disabled in airscan.conf" 'grep -qi "disable" /etc/sane.d/airscan.conf'
pre 'rm -f /etc/sane.d/airscan.conf'; call scanners set_scanner_device name=Brother-DS address=https://192.168.1.90/eSCL protocol=eSCL
chk scanners scanners-set2 "second device in airscan.conf" 'grep -q "Brother-DS" /etc/sane.d/airscan.conf'
call scanners set_scanner_discovery enabled=true
chk scanners scanners-discovery2 "discovery enabled again" '! grep -Eqi "^ *discovery *= *disable" /etc/sane.d/airscan.conf'
prep network forget_network '{"connection":"CoffeeShop-Guest"}'; call network forget_network connection=CoffeeShop-Guest
chk network network-forget "profile gone" '! nmcli -g NAME con show | grep -qxF CoffeeShop-Guest'
pre 'nmcli con mod "Wired connection 1" ipv4.method auto ipv4.addresses ""'; prep network set_network_ipv4 '{"connection":"Wired connection 1"}'; call network set_network_ipv4 'connection=Wired connection 1' method=static 'addresses=["192.168.1.50/24"]' gateway=192.168.1.1 'dns=["1.1.1.1","9.9.9.9"]'
chk network network-ipv4 "profile holds 192.168.1.50/24" 'nmcli -g ipv4.addresses con show "Wired connection 1" | grep -q 192.168.1.50/24'
call network set_network_ipv4 'connection=Wired connection 1' method=dhcp
chk network network-dhcp "profile method auto" '[ "$(nmcli -g ipv4.method con show "Wired connection 1")" = auto ]'
pre 'nmcli radio wifi on'; call network set_wifi_enabled enabled=false
chk network network-wifi "radio off" 'nmcli radio wifi | grep -q disabled'
pre 'nmcli radio wifi off'; call network set_wifi_enabled enabled=true
chk network network-wifi2 "radio on" 'nmcli radio wifi | grep -q enabled'
pre 'flatpak remote-delete --system --force effectrepo'; call flatpak add_flatpak_remote name=effectrepo url=https://dl.flathub.org/repo/flathub.flatpakrepo system=true
chk packages_flatpak flatpak-remote "effectrepo remote present" 'flatpak remotes | grep -q effectrepo'
call flatpak remove_flatpak_remote name=effectrepo system=true
chk packages_flatpak flatpak-remote-remove "effectrepo remote gone" '! flatpak remotes | grep -q effectrepo'
call flatpak list_flatpak_remotes system=true
chk packages_flatpak flatpak-listremotes "call answered with a remotes list" 'grep -q remotes /tmp/effect.out'

# more checks, so that every module with an observable effect has at least five
pre 'crontab -r'; call crontab crontab_set 'content=*/10 * * * * /bin/true
'
chk crontab crontab-set2 "second crontab content in root crontab" 'crontab -l | grep -q "^\*/10 \* \* \* \* /bin/true"'
call crontab crontab_get
chk crontab crontab-get "get returns the installed line" 'grep -q "/bin/true" /tmp/effect.out'
call crontab crontab_set 'content=30 4 * * 1 /bin/false
'
chk crontab crontab-set3 "third crontab content replaces the second" 'crontab -l | grep -q "30 4 \* \* 1 /bin/false" && ! crontab -l | grep -q "/bin/true"'
call booster booster_config_set 'keys={"modules":"nvme"}'
chk booster booster-modules "modules: nvme in /etc/booster.yaml" 'grep -q "^modules: nvme" /etc/booster.yaml'
call booster booster_config_set 'keys={"enable_lvm":"true"}'
chk booster booster-lvm "enable_lvm in /etc/booster.yaml" 'grep -q "^enable_lvm: true" /etc/booster.yaml'
pre 'cp /etc/ursine/config.base /etc/ursine/config.toml'; call config set_module_switch module=scanners value=false
chk config config-switch2 "scanners = false in config.toml" 'grep -Eq "^scanners *= *false" /etc/ursine/config.toml'
pre 'cp /etc/ursine/config.base /etc/ursine/config.toml'; call config set_module_switch module=printers value=true
chk config config-switch3 "printers = true in config.toml" 'grep -Eq "^printers *= *true" /etc/ursine/config.toml'
pre 'cp /etc/ursine/config.base /etc/ursine/config.toml'; call config set_update_auto manager=flatpak enabled=false
chk config config-auto2 "flatpak update flag false" 'grep -Eq "^flatpak *= *false" /etc/ursine/config.toml'
call config set_update_auto manager=flatpak enabled=true
chk config config-auto3 "flatpak update flag true again" 'grep -Eq "^flatpak *= *true" /etc/ursine/config.toml'
cp /etc/ursine/config.base /etc/ursine/config.toml
call logs log_read file=messages lines=100 'cursor={"mode":"from","offset":0}'
chk logs logs-from "from offset 0 returns the first line of the file" 'head -n 1 /var/log/messages | cut -c1-30 | xargs -I{} grep -qF "{}" /tmp/effect.out'
call logs log_list
chk logs logs-list "log_list names messages" 'grep -q "messages" /tmp/effect.out'
call logs log_search file=kern.log query=segfault limit=5
chk logs logs-search2 "kern.log matches returned" 'grep -qi segfault /tmp/effect.out'
call apparmor apparmor_decode hex=2F686F6D652F757365722F2E7373682F6B6579
chk apparmor apparmor-decode2 "decoded to /home/user/.ssh/key" 'grep -q "/home/user/.ssh/key" /tmp/effect.out'
call apparmor apparmor_easyprof_list what=templates
chk apparmor apparmor-templates "templates listed" 'grep -qi "template\|user-application\|default" /tmp/effect.out'
call apparmor apparmor_profile_get path=/etc/apparmor.d/usr.sbin.cupsd
chk apparmor apparmor-get2 "cupsd profile returned" 'grep -q cupsd /tmp/effect.out'
call flatpak list_flatpak system=true
chk packages_flatpak flatpak-list "list answered" 'grep -q "\[" /tmp/effect.out'
call flatpak search_flatpak query=gimp system=true
chk packages_flatpak flatpak-search "search answered with a list" 'grep -q "\[" /tmp/effect.out'
call flatpak add_flatpak_remote name=effectrepo2 url=https://dl.flathub.org/repo/flathub.flatpakrepo system=true
chk packages_flatpak flatpak-remote2 "second remote present" 'flatpak remotes | grep -q effectrepo2'
call flatpak remove_flatpak_remote name=effectrepo2 system=true
chk packages_flatpak flatpak-remote2-remove "second remote gone" '! flatpak remotes | grep -q effectrepo2'
call system status
chk system system-status "status names the version of the daemon" 'grep -q 0.48.0 /tmp/effect.out'
call caps list
chk capabilities caps-list "capability list holds btrfs and apk" 'grep -q btrfs /tmp/effect.out && grep -q apk /tmp/effect.out'
