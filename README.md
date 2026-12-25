# meta-slide

발표 자료를 사내 「전략적 Presentation 기법」 원칙대로 만드는 Claude Code 플러그인입니다. 개요(시놉)만 쓰면 Jev 가 내용에 맞는 **템플릿 → 인포그래픽 여부 → 인포그래픽 → 색 체계 → 한글 서체**를 고르고, 덱을 만든 뒤 장마다 캡처해 자동 검사합니다.

```bash
bin/meta-slide      # 인자 없이 → 템플릿·인포그래픽·색·서체 갤러리를 로컬 브라우저로 연다
```

> 공개 repo입니다(2026-11-10 공개 전환). 원칙 요약(`data/principles.md`)은 사내 「전략적 Presentation 기법」 Keynote를 요약한 것입니다.

## 목차

- [설치](#설치)
- [처음 한 번 — Jev 키 저장](#처음-한-번--jev-키-저장)
- [빠른 시작](#빠른-시작)
- [로컬 갤러리](#로컬-갤러리)
- [명령 모음](#명령-모음)
- [Windows 에서 쓰기](#windows-에서-쓰기)
- [외부 전송](#외부-전송)
- [출처·라이선스](#출처라이선스)
- [시험·자료 다시 만들기](#시험자료-다시-만들기)

## 설치

릴리스 실행 파일의 최소 환경은 다음과 같습니다.

- macOS는 Apple Silicon(arm64) 11.0 이상, Intel(x64) 10.15 이상입니다.
- Windows x64는 VC++ 런타임을 정적으로 연결합니다. 별도의 Visual C++ 재배포 패키지를 설치할 필요가 없습니다. 실행기는 Git Bash에서 사용합니다.
- Linux x64는 Ubuntu 22.04에서 빌드하며 glibc 2.35 이상이 필요합니다.

캡처를 쓰려면 해당 운영체제에서 실행할 수 있는 Chrome, Edge 또는 Chromium이 있어야 합니다.

```bash
claude plugin marketplace add hjsh200219/meta-slide
claude plugin install meta-slide@meta-slide
```

| 필요한 것 | 어디에 | 없으면 |
|---|---|---|
| Bash 3.2 이상, curl, tar, shasum 또는 sha256sum | 첫 실행과 새 버전 설치 | Windows에서는 Git Bash와 unzip을 사용합니다 |
| git(공개 repo라 GitHub 로그인·협업자 권한 불필요) | 설치 | `git ls-remote https://github.com/hjsh200219/meta-slide.git` 로 확인 |
| Jev(TypeSafe) API 키 | `pick`·`outline --jev`(Jev 가 고르기) | `--no-jev` 로 기본값만 — [키 저장](#처음-한-번--jev-키-저장) |
| Chrome, Edge 또는 Chromium | `shots`와 화면 QA | 브라우저를 설치하거나 `META_SLIDE_BROWSER`에 실행 파일의 절대 경로를 지정하세요 |
| Rust stable과 빌드 도구 | 릴리스를 내려받을 수 없을 때만 | [rustup](https://rustup.rs)으로 설치하세요 |
| Tailscale | `--local`(SSH 로 붙은 내 PC 에서 갤러리 보기) | `--local` 만 안 됨 |

- 업데이트: `claude plugin update meta-slide@meta-slide` → 떠 있는 세션은 `/reload-plugins`
- 덱은 웹 서체 CSS 를 인터넷에서 불러옵니다(fonts.googleapis.com · cdn.jsdelivr.net).

### 0.5.x에서 업데이트하기

1. `claude plugin update meta-slide@meta-slide`를 실행하고 Claude Code에서 `/reload-plugins`를 입력합니다.
2. 직접 실행하는 명령과 자동화의 시작 부분을 `bin/meta-slide`로 바꿉니다. 기존 덱, 갤러리 캐시, 이력과 Jev 키를 그대로 씁니다. `bin/meta-slide setup --check`로 키 위치를 확인할 수 있습니다.
3. 캡처에는 설치된 Chrome, Edge 또는 Chromium을 씁니다. 매번 임시 프로필을 만들고 닫습니다. 기존 Python 가상 환경과 Playwright, Pillow는 더 이상 필요하지 않습니다.

`plugin.json`의 버전과 플랫폼이 같은 실행 파일이 캐시에 있으면 오프라인에서도 시작합니다. 기본 위치는 `~/.cache/meta-slide/bin/`입니다. `XDG_CACHE_HOME`을 지정하면 그 아래에 저장합니다. 첫 실행에는 GitHub의 해당 버전 릴리스와 SHA256SUMS를 HTTPS로 받아 대조합니다. 검증에 실패하면 실행을 중단합니다. 다운로드가 불가능하면 Cargo로 빌드합니다. 웹 서체와 Jev에는 별도로 인터넷이 필요합니다.

실행 파일만 다른 위치로 옮겼다면 `META_SLIDE_ROOT`에 `skills/meta-slide/data`가 들어 있는 플러그인 루트 경로를 지정하세요. `bin/meta-slide`로 실행하면 이 경로가 자동으로 설정됩니다.

## 처음 한 번 — Jev 키 저장

Claude Code 에서 `/meta-slide:setup`, 또는 터미널에서:

```bash
bin/meta-slide setup            # 키 입력(화면에 안 보임) → Jev 1회 확인 → 저장
bin/meta-slide setup --check    # 어디서 읽는지만(값은 안 찍음)
bin/meta-slide setup --force    # 새 키로 바꾸기 · --forget 지우기
```

- 저장 위치: macOS 키체인(서비스 `typesafe-jev`) · Windows 자격 증명 관리자(`typesafe-jev/JEV_API_KEY`) · 그 밖 `~/.config/typesafe-jev/key`(0600).
- 키는 환경변수 `JEV_API_KEY` → 위 저장소 → 설치 폴더의 `skills/.env` → `~/workspace/.env` 순서로 읽습니다. 명령을 실행한 폴더에서 설정 파일을 찾지 않습니다.
- **meta-motion 과 같은 저장소**라 한 번 저장하면 두 플러그인 모두 씁니다. meta-slide 는 Jev 키만 씁니다(Fish Audio 키는 meta-motion 내레이션용이라 여기서는 묻지 않습니다).
- 키는 채팅에 붙여 넣지 마세요. Claude 가 실행하면 OS 입력 창이 뜹니다. SSH 로 붙어 있으면 창이 원격 화면에 뜨므로 그 SSH 터미널에서 직접 실행하세요.
- 키 발급: https://typesafe.ai (사내는 관리자에게 받습니다).

## 빠른 시작

| 하고 싶은 일 | 이렇게 |
|---|---|
| 템플릿·인포그래픽 둘러보기 | `bin/meta-slide` (또는 `/meta-slide` 를 인자 없이) |
| 원고(스크립트)에서 시작 | 「이 원고로 슬라이드 만들어줘」 — Jev 가 시놉시스 전략(50종) 고르기 → 그 장 구성대로 개요 → 아래 순서 |
| 발표 자료 만들기 | 「신사업 보고 슬라이드 만들어줘」 — 개요 점검 → 다섯 가지 고르기 → 덱 → 캡처 검사 |
| SSH 로 붙어 있는데 내 PC 에서 보기 | `/meta-slide --local` |
| 키 없이 만들기 | 「…슬라이드, Jev 없이」 → `--no-jev` 기본값(어두운 `broadside`, 밝은 바탕은 `blue-professional`) |

| 고르는 것 | 후보 | 어떻게 |
|---|---|---|
| ⓪ 시놉시스 전략 | 50종 — 컨설팅·광고·키노트·투자·보고·제안·교육·학술·스토리·카피 공식·속도형·명연설·세미나 | Jev choice — 원고의 목적·청중·재료·형식으로. 장 구성(비트)·헤드라인 문체·점검 기준이 정해진다 |
| ① 덱 템플릿 | 231종 — 인터넷 MIT 230 + 자체 브로셔 1 | Jev choice — 많으면 묶음 예선 → 결승 |
| ② 인포그래픽으로 보여 줄지 | 장마다 | Jev noul 0.6 이상 · 표지·간지·한 문장·요약은 제외 |
| ③ 인포그래픽 | AntV Infographic 265종(276종 중 한글 렌더 검사 통과분) + 직접 그린 도식 10계열(AntV 에 없는 벤·폭포·꺾은선·기울기·레이더·트리맵·간트·레이어·피시본·히트맵) | Jev choice — 계열 → 모양. 직접 그린 도식은 Claude 가 `diagram` 규약대로 SVG 로 그린다 |
| ④ 색 체계 | 161종 + 색 조합 637종 + 템플릿 원래 색 | Jev choice — 템플릿과 같은 바탕 밝기, 대비 기준 통과분만 |
| ⑤ 한글 서체 | 17종(제목·본문) | Jev choice — 템플릿 영문 서체 성격에 맞춰 |

원칙 정본은 `skills/meta-slide/data/principles.md`(사내 Keynote PDF 373쪽 요약, 쪽 번호 포함)입니다. 프리젠터 의도 파악 → 간지로 전체 구도 → 1 slide 1 idea → 핵심이 둘 이상이면 도식화 → 마지막에 요약, 단색 + 포인트, 흑백 먼저, 자간, 굴림·바탕 금지, 표는 그래프로.

## 로컬 갤러리

- `http://127.0.0.1:8766/` 에 띄우고 브라우저를 엽니다. 끄기 `Ctrl-C` · 다른 포트 `--port 9000` · 브라우저 안 열기 `--no-open`.
- 탭 다섯: **시놉시스 50**(전략마다 장 구성·헤드라인 문체·규칙·같은 주제 예시 개요, 계열·이름·연설가로 거르기) · **템플릿 231**(표지 썸네일 · 바탕·출처·장 구성으로 거르기 · 누르면 장 구성·색·원본 서체·만들기 명령, 「한글 서체 적용해 열기」·「원본 열기」) · **인포그래픽 265**(한글 예시로 실제 렌더) · **색 체계 161 + 색 조합 637** · **한글 서체 17**.
- 실행할 때마다 `~/.cache/meta-slide/gallery/` 에 새로 만듭니다. 「한글 서체 적용해 열기」는 처음 누를 때 `~/.cache/meta-slide/preview/<id>/` 를 만듭니다.
- **`--local`**: 원격 컴퓨터에 SSH 로 붙어 쓰는 경우, 그 컴퓨터의 Tailscale 주소(`http://<컴퓨터>.<tailnet>.ts.net:8766/`)에도 띄워 내 PC 브라우저에서 엽니다.
  - 들어올 수 있는 것은 **같은 Tailscale 계정의 기기**(내 PC·폰)뿐입니다. 같은 tailnet 의 다른 사람 기기는 403 입니다.
  - 2시간 동안 요청이 없으면 스스로 꺼집니다. 포트를 다른 프로그램이 쓰고 있으면 다음 포트로 옮깁니다.
  - 마지막 줄 `LOCAL_URL=` 이 열 주소입니다. Claude Code 에서는 Claude 가 내 PC 크롬(claude-in-chrome)에서 열어 줍니다.

## 명령 모음

플러그인 폴더에서 `bin/meta-slide` 뒤에 아래 명령을 붙입니다. 전체 사용법은 `bin/meta-slide help`로 확인합니다.

| 명령 | 하는 일 |
|---|---|
| `bin/meta-slide [--local]` | 로컬 갤러리 |
| `synopsis` · `synopsis <전략>` | 시놉시스 전략 목록 · 그 전략의 장 구성·규칙·같은 주제 예시 |
| `synopsis 원고.md [--skeleton 개요.md]` | ⓪ Jev 가 원고에 맞는 전략을 고르고(후보 3) 장 구성을 보여 준다 · 빈 개요를 만든다 |
| `outline 개요.md` | 원칙 점검(간지·한 장 한 메시지·글 양·요약) + 헤드라인만 읽기 |
| `pick 개요.md [--no-jev]` | ① ④ ⑤ — 템플릿(후보 3)·색 체계·서체 |
| `new 덱/ --template <id> --color <id\|template> --title-font <id> --body-font <id>` | 덱 만들기(한글 서체·색·인포그래픽 런타임 넣기) |
| `outline 개요.md --template <id> --jev` | ② ③ + 장마다 한 메시지·헤드라인·레이아웃 · 머리말 `synopsis:` 가 있으면 장마다 전략 단계를 판정해 빠진 단계·순서를 알린다 |
| `ig <인포그래픽>` | 장에 붙일 인포그래픽 조각 |
| `diagram [계열]` | AntV 에 없는 계열의 장표 규약(20px 이상·덱 색·서체)·배치 문법·수치 선언 규칙 |
| `shots 덱/deck.html --pdf` | 장마다 캡처 · 넘침·잘림·대체 서체·인포그래픽 글자 크기·겹침·수치 도식 합계/척도/면적 검사 · `sheet.png` · `deck.pdf` |
| `record 덱/ --series <이름>` · `history` | 이력(같은 시리즈는 같은 템플릿·색·서체) |
| `templates` · `layouts <id>` · `colors` · `fonts` | 목록 |

## Windows 에서 쓰기

- Git Bash에서 플러그인 폴더로 이동한 뒤 `bin/meta-slide`를 실행합니다.
- 키는 Windows 자격 증명 관리자에 저장합니다(SSH 로 붙은 세션처럼 자격 증명 관리자를 못 쓰면 `%APPDATA%\typesafe-jev\key`).
- 경로·한글 파일 이름·콘솔 출력(UTF-8)·`file://` 주소는 OS 에 맞춰 처리합니다.
- `--local` 은 Windows 용 Tailscale(`C:\Program Files\Tailscale\tailscale.exe`)이 있으면 같게 동작합니다.

## 외부 전송

- Jev(api.typesafe.ai)로 나가는 것: `synopsis` 의 원고(6천 자 — 앞 3/4 + 끝 1/4), `pick`·`outline --jev` 의 개요 글, `bin/meta-slide dev build_index` 의 템플릿 예시 글, `bin/meta-slide setup` 의 키 확인용 짧은 문장. 원칙 문서 원문은 보내지 않습니다. 개요에 사내 수치가 있어도 Jev 를 씁니다(같은 내용이 Claude 로도 가므로). `--no-jev` 는 키가 없을 때나 Jev 없이 하라고 할 때만.
- 인포그래픽은 로컬에서 렌더합니다. AntV 기본 동작(아이콘을 weavefox.cn 검색 API 로, 서체를 antgroup CDN 에서)은 `meta-slide-ig.js` 가 막습니다.
- 덱·갤러리는 웹 서체 CSS(fonts.googleapis.com · cdn.jsdelivr.net)를 불러옵니다.

## 출처·라이선스

| 자원 | 출처 | 라이선스 |
|---|---|---|
| 덱 템플릿 230종(+ 자체 `ms-fullbleed-brochure` MIT 1) | codesstar/next-slide 57 · lewislulu/html-ppt-skill 50 · zarazhangrui/beautiful-html-templates 34 · Akxan/ppt-agent-skill 26 · alchaincyf/huashu-design 23 · zarazhangrui/frontend-slides 12 · archlizheng/frontend-slides-editable 11 · vigorX777/ppt-svg-generator 5 · hugohe3/ppt-master 4 · open-slide/open-slide 3 · edu-ai-builders/visual-cognition-slides 2 · FeeiCN/slide-writer 1 · nicobailon/visual-explainer 1 · WayneZhon/KingDee-PPT-Skill 1(벤토 구성만, 브랜드 표기 없음) | MIT |
| 인포그래픽 | antvis/Infographic 0.2.20 | MIT |
| 아이콘 | tabler/tabler-icons 3.49.0 | MIT |
| 도식 배치 문법·수치 검증 10계열 | cathrynlavery/diagram-design `7a12007`(스킬 2.6) — `data/diagrams/SOURCE.md` | MIT |
| 색 체계 | nextlevelbuilder/ui-ux-pro-max-skill colors.csv | MIT |
| 한글 서체 | Google Fonts · Pretendard | SIL OFL |
| 덱 런타임 | beautiful-html-templates `deck-stage.js` | MIT |

- 라이선스 원문: 접두어가 붙은 196종은 템플릿 폴더마다 `LICENSE`·`template.json` 의 `source`(저장소·커밋·원본 경로). 접두어 없는 beautiful-html-templates 34종은 `data/templates/LICENSE`·`SOURCE.md` 한 벌.
- AGPL 등 사내 재배포가 곤란한 라이선스(예: op7418/guizang-ppt-skill)는 넣지 않았습니다.
- 한 장짜리 견본·스타일 사양만 있던 원본(ppt-agent-skill·huashu-design·frontend-slides·ppt-svg-generator·ppt-master·open-slide·KingDee)은 그 색·서체·장식 값을 그대로 써서 장을 늘렸고 `tagline` 에 표시했습니다.
- 실존 브랜드 이름이 붙었던 6종은 중립 이름으로 바꿨습니다(`renamed_from`).

## 시험·자료 다시 만들기

`dev qa_templates`는 기본적으로 `~/.cache/meta-slide/qa`에 결과를 저장합니다. macOS와 Linux에서는 이 폴더를 소유자만 읽고 쓸 수 있습니다(0700). `META_SLIDE_QA_DIR`로 위치를 바꿀 수 있습니다. 출력 폴더나 덱 안에 심볼릭 링크가 있으면 작업을 중단합니다.

[명령별 이식 표와 차등 시험 기록](docs/rust-port.md)에서 이전 판과의 비교 방법과 결과를 확인할 수 있습니다. 아래 자료 생성 명령은 플러그인 폴더의 자료를 갱신합니다.

직접 빌드할 때는 `cli` 폴더로 이동한 뒤 `cargo build --release --locked`를 실행하세요. 그래야 Cargo가 `cli/.cargo/config.toml`의 Windows 정적 연결 설정을 읽습니다.

```bash
cargo test --manifest-path cli/Cargo.toml --workspace
bash tests/launcher.sh
bin/meta-slide dev qa_templates    # 템플릿 전부를 한글 견본 글로 캡처·검사 → data/qa_templates.json
bin/meta-slide dev qa_infographics # 인포그래픽 전부 한글 렌더 검사
bin/meta-slide dev build_diagrams <diagram-design 저장소>  # 직접 그린 도식 참조(data/diagrams/)
bin/meta-slide dev build_thumbs    # 갤러리 표지 썸네일(data/thumbs/)
```

- `bin/meta-slide dev qa_templates` 는 예시 글을 한글 견본으로 바꾼 뒤, 장마다 한글이 시스템 서체로 그려졌는지와 글이 장 밖으로 넘치거나 잘렸는지 봅니다. 2026-10-21 전수: 당시 231종 2255장, 대체 서체 0 · 넘침 0(그중 사내 템플릿 1종 14장은 10-22 뺐습니다).
- 템플릿을 넣거나 고친 뒤에는 그 템플릿만 다시 돌립니다: `bin/meta-slide dev build_index <id>` → `bin/meta-slide dev qa_templates <id>` → `bin/meta-slide dev build_thumbs <id>`.
