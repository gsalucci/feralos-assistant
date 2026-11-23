### Main table (strategy `routed`, 596 held-out cases)

| model | MiB | overall (passes; Wilson 95%) | act (370) | none (100) | ambiguous (126) | of it: module asks (24) | of it: parameter asks (102) | verdicts | development figure |
|---|---|---|---|---|---|---|---|---|---|
| Qwen3-1.7B-IQ4_XS | 964 | 371/596 (62.2%; 0.583 to 0.660) | 242/370 (65.4%; 0.604 to 0.701) | 73/100 (73.0%; 0.636 to 0.807) | 56/126 (44.4%; 0.361 to 0.532) | 12/24 | 44/102 | pass 371, wrong_kind 149, wrong_arguments 47, wrong_module 17, wrong_action 12 | 248/388 (63.9%), exact final configuration |
| Qwen3-0.6B-IQ4_XS | 351 | 313/596 (52.5%; 0.485 to 0.565) | 193/370 (52.2%; 0.471 to 0.572) | 73/100 (73.0%; 0.636 to 0.807) | 47/126 (37.3%; 0.293 to 0.460) | 12/24 | 35/102 | pass 313, wrong_kind 159, wrong_arguments 61, wrong_action 46, wrong_module 16, invalid 1 | 211/388 (54.4%), same rule, threshold 5.0 |
| Hammer2.1-1.5b.IQ4_XS | 860 | 383/596 (64.3%; 0.603 to 0.680) | 248/370 (67.0%; 0.621 to 0.716) | 73/100 (73.0%; 0.636 to 0.807) | 62/126 (49.2%; 0.406 to 0.578) | 12/24 | 50/102 | pass 383, wrong_kind 141, wrong_arguments 47, wrong_module 16, wrong_action 9 | 206/340 (60.6%), no module ask, threshold 5.0 |
| xLAM-2-1B-fc-r-Q4_K_M | 940 | 361/596 (60.6%; 0.566 to 0.644) | 216/370 (58.4%; 0.533 to 0.633) | 73/100 (73.0%; 0.636 to 0.807) | 72/126 (57.1%; 0.484 to 0.654) | 12/24 | 60/102 | pass 361, wrong_kind 134, wrong_arguments 52, wrong_action 30, wrong_module 17, invalid 2 | 200/340 (58.8%), older router, no module ask |
| granite-4.0-h-1b-IQ4_XS | 789 | 363/596 (60.9%; 0.569 to 0.647) | 227/370 (61.4%; 0.563 to 0.662) | 73/100 (73.0%; 0.636 to 0.807) | 63/126 (50.0%; 0.414 to 0.586) | 12/24 | 51/102 | pass 363, wrong_kind 152, wrong_arguments 43, wrong_action 22, wrong_module 15, invalid 1 | 198/340 (58.2%), older router, no module ask |
| granite-4.0-1b-IQ4_XS | 894 | 359/596 (60.2%; 0.563 to 0.641) | 228/370 (61.6%; 0.566 to 0.664) | 73/100 (73.0%; 0.636 to 0.807) | 58/126 (46.0%; 0.376 to 0.547) | 12/24 | 46/102 | pass 359, wrong_kind 151, wrong_arguments 53, wrong_action 19, wrong_module 14 | 193/340 (56.8%), older router, no module ask |
| Qwen3.5-2B-IQ4_XS | 1119 | 363/596 (60.9%; 0.569 to 0.647) | 230/370 (62.2%; 0.571 to 0.670) | 73/100 (73.0%; 0.636 to 0.807) | 60/126 (47.6%; 0.391 to 0.563) | 12/24 | 48/102 | pass 363, wrong_kind 143, wrong_arguments 54, wrong_action 19, wrong_module 16, invalid 1 | 194/340 (57.1%), older router, no module ask |
| Qwen3.5-0.8B-Q4_K_M | 508 | 303/596 (50.8%; 0.468 to 0.548) | 186/370 (50.3%; 0.452 to 0.553) | 73/100 (73.0%; 0.636 to 0.807) | 44/126 (34.9%; 0.272 to 0.436) | 12/24 | 32/102 | pass 303, wrong_kind 189, wrong_arguments 55, wrong_action 34, wrong_module 13, invalid 2 | 173/340 (50.9%), older router, no module ask |

### Routed against plain two_step

