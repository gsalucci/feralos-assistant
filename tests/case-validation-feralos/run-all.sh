#!/bin/sh
# Inside the guest: records of the 34 changed cases and of the modules firewall, disks, users, network.
# Files in /root/validate: plan.jsonl fixture.sh ctl.sh device-map.json; evalrun in /usr/local/bin.
V=/root/validate; cd $V; : > progress.log
rm -f /run/fixture.base; sh $V/fixture.sh base
for m in users disks snapshots firewall network services logs apparmor packages_flatpak packages_nix; do
  echo "$(date +%T) $m" >> progress.log
  to=300; case $m in packages_*) to=90 ;; esac
  evalrun validate run --plan $V/plan.jsonl --ctl $V/ctl.sh --prepare $V/fixture.sh --device-map $V/device-map.json --only $m --timeout $to \
    --hardware 'network:connect_wifi,network:connect_network,network:disconnect_network,network:set_wifi_enabled' --out $V/records.jsonl >/dev/null 2>&1
done
sh $V/fixture.sh reset network; echo "$(date +%T) done" >> progress.log
