#!/bin/sh
# Acceptance with the real model servers (docs/designs/launcher-and-windows.md, section 7 step 5).
#
#   tests/acceptance/launch.sh            build both packages from HEAD, then run the checks
#   FA_SKIP_BUILD=1 tests/acceptance/launch.sh   run the checks on the packages already built
#
# Outer part (on this machine): rebuilds `llama.cpp` and `feralos-assistant` from the committed
# HEAD in the build image fa-launch-builder:3.24 (kept, the script reuses it), with the build kit's
# build.sh and the kit's throwaway signing key, then runs the inner part in a fresh alpine:3.24
# container fa-launch-accept with the real model files mounted read-only. Prints one line per check;
# exits 0 only when every check passed. The container is removed on exit.
# Cores: podman here has no cgroup delegation, so --cpus does not work; `taskset` (installed in the
# containers) pins the work to the processors in FA_CPUS (default 12-17), the jobs to 6.
set -u
here=$(cd "$(dirname "$0")" && pwd)

if [ "${1:-}" != inner ]; then
	repo=$(git -C "$here" rev-parse --show-toplevel)
	kit=${FA_KIT:-$HOME/Backups/claude-jobs/feralos-assistant/launcher-pkg}
	work=${FA_WORK:-$HOME/Backups/claude-jobs/feralos-assistant/launch-accept}
	models=${FA_MODELS:-$(dirname "$(git -C "$repo" rev-parse --path-format=absolute --git-common-dir)")/models}
	cpus=${FA_CPUS:-12-17}
	export FA_CPUS=$cpus
	trap 'podman rm -f fa-launch-accept fa-launch-build >/dev/null 2>&1' EXIT
	# the model files named by packaging/models.toml, found by the name it gives them
	chat=$models/$(awk -F'"' '$1 ~ /^file/ && ++n == 1 { print $2 }' "$repo/packaging/models.toml")
	emb=$models/$(awk -F'"' '$1 ~ /^file/ && ++n == 2 { print $2 }' "$repo/packaging/models.toml")
	[ -f "$chat" ] && [ -f "$emb" ] || { echo "FAIL model files not found: $chat $emb"; exit 1; }

	if [ -z "${FA_SKIP_BUILD:-}" ]; then
		[ -z "$(git -C "$repo" status --porcelain)" ] || echo "note: the packages are built from the committed HEAD, not from the uncommitted changes"
		podman image exists fa-launch-builder:3.24 || podman build -q -t fa-launch-builder:3.24 - <"$kit/Dockerfile" >/dev/null || exit 1
		mkdir -p "$work/distfiles" "$work/recipe-out" "$work/packages" "$work/abuild"
		rm -rf "$work/packages/feralos"
		cp -n "$kit"/distfiles/llama.cpp-* "$work/distfiles/"
		cp "$kit"/abuild/-*.rsa* "$work/abuild/"
		printf 'PACKAGER_PRIVKEY="/home/builder/.abuild/%s"\nJOBS=6\nMAKEFLAGS=-j6\n' "$(basename "$(ls "$kit"/abuild/-*.rsa)")" >"$work/abuild/abuild.conf"
		sed 's/CARGO_BUILD_JOBS=8/CARGO_BUILD_JOBS=6/' "$kit/build.sh" >"$work/build.sh"
		# the two source archives of the recipe, from the commits (git archive is deterministic)
		ver=$(sed -n 's/^pkgver=//p' "$repo/packaging/feralos-assistant/APKBUILD")
		urs=$(sed -n 's/^_ursine=//p' "$repo/packaging/feralos-assistant/APKBUILD")
		git -C "$repo" archive --prefix="feralos-assistant-$ver/" -o "$work/distfiles/feralos-assistant-$ver.tar.gz" HEAD || exit 1
		git -C "$repo/vendor/ursine" archive --prefix="ursine-$urs/" -o "$work/distfiles/ursine-$urs.tar.gz" "$urs" || exit 1
		echo "build: llama.cpp and feralos-assistant (several minutes)"
		podman run --rm --name fa-launch-build --userns=keep-id:uid=1000,gid=1000 \
			-v "$repo/packaging:/recipes:ro" -v "$kit/feralos.rsa.pub:/feralos.pub:ro" \
			-v "$work/abuild:/home/builder/.abuild" -v "$work/distfiles:/var/cache/distfiles" \
			-v "$work/recipe-out:/recipe-out" -v "$work/packages:/home/builder/packages" \
			-v "$work/build.sh:/build.sh:ro" fa-launch-builder:3.24 sh -c "sudo apk add -q util-linux-misc && exec taskset -c $cpus sh /build.sh" >"$work/build.log" 2>&1 \
			|| { tail -n 30 "$work/build.log"; echo "FAIL build (log: $work/build.log)"; exit 1; }
		echo "build: done (log: $work/build.log)"
	fi

	podman run --rm --name fa-launch-accept -e FA_CPUS="$cpus" \
		-v "$work/packages:/repo:ro" -v "$work/abuild:/key:ro" -v "$kit/feralos.rsa.pub:/feralos.pub:ro" \
		-v "$chat:/usr/share/feralos-assistant/models/chat.gguf:ro" \
		-v "$emb:/usr/share/feralos-assistant/models/embedding.gguf:ro" \
		-v "$here/launch.sh:/launch.sh:ro" alpine:3.24 sh /launch.sh inner
	exit $?