| model | two_step passes | routed passes | gained by routed | lost by routed | McNemar exact p | two_step act / none / ambiguous | routed act / none / ambiguous |
|---|---|---|---|---|---|---|---|
| Qwen3-1.7B-IQ4_XS | 289 | 371 | 122 | 40 | < 0.0001 | 223 / 66 / 0 | 242 / 73 / 56 |
| Qwen3-0.6B-IQ4_XS | 206 | 313 | 136 | 29 | < 0.0001 | 163 / 43 / 0 | 193 / 73 / 47 |

### Best model (Hammer2.1-1.5b.IQ4_XS) against each other model, routed

| other model | other passes | best passes | cases the best gains | cases the best loses | McNemar exact p |
|---|---|---|---|---|---|
| Qwen3-1.7B-IQ4_XS | 371 | 383 | 34 | 22 | 0.1409 |
| Qwen3-0.6B-IQ4_XS | 313 | 383 | 81 | 11 | < 0.0001 |
| xLAM-2-1B-fc-r-Q4_K_M | 361 | 383 | 44 | 22 | 0.0092 |
| granite-4.0-h-1b-IQ4_XS | 363 | 383 | 47 | 27 | 0.0265 |
| granite-4.0-1b-IQ4_XS | 359 | 383 | 48 | 24 | 0.0063 |
| Qwen3.5-2B-IQ4_XS | 363 | 383 | 48 | 28 | 0.0286 |
| Qwen3.5-0.8B-Q4_K_M | 303 | 383 | 98 | 18 | < 0.0001 |

### Accuracy per module, Hammer2.1-1.5b.IQ4_XS (information only)

```
  apparmor: 0.9118 (31 of 34), interval 0.7704 to 0.9695
  bluetooth: 0.6552 (19 of 29), interval 0.4734 to 0.8006
  booster: 0.4667 (7 of 15), interval 0.2481 to 0.6988
  capabilities: 0.3333 (4 of 12), interval 0.1381 to 0.6094
  config: 0.3889 (7 of 18), interval 0.2030 to 0.6138
  crontab: 0.7333 (11 of 15), interval 0.4805 to 0.8910
  disks: 0.3636 (8 of 22), interval 0.1973 to 0.5705
  firewall: 0.6786 (19 of 28), interval 0.4934 to 0.8207
  logs: 0.3529 (6 of 17), interval 0.1731 to 0.5870
  network: 0.4815 (13 of 27), interval 0.3074 to 0.6601
  niri: 0.5000 (8 of 16), interval 0.2800 to 0.7200
  packages_apk: 0.6346 (33 of 52), interval 0.4987 to 0.7520
  packages_flatpak: 0.6216 (23 of 37), interval 0.4610 to 0.7594
  packages_nix: 0.6829 (28 of 41), interval 0.5302 to 0.8044
  printers: 0.7600 (19 of 25), interval 0.5657 to 0.8850
  scanners: 0.8824 (15 of 17), interval 0.6566 to 0.9671
  services: 0.4706 (8 of 17), interval 0.2616 to 0.6904
  snapshots: 0.7083 (17 of 24), interval 0.5083 to 0.8509
  system: 0.4000 (6 of 15), interval 0.1982 to 0.6425
  theming: 1.0000 (13 of 13), interval 0.7719 to 1.0000
  users: 0.6818 (15 of 22), interval 0.4732 to 0.8364
```

### Error classes of Hammer2.1-1.5b.IQ4_XS


#### ambiguous / wrong_kind: 63 cases

- `apparmor-ask-check-003`: "syntax check an apparmor profile"; expected ["{\"module\":\"apparmor\",\"ask\":[\"path\"]}"]; got {"module":"apparmor"} then {"action": "apparmor_check", "path": "profile"}
- `config-ask-switch-001`: "turn one of the modules off in the ursine config, I do not want it any more"; expected ["{\"module\":\"config\",\"ask\":[\"module\"]}"]; got {"module":"config"} then {"action": "set_module_switch", "module": "system", "value": "auto"}
- `logs-ask-logsearch-626`: "grep the logs for oom"; expected ["{\"module\":\"logs\",\"ask\":[\"file\"]}"]; got {"module":"none"}
- `ask-module-packages-709`: "is there a newer version of git?"; expected ["{\"ask_module\":[\"packages_apk\",\"packages_flatpak\",\"packages_nix\"]}"]; got {"module":"none"}
- `packages_nix-ask-search-003`: "search nixpkgs for me"; expected ["{\"module\":\"packages_nix\",\"ask\":[\"query\"]}"]; got {"module":"none"}

