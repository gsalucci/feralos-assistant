## Actions that may run unconfirmed

Rule (`data/runs-unconfirmed-rule.json`): zero wrong certain candidates on the development requests and the threshold half, at least 60 distinct certain wordings, at least 10 of them on the threshold half; no wrong certain candidate on the held-out half; not in the ineligible file (0 entries). Wordings are counted after the normalisation of the plan.

non-destructive actions, reads and changes (reads: 53, changes: 43): 96 (the destructive set holds 51 actions); observed as certain at least once: 66; qualify: 0

What the best action reached, to show how far the rule is from the data: Some((5, "list_services"))

| module | action | wordings held: development / threshold half / held-out half | lacks (50 / 10 / 10) | certain wordings (setting) | of them on the threshold half | wrong (setting) | certain wordings (held out) | wrong (held out) | listed |
|---|---|---|---|---|---|---|---|---|---|
| system | status | 1 / 1 / 2 | 49 / 9 / 8 | 1 | 0 | 0 | 0 | 0 | no |
| system | job_output | 2 / 1 / 2 | 48 / 9 / 8 | 2 | 0 | 0 | 0 | 0 | no |
| system | set_hostname | 0 / 0 / 1 | 50 / 10 / 9 | 0 | 0 | 0 | 0 | 0 | no |
| system | set_timezone | 0 / 1 / 0 | 50 / 9 / 10 | 1 | 1 | 0 | 0 | 0 | no |
| config | init | 1 / 1 / 2 | 49 / 9 / 8 | 2 | 1 | 0 | 1 | 0 | no |
| config | get_config | 1 / 1 / 2 | 49 / 9 / 8 | 2 | 1 | 0 | 1 | 0 | no |
| config | set_module_switch | 3 / 1 / 2 | 47 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| config | set_update_auto | 0 / 1 / 2 | 50 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| capabilities | list | 1 / 1 / 2 | 49 / 9 / 8 | 1 | 0 | 0 | 1 | 0 | no |
| capabilities | refresh | 1 / 1 / 2 | 49 / 9 / 8 | 2 | 1 | 0 | 0 | 0 | no |
| packages_nix | list_installed_nix | 2 / 1 / 2 | 48 / 9 / 8 | 3 | 1 | 0 | 0 | 0 | no |
| packages_nix | search_nix | 2 / 1 / 2 | 48 / 9 / 8 | 3 | 1 | 1 | 2 | 0 | no |
| packages_nix | list_nix_repositories | 1 / 1 / 2 | 49 / 9 / 8 | 1 | 0 | 0 | 0 | 0 | no |
| packages_nix | add_nix_repository | 1 / 1 / 2 | 49 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| packages_nix | install_nix | 3 / 1 / 2 | 47 / 9 / 8 | 2 | 0 | 0 | 0 | 0 | no |
| packages_nix | upgrade_nix | 0 / 1 / 2 | 50 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| packages_nix | list_nix_updates | 1 / 1 / 2 | 49 / 9 / 8 | 3 | 2 | 1 | 1 | 0 | no |
| packages_nix | generations_nix | 1 / 1 / 2 | 49 / 9 / 8 | 1 | 1 | 0 | 2 | 0 | no |
| packages_nix | diff_closures_nix | 1 / 1 / 2 | 49 / 9 / 8 | 1 | 0 | 0 | 2 | 0 | no |
| packages_apk | list_apk | 1 / 1 / 2 | 49 / 9 / 8 | 1 | 0 | 0 | 2 | 0 | no |
| packages_apk | search_apk | 2 / 1 / 2 | 48 / 9 / 8 | 2 | 1 | 0 | 0 | 0 | no |
| packages_apk | list_apk_repositories | 1 / 1 / 2 | 49 / 9 / 8 | 1 | 0 | 0 | 1 | 0 | no |
| packages_apk | add_apk_repository | 0 / 1 / 2 | 50 / 9 / 8 | 0 | 0 | 0 | 1 | 1 | no |
| packages_apk | install_apk | 2 / 1 / 2 | 48 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| packages_apk | preview_apk_install | 0 / 1 / 2 | 50 / 9 / 8 | 0 | 0 | 0 | 1 | 0 | no |
| packages_apk | list_apk_updates | 1 / 1 / 2 | 49 / 9 / 8 | 0 | 0 | 0 | 1 | 0 | no |
| packages_flatpak | list_flatpak | 0 / 1 / 2 | 50 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| packages_flatpak | list_flatpak_remotes | 2 / 1 / 2 | 48 / 9 / 8 | 1 | 0 | 0 | 0 | 0 | no |
| packages_flatpak | list_flatpak_updates | 1 / 1 / 2 | 49 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| packages_flatpak | add_flatpak_remote | 1 / 1 / 2 | 49 / 9 / 8 | 1 | 0 | 0 | 0 | 0 | no |
| packages_flatpak | search_flatpak | 1 / 1 / 2 | 49 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| packages_flatpak | install_flatpak | 2 / 1 / 2 | 48 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| packages_flatpak | get_flatpak_info | 1 / 1 / 2 | 49 / 9 / 8 | 1 | 1 | 1 | 0 | 0 | no |
| printers | list_printers | 1 / 1 / 2 | 49 / 9 / 8 | 2 | 1 | 0 | 2 | 0 | no |
| printers | printer_jobs | 1 / 1 / 2 | 49 / 9 / 8 | 2 | 1 | 0 | 1 | 0 | no |
| printers | add_printer | 0 / 1 / 2 | 50 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| printers | add_printer_manual | 1 / 1 / 2 | 49 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| printers | set_default_printer | 1 / 1 / 2 | 49 / 9 / 8 | 2 | 1 | 0 | 0 | 0 | no |
| printers | set_printer_options | 1 / 1 / 2 | 49 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| printers | pause_printer | 1 / 1 / 2 | 49 / 9 / 8 | 1 | 0 | 0 | 0 | 0 | no |
| scanners | list_scanners | 0 / 0 / 0 | 50 / 10 / 10 | 0 | 0 | 0 | 1 | 1 | no |
| scanners | get_scanner_config | 2 / 1 / 2 | 48 / 9 / 8 | 1 | 0 | 0 | 0 | 0 | no |
| scanners | set_scanner_device | 2 / 1 / 2 | 48 / 9 / 8 | 1 | 0 | 0 | 0 | 0 | no |
| scanners | set_scanner_discovery | 0 / 1 / 2 | 50 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| firewall | get_firewall | 1 / 1 / 2 | 49 / 9 / 8 | 2 | 1 | 0 | 2 | 1 | no |
| firewall | set_default_firewall_zone | 1 / 1 / 2 | 49 / 9 / 8 | 3 | 2 | 1 | 2 | 0 | no |
| firewall | add_firewall_service | 1 / 1 / 2 | 49 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| firewall | add_firewall_port | 1 / 1 / 2 | 49 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| firewall | create_firewall_service | 1 / 1 / 2 | 49 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| services | list_services | 2 / 1 / 2 | 48 / 9 / 8 | 5 | 1 | 3 | 3 | 1 | no |
| services | service_action | 5 / 1 / 2 | 45 / 9 / 8 | 1 | 0 | 0 | 0 | 0 | no |
| disks | list_disks | 2 / 1 / 2 | 48 / 9 / 8 | 3 | 1 | 0 | 1 | 0 | no |
| disks | mount_disk | 1 / 1 / 2 | 49 / 9 / 8 | 2 | 1 | 0 | 0 | 0 | no |
| bluetooth | get_bluetooth | 1 / 1 / 2 | 49 / 9 / 8 | 2 | 1 | 0 | 1 | 0 | no |
| bluetooth | set_bluetooth_power | 0 / 1 / 2 | 50 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| bluetooth | scan_bluetooth | 2 / 1 / 2 | 48 / 9 / 8 | 1 | 0 | 0 | 1 | 0 | no |
| bluetooth | bluetooth_action | 6 / 1 / 2 | 44 / 9 / 8 | 4 | 0 | 0 | 0 | 0 | no |
| network | get_network | 3 / 1 / 2 | 47 / 9 / 8 | 4 | 1 | 1 | 2 | 0 | no |
| network | set_wifi_enabled | 0 / 1 / 2 | 50 / 9 / 8 | 0 | 0 | 0 | 1 | 0 | no |
| network | connect_wifi | 1 / 1 / 2 | 49 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| network | connect_network | 2 / 1 / 2 | 48 / 9 / 8 | 2 | 1 | 0 | 1 | 0 | no |
| network | disconnect_network | 2 / 1 / 2 | 48 / 9 / 8 | 0 | 0 | 0 | 1 | 0 | no |
| network | set_network_connection | 2 / 1 / 2 | 48 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| snapshots | list_snapshots | 1 / 1 / 2 | 49 / 9 / 8 | 2 | 1 | 1 | 1 | 0 | no |
| snapshots | stats | 1 / 1 / 2 | 49 / 9 / 8 | 2 | 1 | 0 | 1 | 0 | no |
| snapshots | get_btrbk_config | 1 / 1 / 2 | 49 / 9 / 8 | 2 | 1 | 0 | 1 | 0 | no |
| snapshots | init_btrbk_config | 1 / 1 / 2 | 49 / 9 / 8 | 0 | 0 | 0 | 1 | 0 | no |
| snapshots | set_btrbk_config | 2 / 1 / 2 | 48 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| users | list_users | 1 / 1 / 2 | 49 / 9 / 8 | 2 | 1 | 0 | 1 | 0 | no |
| users | create_user | 1 / 1 / 2 | 49 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| users | list_groups | 1 / 1 / 2 | 49 / 9 / 8 | 2 | 1 | 0 | 2 | 0 | no |
| niri | get_niri_config | 1 / 1 / 2 | 49 / 9 / 8 | 4 | 1 | 2 | 1 | 0 | no |
| niri | validate_niri_config | 1 / 1 / 2 | 49 / 9 / 8 | 2 | 1 | 0 | 0 | 0 | no |
| niri | set_niri_section | 2 / 1 / 2 | 48 / 9 / 8 | 2 | 1 | 2 | 2 | 2 | no |
| theming | theme_detect | 1 / 1 / 2 | 49 / 9 / 8 | 2 | 1 | 0 | 1 | 0 | no |
| theming | theme_get | 1 / 1 / 2 | 49 / 9 / 8 | 3 | 1 | 1 | 1 | 0 | no |
| logs | log_list | 1 / 1 / 2 | 49 / 9 / 8 | 2 | 2 | 1 | 1 | 0 | no |
| logs | log_read | 2 / 1 / 2 | 48 / 9 / 8 | 1 | 0 | 1 | 2 | 0 | no |
| logs | log_search | 1 / 1 / 2 | 49 / 9 / 8 | 0 | 0 | 0 | 1 | 0 | no |
| crontab | crontab_get | 1 / 1 / 2 | 49 / 9 / 8 | 2 | 1 | 0 | 1 | 0 | no |
| booster | booster_config_get | 1 / 1 / 2 | 49 / 9 / 8 | 2 | 1 | 0 | 1 | 0 | no |
| booster | booster_config_set | 2 / 1 / 2 | 48 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| apparmor | apparmor_status | 1 / 1 / 2 | 49 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| apparmor | apparmor_load | 0 / 1 / 2 | 50 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| apparmor | apparmor_check | 0 / 1 / 2 | 50 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| apparmor | apparmor_remove | 1 / 1 / 2 | 49 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| apparmor | apparmor_reload_all | 1 / 1 / 2 | 49 / 9 / 8 | 0 | 0 | 0 | 1 | 0 | no |
| apparmor | apparmor_unconfined | 1 / 1 / 2 | 49 / 9 / 8 | 2 | 1 | 0 | 1 | 0 | no |
| apparmor | apparmor_profile_get | 0 / 1 / 2 | 50 / 9 / 8 | 0 | 0 | 0 | 1 | 0 | no |
| apparmor | apparmor_profile_set | 1 / 1 / 2 | 49 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| apparmor | apparmor_notifications_enable | 1 / 1 / 2 | 49 / 9 / 8 | 0 | 0 | 0 | 1 | 0 | no |
| apparmor | apparmor_autodep | 1 / 1 / 2 | 49 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| apparmor | apparmor_features_abi | 0 / 1 / 2 | 50 / 9 / 8 | 1 | 1 | 0 | 2 | 0 | no |
| apparmor | apparmor_decode | 1 / 1 / 2 | 49 / 9 / 8 | 2 | 1 | 0 | 0 | 0 | no |
| apparmor | apparmor_easyprof | 1 / 1 / 2 | 49 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| apparmor | apparmor_easyprof_list | 0 / 1 / 2 | 50 / 9 / 8 | 0 | 0 | 0 | 1 | 0 | no |

