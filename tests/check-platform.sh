#!/bin/bash
# 각 빌드 이미지에 설치된 도구로 릴리스 실행 파일의 호환성을 검사한다.
set -euo pipefail
target=${1:?target}
binary=${2:?binary}
case "$target" in
    x86_64-pc-windows-msvc)
        # Git Bash에서 Visual Studio 개발자 셸 없이 PE의 직접·지연 로드 목록을 읽는다.
        reader=$(command -v llvm-readobj || printf '%s' '/c/Program Files/LLVM/bin/llvm-readobj.exe')
        imports=$("$reader" --coff-imports "$binary" | tr -d '\r')
        grep -Ei '^[[:space:]]*Name: .*\.dll$' <<< "$imports"
        if grep -Eiq '^[[:space:]]*Name: (vcruntime|msvcp|concrt|vcomp|vccorlib)14[0-9][[:alnum:]_]*\.dll$' <<< "$imports"; then
            echo 'VC++ 재배포 패키지 의존성을 발견했습니다. crt-static 설정을 확인하세요.' >&2
            exit 1
        fi
        ;;
    *-apple-darwin)
        minimum=$(xcrun vtool -show-build "$binary" | awk '$1 == "minos" { print $2 }')
        echo "Mach-O minos $minimum"
        [[ "$minimum" == "${MACOSX_DEPLOYMENT_TARGET:?}" || "$minimum" == "$MACOSX_DEPLOYMENT_TARGET.0" ]]
        ;;
    x86_64-unknown-linux-gnu)
        highest=$(readelf --version-info "$binary" | grep -oE 'GLIBC_[0-9]+(\.[0-9]+)+' | sort -Vu | tail -1)
        echo "최고 요구 버전 $highest"
        [[ "$(printf '%s\n' "$highest" GLIBC_2.35 | sort -V | tail -1)" == GLIBC_2.35 ]]
        ;;
    *) echo "지원하지 않는 대상 $target" >&2; exit 1 ;;
esac