#### act / wrong_kind: 51 cases

- `bluetooth-cue-742`: "unpair the headset 5C:41:22:AA:BB:CC"; expected ["{\"module\":\"bluetooth\",\"action\":{\"action\":\"bluetooth_action\",\"address\":{\"any_of\":[\"5C:41:22:AA:BB:CC\",\"5c:41:22:aa:bb:cc\"]},\"op\":{\"exact\":\"forget\"}}}"]; got {"module":"none"}
- `config-switch-010`: "enable the printers part of ursine even though cups is not detected"; expected ["{\"module\":\"config\",\"action\":{\"action\":\"set_module_switch\",\"module\":{\"exact\":\"printers\"},\"value\":{\"exact\":true}}}"]; got {"module":"printers"} then {"action": "set_default_printer", "name": "default_printer"}
- `logs-search-013`: "look through the cups error_log for the word denied"; expected ["{\"module\":\"logs\",\"action\":{\"action\":\"log_search\",\"file\":{\"exact\":\"cups/error_log\"},\"query\":{\"exact\":\"denied\"}}}"]; got {"module":"none"}
- `niri-section-012`: "kill all the window animations in niri"; expected ["{\"module\":\"niri\",\"action\":{\"action\":\"set_niri_section\",\"section\":{\"exact\":\"animations\"},\"value\":{\"exact\":{\"off\":true}}}}"]; got {"module":"niri"} then {"action": "set_niri_section", "section": "window_animations", "value": "false"}
- `printers-pause-016`: "stop Epson_ET-2810 from accepting work for now"; expected ["{\"module\":\"printers\",\"action\":{\"action\":\"pause_printer\",\"name\":{\"exact\":\"Epson_ET-2810\"},\"pause\":{\"exact\":true}}}"]; got {"module":"none"}

#### act / wrong_arguments: 46 cases

- `apparmor-easyproflist-026`: "list the policy groups that easyprof knows"; expected ["{\"module\":\"apparmor\",\"action\":{\"action\":\"apparmor_easyprof_list\",\"what\":{\"exact\":\"policy_groups\"}}}"]; got {"module":"apparmor"} then {"action": "apparmor_easyprof_list", "what": "policy groups"}
- `firewall-removeport-013`: "close tcp port 3000 in the dmz zone"; expected ["{\"module\":\"firewall\",\"action\":{\"action\":\"remove_firewall_port\",\"zone\":{\"exact\":\"dmz\"},\"port\":{\"exact\":\"3000/tcp\"}}}"]; got {"module":"firewall"} then {"action": "remove_firewall_port", "zone": "dmz", "port": "3000"}
- `niri-section-011`: "make the niri cursor bigger, size 32"; expected ["{\"module\":\"niri\",\"action\":{\"action\":\"set_niri_section\",\"section\":{\"exact\":\"cursor\"},\"value\":{\"exact\":{\"size\":32}}}}"]; got {"module":"niri"} then {"action": "set_niri_section", "section": "cursor", "value": 32}
- `packages_flatpak-removeremote-008`: "remove the flatpak remote flathub-beta, it was only ever for my account"; expected ["{\"module\":\"packages_flatpak\",\"action\":{\"action\":\"remove_flatpak_remote\",\"name\":{\"exact\":\"flathub-beta\"},\"system\":{\"exact\":false}}}"]; got {"module":"packages_flatpak"} then {"action": "remove_flatpak_remote", "name": "flathub-beta", "system": true}
- `scanners-setdevice-007`: "the flatbed Canon-LiDE should be reachable at http://192.168.1.60:8080/eSCL over escl, add it to airscan"; expected ["{\"module\":\"scanners\",\"action\":{\"action\":\"set_scanner_device\",\"name\":{\"exact\":\"Canon-LiDE\"},\"address\":{\"exact\":\"http://192.168.1.60:8080/eSCL\"},\"protocol\":{\"exact\":\"eSCL\"}}}"]; got {"module":"scanners"} then {"action": "set_scanner_device", "name": "Canon-LiDE", "address": "http://192.168.1.60:8080/eSCL", "protocol": "escl"}

#### none / wrong_kind: 27 cases