fi

# ---- inner part: root in a fresh alpine:3.24 container -------------------------------------
[ -n "${FA_PINNED:-}" ] || { apk add -q util-linux-misc >/dev/null && FA_PINNED=1 exec taskset -c "${FA_CPUS:-12-17}" sh /launch.sh inner; }
fails=0
pass() { echo "PASS $1"; }
fail() { echo "FAIL $1"; fails=$((fails + 1)); }
# check NAME CONDITION: the condition is shell text run in this shell
check() { if eval "$2"; then pass "$1"; else fail "$1"; fi; }
# as USER COMMAND: the command as that user, with a runtime folder of the user's own
as() { u=$1; shift; su "$u" -c "export XDG_RUNTIME_DIR=/run/user/$u; $*"; }
servers() { pidof llama-server | wc -w; }

cp /key/*.rsa.pub /etc/apk/keys/
cp /feralos.pub /etc/apk/keys/feralos.rsa.pub
echo "https://skea999.github.io/feralos-aports/feralos-aports" >>/etc/apk/repositories
echo "/repo/feralos" >>/etc/apk/repositories
apk update -q && apk add -q feralos-assistant curl >/dev/null || { echo "FAIL install"; exit 1; }
for u in ada bob; do
	adduser -D $u
	mkdir -p /run/user/$u && chown $u /run/user/$u && chmod 700 /run/user/$u
done
check "the packages install: our llama-server, version 1.0.0" \
	'apk info -W /usr/bin/llama-server | grep -q "llama.cpp-989" && llama-server --version 2>&1 | grep -q "version: 1.0.0"'

# the real files against the hashes the package ships
out=$(as ada "assistant models check" 2>&1); code=$?
check "assistant models check accepts the real files (exit 0: $(echo "$out" | tr '\n' ' '))" '[ $code = 0 ]'

# scenario 1: nothing runs; the bare command starts the service, shows progress, then answers
check "nothing runs at first (status exits 3)" 'as ada "assistant status" >/dev/null 2>&1; [ $? = 3 ]'
# line 1 is a request with an action in it: only the real language model proposing it and the real embedding
# model ranking it leads to the question for the password (ursine itself is not in this container); the
# empty line drops that question; "hello" has no action, which is the model's answer too
as ada "printf 'how much disk space is free\n\nhello\n' | assistant" >/tmp/first.out 2>&1; code=$?
echo "---- the bare command printed:"; cat /tmp/first.out; echo "----"
check "the bare command exits 0" '[ $code = 0 ]'
check "progress: the embedding model, then the language model, ready" \
	'grep -n "ready" /tmp/first.out | head -2 | tr "\n" " " | grep -q "embedding model is ready.*language model is ready\|language model is ready.*embedding model is ready"'
opening=$(grep -n "Say cancel" /tmp/first.out | head -1 | cut -d: -f1)
check "the opening screen follows the progress lines" '[ -n "$opening" ] && [ "$opening" -gt "$(grep -n ready /tmp/first.out | tail -1 | cut -d: -f1)" ]'
check "the first line gets the real model's answer: an action found, so ursine's password is asked" 'sed "1,${opening:-0}d" /tmp/first.out | grep -q "Password of ada for ursine:"'
check "the line with no action gets the answer that says so" 'sed "1,${opening:-0}d" /tmp/first.out | grep -q "ursine has no action for that"'
st=$(as ada "assistant status" 2>&1); scode=$?
check "status: both servers ready" '[ $scode = 0 ] && echo "$st" | grep -q "chat model: chat.gguf (ready" && echo "$st" | grep -q "embedding model: embedding.gguf (ready"'
check "one pair of servers runs" '[ "$(servers)" = 2 ]'

# the model servers are closed: socket files and a key, no loopback port
dir=/run/user/ada/feralos-assistant
check "the folder is 0700, the sockets and the key are the user's alone" \
	'[ "$(stat -c %a $dir)" = 700 ] && [ "$(stat -c %a $dir/model.key)" = 600 ] && ls $dir/chat.sock $dir/embedding.sock >/dev/null && [ "$(stat -c %U $dir/model.key)" = ada ]'
check "no process listens on a network port" '[ -z "$(netstat -ltn 2>/dev/null | grep -E "^tcp")" ]'
key=$(cat $dir/model.key)
for s in chat embedding; do
	nokey=$(as ada "curl -s -o /dev/null -w %{http_code} --unix-socket $dir/$s.sock http://x/v1/models")
	withkey=$(as ada "curl -s -o /dev/null -w %{http_code} -H 'Authorization: Bearer $key' --unix-socket $dir/$s.sock http://x/v1/models")
	health=$(as ada "curl -s -o /dev/null -w %{http_code} --unix-socket $dir/$s.sock http://x/health")
	check "the $s server refuses a request without the key (got $nokey), answers with it (got $withkey), health is public (got $health)" \
		'[ "$nokey" = 401 ] && [ "$withkey" = 200 ] && [ "$health" = 200 ]'
	wrong=$(as ada "curl -s -o /dev/null -w %{http_code} -H 'Authorization: Bearer wrong' --unix-socket $dir/$s.sock http://x/v1/models")
	check "the $s server refuses a wrong key (got $wrong)" '[ "$wrong" = 401 ]'
done

# the peer check: bob cannot reach ada's service, sockets or key, at the folder and at the socket
bobs=$(as bob "assistant --socket $dir/service.sock status" 2>&1); bcode=$?
check "bob: status on ada's socket does not reach it (exit $bcode)" '[ $bcode != 0 ] && ! echo "$bobs" | grep -q "is running"'
check "bob cannot read ada's key" '! as bob "cat $dir/model.key" >/dev/null 2>&1'
check "bob cannot list ada's folder" '! as bob "ls $dir" >/dev/null 2>&1'
check "bob cannot reach a model socket" '! as bob "curl -s --unix-socket $dir/chat.sock http://x/health" >/dev/null 2>&1'
# open every folder to bob: the socket's own mode and the check of the connecting user still hold
chmod 755 /run/user/ada $dir
check "folder opened to bob: he lists it but cannot read the key" 'as bob "ls $dir" >/dev/null 2>&1 && ! as bob "cat $dir/model.key" >/dev/null 2>&1'
bobs=$(as bob "assistant --socket $dir/service.sock status" 2>&1); bcode=$?
check "folder opened: the service socket still refuses bob (exit $bcode)" '[ $bcode != 0 ] && ! echo "$bobs" | grep -q "is running"'
check "folder opened: the model sockets still refuse bob" '! as bob "curl -s --unix-socket $dir/chat.sock http://x/health" >/dev/null 2>&1 && ! as bob "curl -s --unix-socket $dir/embedding.sock http://x/health" >/dev/null 2>&1'
chmod 777 $dir/service.sock
bobs=$(as bob "assistant --socket $dir/service.sock status" 2>&1); bcode=$?
check "even with the socket file open to everyone, the service closes bob's connection (exit $bcode)" '[ $bcode != 0 ] && ! echo "$bobs" | grep -q "is running"'
chmod 600 $dir/service.sock; chmod 700 /run/user/ada $dir
check "ada still reaches her service" 'as ada "assistant status" >/dev/null 2>&1'

# no llama-server outlives a service killed with the kill signal
svc=$(pidof assistant | tr ' ' '\n' | while read -r p; do tr '\0' ' ' </proc/$p/cmdline | grep -q serve && echo $p; done | head -1)
old=$(pidof llama-server)
check "found the service process ($svc) with its servers ($old)" '[ -n "$svc" ] && [ "$(echo $old | wc -w)" = 2 ]'
kill -9 "$svc"
check "after the kill signal the servers are left running (the failure the check guards against)" '[ "$(servers)" = 2 ]'
as ada "assistant start" >/tmp/second.out 2>&1; code=$?
check "start again exits 0 ($(tail -n 1 /tmp/second.out))" '[ $code = 0 ]'
check "one pair runs, not two ($(servers) servers)" '[ "$(servers)" = 2 ]'
check "none of the old servers is left" '(for p in $old; do [ -d /proc/$p ] && exit 1; done; exit 0)'
st=$(as ada "assistant status" 2>&1)
check "status: both ready after the restart" 'echo "$st" | grep -q "chat model: chat.gguf (ready" && echo "$st" | grep -q "embedding model: embedding.gguf (ready"'

# stop: returns, status exits 3, no server and no socket file is left
as ada "assistant stop" >/tmp/stop.out 2>&1; code=$?
check "stop exits 0 ($(cat /tmp/stop.out))" '[ $code = 0 ]'
as ada "assistant status" >/dev/null 2>&1; scode=$?
check "status exits 3 after stop" '[ $scode = 3 ]'
check "no llama-server is left" '[ "$(servers)" = 0 ]'
check "the service socket file is gone" '[ ! -e $dir/service.sock ]'
# the sockets of the servers, the key and the process records go with the service; only the lock file stays
check "the service folder holds only the lock file after stop ($(ls $dir | tr '\n' ' '))" '[ "$(ls $dir)" = service.lock ]'

echo "---- the service's log:"; cut -c1-200 /home/ada/.local/state/feralos-assistant/service.log
if [ $fails = 0 ]; then echo "ALL CHECKS PASSED"; else echo "$fails CHECK(S) FAILED"; exit 1; fi
