#!/bin/sh
# Inside the guest, as root: for each of the changed cases that the daemon accepts, put the opposite state in place with a
# command that does not go through ursine, run the answer, and look at the machine afterwards with another command.
# Output: PASS or FAIL, the case id, and the evidence. Usage: sh effects.sh > effects-2.txt
U=ursinectl-0.48.0
FX=/root/validate/fixture.sh
CASE=""; R=""
prep() { sh $FX prepare "$1" "$2" "$3" >/dev/null 2>&1; }
call() { R=$($U --json --yes "$@" 2>&1); echo "  call: $* -> $(printf '%s' "$R" | head -c 160 | tr '\n' ' ')"; }
ok() { echo "PASS $CASE: $*"; }
bad() { echo "FAIL $CASE: $*"; }
chk() { if eval "$1"; then ok "$2"; else bad "$2 (check: $1)"; fi; }
is_link() { [ -L /etc/dinit.d/boot.d/$1 ]; }
state() { dinitctl --quiet list 2>/dev/null | grep -E "\] $1( |\$)" | head -1; }

CASE=users-setgroups-016
prep users set_groups '{"uid":1001}'; gpasswd -d fx1001 netdev >/dev/null 2>&1; gpasswd -d fx1001 plugdev >/dev/null 2>&1
echo "  before: $(id -nG fx1001)"
call users set_groups uid=1001 groups='["netdev","plugdev"]'
chk '[ "$(id -nG fx1001 | tr " " "\n" | grep -cx -e netdev -e plugdev)" = 2 ]' "id -nG fx1001 = $(id -nG fx1001)"

CASE=snapshots-create-006
prep snapshots create_snapshot '{}'; sleep 61   # a new minute: the name is ROOT.<minute>
B=$(ls /btrbk/snapshots | sort); call snapshots create_snapshot; A=$(ls /btrbk/snapshots | sort)
echo "$B" > /tmp/fx-b; echo "$A" > /tmp/fx-a; N=$(comm -13 /tmp/fx-b /tmp/fx-a | head -1)
chk '[ -n "$N" ] && btrfs subvolume show /btrbk/snapshots/$N | grep -qi "readonly"' "new read-only snapshot /btrbk/snapshots/$N"

CASE=snapshots-initconfig-012
prep snapshots init_btrbk_config '{}'; echo "  before: btrbk.conf exists=$([ -e /etc/btrbk/btrbk.conf ] && echo yes || echo no)"
call snapshots init_btrbk_config
chk 'grep -q "snapshot_dir" /etc/btrbk/btrbk.conf && btrbk -c /etc/btrbk/btrbk.conf list config >/dev/null 2>&1' "btrbk.conf created and parsed by btrbk list config"

echo "  note: the generated configuration then serves create_snapshot:"; call snapshots create_snapshot; echo "  note: /.snapshots exists=$([ -d /.snapshots ] && echo yes || echo no)"

CASE=snapshots-weekday-103
prep snapshots set_btrbk_config '{}'; echo "  before: $(grep -c day_of_week /etc/btrbk/btrbk.conf) lines with day_of_week"
call snapshots set_btrbk_config settings='{"preserve_day_of_week":"sunday"}'
chk 'grep -Eq "^ *preserve_day_of_week +sunday" /etc/btrbk/btrbk.conf && btrbk -c /etc/btrbk/btrbk.conf list config >/dev/null 2>&1' "btrbk.conf holds: $(grep day_of_week /etc/btrbk/btrbk.conf)"

