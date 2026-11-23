#!/bin/sh
# Evidence for the findings about the daemon (not about the cases). Inside the machine box, after
# fixture.sh base. Every block prints the command and what it printed.
U="ursinectl --json --yes"
F=/job/src/tests/case-validation/fixture.sh
show() { echo; echo "\$ $*"; out=$("$@" 2>&1); rc=$?; printf '%s\n' "$out" | head -c 700; echo "[exit $rc]"; }

echo "== 1. format_disk ext4: the daemon passes -f to mkfs.ext4"
sh $F prepare disks format_disk '{"device":"/dev/loop3p1"}'
target=$(readlink /sbin/mkfs.ext4)   # the tool is a link to mke2fs
printf '#!/bin/sh\necho "argv: $*" >> /tmp/mkfs-argv.log\nexec /sbin/mke2fs "$@"\n' > /tmp/mkfs-shim; chmod +x /tmp/mkfs-shim
: > /tmp/mkfs-argv.log
rm /sbin/mkfs.ext4; cp /tmp/mkfs-shim /sbin/mkfs.ext4
show $U disks format_disk device=/dev/loop3p1 fstype=ext4 confirm_device=/dev/loop3p1
cat /tmp/mkfs-argv.log
rm /sbin/mkfs.ext4; ln -s "$target" /sbin/mkfs.ext4
show /sbin/mkfs.ext4 -f /dev/loop3p1
show /sbin/mkfs.ext4 -q -F /dev/loop3p1
show $U disks format_disk device=/dev/loop3p1 fstype=vfat confirm_device=/dev/loop3p1
show $U disks format_disk device=/dev/loop3p1 fstype=xfs confirm_device=/dev/loop3p1

echo; echo "== 2. niri through ursinectl, with and without --as-user"
show $U niri get_niri_config
show $U niri set_niri_section section=layout 'value={"gaps":12}'
show $U niri validate_niri_config
show $U --as-user fxuser niri set_niri_section section=layout 'value={"gaps":12}'
show $U --as-user fxuser niri validate_niri_config
show $U --as-user root niri set_niri_section section=layout 'value={"gaps":12}'

echo; echo "== 3. set_default_firewall_zone against firewalld $(firewall-cmd --version)"
mv /usr/bin/firewall-cmd /usr/bin/firewall-cmd.real
printf '#!/bin/sh\necho "firewall-cmd $*" >> /tmp/fwcmd.log\nexec /usr/bin/firewall-cmd.real "$@"\n' > /usr/bin/firewall-cmd; chmod +x /usr/bin/firewall-cmd
: > /tmp/fwcmd.log
show $U firewall set_default_firewall_zone zone=work
cat /tmp/fwcmd.log
show /usr/bin/firewall-cmd.real --set-default-zone=work --permanent
show /usr/bin/firewall-cmd.real --set-default-zone=work
show /usr/bin/firewall-cmd.real --get-default-zone
/usr/bin/firewall-cmd.real --set-default-zone=public >/dev/null 2>&1
rm -f /usr/bin/firewall-cmd; mv /usr/bin/firewall-cmd.real /usr/bin/firewall-cmd

echo; echo "== 4. services: disable of a service that is not enabled"
rc-update del bluetooth default >/dev/null 2>&1
show $U services service_action name=bluetooth op=disable
echo; echo "== 5. firewall: minecraft is a built-in service"
show sh -c 'firewall-cmd --permanent --get-services | tr " " "\n" | grep -x minecraft'
show $U firewall create_firewall_service service=minecraft 'ports=["25565/tcp"]'
show $U firewall delete_firewall_service service=minecraft

echo; echo "== 6. user Flatpak remotes cannot be changed through ursinectl"
show $U packages_flatpak add_flatpak_remote name=testrepo url=https://dl.flathub.org/repo/flathub.flatpakrepo system=false
show $U --as-user fxuser packages_flatpak add_flatpak_remote name=testrepo url=https://dl.flathub.org/repo/flathub.flatpakrepo system=false
show $U --as-user fxuser packages_flatpak install_flatpak app_id=org.gnome.Calculator system=false
echo; echo "== 7. printers: a driver and a PPD together are refused, one of them is accepted"
lpadmin -x plotter 2>/dev/null
show $U printers add_printer_manual name=plotter uri=socket://10.0.0.9:9100 driver=drv-plotter ppd=/usr/share/ppd/plotter.ppd description=Plotter location=basement 'options=["media=A3"]'
show $U printers add_printer_manual name=plotter uri=socket://10.0.0.9:9100 driver= ppd=/usr/share/ppd/plotter.ppd description=Plotter location=basement 'options=["media=A3"]'
lpadmin -x plotter 2>/dev/null
