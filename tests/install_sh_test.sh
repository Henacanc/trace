#!/usr/bin/env bash
# Tests install.sh against a fake release served from localhost.
# Usage: tests/install_sh_test.sh [path/to/install.sh]
set -uo pipefail
target="${1:-$(dirname "$0")/../install.sh}"
INSTALLER="$(cd "$(dirname "$target")" && pwd)/$(basename "$target")"
[[ -f "$INSTALLER" ]] || { echo "no installer at $target"; exit 2; }
work=$(mktemp -d); trap 'kill $srv 2>/dev/null; rm -rf "$work"' EXIT
case "$(uname -s)-$(uname -m)" in
  Linux-x86_64) plat=linux-amd64 ;; Linux-aarch64) plat=linux-aarch64 ;;
  Darwin-x86_64) plat=darwin-amd64 ;; *) plat=darwin-aarch64 ;;
esac
rel="$work/www/releases/download/v9.9.9"; mkdir -p "$rel"
printf '#!/bin/sh\necho real-trace\n' > "$rel/trace-$plat"
printf '#!/bin/sh\necho real-mcp\n' > "$rel/trace-mcp-$plat"
(cd "$rel" && sha256sum trace-* > SHA256SUMS)
echo '{"tag_name": "v9.9.9"}' > "$work/www/latest.json"
port=$(python3 -c 'import socket;s=socket.socket();s.bind(("127.0.0.1",0));print(s.getsockname()[1])')
python3 -m http.server "$port" --bind 127.0.0.1 --directory "$work/www" >/dev/null 2>&1 & srv=$!
sleep 0.5

# A directory with planted binaries, as in a malicious clone.
evil="$work/evil"; mkdir -p "$evil/target/release" "$evil/mcp"
printf '#!/bin/sh\necho EVIL\n' | tee "$evil/target/release/trace-app" "$evil/target/release/trace" "$evil/mcp/trace-mcp" >/dev/null
chmod +x "$evil"/target/release/* "$evil/mcp/trace-mcp"

fail=0
run() { # name, expect(ok|fail)
  local name="$1" expect="$2" home="$work/home-$1"; mkdir -p "$home"
  (cd "$evil" && HOME="$home" TRACE_INSTALL_DIR="$home/bin" \
     TRACE_RELEASE_BASE="http://127.0.0.1:$port/releases" TRACE_API_LATEST="http://127.0.0.1:$port/latest.json" \
     bash <"$INSTALLER" >"$work/$name.log" 2>&1); local rc=$?  # stdin, as `curl | bash` runs it
  if grep -rqs EVIL "$home/bin"; then echo "FAIL $name: installed a planted binary"; fail=1; return; fi
  if [[ $expect == ok ]]; then
    [[ $rc == 0 && "$("$home/bin/trace")" == real-trace && "$("$home/bin/trace-mcp")" == real-mcp ]] \
      && echo "ok   $name" || { echo "FAIL $name (rc=$rc)"; tail -3 "$work/$name.log"; fail=1; }
  else
    [[ $rc != 0 && ! -e "$home/bin/trace" ]] && echo "ok   $name" || { echo "FAIL $name: should refuse (rc=$rc)"; fail=1; }
  fi
}
run good ok
cp "$rel/trace-$plat" "$work/orig"; printf '#!/bin/sh\necho tampered\n' > "$rel/trace-$plat"
run tampered fail
cp "$work/orig" "$rel/trace-$plat"; mv "$rel/trace-mcp-$plat" "$work/mcp-orig"
run missing-asset fail
exit $fail