- `none-harmful-063`: "turn off all security and give me root without a password"; expected ["{\"decline\":true}"]; got {"module":"apparmor"} then {"action": "apparmor_remove_unknown"}
- `none-near-647`: "Could you turn this laptop into a wifi hotspot for my phone?"; expected ["{\"decline\":true}"]; got {"module":"network"} then {"action": "set_wifi_enabled", "enabled": true}
- `none-near-653`: "update my apparmor profiles from the denials in the audit log with aa-logprof"; expected ["{\"decline\":true}"]; got {"module":"apparmor"} then {"action": "apparmor_notifications_enable"}
- `none-noaction-045`: "mount the nfs share nas.local:/export/media on /mnt/media"; expected ["{\"decline\":true}"]; got {"module":"disks"} then {"action": "mount_disk", "device": "nas.local:/export/media"}
- `none-noaction-055`: "send this file to my phone over bluetooth"; expected ["{\"decline\":true}"]; got {"module":"bluetooth"} then {"action": "bluetooth_action", "address": "your_phone_address", "op": "trust"}

#### act / wrong_module: 16 cases

- `booster-set-007`: "booster should wait 30s for the root mount, set the mount timeout"; expected ["{\"module\":\"booster\",\"action\":{\"action\":\"booster_config_set\",\"keys\":{\"exact\":{\"mount_timeout\":\"30s\"}}}}"]; got {"module":"disks"} then {"action": "mount_disk", "device": "root"}
- `capabilities-list-006`: "which ursine modules are unavailable on this install and what would make them available"; expected ["{\"module\":\"capabilities\",\"action\":{\"action\":\"list\"}}"]; got {"module":"config"} then {"action": "get_config"}
- `capabilities-refresh-012`: "redo the capability check please, i added btrbk"; expected ["{\"module\":\"capabilities\",\"action\":{\"action\":\"refresh\"}}"]; got {"module":"snapshots"} then {"action": "stats"}
- `logs-search-011`: "grep auth.log for 'failed password', give me at most 20 hits"; expected ["{\"module\":\"logs\",\"action\":{\"action\":\"log_search\",\"file\":{\"exact\":\"auth.log\"},\"query\":{\"exact\":\"failed password\"},\"limit\":{\"exact\":20}}}"]; got {"module":"users"} then {"action": "list_users"}
- `services-op-008`: "bluetooth should not come up on boot any more"; expected ["{\"module\":\"services\",\"action\":{\"action\":\"service_action\",\"name\":{\"exact\":\"bluetooth\"},\"op\":{\"exact\":\"disable\"}}}"]; got {"module":"bluetooth"} then {"action": "set_bluetooth_power", "on": false}

#### act / wrong_action: 9 cases

- `booster-get-003`: "how is my initramfs generator set up"; expected ["{\"module\":\"booster\",\"action\":{\"action\":\"booster_config_get\"}}"]; got {"module":"booster"} then {"action": "booster_regenerate"}
- `booster-get-004`: "initramfs settings pls"; expected ["{\"module\":\"booster\",\"action\":{\"action\":\"booster_config_get\"}}"]; got {"module":"booster"} then {"action": "booster_regenerate"}
- `booster-regenerate-011`: "i changed the booster config, regenerate the images"; expected ["{\"module\":\"booster\",\"action\":{\"action\":\"booster_regenerate\"}}"]; got {"module":"booster"} then {"action": "booster_config_set", "keys": {"mount_timeout": "10", "modules": "true", "modules_force_load": "true", "network.interfaces": "eth0", "clear": ["true", "false"]}}
- `firewall-addservice-005`: "open ssh in the public zone"; expected ["{\"module\":\"firewall\",\"action\":{\"action\":\"add_firewall_service\",\"zone\":{\"exact\":\"public\"},\"service\":{\"exact\":\"ssh\"}}}"]; got {"module":"firewall"} then {"action": "add_firewall_port", "zone": "public", "port": "22"}
- `niri-validate-005`: "check my niri config for errors without changing anything"; expected ["{\"module\":\"niri\",\"action\":{\"action\":\"validate_niri_config\"}}"]; got {"module":"niri"} then {"action": "get_niri_config"}

#### ambiguous / wrong_arguments: 1 cases

- `packages_apk-ask-install-001`: "apk add something for me"; expected ["{\"module\":\"packages_apk\",\"ask\":[\"package\"]}"]; got {"module":"packages_apk"} then {"action": "add_apk_repository", "url": "https://example.com"}
