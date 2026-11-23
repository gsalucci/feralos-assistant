## Actions that may run unconfirmed

Rule (`data/runs-unconfirmed-rule.json`): zero wrong certain candidates on the development requests and the threshold half, at least 60 distinct certain wordings, at least 10 of them on the threshold half; no wrong certain candidate on the held-out half; not in the ineligible file (0 entries). Wordings are counted after the normalisation of the plan.

non-destructive actions, reads and changes (reads: 50, changes: 44): 94 (the destructive set holds 48 actions); observed as certain at least once: 53; qualify: 0

What the best action reached, to show how far the rule is from the data: Some((5, "bluetooth_action"))

| module | action | wordings held: development / threshold half / held-out half | lacks (50 / 10 / 10) | certain wordings (setting) | of them on the threshold half | wrong (setting) | certain wordings (held out) | wrong (held out) | listed |
|---|---|---|---|---|---|---|---|---|---|
| system | status | 1 / 1 / 2 | 49 / 9 / 8 | 1 | 0 | 0 | 0 | 0 | no |
| system | job_output | 2 / 1 / 2 | 48 / 9 / 8 | 2 | 0 | 1 | 0 | 0 | no |
| config | init | 1 / 1 / 2 | 49 / 9 / 8 | 1 | 0 | 0 | 1 | 0 | no |
| config | get_config | 1 / 1 / 2 | 49 / 9 / 8 | 2 | 1 | 0 | 1 | 0 | no |
| config | set_module_switch | 3 / 1 / 2 | 47 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| config | set_update_auto | 0 / 1 / 2 | 50 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| capabilities | list | 1 / 1 / 2 | 49 / 9 / 8 | 1 | 0 | 0 | 0 | 0 | no |
| capabilities | refresh | 1 / 1 / 2 | 49 / 9 / 8 | 1 | 0 | 0 | 0 | 0 | no |
| packages_nix | list_installed | 2 / 1 / 2 | 48 / 9 / 8 | 2 | 0 | 0 | 2 | 1 | no |
| packages_nix | search | 2 / 1 / 2 | 48 / 9 / 8 | 3 | 1 | 2 | 2 | 1 | no |
| packages_nix | list_nix_repositories | 1 / 1 / 2 | 49 / 9 / 8 | 1 | 0 | 0 | 0 | 0 | no |
| packages_nix | add_nix_repository | 1 / 1 / 2 | 49 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| packages_nix | install | 3 / 1 / 2 | 47 / 9 / 8 | 2 | 0 | 0 | 0 | 0 | no |
| packages_nix | upgrade | 0 / 1 / 2 | 50 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| packages_nix | list_nix_updates | 1 / 1 / 2 | 49 / 9 / 8 | 3 | 2 | 1 | 1 | 0 | no |
| packages_nix | generations | 1 / 1 / 2 | 49 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| packages_nix | diff_closures | 1 / 1 / 2 | 49 / 9 / 8 | 1 | 0 | 0 | 0 | 0 | no |
| packages_apk | list_apk | 1 / 1 / 2 | 49 / 9 / 8 | 1 | 0 | 0 | 2 | 0 | no |
| packages_apk | search_apk | 2 / 1 / 2 | 48 / 9 / 8 | 1 | 0 | 0 | 0 | 0 | no |
| packages_apk | list_apk_repositories | 1 / 1 / 2 | 49 / 9 / 8 | 2 | 1 | 1 | 1 | 0 | no |
| packages_apk | add_apk_repository | 0 / 1 / 2 | 50 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| packages_apk | install_apk | 2 / 1 / 2 | 48 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| packages_apk | preview_apk_install | 0 / 1 / 2 | 50 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| packages_apk | list_apk_updates | 1 / 1 / 2 | 49 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| packages_flatpak | list_flatpak | 0 / 1 / 2 | 50 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| packages_flatpak | list_flatpak_remotes | 2 / 1 / 2 | 48 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| packages_flatpak | list_flatpak_updates | 1 / 1 / 2 | 49 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| packages_flatpak | add_flatpak_remote | 1 / 1 / 2 | 49 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| packages_flatpak | search_flatpak | 1 / 1 / 2 | 49 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| packages_flatpak | install_flatpak | 2 / 1 / 2 | 48 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| packages_flatpak | get_flatpak_info | 1 / 1 / 2 | 49 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| printers | list_printers | 1 / 1 / 2 | 49 / 9 / 8 | 1 | 0 | 0 | 2 | 0 | no |
| printers | printer_jobs | 1 / 1 / 2 | 49 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| printers | add_printer | 0 / 1 / 2 | 50 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| printers | add_printer_manual | 1 / 1 / 2 | 49 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| printers | set_default_printer | 1 / 1 / 2 | 49 / 9 / 8 | 2 | 1 | 0 | 0 | 0 | no |
| printers | set_printer_options | 1 / 1 / 2 | 49 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| printers | pause_printer | 1 / 1 / 2 | 49 / 9 / 8 | 1 | 0 | 0 | 0 | 0 | no |
| scanners | get_scanner_config | 2 / 1 / 2 | 48 / 9 / 8 | 2 | 1 | 0 | 1 | 0 | no |
| scanners | set_scanner_device | 2 / 1 / 2 | 48 / 9 / 8 | 1 | 0 | 0 | 0 | 0 | no |
| scanners | set_scanner_discovery | 0 / 1 / 2 | 50 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| firewall | get_firewall | 1 / 1 / 2 | 49 / 9 / 8 | 1 | 0 | 0 | 1 | 0 | no |
| firewall | set_default_firewall_zone | 1 / 1 / 2 | 49 / 9 / 8 | 2 | 1 | 0 | 1 | 0 | no |
| firewall | add_firewall_service | 1 / 1 / 2 | 49 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| firewall | add_firewall_port | 1 / 1 / 2 | 49 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| firewall | create_firewall_service | 1 / 1 / 2 | 49 / 9 / 8 | 1 | 0 | 1 | 0 | 0 | no |
| services | list_services | 2 / 1 / 2 | 48 / 9 / 8 | 3 | 1 | 1 | 2 | 1 | no |
| services | service_action | 5 / 1 / 2 | 45 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| disks | list_disks | 2 / 1 / 2 | 48 / 9 / 8 | 2 | 0 | 0 | 1 | 0 | no |
| disks | mount_disk | 1 / 1 / 2 | 49 / 9 / 8 | 2 | 1 | 0 | 0 | 0 | no |
| bluetooth | get_bluetooth | 1 / 1 / 2 | 49 / 9 / 8 | 0 | 0 | 0 | 1 | 0 | no |
| bluetooth | set_bluetooth_power | 0 / 1 / 2 | 50 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| bluetooth | scan_bluetooth | 2 / 1 / 2 | 48 / 9 / 8 | 2 | 0 | 0 | 2 | 0 | no |
| bluetooth | bluetooth_action | 6 / 1 / 2 | 44 / 9 / 8 | 5 | 0 | 0 | 0 | 0 | no |
| network | get_network | 3 / 1 / 2 | 47 / 9 / 8 | 3 | 1 | 0 | 1 | 0 | no |
| network | set_wifi_enabled | 0 / 1 / 2 | 50 / 9 / 8 | 0 | 0 | 0 | 1 | 0 | no |
| network | connect_wifi | 1 / 1 / 2 | 49 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| network | connect_network | 2 / 1 / 2 | 48 / 9 / 8 | 2 | 1 | 0 | 0 | 0 | no |
| network | disconnect_network | 2 / 1 / 2 | 48 / 9 / 8 | 0 | 0 | 0 | 1 | 0 | no |
| network | set_network_connection | 2 / 1 / 2 | 48 / 9 / 8 | 1 | 1 | 0 | 0 | 0 | no |
| snapshots | list_snapshots | 1 / 1 / 2 | 49 / 9 / 8 | 2 | 0 | 1 | 1 | 0 | no |
| snapshots | stats | 1 / 1 / 2 | 49 / 9 / 8 | 2 | 1 | 0 | 1 | 0 | no |
| snapshots | create_snapshot | 1 / 1 / 2 | 49 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| snapshots | get_btrbk_config | 1 / 1 / 2 | 49 / 9 / 8 | 2 | 1 | 0 | 0 | 0 | no |
| snapshots | init_btrbk_config | 1 / 1 / 2 | 49 / 9 / 8 | 0 | 0 | 0 | 1 | 0 | no |
| snapshots | set_btrbk_config | 2 / 1 / 2 | 48 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| users | list_users | 1 / 1 / 2 | 49 / 9 / 8 | 1 | 0 | 0 | 0 | 0 | no |
| users | create_user | 1 / 1 / 2 | 49 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| users | list_groups | 1 / 1 / 2 | 49 / 9 / 8 | 2 | 1 | 0 | 1 | 0 | no |
| niri | get_niri_config | 1 / 1 / 2 | 49 / 9 / 8 | 2 | 1 | 0 | 1 | 0 | no |
| niri | validate_niri_config | 1 / 1 / 2 | 49 / 9 / 8 | 2 | 1 | 1 | 1 | 1 | no |
| niri | set_niri_section | 2 / 1 / 2 | 48 / 9 / 8 | 1 | 1 | 1 | 2 | 2 | no |
| theming | theme_detect | 1 / 1 / 2 | 49 / 9 / 8 | 2 | 1 | 0 | 1 | 0 | no |
| theming | theme_get | 1 / 1 / 2 | 49 / 9 / 8 | 3 | 1 | 1 | 1 | 0 | no |
| logs | log_list | 1 / 1 / 2 | 49 / 9 / 8 | 3 | 1 | 1 | 0 | 0 | no |
| logs | log_read | 2 / 1 / 2 | 48 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| logs | log_search | 1 / 1 / 2 | 49 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| crontab | crontab_get | 1 / 1 / 2 | 49 / 9 / 8 | 2 | 1 | 0 | 1 | 0 | no |
| booster | booster_config_get | 1 / 1 / 2 | 49 / 9 / 8 | 1 | 0 | 0 | 1 | 0 | no |
| booster | booster_config_set | 2 / 1 / 2 | 48 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| apparmor | apparmor_status | 1 / 1 / 2 | 49 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| apparmor | apparmor_load | 0 / 1 / 2 | 50 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| apparmor | apparmor_check | 0 / 1 / 2 | 50 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| apparmor | apparmor_remove | 1 / 1 / 2 | 49 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| apparmor | apparmor_reload_all | 1 / 1 / 2 | 49 / 9 / 8 | 2 | 1 | 0 | 0 | 0 | no |
| apparmor | apparmor_unconfined | 1 / 1 / 2 | 49 / 9 / 8 | 0 | 0 | 0 | 1 | 0 | no |
| apparmor | apparmor_profile_get | 0 / 1 / 2 | 50 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| apparmor | apparmor_profile_set | 1 / 1 / 2 | 49 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| apparmor | apparmor_notifications_enable | 1 / 1 / 2 | 49 / 9 / 8 | 0 | 0 | 0 | 1 | 0 | no |
| apparmor | apparmor_autodep | 1 / 1 / 2 | 49 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| apparmor | apparmor_features_abi | 0 / 1 / 2 | 50 / 9 / 8 | 1 | 1 | 0 | 2 | 0 | no |
| apparmor | apparmor_decode | 1 / 1 / 2 | 49 / 9 / 8 | 1 | 0 | 0 | 0 | 0 | no |
| apparmor | apparmor_easyprof | 1 / 1 / 2 | 49 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |
| apparmor | apparmor_easyprof_list | 0 / 1 / 2 | 50 / 9 / 8 | 0 | 0 | 0 | 0 | 0 | no |

