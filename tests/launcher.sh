#!/bin/bash
# Bash 실행기와 같은 셸에서 로컬 HTTPS, 캐시와 소스 빌드를 시험한다.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd -P)
test -x "$root/bin/meta-slide" || { echo "bin/meta-slide 실행 파일이 없습니다." >&2; exit 1; }
tmp=$(mktemp -d "${TMPDIR:-/tmp}/launcher.XXXXXXXX")
cleanup_launcher_test() {
    if [[ -n ${server:-} ]]; then kill "$server" 2>/dev/null || true; wait "$server" 2>/dev/null || true; fi
    rm -rf "$tmp"
}
trap cleanup_launcher_test EXIT
export HOME="$tmp/home folder" XDG_CACHE_HOME="$tmp/test cache"
plugin="$tmp/plugin dir"
mkdir -p "$plugin/bin" "$plugin/.claude-plugin" "$plugin/cli" "$HOME" "$tmp/tools" "$tmp/site"
cp "$root/bin/meta-slide" "$plugin/bin"
launcher="$plugin/bin/meta-slide"
printf '{"name":"meta-slide","version":"9.8.7"}\n' > "$plugin/.claude-plugin/plugin.json"
REAL_CURL=$(command -v curl)
export REAL_CURL SITE="$tmp/site" LOG="$tmp/log"
cd "$tmp/site"
openssl req -new -x509 -newkey rsa:2048 -nodes -keyout "$tmp/key" -out "$tmp/cert" -days 1 \
    -subj /CN=localhost -addext 'subjectAltName=DNS:localhost' >/dev/null 2>&1
export PORT=$((22000 + RANDOM))
openssl s_server -accept "127.0.0.1:$PORT" -key "$tmp/key" -cert "$tmp/cert" -WWW -quiet >"$tmp/tls.log" 2>&1 &
server=$!
sleep 1
kill -0 "$server"
cd "$tmp"
cat > tools/curl <<'CURL'
#!/bin/bash
set -eu
echo "curl $*" >>"$LOG"
[[ "$1" == -q && "$PWD" -ef "$SITE/../plugin dir" ]] || exit 92
[[ "$*" == *"--proto =https"* && "$*" == *"--proto-redir =https"* ]] || exit 90
args=()
for arg in "$@"; do
    case "$arg" in
        https://github.com/hjsh200219/meta-slide/releases/download/v9.8.7/*) arg="https://localhost:$PORT/${arg##*/}";;
        http*://*) exit 91;;
    esac
    args+=("$arg")
done
[[ -z ${OFFLINE:-} ]] || exit 7
exec "$REAL_CURL" --noproxy '*' --cacert "$SITE/../cert" "${args[@]}"
CURL
cat > tools/cargo <<'CARGO'
#!/bin/bash
set -eu
echo cargo >>"$LOG"
[[ "$*" == *"build --release --locked"* && -n "$CARGO_TARGET_DIR" ]]
mkdir -p "$CARGO_TARGET_DIR/release"
cp "$SITE/meta-slide" "$CARGO_TARGET_DIR/release/meta-slide"
CARGO
cat > tools/uname <<'UNAME'
#!/bin/bash
if [[ "$1" == -s ]]; then echo "${TEST_OS:-Linux}"; else echo "${TEST_ARCH:-x86_64}"; fi
UNAME
cat > site/meta-slide <<'APP'
#!/bin/bash
[[ "$1" == fonts && "$2" == '한글 인자' && -f "$META_SLIDE_ROOT/.claude-plugin/plugin.json" ]] || exit 19
echo OK
exit "${STATUS:-0}"
APP
chmod +x tools/* site/meta-slide
cp site/meta-slide site/meta-slide.exe
export PATH="$tmp/tools:$PATH"
(cd site
 for target in x86_64-unknown-linux-gnu aarch64-apple-darwin x86_64-apple-darwin; do
    tar -czf "meta-slide-$target.tar.gz" meta-slide
 done
 zip -q meta-slide-x86_64-pc-windows-msvc.zip meta-slide.exe
 shasum -a 256 -- *.tar.gz *.zip > SHA256SUMS)
run_launcher(){
    local rc=0
    "$launcher" fonts '한글 인자' >out 2>err || rc=$?
    if [[ "$rc" != "$1" ]]; then cat err >&2; echo "기대 $1 실제 $rc" >&2; exit 1; fi
    if [[ "$rc" == 1 ]]; then [[ ! -s out ]]; else [[ $(cat out) == OK ]]; fi
}
cat > curl <<'FAKE'
#!/bin/bash
echo 'caller curl' >> "$LOG"
exit 99
FAKE
chmod +x curl
PATH=".:$PWD::$PATH" run_launcher 0
[[ $(wc -l <log) -eq 2 && $(grep -c 'v9.8.7' log) == 2 ]]
STATUS=7 OFFLINE=1 run_launcher 7
[[ $(wc -l <log) -eq 2 ]]
TEST_OS=Darwin TEST_ARCH=arm64 run_launcher 0
TEST_OS=Darwin TEST_ARCH=x86_64 run_launcher 0
TEST_OS=MINGW64_NT-10.0 run_launcher 0
[[ $(wc -l <log) -eq 8 ]]
rm -rf "$XDG_CACHE_HOME"
cp site/SHA256SUMS original
cat original >>site/SHA256SUMS
run_launcher 1
grep -q SHA256 err
grep -v 'linux-gnu' original >site/SHA256SUMS
run_launcher 1
grep -q SHA256 err
cp original site/SHA256SUMS
echo modified >> site/meta-slide-x86_64-unknown-linux-gnu.tar.gz
run_launcher 1
grep -q SHA256 err
if grep -q cargo log; then echo '검증 실패 뒤 cargo가 실행됐습니다.' >&2; exit 1; fi
OFFLINE=1 run_launcher 0
[[ $(grep -c cargo log) == 1 ]]
OFFLINE=1 run_launcher 0
[[ $(grep -c cargo log) == 1 ]]
rm -rf "$XDG_CACHE_HOME"
mkdir no-cargo
for tool in bash dirname readlink sed uname mkdir mktemp rm cat curl awk cut; do ln -s "$(command -v "$tool")" "no-cargo/$tool"; done
PATH="$tmp/no-cargo" OFFLINE=1 run_launcher 1
grep -q 'rustup.rs' err
echo '실행기 통과 — 네 대상 HTTPS, 버전 캐시, 종료 코드, 변조 거절, 오프라인 빌드, 설치 안내'
