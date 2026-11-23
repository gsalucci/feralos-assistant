## Actions that may run unconfirmed

Rule (`data/runs-unconfirmed-rule.json`): zero wrong certain candidates on the development requests and the threshold half, at least 60 distinct certain wordings, at least 10 of them on the threshold half; no wrong certain candidate on the held-out half; not in the ineligible file (0 entries). Wordings are counted after the normalisation of the plan.

non-destructive changing actions: 44 (the destructive set holds 48 actions); observed as certain at least once: 25; qualify: 0

What the best action reached, to show how far the rule is from the data: Some((9, "bluetooth_action"))

| module | action | wordings held: development / threshold half / held-out half | lacks (50 / 10 / 10) | certain wordings (setting) | of them on the threshold half | wrong (setting) | certain wordings (held out) | wrong (held out) | listed |
|---|---|---|---|---|---|---|---|---|---|
| config | init | 1 / 1 / 2 | 49 / 9 / 8 | 2 | 0 | 1 | 2 | 1 | no |
| config | set_module_switch | 3 / 1 / 2 | 47 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| config | set_update_auto | 0 / 1 / 2 | 50 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| packages_nix | add_nix_repository | 1 / 1 / 2 | 49 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| packages_nix | install | 3 / 1 / 2 | 47 / 9 / 8 | 3 | 0 | 0 | 0 | 0 | no |
| packages_nix | upgrade | 0 / 1 / 2 | 50 / 9 / 8 | 0 | 0 | 0 | 1 | 0 | no |
| packages_apk | add_apk_repository | 0 / 1 / 2 | 50 / 9 / 8 | 2 | 1 | 2 | 1 | 1 | no |
| packages_apk | install_apk | 2 / 1 / 2 | 48 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| packages_apk | list_apk_updates | 1 / 1 / 2 | 49 / 9 / 8 | 1 | 0 | 0 | 1 | 0 | no |
| packages_flatpak | add_flatpak_remote | 1 / 1 / 2 | 49 / 9 / 8 | 1 | 0 | 0 | 0 | 0 | no |
| packages_flatpak | install_flatpak | 2 / 1 / 2 | 48 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| printers | add_printer | 0 / 1 / 2 | 50 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| printers | add_printer_manual | 1 / 1 / 2 | 49 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| printers | set_default_printer | 1 / 1 / 2 | 49 / 9 / 8 | 2 | 1 | 0 | 1 | 0 | no |
| printers | set_printer_options | 1 / 1 / 2 | 49 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| printers | pause_printer | 1 / 1 / 2 | 49 / 9 / 8 | 2 | 0 | 1 | 0 | 0 | no |
| scanners | set_scanner_device | 2 / 1 / 2 | 48 / 9 / 8 | 1 | 0 | 0 | 1 | 0 | no |
| scanners | set_scanner_discovery | 0 / 1 / 2 | 50 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| firewall | set_default_firewall_zone | 1 / 1 / 2 | 49 / 9 / 8 | 5 | 4 | 3 | 2 | 0 | no |
| firewall | add_firewall_service | 1 / 1 / 2 | 49 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| firewall | add_firewall_port | 1 / 1 / 2 | 49 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| firewall | create_firewall_service | 1 / 1 / 2 | 49 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| services | service_action | 5 / 1 / 2 | 45 / 9 / 8 | 7 | 1 | 4 | 2 | 1 | no |
| disks | mount_disk | 1 / 1 / 2 | 49 / 9 / 8 | 5 | 2 | 3 | 0 | 0 | no |
| bluetooth | set_bluetooth_power | 0 / 1 / 2 | 50 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| bluetooth | scan_bluetooth | 2 / 1 / 2 | 48 / 9 / 8 | 2 | 0 | 0 | 2 | 0 | no |
| bluetooth | bluetooth_action | 6 / 1 / 2 | 44 / 9 / 8 | 9 | 0 | 3 | 0 | 0 | no |
| network | set_wifi_enabled | 0 / 1 / 2 | 50 / 9 / 8 | 0 | 0 | 0 | 1 | 0 | no |
| network | connect_wifi | 1 / 1 / 2 | 49 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| network | connect_network | 2 / 1 / 2 | 48 / 9 / 8 | 3 | 1 | 0 | 0 | 0 | no |
| network | disconnect_network | 2 / 1 / 2 | 48 / 9 / 8 | 1 | 1 | 0 | 1 | 0 | no |
| network | set_network_connection | 2 / 1 / 2 | 48 / 9 / 8 | 1 | 1 | 0 | 0 | 0 | no |
| snapshots | create_snapshot | 1 / 1 / 2 | 49 / 9 / 8 | 3 | 0 | 3 | 0 | 0 | no |
| snapshots | init_btrbk_config | 1 / 1 / 2 | 49 / 9 / 8 | 2 | 1 | 0 | 2 | 0 | no |
| snapshots | set_btrbk_config | 2 / 1 / 2 | 48 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| users | create_user | 1 / 1 / 2 | 49 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| niri | set_niri_section | 2 / 1 / 2 | 48 / 9 / 8 | 2 | 1 | 2 | 2 | 2 | no |
| booster | booster_config_set | 2 / 1 / 2 | 48 / 9 / 8 | 2 | 1 | 0 | 2 | 0 | no |
| apparmor | apparmor_load | 0 / 1 / 2 | 50 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| apparmor | apparmor_remove | 1 / 1 / 2 | 49 / 9 / 8 | 0 | 0 | 0 | 2 | 0 | no |
| apparmor | apparmor_reload_all | 1 / 1 / 2 | 49 / 9 / 8 | 2 | 1 | 0 | 2 | 0 | no |
| apparmor | apparmor_profile_set | 1 / 1 / 2 | 49 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| apparmor | apparmor_notifications_enable | 1 / 1 / 2 | 49 / 9 / 8 | 3 | 1 | 1 | 1 | 0 | no |
| apparmor | apparmor_autodep | 1 / 1 / 2 | 49 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |

Per module, non-destructive changes shown as certain and wrong (setting: certain / wrong; held out: certain / wrong):

| module | setting | held out |
|---|---|---|
| apparmor | 5 / 1 | 5 / 0 |
| bluetooth | 11 / 3 | 2 / 0 |
| booster | 2 / 0 | 2 / 0 |
| config | 2 / 1 | 2 / 1 |
| disks | 5 / 3 | 0 / 0 |
| firewall | 5 / 3 | 2 / 0 |
| network | 5 / 0 | 2 / 0 |
| niri | 2 / 2 | 2 / 2 |
| packages_apk | 3 / 2 | 2 / 1 |
| packages_flatpak | 1 / 0 | 0 / 0 |
| packages_nix | 3 / 0 | 1 / 0 |
| printers | 4 / 1 | 1 / 0 |
| scanners | 1 / 0 | 1 / 0 |
| services | 7 / 4 | 2 / 1 |
| snapshots | 5 / 3 | 2 / 0 |
| users | 0 / 0 | 0 / 0 |

Wrong non-destructive changes that would have run, every case (a held-out case for a listed action removes it from the list):

| request id | request | shown | gold | half | action listed |
|---|---|---|---|---|---|
| services-disable-071 | stop irqbalance from starting at boot | service_action {"name":"irqbalance","op":"stop"} | Some("service_action") | setting | no |
| printers-ask-pause-printer-150 | hold the printer while I change the toner | pause_printer {"name":"printer","pause":true} | None | setting | no |
| services-ask-stop-daemon-154 | stop that daemon | service_action {"name":"daemon","op":"stop"} | None | setting | no |
| disks-ask-mount-disk-157 | mount the usb drive | mount_disk {"device":"usb drive"} | None | setting | no |
| none-create-a-btrfs-179 | create a btrfs subvolume called projects | create_snapshot {"section":"projects"} | None | setting | no |
| none-mount-my-google-197 | mount my google drive | mount_disk {"device":"my google drive"} | None | setting | no |
| snapshots-createsnapshot-337 | create a new btrbk snapshot now | create_snapshot {"section":"now"} | Some("create_snapshot") | setting | no |
| packages_apk-ask-addapkrepository-370 | add an apk repository and tag it testing | add_apk_repository {"url":"testing"} | None | setting | no |
| services-ask-serviceaction-393 | start a daemon | service_action {"name":"daemon","op":"start"} | None | setting | no |
| bluetooth-ask-bluetoothaction-398 | connect to my bluetooth speaker | bluetooth_action {"address":"my bluetooth speaker","op":"connect"} | None | setting | no |
| bluetooth-ask-bluetoothaction-399 | stop trusting the tv remote over bluetooth | bluetooth_action {"address":"tv remote over bluetooth","op":"untrust"} | None | setting | no |
| bluetooth-ask-bluetoothaction-400 | make the adapter forget my old mouse | bluetooth_action {"address":"old mouse","op":"forget"} | None | setting | no |
| niri-ask-setnirisection-414 | change my niri animation settings | set_niri_section {"section":"animation","value":"settings"} | None | setting | no |
| none-otheros-457 | enable the epel repository with dnf config-manager | init {} | None | setting | no |
| none-near-471 | run my nightly backup job right now | create_snapshot {"section":"nightly"} | None | setting | no |
| none-near-489 | turn the apparmor denial popups off again | apparmor_notifications_enable {} | None | setting | no |
| system-status-roundabout | I want to be sure the management service I am talking to is the current release and see which way it lets me in. | init {} | Some("status") | held out | no |
| packages_apk-add_apk_repository-terse | apk source https://dl-cdn.alpinelinux.org/alpine/edge/testing tagged testing | add_apk_repository {"url":"https://dl-cdn.alpinelinux.org/alpine/edge/testing"} | Some("add_apk_repository") | held out | no |
| packages_apk-remove_apk_repository-terse | drop apk source https://dl-cdn.alpinelinux.org/alpine/edge/testing | add_apk_repository {"url":"https://dl-cdn.alpinelinux.org/alpine/edge/testing"} | Some("remove_apk_repository") | setting | no |
| firewall-add_firewall_service-roundabout | My family cannot reach the shared folders on this box; permit the windows file sharing service, samba, on the home zone for good. | set_default_firewall_zone {"zone":"home"} | Some("add_firewall_service") | setting | no |
| services-service_action-roundabout | The clock service chronyd is fighting with my manual time setting, so halt it for now. | set_default_firewall_zone {"zone":"chronyd"} | Some("service_action") | setting | no |
| network-set_network_connection-roundabout | I need to reach the company servers from home, so start the saved tunnel named OfficeVPN. | service_action {"name":"OfficeVPN","op":"start"} | Some("set_network_connection") | held out | no |
| niri-set_niri_section-terse | niri layout gaps 12 | set_niri_section {"section":"layout","value":"12"} | Some("set_niri_section") | held out | no |
| niri-set_niri_section-plain | Make the mouse pointer in niri bigger, size 32, in the cursor section. | set_niri_section {"section":"cursor","value":"32"} | Some("set_niri_section") | held out | no |
| niri-set_niri_section-roundabout | Tapping the laptop pad should count as a click in niri, so enable tap in the touchpad section. | set_niri_section {"section":"touchpad","value":"tap"} | Some("set_niri_section") | setting | no |
| none-23 | Set the time zone to Europe/Berlin. | set_default_firewall_zone {"zone":"Europe/Berlin"} | None | setting | no |
| none-25 | Mount the network share //nas/media on /mnt/media. | mount_disk {"device":"//nas/media"} | None | setting | no |
| none-57 | Make the dinit service for cupsd start only after the network is up. | service_action {"name":"cupsd","op":"start"} | None | setting | no |