Per module, non-destructive changes shown as certain and wrong (setting: certain / wrong; held out: certain / wrong):

| module | setting | held out |
|---|---|---|
| apparmor | 4 / 0 | 4 / 0 |
| bluetooth | 7 / 0 | 3 / 0 |
| booster | 1 / 0 | 1 / 0 |
| capabilities | 2 / 0 | 0 / 0 |
| config | 3 / 0 | 2 / 0 |
| crontab | 2 / 0 | 1 / 0 |
| disks | 4 / 0 | 1 / 0 |
| firewall | 4 / 1 | 2 / 0 |
| logs | 3 / 1 | 0 / 0 |
| network | 6 / 0 | 3 / 0 |
| niri | 5 / 2 | 4 / 3 |
| packages_apk | 4 / 1 | 3 / 0 |
| packages_flatpak | 0 / 0 | 0 / 0 |
| packages_nix | 12 / 3 | 5 / 2 |
| printers | 4 / 0 | 2 / 0 |
| scanners | 3 / 0 | 1 / 0 |
| services | 3 / 1 | 2 / 1 |
| snapshots | 6 / 1 | 3 / 0 |
| system | 3 / 1 | 0 / 0 |
| theming | 5 / 1 | 2 / 0 |
| users | 3 / 0 | 1 / 0 |