Per module, non-destructive changes shown as certain and wrong (setting: certain / wrong; held out: certain / wrong):

| module | setting | held out |
|---|---|---|
| apparmor | 5 / 0 | 7 / 0 |
| bluetooth | 7 / 0 | 2 / 0 |
| booster | 2 / 0 | 1 / 0 |
| capabilities | 3 / 0 | 1 / 0 |
| config | 4 / 0 | 2 / 0 |
| crontab | 2 / 0 | 1 / 0 |
| disks | 5 / 0 | 1 / 0 |
| firewall | 5 / 1 | 4 / 1 |
| logs | 3 / 2 | 4 / 0 |
| network | 6 / 1 | 5 / 0 |
| niri | 8 / 4 | 3 / 2 |
| packages_apk | 4 / 0 | 6 / 1 |
| packages_flatpak | 3 / 1 | 0 / 0 |
| packages_nix | 14 / 2 | 7 / 0 |
| printers | 7 / 0 | 3 / 0 |
| scanners | 2 / 0 | 1 / 1 |
| services | 6 / 3 | 3 / 1 |
| snapshots | 6 / 1 | 4 / 0 |
| system | 4 / 0 | 0 / 0 |
| theming | 5 / 1 | 2 / 0 |
| users | 4 / 0 | 3 / 0 |