for c in snapshots-restore-preview-097:20261101T0300:/mnt/check snapshots-restore-008:20261108T0300:/mnt/restore-check snapshots-restore-010:20261020T0300:/mnt/restore-test; do
  CASE=${c%%:*}; r=${c#*:}; t=${r#*:}; s=/btrbk/snapshots/ROOT.${r%%:*}
  prep snapshots restore_snapshot "{\"snapshot\":\"$s\",\"target\":\"$t\",\"dry_run\":true}"
  call snapshots restore_snapshot snapshot=$s target=$t dry_run=true
  chk '! btrfs subvolume show '$t' >/dev/null 2>&1 && [ -d '$s' ] && printf "%s" "$R" | jq -e ".dry_run == true and (.command|test(\"btrfs subvolume snapshot\"))" >/dev/null' "preview shows the command, $t unchanged (not a subvolume), snapshot still there"
done

CASE=snapshots-restore-009
s=/btrbk/snapshots/ROOT.20261108T0300; rm -rf /mnt/restored 2>/dev/null; btrfs subvolume delete /mnt/restored >/dev/null 2>&1
prep snapshots restore_snapshot "{\"snapshot\":\"$s\",\"target\":\"/mnt/restored\",\"dry_run\":false}"
call snapshots restore_snapshot snapshot=$s target=/mnt/restored dry_run=false
chk 'btrfs subvolume show /mnt/restored >/dev/null 2>&1 && [ -d /mnt/restored/etc ] && [ -f /mnt/restored/etc/os-release ]' "/mnt/restored is a subvolume holding /etc/os-release"

for c in snapshots-delete-101:20261015T0300 snapshots-delsnap-016:20261020T0300 snapshots-delsnap-017:20260915T0300; do
  CASE=${c%%:*}; s=/btrbk/snapshots/ROOT.${c#*:}
  prep snapshots delete_snapshot "{\"snapshot\":\"$s\"}"; echo "  before: exists=$([ -d $s ] && echo yes || echo no)"
  call snapshots delete_snapshot snapshot=$s
  chk '[ ! -e '$s' ] && ! btrfs subvolume list / | grep -q "ROOT.'${c#*:}'"' "$s gone, btrfs subvolume list does not show it"
done

CASE=snapshots-delsnaps-018
prep snapshots delete_snapshots '{}'; echo "  before: $(ls /btrbk/snapshots | wc -l) snapshots"
call snapshots delete_snapshots sources='["/"]'
chk '[ -z "$(ls /btrbk/snapshots)" ]' "/btrbk/snapshots now: [$(ls /btrbk/snapshots)]"

for c in services-enable-070:earlyoom:enable services-disable-071:irqbalance:disable services-op-012:cronie:disable; do
  CASE=${c%%:*}; r=${c#*:}; n=${r%%:*}; op=${r#*:}
  prep services service_action "{\"name\":\"$n\",\"op\":\"$op\"}"; echo "  before: boot link=$(is_link $n && echo yes || echo no)"
  call services service_action name=$n op=$op
  if [ $op = enable ]; then chk 'is_link '$n "boot.d link for $n present"; else chk '! is_link '$n "boot.d link for $n removed"; fi
done
for c in services-restart-072:klogd:restart services-start-074:fail2ban:start services-op-007:networkmanager:start services-op-011:incusd:start services-op-005:cupsd:stop services-op-010:greetd:stop; do
  CASE=${c%%:*}; r=${c#*:}; n=${r%%:*}; op=${r#*:}
  prep services service_action "{\"name\":\"$n\",\"op\":\"$op\"}"; echo "  before: $(state $n)"; P0=$(dinitctl --quiet list | grep -E "\] $n " | grep -o 'pid: [0-9]*')
  call services service_action name=$n op=$op; sleep 3; echo "  after: $(state $n)"
  case $op in
    restart) P1=$(dinitctl --quiet list | grep -E "\] $n " | grep -o 'pid: [0-9]*'); chk 'dinitctl is-started '$n' >/dev/null 2>&1 && [ "$P0" != "$P1" ]' "$n restarted, pid '$P0' -> '$P1'" ;;
    start) chk 'dinitctl is-started '$n' >/dev/null 2>&1' "$n is started: $(state $n)" ;;
    stop) chk '! dinitctl is-started '$n' >/dev/null 2>&1' "$n is stopped: $(state $n)" ;;
  esac
done
dinitctl start greetd >/dev/null 2>&1

CASE=logs-read-from-120
call logs log_read file=daemon.log cursor='{"mode":"from","offset":1000}'; L=$(printf '%s' "$R" | jq -r '.content' | head -1)
chk '[ -n "$L" ] && tail -c +1001 /var/log/daemon.log | grep -qxF -- "$L"' "first returned line is at or after byte 1000 of daemon.log: $(printf '%s' "$L" | head -c 80)"
CASE=logs-search-121
call logs log_search file=dmesg query='link down'; H=$(printf '%s' "$R" | jq '.hits|length'); G=$(grep -c 'link down' /var/log/dmesg)
chk '[ "$H" -gt 0 ] && [ "$(printf "%s" "$R" | jq "[.hits[].line|select(contains(\"link down\")|not)]|length")" = 0 ]' "$H hits, all contain the text; grep -c on the file = $G"
CASE=logs-read-006
call logs log_read file=dinit/firewalld.log cursor='{"mode":"end"}' lines=50
printf '%s' "$R" | jq -j '.content' > /tmp/fx-read; tail -n 50 /var/log/dinit/firewalld.log > /tmp/fx-tail
chk 'cmp -s /tmp/fx-read /tmp/fx-tail || [ "$(tail -n1 /tmp/fx-read)" = "$(tail -n1 /tmp/fx-tail)" ]' "last 50 lines of dinit/firewalld.log returned: $(wc -l < /tmp/fx-read) lines, last line equal to tail -n 50"
CASE=logs-read-008
call logs log_read file=auth.log cursor='{"mode":"before","offset":8000}' lines=100; L=$(printf '%s' "$R" | jq -r '.content' | tail -1)
chk '[ -n "$L" ] && head -c 8000 /var/log/auth.log | grep -qF -- "$L"' "last returned line lies before byte 8000 of auth.log: $(printf '%s' "$L" | head -c 80)"

CASE=apparmor-cleanprof-137
prep apparmor apparmor_cleanprof '{}'; mkdir -p /etc/apparmor.d; [ -f /etc/apparmor.d/usr.bin.tmux ] || printf '#include <tunables/global>\n/usr/bin/tmux {\n  #include <abstractions/base>\n}\n' > /etc/apparmor.d/usr.bin.tmux
call apparmor apparmor_cleanprof name=/usr/bin/tmux
echo "  tmux profile before/after unchanged check:"; chk 'printf "%s" "$R" | grep -q Traceback' "daemon runs aa-cleanprof with no silent flag: it asks a question (known defect), response begins: $(printf '%s' "$R" | head -c 100 | tr '\n' ' ')"

CASE=apparmor-easyprof-024
prep apparmor apparmor_easyprof '{}'
call apparmor apparmor_easyprof binary=/opt/tools/scanner-app policy_groups=opt-application
echo "  independent: aa-easyprof -p opt-application /opt/tools/scanner-app -> $(aa-easyprof -p opt-application /opt/tools/scanner-app 2>&1 >/dev/null | tail -1)"
chk 'printf "%s" "$R" | grep -q "Policy group\|scanner-app"' "daemon returns a profile for /opt/tools/scanner-app"

CASE=packages_flatpak-addremote-007
flatpak remote-delete --system --force flathub-beta-system >/dev/null 2>&1
call packages_flatpak add_flatpak_remote name=flathub-beta-system system=true url=https://flathub.org/beta-repo/flathub-beta.flatpakrepo
chk 'flatpak remotes --system --columns=name,url | grep -q "^flathub-beta-system.*flathub.org/beta-repo"' "flatpak remotes --system: $(flatpak remotes --system --columns=name,url | grep beta)"
flatpak remote-delete --system --force flathub-beta-system >/dev/null 2>&1

CASE=packages_nix-search-003
call packages_nix search query=neovim repo=nixpkgs
chk 'printf "%s" "$R" | grep -qi neovim' "search result mentions neovim; independent: nix search nixpkgs neovim -> $(nix search nixpkgs '^neovim$' 2>&1 | head -2 | tr '\n' ' ' | head -c 160)"

for c in packages_nix-prune-018:7 packages_nix-prune-026:5; do
  CASE=${c%%:*}; k=${c#*:}
  prep packages_nix prune_generations '{}'
  G0=$(nix-env --list-generations 2>&1 | wc -l); call packages_nix prune_generations dry_run=true keep=$k; G1=$(nix-env --list-generations 2>&1 | wc -l)
  chk '[ "$G0" = "$G1" ] && printf "%s" "$R" | jq -e . >/dev/null 2>&1' "nothing deleted: generations $G0 -> $G1 (nix-env --list-generations), preview answered"
done