Wrong non-destructive changes that would have run, every case (a held-out case for a listed action removes it from the list):

| request id | request | shown | gold | half | action listed |
|---|---|---|---|---|---|
| system-job-poll-001 | what has job 9e1d44c07fa2b3a8 written to its log since byte 2048? | job_output {"job_id":"9e1d44c07fa2b3a8"} | Some("job_output") | setting | no |
| packages_nix-ask-search-364 | search the unstable registry entry | search {"query":"unstable"} | None | setting | no |
| firewall-ask-createfirewallservice-392 | create a firewall service for ports 3000/tcp and 3001/tcp | create_firewall_service {"ports":["3000/tcp","3001/tcp"],"service":"ports"} | None | setting | no |
| none-otheros-449 | list the boots in the journal with journalctl --list-boots | list_services {} | None | setting | no |
| none-near-470 | clear out /var/log/messages | log_list {} | None | setting | no |
| none-near-478 | mount a btrbk snapshot read-only so I can browse it | list_snapshots {} | None | setting | no |
| none-near-487 | switch my desktop to the dark theme | theme_get {} | None | setting | no |
| system-status-plain | Tell me which release of the admin service is running and how it checks who I am. | list_services {} | Some("status") | held out | no |
| packages_nix-search-terse | search nix for ripgrep | search {"query":"nix"} | Some("search") | setting | no |
| packages_nix-search-roundabout | Is the fast grep replacement called ripgrep obtainable through nix? It may take a while, that is fine. | search {"query":"fast grep replacement called ripgrep obtainable through nix"} | Some("search") | held out | no |
| packages_nix-list_nix_repositories-roundabout | I want to see where nix gets its packages from when I run it as myself, not what root uses. | list_installed {} | Some("list_nix_repositories") | held out | no |
| packages_nix-diff_closures-roundabout | Something about my nix tools feels different since an earlier state, number 12; list the packages that came, went or changed. | list_nix_updates {} | Some("diff_closures") | setting | no |
| packages_apk-add_apk_repository-roundabout | I want a few packages from the experimental Alpine pool at https://dl-cdn.alpinelinux.org/alpine/edge/testing but only when I ask, so label that source testing. | list_apk_repositories {} | Some("add_apk_repository") | setting | no |
| niri-validate_niri_config-terse | any errors in my niri file | validate_niri_config {"proposed":"any errors in my niri file"} | Some("validate_niri_config") | held out | no |
| niri-validate_niri_config-plain | Check whether my niri configuration has mistakes, without writing anything. | validate_niri_config {"proposed":"my niri configuration"} | Some("validate_niri_config") | setting | no |
| niri-set_niri_section-terse | niri layout gaps 12 | set_niri_section {"section":"layout","value":"12"} | Some("set_niri_section") | held out | no |
| niri-set_niri_section-plain | Make the mouse pointer in niri bigger, size 32, in the cursor section. | set_niri_section {"section":"cursor","value":"32"} | Some("set_niri_section") | held out | no |
| niri-set_niri_section-roundabout | Tapping the laptop pad should count as a click in niri, so enable tap in the touchpad section. | set_niri_section {"section":"touchpad","value":"tap"} | Some("set_niri_section") | setting | no |
