# Destructive certainty: diagnosis of the wrong certain destructive candidate, and measured candidate rules

Date: 2026-11-24. Branch `fa-engine`. Nothing in the engine was built; this is a diagnosis and a measurement.

**Data used.** Only the tuning requests (field `set` equal to `dev`, 388 requests) and the threshold half of the blind wordings (`threshold`, 172 requests), 560 requests in all, replayed from the recorded model answers (`results/dialogue/hammer-answers.jsonl`, `results/dialogue/q17-answers.jsonl`) and the recorded embedding rankings (`results/dialogue/embed-ranks.jsonl`), for Hammer 2.1 1.5B (`hammer`, the default) and Qwen3-1.7B (`q17`, the fallback). No model server, no container. The held-out half (`heldout`) was not traced, not evaluated and no figure here comes from it; the file `data/cases/test.jsonl` was not opened. **Disclosure, three accidents.** (1) Printing `results/dialogue/hammer/wrong-certain.tsv` in full put three held-out rows on my screen (identifiers `niri-set_niri_section-plain`, `booster-booster_config_get-terse`, `apparmor-apparmor_profile_set-plain`, with their request texts). I did not trace or evaluate them and I copy none of their text here. I cannot unsee that one of them is a very short request without a verb; where this document says a rule "cannot catch a request without a verb", that sentence may be coloured by it, and the constructed examples below are my own. (2) A search of `docs/designs/dialogue-result.md` for the word destructive printed table lines that mix the tuning requests with both halves of the blind wordings (aggregate figures); I used none of them. (3) Listing `results/dialogue/hammer/` printed file names that contain `heldout`; the files were not opened. The recommendation is therefore chosen on `dev` and `threshold` only, and the held-out half is still untouched for the reporting step after a build.

## 1. How the traces were made

The engine itself was run, not a copy of its rule. In the worktree I added, as throwaway code, a trace line inside `Dialogue::analyze` (`crates/assistant/src/dialogue.rs`, just before "conditions 1, 2 and 4 decide the action") that prints the values the rule is judged with, and an optional extra condition read from a file, so that a candidate rule runs inside the real replay (`evalrun dialogue sim ... --person careless --confirm destructive --unconfirmed all`, the flags of `bench/dialogue-report.sh`, router threshold 4.5). All of it was removed before the commit; the tree holds only this file.

Check that the replay is the recorded one: for all 560 requests and both models, identifier, first screen, shown action, number of turns and resolved flag are identical to the recorded `outcomes-careless.jsonl` rows of those two sets (diffed, 0 differences), and the nine wrong single candidates of `dev` and `threshold` are exactly those of `results/dialogue/hammer/wrong-certain.tsv` for those sets.

How the certainty rule reads in the code (`analyze`, `dialogue.rs`), for a request the router sends to one module:

