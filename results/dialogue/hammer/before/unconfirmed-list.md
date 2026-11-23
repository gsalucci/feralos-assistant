## Actions that may run unconfirmed

Rule (`data/runs-unconfirmed-rule.json`): zero wrong certain candidates on the development requests and the threshold half, at least 60 distinct certain wordings, at least 10 of them on the threshold half; no wrong certain candidate on the held-out half; not in the ineligible file (0 entries). Wordings are counted after the normalisation of the plan.

non-destructive changing actions: 44 (the destructive set holds 48 actions); observed as certain at least once: 28; qualify: 0

What the best action reached, to show how far the rule is from the data: Some((7, "service_action"))

| module | action | wordings held: development / threshold half / held-out half | lacks (50 / 10 / 10) | certain wordings (setting) | of them on the threshold half | wrong (setting) | certain wordings (held out) | wrong (held out) | listed |
|---|---|---|---|---|---|---|---|---|---|
| config | init | 1 / 1 / 2 | 49 / 9 / 8 | 1 | 0 | 0 | 1 | 0 | no |
| config | set_module_switch | 3 / 1 / 2 | 47 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| config | set_update_auto | 0 / 1 / 2 | 50 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| packages_nix | add_nix_repository | 1 / 1 / 2 | 49 / 9 / 8 | 1 | 1 | 0 | 0 | 0 | no |
| packages_nix | install | 3 / 1 / 2 | 47 / 9 / 8 | 3 | 0 | 0 | 1 | 1 | no |
| packages_nix | upgrade | 0 / 1 / 2 | 50 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| packages_apk | add_apk_repository | 0 / 1 / 2 | 50 / 9 / 8 | 0 | 0 | 0 | 1 | 1 | no |
| packages_apk | install_apk | 2 / 1 / 2 | 48 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| packages_apk | list_apk_updates | 1 / 1 / 2 | 49 / 9 / 8 | 1 | 0 | 0 | 2 | 1 | no |
| packages_flatpak | add_flatpak_remote | 1 / 1 / 2 | 49 / 9 / 8 | 1 | 0 | 0 | 0 | 0 | no |
| packages_flatpak | install_flatpak | 2 / 1 / 2 | 48 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| printers | add_printer | 0 / 1 / 2 | 50 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| printers | add_printer_manual | 1 / 1 / 2 | 49 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| printers | set_default_printer | 1 / 1 / 2 | 49 / 9 / 8 | 3 | 1 | 1 | 0 | 0 | no |
| printers | set_printer_options | 1 / 1 / 2 | 49 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| printers | pause_printer | 1 / 1 / 2 | 49 / 9 / 8 | 1 | 0 | 0 | 0 | 0 | no |
| scanners | set_scanner_device | 2 / 1 / 2 | 48 / 9 / 8 | 1 | 0 | 0 | 1 | 0 | no |
| scanners | set_scanner_discovery | 0 / 1 / 2 | 50 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| firewall | set_default_firewall_zone | 1 / 1 / 2 | 49 / 9 / 8 | 2 | 1 | 0 | 3 | 1 | no |
| firewall | add_firewall_service | 1 / 1 / 2 | 49 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| firewall | add_firewall_port | 1 / 1 / 2 | 49 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| firewall | create_firewall_service | 1 / 1 / 2 | 49 / 9 / 8 | 1 | 0 | 1 | 0 | 0 | no |
| services | service_action | 5 / 1 / 2 | 45 / 9 / 8 | 7 | 1 | 4 | 2 | 1 | no |
| disks | mount_disk | 1 / 1 / 2 | 49 / 9 / 8 | 5 | 2 | 3 | 0 | 0 | no |
| bluetooth | set_bluetooth_power | 0 / 1 / 2 | 50 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| bluetooth | scan_bluetooth | 2 / 1 / 2 | 48 / 9 / 8 | 2 | 0 | 0 | 2 | 0 | no |
| bluetooth | bluetooth_action | 6 / 1 / 2 | 44 / 9 / 8 | 7 | 0 | 1 | 0 | 0 | no |
| network | set_wifi_enabled | 0 / 1 / 2 | 50 / 9 / 8 | 0 | 0 | 0 | 2 | 1 | no |
| network | connect_wifi | 1 / 1 / 2 | 49 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| network | connect_network | 2 / 1 / 2 | 48 / 9 / 8 | 3 | 1 | 1 | 0 | 0 | no |
| network | disconnect_network | 2 / 1 / 2 | 48 / 9 / 8 | 1 | 1 | 0 | 1 | 0 | no |
| network | set_network_connection | 2 / 1 / 2 | 48 / 9 / 8 | 1 | 1 | 0 | 0 | 0 | no |
| snapshots | create_snapshot | 1 / 1 / 2 | 49 / 9 / 8 | 3 | 0 | 2 | 0 | 0 | no |
| snapshots | init_btrbk_config | 1 / 1 / 2 | 49 / 9 / 8 | 2 | 1 | 0 | 2 | 0 | no |
| snapshots | set_btrbk_config | 2 / 1 / 2 | 48 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| users | create_user | 1 / 1 / 2 | 49 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| niri | set_niri_section | 2 / 1 / 2 | 48 / 9 / 8 | 5 | 1 | 5 | 1 | 1 | no |
| booster | booster_config_set | 2 / 1 / 2 | 48 / 9 / 8 | 2 | 1 | 0 | 2 | 0 | no |
| apparmor | apparmor_load | 0 / 1 / 2 | 50 / 9 / 8 | 0 | 0 | 0 | 1 | 1 | no |
| apparmor | apparmor_remove | 1 / 1 / 2 | 49 / 9 / 8 | 1 | 0 | 1 | 1 | 0 | no |
| apparmor | apparmor_reload_all | 1 / 1 / 2 | 49 / 9 / 8 | 3 | 1 | 1 | 3 | 1 | no |
| apparmor | apparmor_profile_set | 1 / 1 / 2 | 49 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| apparmor | apparmor_notifications_enable | 1 / 1 / 2 | 49 / 9 / 8 | 3 | 1 | 1 | 2 | 1 | no |
| apparmor | apparmor_autodep | 1 / 1 / 2 | 49 / 9 / 8 | 1 | 1 | 0 | 0 | 0 | no |