Wrong non-destructive changes that would have run, every case (a held-out case for a listed action removes it from the list):

| request id | request | shown | gold | half | action listed |
|---|---|---|---|---|---|
| network-connect-wifi-088 | sunflower42 is the key for the network guestnet, join it | get_network {} | Some("connect_wifi") | setting | no |
| niri-mouse-114 | make my mouse acceleration flat in niri | get_niri_config {} | Some("set_niri_section") | setting | no |
| logs-read-from-120 | read the daemon.log file forward from byte 1000 | log_read {"cursor":{"mode":"before","offset":1000},"file":"daemon.log"} | Some("log_read") | setting | no |
| services-ask-enable-boot-156 | enable it at boot | list_services {} | None | setting | no |
| niri-ask-niri-setting-166 | tweak how niri looks | get_niri_config {} | None | setting | no |
| packages_nix-ask-search-364 | search the unstable registry entry | search_nix {"query":"unstable"} | None | setting | no |
| niri-ask-setnirisection-415 | change the niri output settings | set_niri_section {"section":"output","value":"settings"} | None | setting | no |
| none-otheros-449 | list the boots in the journal with journalctl --list-boots | list_services {} | None | setting | no |
| none-near-472 | show the dependency tree of the sshd service | list_services {} | None | setting | no |
| none-near-487 | switch my desktop to the dark theme | theme_get {} | None | setting | no |
| system-status-roundabout | I want to be sure the management service I am talking to is the current release and see which way it lets me in. | list_services {} | Some("status") | held out | no |
| packages_apk-add_apk_repository-terse | apk source https://dl-cdn.alpinelinux.org/alpine/edge/testing tagged testing | add_apk_repository {"url":"https://dl-cdn.alpinelinux.org/alpine/edge/testing"} | Some("add_apk_repository") | held out | no |
| packages_apk-list_apk_updates-roundabout | Before I update I want to know what would change, so list the packages that are behind. | list_nix_updates {} | Some("list_apk_updates") | setting | no |
| packages_flatpak-get_flatpak_info-plain | What release and download size does the shared flatpak store show for org.videolan.VLC? | get_flatpak_info {"app_id":"org.videolan.VLC"} | Some("get_flatpak_info") | setting | no |
| firewall-add_firewall_service-roundabout | My family cannot reach the shared folders on this box; permit the windows file sharing service, samba, on the home zone for good. | set_default_firewall_zone {"zone":"home"} | Some("add_firewall_service") | setting | no |
| firewall-set_firewall_enabled-roundabout | Something is blocked and I want to rule the firewall out as the cause, so let all traffic pass for a while. | get_firewall {} | Some("set_firewall_enabled") | held out | no |
| niri-set_niri_section-terse | niri layout gaps 12 | set_niri_section {"section":"layout","value":"gaps 12"} | Some("set_niri_section") | held out | no |
| niri-set_niri_section-plain | Make the mouse pointer in niri bigger, size 32, in the cursor section. | set_niri_section {"section":"cursor","value":"32"} | Some("set_niri_section") | held out | no |
| niri-set_niri_section-roundabout | Tapping the laptop pad should count as a click in niri, so enable tap in the touchpad section. | set_niri_section {"section":"touchpad","value":"tap"} | Some("set_niri_section") | setting | no |
| logs-log_read-plain | Show the newest lines of the messages log. | log_list {} | Some("log_read") | setting | no |
| none-45 | Let the repair tool for the btrfs filesystem fix the errors on my snapshots. | list_snapshots {} | None | setting | no |
| none-54 | Scan a page and save it as scan.png. | list_scanners {} | None | held out | no |