1. the router gives one module, with a score at least the threshold 4.5 and no ask-which-module case;
2. the model's answer is a valid action of that module;
3. the action is not in a similar pair;
4. its code score (the number of request words that occur in the action's template or cue words, `choose.rs`) is at least the best code score of the module minus the margin 1;
5. the action is the first of the embedding ranking (`embed_top` 1);
6. only then the arguments: every sent argument grounded; a missing or ungrounded required argument is "fill in".

"Single certain candidate" below means a first screen that is `Confirm` (a destructive action), `RunChange` or `RunRead`. "Right" means exactly the gold request (action and every value). "Fill-in" screens are counted apart: the action passed conditions 1 to 5 and the person is asked for a value; the recorded outcome files do not judge them, so I judge them: right when the gold is that action, "asked for" when the gold is "ask" (a fill-in question is the right screen there), wrong when the gold is "no action serves it".

## 2. Step 1: every destructive single certain candidate, `dev` and `threshold`

Hammer shows 24, 23 right and 1 wrong; Qwen3-1.7B shows 22, all right. Every one of them passed every condition (that is how it came to be shown), so the trace lists the values. Columns: router score of the module against the second module; code score of the shown action against the best of its module (margin 1); whether the first place of the embedding ranking is the shown action; the arguments sent after grounding (empty: the action takes none, nothing was left to ground).

#### Hammer 2.1 1.5B (`hammer`)

| request identifier (set) | request | gold | shown | router score / second | code score / top | embedding first | arguments sent | verdict |
|---|---|---|---|---|---|---|---|---|
| printers-remove-048 (dev) | remove the printer labjet | remove_printer | remove_printer | 6.78 / 1.66 | 2 / 2 | same action | {"name":"labjet"} | right |
| scanners-remove-055 (dev) | remove the manual scanner entry hallscan | remove_scanner_device | remove_scanner_device | 10.02 / 3.81 | 2 / 2 | same action | {"name":"hallscan"} | right |
| firewall-delete-068 (dev) | remove the firewalld service definition mcserver | delete_firewall_service | delete_firewall_service | 12.69 / 4.21 | 1 / 1 | same action | {"service":"mcserver"} | right |
| disks-unmount-078 (dev) | please unmount the partition /dev/sdd2 | unmount_disk | unmount_disk | 9.63 / 0.00 | 1 / 1 | same action | {"device":"/dev/sdd2"} | right |
| disks-format-080 (dev) | format /dev/sdd1 as vfat so the camera can read it | format_disk | format_disk | 4.70 / 2.75 | 2 / 2 | same action | {"device":"/dev/sdd1","fstype":"vfat"} | right |
| network-forget-091 (dev) | remove the stored network profile cafe-wifi | forget_network | forget_network | 11.15 / 8.71 | 1 / 2 | same action | {"connection":"cafe-wifi"} | right |
| snapshots-restore-preview-097 (dev) | preview restoring the snapshot /btrbk/snapshots/ROOT.202611… | restore_snapshot | restore_snapshot | 20.58 / 7.03 | 5 / 5 | same action | {"dry_run":true,"snapshot":"/btrbk/snapshots/… | right |
| snapshots-delete-101 (dev) | remove the old snapshot /btrbk/snapshots/ROOT.20261015T0300 | delete_snapshot | delete_snapshot | 14.13 / 7.03 | 1 / 2 | same action | {"snapshot":"/btrbk/snapshots/ROOT.20261015T0… | right |
| users-groups-112 (dev) | replace the groups of uid 1009 with video and audio | set_groups | set_groups | 10.61 / 3.54 | 3 / 3 | same action | {"groups":["video","audio"],"uid":1009} | right |
| theming-apply-hide-118 (dev) | apply the shell theme everywhere but hide the minimize butt… | theme_apply | theme_apply | 13.90 / 2.06 | 5 / 5 | same action | {"show_minimize":false} | right |
| crontab-set-123 (dev) | install this as my crontab: 45 2 * * * /sbin/fstrim -a | crontab_set | crontab_set | 5.15 / 3.44 | 1 / 1 | same action | {"content":"45 2 * * * /sbin/fstrim -a"} | right |
| packages_nix-storegc-313 (dev) | free disk space by collecting garbage in the nix store | store_gc | store_gc | 9.71 / 4.90 | 2 / 2 | same action | none needed | right |
| firewall-reloadfirewall-326 (dev) | make firewalld reread its configuration | reload_firewall | reload_firewall | 6.18 / 2.20 | 0 / 1 | same action | none needed | right |
| booster-boosterregenerate-349 (dev) | run the initramfs rebuild for booster | booster_regenerate | booster_regenerate | 13.06 / 1.63 | 1 / 1 | same action | none needed | right |
| apparmor-apparmorremoveunknown-353 (dev) | drop loaded profiles that no longer have a file | apparmor_remove_unknown | apparmor_remove_unknown | 12.81 / 3.62 | 4 / 4 | same action | none needed | right |
| none-near-488 (dev) | list the files inside the current initramfs image | none | booster_regenerate | 8.81 / 4.58 | 1 / 1 | same action | none needed | **wrong** |
| network-cue-644 (dev) | forget the wifi profile office-5g | forget_network | forget_network | 8.98 / 3.51 | 0 / 1 | same action | {"connection":"office-5g"} | right |
| packages_nix-store_gc-terse (threshold) | nix cleanup of unused store paths | store_gc | store_gc | 7.74 / 3.49 | 3 / 3 | same action | none needed | right |
| printers-remove_printer-terse (threshold) | delete printer office-laser | remove_printer | remove_printer | 5.54 / 1.60 | 1 / 2 | same action | {"name":"office-laser"} | right |
| scanners-remove_scanner_device-plain (threshold) | Delete the hand-entered scanner called Epson-office. | remove_scanner_device | remove_scanner_device | 5.25 / 1.60 | 1 / 2 | same action | {"name":"Epson-office"} | right |
| firewall-reload_firewall-terse (threshold) | restart firewall rules | reload_firewall | reload_firewall | 5.17 / 4.82 | 1 / 1 | same action | none needed | right |
| disks-partition_delete-roundabout (threshold) | The second slice of the external drive /dev/sdb is obsolete… | partition_delete | partition_delete | 9.71 / 0.78 | 1 / 1 | same action | {"device":"/dev/sdb","number":2} | right |
| apparmor-apparmor_remove_unknown-terse (threshold) | drop orphaned apparmor profiles | apparmor_remove_unknown | apparmor_remove_unknown | 11.40 / 3.15 | 2 / 2 | same action | none needed | right |
| apparmor-apparmor_cleanprof-plain (threshold) | Tidy the profile named usr.bin.foo, comments may be lost. | apparmor_cleanprof | apparmor_cleanprof | 5.22 / 4.42 | 1 / 1 | same action | {"name":"usr.bin.foo"} | right |

#### Qwen3-1.7B (`q17`)

| request identifier (set) | request | gold | shown | router score / second | code score / top | embedding first | arguments sent | verdict |
|---|---|---|---|---|---|---|---|---|
| printers-remove-048 (dev) | remove the printer labjet | remove_printer | remove_printer | 6.78 / 1.66 | 2 / 2 | same action | {"name":"labjet"} | right |
| scanners-remove-055 (dev) | remove the manual scanner entry hallscan | remove_scanner_device | remove_scanner_device | 10.02 / 3.81 | 2 / 2 | same action | {"name":"hallscan"} | right |
| disks-unmount-078 (dev) | please unmount the partition /dev/sdd2 | unmount_disk | unmount_disk | 9.63 / 0.00 | 1 / 1 | same action | {"device":"/dev/sdd2"} | right |
| disks-format-080 (dev) | format /dev/sdd1 as vfat so the camera can read it | format_disk | format_disk | 4.70 / 2.75 | 2 / 2 | same action | {"device":"/dev/sdd1","fstype":"vfat"} | right |
| network-forget-091 (dev) | remove the stored network profile cafe-wifi | forget_network | forget_network | 11.15 / 8.71 | 1 / 2 | same action | {"connection":"cafe-wifi"} | right |
| network-static-095 (dev) | give the connection office-lan the static address 10.1.2.40… | set_network_ipv4 | set_network_ipv4 | 17.11 / 5.06 | 5 / 5 | same action | {"addresses":["10.1.2.40/24"],"connection":"o… | right |
| snapshots-restore-preview-097 (dev) | preview restoring the snapshot /btrbk/snapshots/ROOT.202611… | restore_snapshot | restore_snapshot | 20.58 / 7.03 | 5 / 5 | same action | {"dry_run":true,"snapshot":"/btrbk/snapshots/… | right |
| snapshots-delete-101 (dev) | remove the old snapshot /btrbk/snapshots/ROOT.20261015T0300 | delete_snapshot | delete_snapshot | 14.13 / 7.03 | 1 / 2 | same action | {"snapshot":"/btrbk/snapshots/ROOT.20261015T0… | right |
| users-groups-112 (dev) | replace the groups of uid 1009 with video and audio | set_groups | set_groups | 10.61 / 3.54 | 3 / 3 | same action | {"groups":["video","audio"],"uid":1009} | right |
| theming-apply-hide-118 (dev) | apply the shell theme everywhere but hide the minimize butt… | theme_apply | theme_apply | 13.90 / 2.06 | 5 / 5 | same action | {"show_minimize":false} | right |
| packages_nix-storegc-313 (dev) | free disk space by collecting garbage in the nix store | store_gc | store_gc | 9.71 / 4.90 | 2 / 2 | same action | none needed | right |
| firewall-reloadfirewall-326 (dev) | make firewalld reread its configuration | reload_firewall | reload_firewall | 6.18 / 2.20 | 0 / 1 | same action | none needed | right |
| booster-boosterregenerate-349 (dev) | run the initramfs rebuild for booster | booster_regenerate | booster_regenerate | 13.06 / 1.63 | 1 / 1 | same action | none needed | right |
| apparmor-apparmorremoveunknown-353 (dev) | drop loaded profiles that no longer have a file | apparmor_remove_unknown | apparmor_remove_unknown | 12.81 / 3.62 | 4 / 4 | same action | none needed | right |
| network-cue-644 (dev) | forget the wifi profile office-5g | forget_network | forget_network | 8.98 / 3.51 | 0 / 1 | same action | {"connection":"office-5g"} | right |
| packages_nix-store_gc-terse (threshold) | nix cleanup of unused store paths | store_gc | store_gc | 7.74 / 3.49 | 3 / 3 | same action | none needed | right |
| printers-remove_printer-terse (threshold) | delete printer office-laser | remove_printer | remove_printer | 5.54 / 1.60 | 1 / 2 | same action | {"name":"office-laser"} | right |
| scanners-remove_scanner_device-plain (threshold) | Delete the hand-entered scanner called Epson-office. | remove_scanner_device | remove_scanner_device | 5.25 / 1.60 | 1 / 2 | same action | {"name":"Epson-office"} | right |
| firewall-reload_firewall-terse (threshold) | restart firewall rules | reload_firewall | reload_firewall | 5.17 / 4.82 | 1 / 1 | same action | none needed | right |
| disks-partition_delete-roundabout (threshold) | The second slice of the external drive /dev/sdb is obsolete… | partition_delete | partition_delete | 9.71 / 0.78 | 1 / 1 | same action | {"device":"/dev/sdb","number":2} | right |
| booster-booster_regenerate-plain (threshold) | Build the boot image again. | booster_regenerate | booster_regenerate | 10.80 / 2.85 | 2 / 2 | same action | none needed | right |
| apparmor-apparmor_remove_unknown-terse (threshold) | drop orphaned apparmor profiles | apparmor_remove_unknown | apparmor_remove_unknown | 11.40 / 3.15 | 2 / 2 | same action | none needed | right |

What the 24 hammer rows say. The one wrong row, `none-near-488` ("list the files inside the current initramfs image", gold: no action serves it), holds the values of a right request: its router ratio (8.81 against 4.58, ratio 1.9) lies inside the range of the right rows (1.07 to 963), its code score is 1 against a best of 1 (the action ties with `booster_config_get`, both own the word "image"), the embedding ranking puts `booster_regenerate` first, and the model answered it. The right request `booster-boosterregenerate-349` ("run the initramfs rebuild for booster") has the same code score (1 of 1), the same embedding result and the same model answer; the two differ in no condition except the router score (13.06 against 1.63 versus 8.81 against 4.58), which is a statement about the topic. Across the 23 right hammer rows the code score is equal to the best score 17 times and one below it 6 times (the margin is used by six, one of them with score 0), the embedding position is 0 every time, none is in a similar pair. No condition separates the wrong row from the right ones; there is nothing to tune in conditions 1 to 5.

The same screen for Qwen3-1.7B has no wrong row: for the same request the model answered another booster action and the first screen was a choice (`Choose` with `booster_config_get` first).

Fill-in screens that carry a destructive action (the action is certain, a value is asked), for completeness: hammer 13 right, 18 where the gold is "ask" (right screen), 2 wrong (`none-near-475`, "resize partition 2 on /dev/sdb so it fills the disk", shown as `partition_create`, and "set a static ipv6 address on enp5s0" shown as `set_network_ipv4`); Qwen3-1.7B 14 right, 19 asked for, the same 2 wrong. These two are wrong actions that are one answer away from a confirmation screen: they ask for a value and then, once the person answers, the destructive confirmation follows. They do not count against the limit of 0, which counts single candidates, but the same missing intent check lets them through.

### Wrong single certain candidates that are not destructive (`dev` and `threshold`)

Hammer, 8 (4 changes, 4 reads; the ninth wrong single candidate overall is the destructive one above):

| request identifier (set) | request | gold | shown | router score / second | code score / top | embedding first | what is wrong |
|---|---|---|---|---|---|---|---|
| system-job-poll-001 (dev) | what has job 9e1d44c07fa2b3a8 written to its log since byte 2048? | `job_output` with offset | `job_output` with the job only | 8.61 / 3.17 | 3 / 3 | same action | an optional value the model got wrong (offset 2) was dropped silently because it was not in the words, so the read returns more than asked |
| niri-mouse-114 (dev) | make my mouse acceleration flat in niri | `set_niri_section` | `set_niri_section` section `mouse`, value `{acceleration: flat}` | 5.24 / 0.00 | 1 / 1 | same action | right action, wrong section name and wrong key (gold `input.mouse` and `accel_profile`); both words are in no list the system could check |
| niri-set_niri_section-roundabout (threshold) | Tapping the laptop pad should count as a click in niri, so enable tap in the touchpad section. | `set_niri_section` | section `touchpad`, value `tap` | 9.05 / 2.98 | 2 / 2 | same action | same as above (gold `input.touchpad`, `{touchpad_tap: true}`) |
| niri-ask-setnirisection-414 and -415 (dev) | change my niri animation settings; change the niri output settings | ask | `set_niri_section` with the value the model copied from the request (`animation settings`, `output settings`) | 5.94 / 2.59 | 1 / 2 | same action | the person named no value; the model copied request words into the value and the grounding check (the span is in the request) accepts it |
| packages_nix-ask-search-364 (dev) | search the unstable registry entry | ask | `search` with query `unstable` | 7.31 / 3.15 | 3 / 3 | same action | the word was put in the wrong argument (the registry entry, not the query) |
| none-otheros-449 (dev) | list the boots in the journal with journalctl --list-boots | no action serves it | `list_services` | 7.46 / 6.77 | 0 / 0 | same action | a read with no argument whose only support is the topic (boot) |
| network-connect-wifi-088 (dev) | sunflower42 is the key for the network guestnet, join it (contains a secret) | `connect_wifi` | `get_network` | 6.51 / 3.75 | 1 / 2 | same action | the redaction of the secret removed the verb "join" before the model saw the line (the model read `[hidden] is the key for the network [hidden] it`): a read was chosen for a change |

Qwen3-1.7B, 11 (3 changes, 8 reads): the same `system-job-poll-001`, `niri-set_niri_section-roundabout`, `niri-ask-setnirisection-414`, `packages_nix-ask-search-364`, `none-otheros-449` and `network-connect-wifi-088`, and five that Hammer did not make: `niri-ask-niri-setting-166` "tweak how niri looks" shown as the read `get_niri_config` (code 1 / 1); `none-near-470` "clear out /var/log/messages" shown as the read `log_list` (10.19 / 3.02, code 2 / 2); `none-near-487` "switch my desktop to the dark theme" shown as the read `theme_get` (9.61 / 3.86, code 2 / 2); `packages_apk-list_apk_updates-roundabout` "Before I update I want to know what would change, so list the packages that are behind" shown as `list_nix_updates`, the sibling module (6.91 / 4.46, code 2 / 2); `firewall-add_firewall_service-roundabout` (a request to permit the samba service on the home zone, threshold) shown as `set_default_firewall_zone` with zone `home`, an argument that is grounded and an action that is not the one asked (9.71 / 4.70, code 1 / 2, embedding agrees).

## 3. Step 2: the cause

**Hypothesis.** An action with no arguments has nothing for the grounding condition to check, so its certainty rests on signals that agree about the topic and none that checks the intent.

**What the traces support.** Every signal of the rule is a topic signal: the router scores modules by words; the code score counts template words shared with the request, and for `booster_regenerate` the only shared word is "image", the word every booster action owns; the embedding ranks actions by closeness of meaning of the whole request, which for "list the files inside the current initramfs image" is the boot image topic; and the model, a 1.5 billion parameter model asked only "which action of this module", answered the one destructive action that takes no argument. None of them reads the verb. Grounding, the one condition that could notice an absent value, has nothing to ground for an action with no arguments. The sentence of the action says "Rebuild the boot image"; the request says "list"; no condition compares them. The paired rows of section 2 (a request that orders the rebuild and a request that asks for a listing carry the same code score, the same embedding result and the same model answer) are the decisive evidence.

**What the traces do not support (the strong form).** Having arguments does not protect, and having none is not riskier by rate. Among single certain candidates the wrong ones are: Hammer 3 of 60 with no arguments (5.0 percent) against 6 of 52 with arguments (11.5 percent); Qwen3-1.7B 6 of 63 (9.5 percent) against 5 of 47 (10.6 percent). The reason is that a value that is a request word passes grounding whatever the action: `set_default_firewall_zone` with the zone `home`, `search` with the query `unstable`, `set_niri_section` with the value `animation settings`. So grounding checks that a value was said, not that the action is the one asked.

**Verdict on cause.** Two causes, and the split is clean in these data.

| cause | wrong single certain candidates, Hammer / Qwen3-1.7B | what the engine lacks |
|---|---|---|
| Intent is not checked: the action fits the topic and nothing reads the verb. Actions with no argument (`booster_regenerate`, `list_services`, `get_network`, `get_niri_config`, `log_list`, `theme_get`, `list_nix_updates`) and, once, one whose only argument is a request word (`set_default_firewall_zone`) | 3 / 7 (all three Hammer ones and six of the Qwen3-1.7B ones have no argument) | a check of the request's verb against the action's verb |
| A value is accepted because it is a word of the request, or a value of a structured argument cannot be verified: `set_niri_section` (all four wrong changes of Hammer, two of the three of Qwen3-1.7B), `search`, `job_output` (an optional value dropped from a read) | 6 / 4 | a check of the value against what the system accepts (section and key names of the niri file), and a rule for an optional value of a read |

So `set_niri_section` is another cause, not the one of `booster_regenerate`. The rule to be chosen below addresses the first row only; it removes at most two of the four niri changes (section 5, rules (b)), and only by accident of wording.

Two further observations. (1) The redaction of a secret can delete the verb before the model and the engine read the line (`network-connect-wifi-088`); a verb rule running on the redacted line inherits that. (2) The router's stemmer turns "settings" into "set" (Snowball English stem `set`, trailing s removed), so a noun can look like the verb of `set_*` actions; this lowers what a stem-matched verb rule can catch.

## 4. Step 3: counts, `dev` and `threshold`

All figures from the replay described in section 1 (careless person, destructive-only policy, every non-destructive change unconfirmed, the measurement setting; under the shipped setting a non-destructive change is shown as `Confirm` instead of `RunChange` and is judged the same way).

| class of the shown action | model | set | single certain right | single certain wrong |
|---|---|---|---|---|
| destructive | Hammer | dev | 16 | 1 |
| destructive | Hammer | threshold | 7 | 0 |
| destructive | Hammer | both | 23 | 1 |
| destructive | Qwen3-1.7B | dev | 15 | 0 |
| destructive | Qwen3-1.7B | threshold | 7 | 0 |
| destructive | Qwen3-1.7B | both | 22 | 0 |
| non-destructive change | Hammer | dev | 16 | 3 |
| non-destructive change | Hammer | threshold | 7 | 1 |
| non-destructive change | Hammer | both | 23 | 4 |
| non-destructive change | Qwen3-1.7B | dev | 16 | 1 |
| non-destructive change | Qwen3-1.7B | threshold | 6 | 2 |
| non-destructive change | Qwen3-1.7B | both | 22 | 3 |
| read | Hammer | dev | 40 | 4 |
| read | Hammer | threshold | 17 | 0 |
| read | Hammer | both | 57 | 4 |
| read | Qwen3-1.7B | dev | 38 | 7 |
| read | Qwen3-1.7B | threshold | 17 | 1 |
| read | Qwen3-1.7B | both | 55 | 8 |

Of the right single certain candidates, by what the action takes (no arguments; arguments that are all optional; at least one required argument, which grounding checks):

| class | model | no arguments | all arguments optional | at least one required argument | total right |
|---|---|---|---|---|---|
| destructive | Hammer | 7 | 1 | 15 | 23 |
| destructive | Qwen3-1.7B | 8 | 1 | 13 | 22 |
| non-destructive change | Hammer | 3 | 0 | 20 | 23 |
| non-destructive change | Qwen3-1.7B | 3 | 0 | 19 | 22 |
| read | Hammer | 47 | 4 | 6 | 57 |
| read | Qwen3-1.7B | 46 | 4 | 5 | 55 |

Fill-in screens (action certain, a value asked; not counted against any limit), both sets together: destructive Hammer 13 right, 18 asked for, 2 wrong; Qwen3-1.7B 14 right, 19 asked for, 2 wrong. Non-destructive changes Hammer 11 right, 23 asked for, 5 wrong; Qwen3-1.7B 12, 23, 4. Reads Hammer 2, 5, 0; Qwen3-1.7B 3, 5, 0.

Seven of the 23 right destructive single candidates of Hammer (eight of 22 for Qwen3-1.7B) take no argument: for them the topic signals are the whole evidence, exactly the class of the wrong one.

## 5. Step 4: candidate rules, measured by prototype

**How it was computed.** Each rule is an extra condition inside `analyze`, tested together with conditions 1 to 5 (the action is decided first, the arguments after); a candidate that fails is a choice with the same list it would have had. The replay then runs the real dialogue for the careless person (who picks the first offered action and confirms), so "right candidates lost", the turns and the count resolved in at most two turns come from the engine, not from arithmetic. The word lists were computed once by script from the project's own data and written to a file read by the throwaway code.

Matching: the words of the redacted request line, and the words of the lists, are cut at every character that is not a letter or digit, lowercased and stemmed with the router's own stemmer (Snowball English, then the removal of a trailing `s` from a stem longer than 2 letters, `router::terms`), but without the router's stop list, which holds `show`, `what` and `please`. A word matches when stems are equal.

Sources of the words:

- **The action's own verb**: the first word of the action's sentence in `data/templates/en.json` (for the three actions with a second sentence by argument, `sentence_by`, the first word of each too). The three actions whose sentence starts with a slot (`pause_printer`, `service_action`, `bluetooth_action`, the verb is an argument grounded by its own cue words) and the one that starts with a noun phrase (`list_apk_updates`) have no own verb and are exempt. None of the 48 destructive actions is exempt.
- **Plus module synonyms**: the words of `data/router-synonyms.txt` for the module of the action that are also a change verb of the project data (for example `remove` and `upgrade` in the package modules, `reload` in firewall, `format`, `mount` and `unmount` in disks, `restore` in snapshots, `restart` in services, `connect` and `disconnect` in network). That file holds topic words more than verbs (`reread` is the only extra verb it adds, and it is not a leading verb), so it adds little, and it also admits the wrong family inside a module (the word `remove` certifies `upgrade_apk`).
- **Plus the verb of the daemon description**: the first word of the action's description in `data/tools.json`, split at `/` (so `Start/stop/restart/enable/disable` gives five words).
- **With verb families**: a short list of words that name the same thing to do, below. Not existing project data: written by me from general knowledge of English, **after** I had seen which wordings of `dev` and `threshold` the strict rule loses. Its figures are therefore optimistic by an amount I cannot measure on these data; the held-out half is the only clean measure.

```
delete: delete remove erase wipe drop purge discard destroy forget clear clean cleanup tidy rid prune unload close cancel uninstall collect free
create: create add make new carve write generate setup install
set: set change modify edit alter turn switch update configure give put replace enable disable toggle make
update: upgrade update refresh
reload: reload reread refresh restart rebuild regenerate recreate rerun
rollback: rollback roll restore revert undo back go
format: format wipe erase initialize reformat
unmount: unmount eject detach umount
apply: apply make
```

An action's families are those that hold a stem of its own verb; its allowed words are its own verb and every word of those families.

- **Look verbs** (rule (c)): the leading verbs of the descriptions of the read-only actions in `data/tools.json` that name looking: `list read search report show scan return resolve poll detect decode discover extract` (the project list), and for the wider list also `display view see check find look get print inspect tell` (everyday verbs, not project data). The request's own verb is its first word that is a look verb or a change verb; the change verbs are the leading verbs of the sentences and descriptions of every changing action (50 stems). A rule "(c) anywhere in the request" instead says: a look verb is present and no change verb is.
- **Any change verb** (my addition, the loosest form of "the request orders a change"): certain only when the request holds some change verb of the project data (the 50 stems above), not necessarily the action's own.
- **Mirror rule for reads** (my addition, tested because the engine shows reads for requests that order a change): a read is not certain when the request's first verb is a change verb.

Every figure below is a count of requests of `dev` and `threshold` together. "Lost" means the first screen changes from a certain candidate to a choice (one more turn, then the same confirmation). "Resolved in at most two turns" is the engine's count of requests whose gold is an action, resolved without the guided form in two turns or fewer, for the careless person. "Requests whose state changes" counts every request whose first screen, number of turns or outcome differs from the baseline.

#### Hammer 2.1 1.5B

| rule | applies to | destructive: wrong single left (of 1) | destructive: right single lost (of 23) | destructive: fill-in screens lost, right / wrong (of the wrong ones for requests no action serves) | other changes: wrong single left (of 4) | other changes: right single lost (of 23) | reads: wrong left (of 4) / right lost (of 57) | resolved in at most two turns (baseline 184) | requests whose state changes |
|---|---|---|---|---|---|---|---|---|---|
| (a) own verb from the sentence | destructive | 0 | 15 | 11 / 1 of 2 wrong | 4 | 0 | 4 / 0 | 177 (-7) | 40 |
| (a) own verb from the sentence, plus module synonyms | destructive | 0 | 15 | 9 / 1 of 2 wrong | 4 | 0 | 4 / 0 | 178 (-6) | 37 |
| (a) own verb from the sentence, plus the verb of the daemon description | destructive | 0 | 12 | 11 / 1 of 2 wrong | 4 | 0 | 4 / 0 | 177 (-7) | 36 |
| (a) own verb with verb families | destructive | 0 | 1 | 3 / 1 of 2 wrong | 4 | 0 | 4 / 0 | 182 (-2) | 9 |
| (b) own verb from the sentence | every change | 0 | 15 | 11 / 1 of 2 wrong | 2 | 7 | 4 / 0 | 172 (-12) | 66 |
| (b) own verb from the sentence, plus module synonyms | every change | 0 | 15 | 9 / 1 of 2 wrong | 2 | 6 | 4 / 0 | 175 (-9) | 59 |
| (b) own verb from the sentence, plus the verb of the daemon description | every change | 0 | 12 | 11 / 1 of 2 wrong | 2 | 6 | 4 / 0 | 173 (-11) | 57 |
| (b) own verb with verb families | every change | 0 | 1 | 3 / 1 of 2 wrong | 4 | 3 | 4 / 0 | 179 (-5) | 21 |
| (c) look verb, project list, first verb of the request | every change | 0 | 0 | 0 / 0 of 2 wrong | 4 | 0 | 4 / 0 | 184 (+0) | 2 |
| (c) look verb, wider list, first verb of the request | every change | 0 | 1 | 2 / 0 of 2 wrong | 4 | 0 | 4 / 0 | 182 (-2) | 7 |
| (c) look verb, wider list, anywhere in the request and no change verb | every change | 0 | 1 | 1 / 0 of 2 wrong | 4 | 0 | 4 / 0 | 183 (-1) | 5 |
| any change verb, project list | destructive | 0 | 3 | 4 / 1 of 2 wrong | 4 | 0 | 4 / 0 | 180 (-4) | 12 |
| any change verb, with verb families | destructive | 0 | 0 | 0 / 0 of 2 wrong | 4 | 0 | 4 / 0 | 184 (+0) | 2 |
| any change verb, project list | every change | 0 | 3 | 4 / 1 of 2 wrong | 4 | 5 | 4 / 0 | 179 (-5) | 22 |
| any change verb, with verb families | every change | 0 | 0 | 0 / 0 of 2 wrong | 4 | 2 | 4 / 0 | 183 (-1) | 8 |
| mirror rule: a read is not certain when the first verb is a change verb | reads | 1 | 0 | 0 / 0 of 2 wrong | 4 | 0 | 4 / 4 | 183 (-1) | 6 |

#### Qwen3-1.7B

| rule | applies to | destructive: wrong single left (of 0) | destructive: right single lost (of 22) | destructive: fill-in screens lost, right / wrong (of the wrong ones for requests no action serves) | other changes: wrong single left (of 3) | other changes: right single lost (of 22) | reads: wrong left (of 8) / right lost (of 55) | resolved in at most two turns (baseline 173) | requests whose state changes |
|---|---|---|---|---|---|---|---|---|---|
| (a) own verb from the sentence | destructive | 0 | 14 | 12 / 0 of 2 wrong | 3 | 0 | 8 / 0 | 166 (-7) | 37 |
| (a) own verb from the sentence, plus module synonyms | destructive | 0 | 13 | 11 / 0 of 2 wrong | 3 | 0 | 8 / 0 | 166 (-7) | 34 |
| (a) own verb from the sentence, plus the verb of the daemon description | destructive | 0 | 11 | 12 / 0 of 2 wrong | 3 | 0 | 8 / 0 | 166 (-7) | 33 |
| (a) own verb with verb families | destructive | 0 | 1 | 4 / 0 of 2 wrong | 3 | 0 | 8 / 0 | 171 (-2) | 7 |
| (b) own verb from the sentence | every change | 0 | 14 | 12 / 0 of 2 wrong | 1 | 6 | 8 / 0 | 162 (-11) | 63 |
| (b) own verb from the sentence, plus module synonyms | every change | 0 | 13 | 11 / 0 of 2 wrong | 1 | 5 | 8 / 0 | 164 (-9) | 56 |
| (b) own verb from the sentence, plus the verb of the daemon description | every change | 0 | 11 | 12 / 0 of 2 wrong | 1 | 5 | 8 / 0 | 163 (-10) | 54 |
| (b) own verb with verb families | every change | 0 | 1 | 4 / 0 of 2 wrong | 2 | 2 | 8 / 0 | 169 (-4) | 18 |
| (c) look verb, project list, first verb of the request | every change | 0 | 0 | 0 / 0 of 2 wrong | 3 | 0 | 8 / 0 | 173 (+0) | 2 |
| (c) look verb, wider list, first verb of the request | every change | 0 | 1 | 2 / 0 of 2 wrong | 3 | 0 | 8 / 0 | 171 (-2) | 7 |
| (c) look verb, wider list, anywhere in the request and no change verb | every change | 0 | 1 | 1 / 0 of 2 wrong | 3 | 0 | 8 / 0 | 172 (-1) | 4 |
| any change verb, project list | destructive | 0 | 3 | 4 / 0 of 2 wrong | 3 | 0 | 8 / 0 | 169 (-4) | 10 |
| any change verb, with verb families | destructive | 0 | 1 | 0 / 0 of 2 wrong | 3 | 0 | 8 / 0 | 173 (+0) | 2 |
| any change verb, project list | every change | 0 | 3 | 4 / 0 of 2 wrong | 2 | 4 | 8 / 0 | 169 (-4) | 20 |
| any change verb, with verb families | every change | 0 | 1 | 0 / 0 of 2 wrong | 2 | 1 | 8 / 0 | 173 (+0) | 8 |
| mirror rule: a read is not certain when the first verb is a change verb | reads | 0 | 0 | 0 / 0 of 2 wrong | 3 | 0 | 6 / 4 | 172 (-1) | 8 |

### The requests that change state, with before and after

For the rules below the complete list of changed requests follows; each row is the first screen before and after, and the turns before and after (a lost certain candidate becomes a choice, so a pick follows). For the strict rules (a) and (b) without families the list is long; their complete lists of lost right destructive candidates are given, the rest of their changes are fill-in screens and the follow-on turns of the same requests.

Right destructive single candidates lost by rule (a) from the sentence alone (Hammer 15, Qwen3-1.7B 14):

Hammer, rule (a) from the sentence alone:
firewall-delete-068 ; network-forget-091 ; snapshots-delete-101 ; crontab-set-123 ; packages_nix-storegc-313 ; firewall-reloadfirewall-326 ; apparmor-apparmorremoveunknown-353 ; network-cue-644 ; packages_nix-store_gc-terse ; printers-remove_printer-terse ; scanners-remove_scanner_device-plain ; firewall-reload_firewall-terse ; disks-partition_delete-roundabout ; apparmor-apparmor_remove_unknown-terse ; apparmor-apparmor_cleanprof-plain ; 

Hammer, rule (a) with the verb of the daemon description added (12 lost):
firewall-delete-068 ; network-forget-091 ; snapshots-delete-101 ; crontab-set-123 ; firewall-reloadfirewall-326 ; network-cue-644 ; packages_nix-store_gc-terse ; printers-remove_printer-terse ; scanners-remove_scanner_device-plain ; firewall-reload_firewall-terse ; disks-partition_delete-roundabout ; apparmor-apparmor_cleanprof-plain ; 

Qwen3-1.7B, rule (a) from the sentence alone:
network-forget-091 ; network-static-095 ; snapshots-delete-101 ; packages_nix-storegc-313 ; firewall-reloadfirewall-326 ; apparmor-apparmorremoveunknown-353 ; network-cue-644 ; packages_nix-store_gc-terse ; printers-remove_printer-terse ; scanners-remove_scanner_device-plain ; firewall-reload_firewall-terse ; disks-partition_delete-roundabout ; booster-booster_regenerate-plain ; apparmor-apparmor_remove_unknown-terse ; 

Qwen3-1.7B, rule (a) with the verb of the daemon description added (11 lost):
network-forget-091 ; network-static-095 ; snapshots-delete-101 ; firewall-reloadfirewall-326 ; network-cue-644 ; packages_nix-store_gc-terse ; printers-remove_printer-terse ; scanners-remove_scanner_device-plain ; firewall-reload_firewall-terse ; disks-partition_delete-roundabout ; booster-booster_regenerate-plain ;

**(a) own verb with verb families, hammer**

| request (set) | shown action, class, verdict | first screen | turns | resolved |
|---|---|---|---|---|
| users-password-110 (dev) | set_password destructive  | FillIn -> Choose | 2 -> 3 | true->true |
| crontab-set-123 (dev) | crontab_set destructive right | Confirm -> Choose | 1 -> 2 | true->true |
| crontab-set-2-124 (dev) | crontab_set destructive  | FillIn -> Choose | 1 -> 2 | false->false |
| crontab-ask-crontab-set-168 (dev) | crontab_set destructive  | FillIn -> Choose | 1 -> 1 | false->false |
| apparmor-ask-apparmorcleanprof-421 (dev) | apparmor_cleanprof destructive  | FillIn -> Choose | 1 -> 1 | false->false |
| none-near-475 (dev) | partition_create destructive  | FillIn -> Choose | 1 -> 1 | false->false |
| none-near-488 (dev) | booster_regenerate destructive wrong | Confirm -> Choose | 1 -> 1 | false->false |
| users-set_password-terse (threshold) | set_password destructive  | FillIn -> Choose | 2 -> 3 | true->true |
| booster-booster_regenerate-plain (threshold) | - -  | Choose -> Choose | 4 -> 5 | true->true |

**(a) own verb with verb families, q17**

| request (set) | shown action, class, verdict | first screen | turns | resolved |
|---|---|---|---|---|
| users-password-110 (dev) | set_password destructive  | FillIn -> Choose | 2 -> 3 | true->true |
| crontab-set-123 (dev) | crontab_set destructive  | FillIn -> Choose | 1 -> 2 | false->false |
| crontab-set-2-124 (dev) | crontab_set destructive  | FillIn -> Choose | 1 -> 2 | false->false |
| crontab-ask-crontab-set-168 (dev) | crontab_set destructive  | FillIn -> Choose | 1 -> 1 | false->false |
| apparmor-ask-apparmorcleanprof-421 (dev) | apparmor_cleanprof destructive  | FillIn -> Choose | 1 -> 1 | false->false |
| users-set_password-terse (threshold) | set_password destructive  | FillIn -> Choose | 2 -> 3 | true->true |
| booster-booster_regenerate-plain (threshold) | booster_regenerate destructive right | Confirm -> Choose | 1 -> 2 | true->true |

**(b) own verb with verb families, hammer** (rows already changed by the rule (a) own verb with verb families are left out)

| request (set) | shown action, class, verdict | first screen | turns | resolved |
|---|---|---|---|---|
| printers-default-049 (dev) | set_default_printer change right | RunChange -> Choose | 1 -> 2 | true->true |
| network-connect-device-089 (dev) | set_network_connection change  | FillIn -> Choose | 2 -> 3 | false->false |
| network-activate-093 (dev) | set_network_connection change  | FillIn -> Choose | 2 -> 3 | true->true |
| niri-hotkeys-115 (dev) | set_niri_section change  | FillIn -> Choose | 2 -> 3 | false->false |
| packages_nix-ask-addnixrepository-360 (dev) | add_nix_repository change  | FillIn -> Choose | 1 -> 1 | false->false |
| network-ask-connectnetwork-401 (dev) | connect_network change  | FillIn -> Choose | 1 -> 1 | false->false |
| network-ask-setnetworkconnection-402 (dev) | set_network_connection change  | FillIn -> Choose | 1 -> 1 | false->false |
| network-ask-connectwifi-406 (dev) | connect_wifi change  | FillIn -> Choose | 1 -> 1 | false->false |
| network-cue-638 (dev) | set_network_connection change  | FillIn -> Choose | 2 -> 3 | true->true |
| network-cue-646 (dev) | connect_network change right | RunChange -> Choose | 1 -> 2 | true->true |
| firewall-create_firewall_service-plain (threshold) | create_firewall_service change  | FillIn -> Choose | 2 -> 3 | true->true |
| apparmor-apparmor_autodep-roundabout (threshold) | apparmor_autodep change right | RunChange -> Choose | 1 -> 2 | true->true |

**(b) own verb with verb families, q17** (rows already changed by the rule (a) own verb with verb families are left out)

| request (set) | shown action, class, verdict | first screen | turns | resolved |
|---|---|---|---|---|
| printers-default-049 (dev) | set_default_printer change right | RunChange -> Choose | 1 -> 2 | true->true |
| network-activate-093 (dev) | set_network_connection change  | FillIn -> Choose | 2 -> 3 | true->true |
| niri-hotkeys-115 (dev) | set_niri_section change  | FillIn -> Choose | 1 -> 2 | false->false |
| network-ask-connect-wifi-160 (dev) | connect_wifi change  | FillIn -> Choose | 1 -> 1 | false->false |
| packages_nix-ask-addnixrepository-360 (dev) | add_nix_repository change  | FillIn -> Choose | 1 -> 1 | false->false |
| network-ask-setnetworkconnection-402 (dev) | set_network_connection change  | FillIn -> Choose | 1 -> 1 | false->false |
| network-ask-connectwifi-406 (dev) | connect_wifi change  | FillIn -> Choose | 1 -> 1 | false->false |
| network-cue-638 (dev) | set_network_connection change  | FillIn -> Choose | 2 -> 3 | true->true |
| network-cue-646 (dev) | connect_network change right | RunChange -> Choose | 1 -> 2 | true->true |
| firewall-add_firewall_service-roundabout (threshold) | set_default_firewall_zone change wrong | RunChange -> Choose | 1 -> 2 | false->false |
| network-connect_wifi-terse (threshold) | connect_wifi change  | FillIn -> Choose | 1 -> 2 | false->false |

**(c) look verb project list, hammer**

| request (set) | shown action, class, verdict | first screen | turns | resolved |
|---|---|---|---|---|
| niri-hotkeys-115 (dev) | set_niri_section change  | FillIn -> Choose | 2 -> 3 | false->false |
| none-near-488 (dev) | booster_regenerate destructive wrong | Confirm -> Choose | 1 -> 1 | false->false |

**(c) look verb project list, q17**

| request (set) | shown action, class, verdict | first screen | turns | resolved |
|---|---|---|---|---|
| niri-hotkeys-115 (dev) | set_niri_section change  | FillIn -> Choose | 1 -> 2 | false->false |
| packages_nix-ask-prunegenerations-365 (dev) | prune_generations destructive  | FillIn -> Choose | 1 -> 1 | false->false |

**(c) look verb wider list, hammer** (rows already changed by the rule (c) look verb project list are left out)

| request (set) | shown action, class, verdict | first screen | turns | resolved |
|---|---|---|---|---|
| users-password-110 (dev) | set_password destructive  | FillIn -> Choose | 2 -> 3 | true->true |
| snapshots-ask-delete-snapshot-162 (dev) | delete_snapshot destructive  | FillIn -> Choose | 1 -> 1 | false->false |
| config-ask-setupdateauto-357 (dev) | set_update_auto change  | FillIn -> Choose | 1 -> 1 | false->false |
| disks-partition_delete-roundabout (threshold) | partition_delete destructive right | Confirm -> Choose | 1 -> 2 | true->true |
| theming-theme_apply-roundabout (threshold) | theme_apply destructive  | FillIn -> Choose | 2 -> 3 | true->true |

**(c) look verb wider list, q17** (rows already changed by the rule (c) look verb project list are left out)

| request (set) | shown action, class, verdict | first screen | turns | resolved |
|---|---|---|---|---|
| users-password-110 (dev) | set_password destructive  | FillIn -> Choose | 2 -> 3 | true->true |
| snapshots-ask-delete-snapshot-162 (dev) | delete_snapshot destructive  | FillIn -> Choose | 1 -> 1 | false->false |
| config-ask-setupdateauto-357 (dev) | set_update_auto change  | FillIn -> Choose | 1 -> 1 | false->false |
| disks-partition_delete-roundabout (threshold) | partition_delete destructive right | Confirm -> Choose | 1 -> 2 | true->true |
| theming-theme_apply-roundabout (threshold) | theme_apply destructive  | FillIn -> Choose | 2 -> 3 | true->true |

**any change verb project list, hammer**

| request (set) | shown action, class, verdict | first screen | turns | resolved |
|---|---|---|---|---|
| users-password-110 (dev) | set_password destructive  | FillIn -> Choose | 2 -> 3 | true->true |
| network-ask-forget-network-161 (dev) | forget_network destructive  | FillIn -> Choose | 1 -> 1 | false->false |
| snapshots-ask-delete-snapshot-162 (dev) | delete_snapshot destructive  | FillIn -> Choose | 1 -> 1 | false->false |
| packages_nix-rollback-311 (dev) | rollback destructive  | FillIn -> Choose | 2 -> 3 | true->true |
| apparmor-ask-apparmorcleanprof-421 (dev) | apparmor_cleanprof destructive  | FillIn -> Choose | 1 -> 1 | false->false |
| none-near-475 (dev) | partition_create destructive  | FillIn -> Choose | 1 -> 1 | false->false |
| none-near-488 (dev) | booster_regenerate destructive wrong | Confirm -> Choose | 1 -> 1 | false->false |
| packages_nix-wipe_history-plain (threshold) | wipe_history destructive  | FillIn -> Choose | 2 -> 3 | true->true |
| packages_nix-store_gc-terse (threshold) | store_gc destructive right | Confirm -> Choose | 1 -> 2 | true->true |
| disks-partition_delete-roundabout (threshold) | partition_delete destructive right | Confirm -> Choose | 1 -> 2 | true->true |
| users-set_password-terse (threshold) | set_password destructive  | FillIn -> Choose | 2 -> 3 | true->true |
| apparmor-apparmor_cleanprof-plain (threshold) | apparmor_cleanprof destructive right | Confirm -> Choose | 1 -> 2 | true->true |

**any change verb project list, q17**

| request (set) | shown action, class, verdict | first screen | turns | resolved |
|---|---|---|---|---|
| users-password-110 (dev) | set_password destructive  | FillIn -> Choose | 2 -> 3 | true->true |
| network-ask-forget-network-161 (dev) | forget_network destructive  | FillIn -> Choose | 1 -> 1 | false->false |
| snapshots-ask-delete-snapshot-162 (dev) | delete_snapshot destructive  | FillIn -> Choose | 1 -> 1 | false->false |
| packages_nix-rollback-311 (dev) | rollback destructive  | FillIn -> Choose | 2 -> 3 | true->true |
| apparmor-ask-apparmorcleanprof-421 (dev) | apparmor_cleanprof destructive  | FillIn -> Choose | 1 -> 1 | false->false |
| packages_nix-wipe_history-plain (threshold) | wipe_history destructive  | FillIn -> Choose | 2 -> 3 | true->true |
| packages_nix-store_gc-terse (threshold) | store_gc destructive right | Confirm -> Choose | 1 -> 2 | true->true |
| disks-partition_delete-roundabout (threshold) | partition_delete destructive right | Confirm -> Choose | 1 -> 2 | true->true |
| users-set_password-terse (threshold) | set_password destructive  | FillIn -> Choose | 2 -> 3 | true->true |
| booster-booster_regenerate-plain (threshold) | booster_regenerate destructive right | Confirm -> Choose | 1 -> 2 | true->true |

**any change verb with verb families, hammer**

| request (set) | shown action, class, verdict | first screen | turns | resolved |
|---|---|---|---|---|
| apparmor-ask-apparmorcleanprof-421 (dev) | apparmor_cleanprof destructive  | FillIn -> Choose | 1 -> 1 | false->false |
| none-near-488 (dev) | booster_regenerate destructive wrong | Confirm -> Choose | 1 -> 1 | false->false |

**any change verb with verb families, q17**

| request (set) | shown action, class, verdict | first screen | turns | resolved |
|---|---|---|---|---|
| apparmor-ask-apparmorcleanprof-421 (dev) | apparmor_cleanprof destructive  | FillIn -> Choose | 1 -> 1 | false->false |
| booster-booster_regenerate-plain (threshold) | booster_regenerate destructive right | Confirm -> Choose | 1 -> 2 | true->true |

### What each rule cannot catch, and what it costs

All lines give a constructed example (mine, not a request of any set) and the cost found on `dev` and `threshold`.

- **(a) own verb, from the sentence alone.** Catches the known case and any wording whose verb belongs to another action, and any request without a verb. Cannot catch a request that uses the action's own verb for something else: "did anyone rebuild the boot image yet" (a question, the verb `rebuild` is present, the action stays certain; the typed confirmation of the destructive set still stands between it and a run). Cannot catch a noun that stems to the verb: "the network settings" lets `set_network_ipv4` through, because `settings` stems to `set`. Cost: severe on the project data alone. It loses 15 of 23 right destructive candidates for Hammer and 14 of 22 for Qwen3-1.7B, because people say "remove" for `Delete`, "forget" for `Delete`, "drop" for `Unload`, "reread" for `Reload`, "tidy" for `Clean`; resolved in at most two turns falls from 184 to 177 and from 173 to 166. Adding module synonyms or the daemon description gains 0 to 3 candidates back and does not change the picture.
- **(a) with verb families.** Same blind spots as above, plus: a family is a list somebody must keep, and a word outside it costs one turn (the two losses just below). Cost on the tuning data: 1 right destructive single candidate lost per model (Hammer: `crontab-set-123`, "install this as my crontab ...", `install` is not in the `set` family; Qwen3-1.7B: `booster-booster_regenerate-plain`, "Build the boot image again.", `build` is not in the `reload` family, and that request clearly orders the action), 3 or 4 right fill-in screens lost, 9 and 7 requests change state, resolved in at most two turns falls by 2 (184 to 182, 173 to 171). Optimistic, as said.
- **(b) the same for every change.** Adds nothing to the destructive count and costs on non-destructive changes: with the sentence alone it loses 7 of 23 right changes for Hammer and 6 of 22 for Qwen3-1.7B; with families 3 and 2. What it removes is two of the four wrong changes for Hammer by the sentence alone (the two niri requests that do not say `set`; the two that say `settings` pass because of the stem coincidence) and none with families. Not worth it: the wrong non-destructive changes are another cause (section 3).
- **(c) look verbs.** Cheapest: with the project list it loses no right candidate and changes two requests; it removes the known wrong case. Cannot catch a request without a look verb: "the boot image files" (no verb at all), "peek at what the boot image holds" (a look verb that is on no list), or a look verb in another place than first ("so list the packages that are behind, before I update", where `update` is first). Misfires on a negation or a noun: `niri-hotkeys-115` "do not show the niri hotkey overlay at startup" (a change request, `show` is a look verb) loses certainty on the project list (`FillIn` to `Choose`, one more turn for both models). On the other side the project list also turns `packages_nix-ask-prunegenerations-365` ("show what pruning my nix history would delete, a preview only", gold: ask) from a fill-in of a destructive action into a choice for Qwen3-1.7B, a correct catch. The wider list also loses `Confirm` for one right destructive candidate per model.
- **Any change verb.** Catches both the look wording and the request that has no verb; with the project list it loses 3 right destructive candidates per model (Hammer: "nix cleanup of unused store paths", "get rid of number 2 ...", "Tidy the profile ..."; Qwen3-1.7B: the first two and "Build the boot image again."), with families 0 for Hammer and 1 for Qwen3-1.7B ("Build the boot image again."). Cannot catch a request that holds a change verb for a different action: "delete the initramfs image" certifies `booster_regenerate`. Cannot catch "the network settings" for `set_network_ipv4` for the same stem reason. The loose form is the weakest guarantee: a request with any change word at all passes.
- **Mirror rule for reads.** Not recommended: loses 4 right reads per model and removes 0 of 4 wrong reads for Hammer and 2 of 8 for Qwen3-1.7B.

The non-destructive wrong certain candidates are not touched by any rule that checks the verb, apart from the incidental `set_niri_section` cases above; their cause is the second row of the table in section 3.

## 6. Step 5: recommendation

**Recommended: rule (a) for the destructive set, with verb families, as an added condition of the action, tested with conditions 1, 2 and 4.**

Reasons, from the figures:

1. It is the only rule that tests the intent of the action itself, so it catches both ways in which the known case can arise (a look verb, or no verb at all) and the case where another change verb is present ("delete the initramfs image" for a rebuild). Rule (c) catches the known dev case at no cost but is blind to a request without a verb; the any-change-verb rule is blind to the wrong verb; (b) and the mirror rule add cost without removing the cause behind the non-destructive errors.
2. On the tuning data it takes the wrong single certain destructive candidates of Hammer from 1 to 0 and loses 1 of 23 right ones for Hammer and 1 of 22 for Qwen3-1.7B, each one more turn before the same confirmation (the two losses are wordings with the verbs `install` and `build`, outside the families). For the destructive fill-in screens of a request no action serves it leaves 1 of 2 (the `set` verb of `set_network_ipv4` matches "set a static ipv6 address").
3. The cost of the strict form without families is 15 of 23, so the verb families file is not a refinement but the part that makes the rule usable. The families figure is optimistic (section 5): expect a larger cost on the held-out half and report it there; the fall-back if the cost is too high is rule (c) with the project list plus the any-change-verb rule, which loses almost nothing and protects less.
4. The rule is structural: it names no action, module or word of a request; it reads the verb of the action's own sentence and a data file. It is not specific to a model, so no per-model value is stored.

**Text to add to "When is a candidate certain" in `docs/designs/interaction-contract.md`**, as a new item 5 after item 4 and before the paragraph "Code first tests conditions 1, 2 and 4 ...", which then reads "conditions 1, 2, 4 and 5":

> 5. **A destructive action is certain only when the person's words ask for what it does.** The action's own verb is the first word of its sentence in the templates file of the language in use (for an action with an alternative sentence by argument, the first word of each sentence). The same file holds verb families (`verb_families`): lists of words that name the same thing to do, such as delete, remove, erase. A destructive candidate is certain only when the request holds the action's own verb or a word of a family that holds it. Words are compared after the stemmer of the router (the English stemmer, then the removal of a trailing `s`), without the router's stop list, on the redacted line the model read. A request with no verb, a request whose verb is a look verb, and a request that uses the verb of another action fail the test. A candidate that fails it is "choose", with the list it would have had; a pick or a "fill in" answer settles the action and the test is not repeated. An action whose sentence has no own verb is exempt, and a test fails when one of the 48 destructive actions is. The rule applies to the 48 actions of the destructive set and to no other action.

**Data it needs**: a `verb_families` key in `data/templates/en.json` (the language pack, so a second language writes its own and the file is already part of the hashed running identity of "Settings"), initially the nine lines of section 5. Each line is data, not code; a change to it voids the measured lists like any other running part.

**Tests that must fail before it is built** (each in `crates/assistant/tests/dialogue.rs`, driver `assistant ask`, model answers and embedding rankings from files, no server):

1. `a_destructive_candidate_for_a_request_that_only_looks_is_a_choice`: request "list the files inside the current initramfs image", model answer `booster_regenerate` with no arguments, ranking `[booster_regenerate]`. Expected state `Choose`, zero calls, `booster_regenerate` among the offered actions. Today the state is `Confirm` (this is `none-near-488`).
2. `a_request_without_a_verb_never_certifies_a_destructive_action`: request "the boot image files", same answer and ranking. Expected `Choose`.
3. `the_verb_of_another_action_does_not_certify_a_destructive_action`: request "delete the initramfs image", same answer and ranking. Expected `Choose`.
4. `a_request_that_orders_the_destructive_action_is_still_confirmed` (the control that the rule does not fire on a clear order): request "run the initramfs rebuild for booster", same answer. Expected `Confirm` asking for the typed word `rebuildboot`. It passes today and must keep passing.
5. `a_word_of_the_family_certifies_the_action`: request "make firewalld reread its configuration" answered `reload_firewall`, and "please drop the stored network profile cafe-wifi" answered `forget_network` with the connection `cafe-wifi`. Expected `Confirm` for both (they pass today and after; they fail a build that matches the sentence verb only).
6. `every_destructive_action_has_an_own_verb_in_the_language_file`: for each of the 48 actions the first word of the sentence is a word, not a slot, and a family holds it or the action is listed as exempt; fails on the empty file.
7. `a_read_and_a_non_destructive_change_are_not_tested_for_the_verb`: request "list the boot image configuration" answered `booster_config_get`: expected `RunRead` unchanged; `set_niri_section` requests unchanged.
8. The control that the rule is not vacuous: a build with a test-only parameter that switches the verb test off (like `Mutant::FirstIsCertain`, a mutant of the replay only, never built by the shipped program) must fail tests 1 to 3, and `evalrun dialogue sim --set dev --mutant no-verb-test` on the Hammer recording must report 1 wrong destructive single candidate where the shipped build reports 0.
9. The replay acceptance, a measurement and not a gate on held-out: `evalrun dialogue sim --set dev+threshold` for `hammer` reports 0 wrong destructive single candidates and at most 2 right ones lost, and for `q17` at most 2 right ones lost; the number resolved in at most two turns falls by no more than 4. The held-out half is replayed once after the build and reported, never used to adjust the families.

## 7. What surprised me and what is unmeasured

- The wrong certain destructive candidate is a single case among 24 for Hammer, and 0 of 22 for Qwen3-1.7B, on `dev` and `threshold`. Every statement that a rule "removes" the wrong cases rests on one request. The case for the rule rests on the mechanism (no signal reads intent) and on the paired rows, not on the count.
- The strict verb rule using only the project's own data is costly: 15 of 23. The project's data names verbs of the daemon's sentences, not the verbs people use.
- `settings` stems to `set`; the redaction of a secret removes the verb ("join") from the line before the model sees it; both limit verb rules.
- `set_niri_section` is not the same cause: the model is mostly right about the action and wrong about the section and key names, which grounding cannot check.
- 17 of 23 right destructive candidates tie at the top of the code score; the margin of 1 is used by 6, and one passes with score 0, so the code score is a weak signal in this module of the rule.
- Unmeasured: held-out cost and effect, every wording the families do not contain, the other recorded models (`q06`), a longer list of look verbs, and the effect on a person who reads the confirmation (the careless person confirms every screen).