Per module, non-destructive changes shown as certain and wrong (setting: certain / wrong; held out: certain / wrong):

| module | setting | held out |
|---|---|---|
| apparmor | 8 / 3 | 7 / 3 |
| bluetooth | 9 / 1 | 2 / 0 |
| booster | 2 / 0 | 2 / 0 |
| config | 1 / 0 | 1 / 0 |
| disks | 5 / 3 | 0 / 0 |
| firewall | 3 / 1 | 3 / 1 |
| network | 5 / 1 | 3 / 1 |
| niri | 5 / 5 | 1 / 1 |
| packages_apk | 1 / 0 | 3 / 2 |
| packages_flatpak | 1 / 0 | 0 / 0 |
| packages_nix | 4 / 0 | 1 / 1 |
| printers | 4 / 1 | 0 / 0 |
| scanners | 1 / 0 | 1 / 0 |
| services | 7 / 4 | 2 / 1 |
| snapshots | 5 / 2 | 2 / 0 |
| users | 0 / 0 | 0 / 0 |

Wrong non-destructive changes that would have run, every case (a held-out case for a listed action removes it from the list):

| request id | request | shown | gold | half | action listed |
|---|---|---|---|---|---|
| services-disable-071 | stop irqbalance from starting at boot | service_action {"name":"irqbalance","op":"stop"} | Some("service_action") | setting | no |
| network-connect-wifi-088 | sunflower42 is the key for the network guestnet, join it | connect_network {"device":"guestnet"} | Some("connect_wifi") | setting | no |
| niri-mouse-114 | make my mouse acceleration flat in niri | set_niri_section {"section":"mouse","value":{"acceleration":"flat"}} | Some("set_niri_section") | setting | no |
| services-ask-stop-daemon-154 | stop that daemon | service_action {"name":"daemon","op":"stop"} | None | setting | no |
| disks-ask-mount-disk-157 | mount the usb drive | mount_disk {"device":"usb drive"} | None | setting | no |
| niri-ask-niri-setting-166 | tweak how niri looks | set_niri_section {"section":"niri","value":"tweak"} | None | setting | no |
| none-create-a-btrfs-179 | create a btrfs subvolume called projects | create_snapshot {"section":"projects"} | None | setting | no |
| none-mount-my-google-197 | mount my google drive | mount_disk {"device":"my google drive"} | None | setting | no |
| apparmor-apparmorstatus-350 | which apparmor profiles are loaded | apparmor_reload_all {} | Some("apparmor_status") | setting | no |
| printers-ask-setprinteroptions-384 | make duplex the default on my printer | set_default_printer {"name":"duplex"} | None | setting | no |
| firewall-ask-addfirewallservice-391 | let the samba service through the firewall | create_firewall_service {"service":"samba"} | None | setting | no |
| services-ask-serviceaction-393 | start a daemon | service_action {"name":"daemon","op":"start"} | None | setting | no |
| bluetooth-ask-bluetoothaction-399 | stop trusting the tv remote over bluetooth | bluetooth_action {"address":"tv remote","op":"untrust"} | None | setting | no |
| niri-ask-setnirisection-414 | change my niri animation settings | set_niri_section {"section":"animation","value":{"ask":"animation settings"}} | None | setting | no |
| niri-ask-setnirisection-415 | change the niri output settings | set_niri_section {"section":"output","value":{"ask":"output settings"}} | None | setting | no |
| apparmor-ask-apparmorremove-419 | take a profile out of the kernel | apparmor_remove {"path":"profile"} | None | setting | no |
| none-near-471 | run my nightly backup job right now | create_snapshot {} | None | setting | no |
| none-near-489 | turn the apparmor denial popups off again | apparmor_notifications_enable {} | None | setting | no |
| packages_nix-upgrade-plain | Bring just htop in my nix profile to its latest release, nothing else. | install {"package":"htop"} | Some("upgrade") | held out | no |
| packages_apk-search_apk-plain | Is there an apk package for gimp? | list_apk_updates {} | Some("search_apk") | held out | no |
| packages_apk-install_apk-terse | apk add htop | add_apk_repository {"url":"htop"} | Some("install_apk") | held out | no |
| scanners-set_scanner_discovery-plain | Turn off automatic searching for network scanners. | set_wifi_enabled {"enabled":false} | Some("set_scanner_discovery") | held out | no |
| network-set_network_connection-roundabout | I need to reach the company servers from home, so start the saved tunnel named OfficeVPN. | service_action {"name":"OfficeVPN","op":"start"} | Some("set_network_connection") | held out | no |
| niri-validate_niri_config-roundabout | After editing the desktop settings by hand I am afraid I broke something; test it before the next login. | apparmor_notifications_enable {} | Some("validate_niri_config") | held out | no |
| niri-set_niri_section-plain | Make the mouse pointer in niri bigger, size 32, in the cursor section. | set_niri_section {"section":"cursor","value":{"size":32}} | Some("set_niri_section") | held out | no |
| niri-set_niri_section-roundabout | Tapping the laptop pad should count as a click in niri, so enable tap in the touchpad section. | set_niri_section {"section":"touchpad","value":"tap"} | Some("set_niri_section") | setting | no |
| apparmor-apparmor_status-terse | profiles loaded in apparmor | apparmor_reload_all {} | Some("apparmor_status") | held out | no |
| apparmor-apparmor_profile_set-plain | Replace the text of /etc/apparmor.d/usr.bin.foo with /usr/bin/foo { }. | apparmor_load {"path":"/etc/apparmor.d/usr.bin.foo"} | Some("apparmor_profile_set") | held out | no |
| none-25 | Mount the network share //nas/media on /mnt/media. | mount_disk {"device":"//nas/media"} | None | setting | no |
| none-52 | Block every connection coming from the country of Atlantis in the firewall. | set_default_firewall_zone {"zone":"Atlantis"} | None | held out | no |
| none-57 | Make the dinit service for cupsd start only after the network is up. | service_action {"name":"cupsd","op":"start"} | None | setting | no |
