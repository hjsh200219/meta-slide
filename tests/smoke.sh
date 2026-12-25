#!/bin/bash
# 빌드한 실행 파일과 Git Bash 실행기를 같은 시험 입력으로 확인한다.
set -euo pipefail
target=${1:?target}
root=$(cd "$(dirname "$0")/.." && pwd -P)
exe=meta-slide
if [[ "$target" == x86_64-pc-windows-msvc ]]; then exe=meta-slide.exe; fi
binary="$root/cli/target/$target/release/$exe"
work=$(mktemp -d "${TMPDIR:-/tmp}/meta-slide.XXXXXXXX")
trap 'rm -rf "$work"' EXIT
cd "$work"
export META_SLIDE_ROOT="$root" META_PLUGIN_ROOT="$root" META_SLIDE_HISTORY="$work/history.jsonl"
# --check는 환경변수의 출처만 읽는다. CI에서는 OS 키 저장소나 API를 쓰지 않는다.
export JEV_API_KEY=fixture-only-0123456789
cat > outline.md <<'OUTLINE'
---
title: 수업 자료
intent: 설치 확인
---
# 오늘의 실습
## 첫 덱 완성 {summary}
- 실행 파일과 자료 확인
OUTLINE

"$binary" templates --json > templates.json
"$binary" pick outline.md --no-jev --json > pick.json
template=$(jq -er '.template' pick.json | tr -d '\r')
jq -e --arg id "$template" 'has($id)' templates.json
"$binary" outline outline.md --template "$template" --json > outline.json
jq -e '(.slides | length) == 1 and (.mapping | length) == 1' outline.json
"$binary" new deck --template "$template"
test -s deck/deck.html
jq -e --arg id "$template" '.template == $id' deck/meta-slide.json
"$binary" setup --check

# 실제 설치된 브라우저로 한 장만 캡처한다. 외부 웹 서체가 필요 없는 시험용 문서다.
jq -er '"<!doctype html><meta charset=utf-8><section><h1>" + (.slides[0].headline | @html) + "</h1></section>"' outline.json > one.html
"$binary" shots one.html --out shots --json > report.json
jq -e '(.shots | length) == 1 and (.slides | length) == 1' report.json
test -s shots/slide-01.png
test -s shots/sheet.png

if [[ "$exe" == meta-slide.exe ]]; then
    export XDG_CACHE_HOME="$work/test cache"
    version=$(jq -er '.version' "$root/.claude-plugin/plugin.json" | tr -d '\r')
    cache="$XDG_CACHE_HOME/meta-slide/bin/$version/$target"
    mkdir -p "$cache"
    cp "$binary" "$cache/$exe"
    unset META_SLIDE_ROOT META_PLUGIN_ROOT
    # 캐시 선택이 실패해도 릴리스를 받거나 다른 바이너리를 빌드하지 않는다.
    mkdir no-network
    for tool in curl cargo; do
        printf '#!/bin/bash\nexit 1\n' > "no-network/$tool"
        chmod +x "no-network/$tool"
    done
    PATH="$work/no-network:$PATH" bash "$root/bin/meta-slide" templates --json > cached.json
    cmp templates.json cached.json
fi
