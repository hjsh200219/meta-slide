# meta-slide 명령 이식

기준은 9e2bb2ab95d565bc9276556645eded30fba8411d 입니다. 임시 HOME에서 test_slide.py -v를 실행해 53건 통과를 확인했습니다. 공개 데이터는 실행할 때 플러그인에서 읽습니다.

| 명령 | 이전 구현 | Rust 모듈 | 대조 방법 |
|---|---|---|---|
| 인자 없음, --local, --port, --no-open, --out | serve.py, localnet.py | gallery, meta-common/server | 소켓, Host, 경로, 캐시, 서버 교체 |
| help, -h, --help, 알 수 없는 명령 | slide.py | main | 사용법과 종료 코드 |
| templates, layouts, colors, fonts | slide.py | catalog | 전체 목록과 필터 |
| ig, diagram | slide.py | catalog | 전체 항목과 계열 |
| history, record | slide.py | catalog | 임시 이력 파일과 출력 |
| pick, synopsis, outline | slide.py | choice | 전략, 개요, 모의 응답 |
| new | slide.py | deck | 파일 트리와 HTML 바이트 |
| shots | slide.py | shots | 임시 브라우저 캡처, PDF, 검사 결과 |
| setup | setup.py, jev.py | meta-common/setup, jev | 가짜 키 저장소와 HTTP 요청 |
| dev build_colors, build_diagrams, build_index, build_infographics, build_thumbs | 같은 이름의 .py | dev | 입력 자료와 생성물 |
| dev qa_infographics, qa_templates | 같은 이름의 .py | dev | CDP 렌더링 |
| dev verify-slopegraph, verify-treemap, verify-waterfall | data/diagrams/verify/*.py | dev | 정상과 오류 도식 |

## 재현 방법

플러그인 루트에서 실행합니다. 기본 시험은 사용자 키와 외부 API를 쓰지 않습니다. 실행기 시험은 임시 인증서와 로컬 HTTPS 서버를 씁니다.

```sh
cd cli
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo fmt --all --check
cargo build --release --locked -p meta-slide
cd ..
bash tests/launcher.sh
claude plugin validate .
```

### 빌드 위치와 배포 호환성

단위 시험은 `CARGO_MANIFEST_DIR`의 상위 폴더에서 자료를 읽습니다. 통합 시험에서 실행하는 바이너리에는 같은 폴더를 `META_SLIDE_ROOT`로 전달합니다. 실행 파일 안에 빌드 PC의 자료 경로를 고정하지 않습니다. 자료가 없을 때는 찾은 경로와 복구 방법을 표준 오류에 출력하고 종료 코드 1을 반환합니다.

두 워크플로는 플랫폼별로 릴리스 실행 파일을 만든 뒤 `tests/check-platform.sh`와 `tests/smoke.sh`를 실행합니다. Linux에서는 별도 `CARGO_TARGET_DIR`로 기본 시험도 반복합니다.

- Windows는 `cli/.cargo/config.toml`을 읽도록 `cli`에서 빌드합니다. `llvm-readobj`로 `vcruntime140.dll` 등 VC++ 런타임의 DLL 의존성을 검사합니다. Git Bash에서는 방금 빌드한 exe를 임시 캐시에 넣고 실행기의 템플릿 출력을 직접 실행 결과와 비교합니다.
- Linux는 Ubuntu 22.04에서 빌드합니다. `readelf`로 glibc 2.35보다 높은 버전의 심볼을 요구하는지 검사합니다.
- macOS는 `xcrun vtool`로 Mach-O의 최소 버전을 읽어 arm64 11.0, x64 10.15와 대조합니다.
- 실행 시험은 한 장짜리 개요로 `pick --no-jev`와 `outline`을 실행하고, 선택한 템플릿으로 `new`를 실행합니다. `setup --check`에는 시험용 환경변수를 사용합니다. `shots`는 같은 개요의 헤드라인을 담은 한 장을 설치된 브라우저로 캡처합니다.

이전 판을 대조하려면 기준 커밋을 포함한 Git 이력과 Python 3가 필요합니다. 차등 시험은 `git show`로 해당 소스만 임시 폴더에 복원합니다. 화면 대조에는 기준판용 Playwright와 Pillow가 있는 인터프리터(`META_SLIDE_BASELINE_PYTHON`), 동일한 Chrome 계열 실행 파일(`META_SLIDE_BROWSER`), `pdfinfo`가 필요합니다. 플러그인 실행에는 이 인터프리터나 비교 도구가 필요하지 않습니다.

```sh
cd cli
cargo test --release --locked --test differential -- --ignored --nocapture
cargo test --workspace --locked -- --ignored --nocapture --skip all_decks --skip catalog_and_decks --skip infographic_rendering_and_serialized_catalog
```

- `tests/differential.rs`는 종료 코드, 표준 출력과 오류, 경로별 생성 파일을 비교합니다. 이전 실행기 안내만 새 명령으로 바꾸고 생성 시각을 제외합니다. HTML 바이트는 정규화하지 않습니다.
- Python의 두 서체 링크 순서는 집합 순회 순서에 따라 달라집니다. `PYTHONHASHSEED=0`인 기준판으로 17×17쌍의 순서를 기록해 `data/font-order.json`으로 고정했습니다. 새 서체 쌍은 제목부터 넣습니다.
- 색 체계 161종과 조합 637종을 한 번씩 사용합니다. 템플릿을 정렬한 뒤 순환하고 제목과 본문 서체를 서로 다른 주기로 순환합니다. 브랜드색 한 건을 추가합니다. 템플릿, 색, 서체의 모든 조합을 곱한 시험은 아닙니다.
- `tests/capture.rs`는 한글, 본문 겹침, 부록을 넣은 4장 덱을 비교합니다. PNG를 RGB로 디코딩하고 세 채널 중 하나라도 다르면 그 픽셀을 셉니다. PDF는 쪽 수와 크기를 대조합니다.
- `tests/verify.rs`는 원본 예시와 수치·기하·라벨을 바꾼 입력을 검사합니다. `choice/fixtures/README.md`에는 모의 Jev, 유니코드, 반올림 입력의 추출 방법이 있습니다.

## 동작과 호환 범위

- 공통 `process` 모듈은 실행할 프로그램의 절대 경로를 정합니다. 검색 경로에서 상대 경로와 호출 폴더를 제외합니다. Windows 시스템 명령은 System32에서 찾고, 브라우저는 전용 임시 프로필 폴더에서 실행합니다. 설치 위치와 Jev 키를 찾을 때 호출 폴더의 설정을 읽지 않습니다.
- 갤러리는 검증한 경로 조각을 다시 인코딩해서 같은 서버 안에서만 폴더 주소를 보정합니다. 네트워크 경로, 역슬래시, 제어 문자를 거절합니다.
- 템플릿 QA는 사용자 캐시의 `~/.cache/meta-slide/qa`를 사용합니다. Unix에서는 0700으로 제한합니다. `META_SLIDE_QA_DIR`로 지정한 폴더와 기본 폴더 모두 링크를 거절합니다.

- `meta-common`은 갤러리의 주소, 포트, 캐시, 프로세스 식별 문자열, 연결 기기 설정을 `server::Config`로 받습니다. Jev와 키 등록은 각각 `ask_for`와 `run_code`로 플러그인 이름을 받습니다. meta-slide에서는 Jev만 기본 등록 대상입니다.
- 두 원본 서버에는 토큰 검사 코드가 없습니다. 루프백 바인드, 요청 Host와 포트, Tailscale 계정과 태그 검사를 유지했습니다. 캐시의 심볼릭 링크, 중복 Host와 Windows 경로를 통한 외부 접근을 차단했습니다. Windows 갤러리 URL의 구분자는 `/`로 통일했습니다.
- Jev 인증 헤더가 다른 서버로 전달되지 않도록 리다이렉트를 거절합니다. 실제 서비스 호출과 실제 키 저장소 변경은 시험에서 제외합니다.
- `dev verify-*`의 `--all`은 기준판처럼 diagram-design 원본의 폴더 구조를 찾습니다. 이 플러그인에서는 예시를 찾지 못할 수 있습니다. 저장소의 예시는 파일을 직접 지정합니다.
- 수치 도식의 설명은 `data/diagrams/verify/*.txt`에서 읽고 검증은 Rust로 실행합니다. 원본 카탈로그의 검증기 식별자는 호환성을 위해 유지합니다. 실행용 Python 파일은 남기지 않습니다.

```sh
bin/meta-slide dev verify-waterfall skills/meta-slide/data/diagrams/examples/example-waterfall.html
bin/meta-slide dev verify-slopegraph skills/meta-slide/data/diagrams/examples/example-slopegraph.html
bin/meta-slide dev verify-treemap skills/meta-slide/data/diagrams/examples/example-treemap.html
```

## 기존 시험 53건의 대응

모듈 안의 `tests` 경로는 생략했습니다. 여러 기존 시험에서 같은 함수의 규칙을 검사하는 경우 한 Rust 시험으로 묶었습니다.

| test_slide.py | Rust 시험 |
|---|---|
| FontInsert.test_before_system_fonts | deck::before_system_fonts |
| FontInsert.test_quoted_and_important | deck::quoted_and_important |
| FontInsert.test_var_untouched | deck::var_untouched |
| FontInsert.test_var_fallback_list | deck::var_fallback_list |
| FontInsert.test_rewrite_style_and_attr | deck::rewrite_style_and_attr |
| FontInsert.test_css_var_role | deck::css_var_role |
| FontInsert.test_script_strings_untouched | deck::script_strings_untouched |
| FontInsert.test_short_font_var | deck::short_font_var |
| Outline.test_parse_and_checks | choice::parse_and_checks |
| Outline.test_no_summary_warns | choice::no_summary_warns |
| Outline.test_layout_fallback | choice::layout_fallback |
| Outline.test_ig_families_min_aspect | catalog::ig_families_min_aspect |
| Outline.test_layout_missing_is_none | choice::layout_missing_is_none |
| Colors.test_contrast | deck::color_contrast |
| Colors.test_colors_load_and_filter | choice::colors_load_and_filter |
| Colors.test_recolor_keeps_structure | deck::recolor_keeps_structure |
| ColorMixes.test_all_mixes_loaded_and_originals_untouched | deck::all_mixes_loaded_and_originals_untouched |
| ColorMixes.test_mix_roles | deck::mix_roles |
| ColorMixes.test_same_gate_for_auto_pick | choice::same_gate_for_auto_pick |
| ColorMixes.test_jev_sees_moods_first_then_distinct_mixes | choice::jev_sees_moods_first_then_distinct_mixes |
| ColorMixes.test_second_question_failure_keeps_mood | choice::second_question_failure_keeps_mood |
| ColorMixes.test_keep_or_system_still_suggests_three_mixes | choice::keep_or_system_still_suggests_three_mixes |
| ColorMixes.test_no_question_when_color_given | choice::no_question_when_color_given |
| Assets.test_templates_have_license_and_meta | catalog::templates_have_license_and_meta |
| Assets.test_fonts_no_gulim_batang | catalog::fonts_no_gulim_batang |
| Assets.test_infographic_catalog | catalog::infographic_catalog |
| Assets.test_diagram_catalog | catalog::diagram_catalog |
| Assets.test_ig_on | deck::ig_on_matches_translucent_faces |
| Assets.test_verify_diagram_waterfall | dev::waterfall_deck_colors_hangul_and_conservation |
| Synopsis.test_archive_fields | choice::archive_fields |
| Synopsis.test_examples_pass_own_checks | choice::examples_pass_own_checks |
| Synopsis.test_knobs_change_checks | choice::knobs_change_checks |
| Synopsis.test_pick_order_without_jev | choice::pick_order_without_jev |
| Synopsis.test_skeleton_roundtrip | choice::skeleton_roundtrip |
| Synopsis.test_beat_issues | choice::beats_missing_and_order |
| Synopsis.test_script_excerpt_keeps_tail | choice::script_excerpt_keeps_tail |
| Shots.test_fit_and_capture_scripts | deck::fit_scripts, shots::original_checks_and_navigation_are_preserved |
| Shots.test_layout_repeats_skips_appendix | shots::layout_repeat_threshold_and_appendix |
| Shots.test_table_heavy | shots::table_heavy_excludes_appendix |
| Shots.test_ig_tight_check | shots::original_checks_and_navigation_are_preserved |
| Shots.test_text_overlap_check | shots::original_checks_and_navigation_are_preserved |
| Shots.test_title_rule | shots::original_checks_and_navigation_are_preserved, shots::institutional_template_has_no_full_width_title_rule |
| Shots.test_sentence_headline | choice::sentence_headline |
| Shots.test_default_tracking_95 | deck::default_tracking_95 |
| Shots.test_table_header_centered | deck::table_header_centered |
| Shots.test_layout_repeats | shots::layout_repeat_threshold_and_appendix |
| KeyStore.test_file_backend_roundtrip | meta-common/tests/jev::file_backend_roundtrip |
| Setup.test_slide_asks_jev_only | meta-common/setup::slide_asks_jev_only |
| Gallery.test_gate | meta-common/server/gate::gate_rejects_rebinding_and_other_accounts |
| Gallery.test_tagged_nodes | meta-common/server::tagged_nodes_are_excluded |
| Gallery.test_build_page | gallery::build_page_contains_every_gallery_resource |
| Gallery.test_routes | gallery::routes_use_data_and_gallery_roots |
| NewDeck.test_new_injects_fonts_ig_and_color | deck::new_injects_fonts_ig_and_color |

## 0.6.0 검증 기록

macOS arm64에서 기준판과 같은 설치형 Chrome을 사용했습니다. 실행기와 명령어 예시의 변경은 위 비교 규칙을 적용했습니다.

- 기본 시험은 외부 Jev를 부르지 않습니다. 모의 응답 10개 시나리오에서 21개 질문 요청, 한글·유니코드 개요 9개, 반올림 경계 13개를 대조했습니다. 색인 생성의 21장 예시는 20장과 1장 두 요청으로 나뉩니다. 템플릿별 강조색 개수도 231종 모두 기존 색인과 일치합니다.
- 목록·오류·전략·개요 412건, 덱 799건, 이력과 시리즈 우선순위 5건, 색 CSV 1건, 도식 검증 28건을 비교했습니다. 덱 799건의 HTML은 모두 바이트가 같습니다. 갤러리 전체 HTML도 실행기 안내를 바꾼 뒤 일치합니다.
- AntV 276종을 두 판에서 각각 새로 색인하고 한글 견본으로 렌더링했습니다. 둘 다 정상 265종, 고정 영문 11종, 오류와 빈 그림 각 0종입니다. 재생성된 catalog.json도 바이트 단위로 일치했습니다.
- 한글 시험 덱 4장과 모아보기의 RGB 차이는 각각 0/8,294,400픽셀과 0/595,840픽셀입니다. 두 판 모두 3장의 글자 겹침을 검출했습니다. PDF는 두 판 모두 4쪽이며 각 쪽은 960×540pt입니다.
- 추가로 `broadside`에 같은 한글 견본을 넣어 16장을 비교했습니다. 두 판 모두 3장과 14장에서 제목 아래 가로줄을 검출했습니다. 대체 서체 검출은 없었습니다. PNG를 8비트 RGB로 풀어 비교한 차이는 6,605/33,177,600픽셀(0.0199%)입니다. 모아보기 차이는 423/2,336,320픽셀입니다. 같은 기준판을 재실행해도 16장에서 31,098픽셀이 바뀌었습니다. 이 수치만으로 변동 원인을 특정할 수 없습니다.
- `dev build_thumbs`의 합성 표지 1장은 두 판 모두 480×270입니다. Rust JPEG 인코더와 이전 Pillow 인코더의 출력은 디코딩 후 44,181/129,600픽셀이 다릅니다. 채널당 절대 차이는 0~255에서 평균 0.748807, 최대 71입니다. 기존 저장소 썸네일은 교체하지 않았습니다.
- 가짜 HTTPS 릴리스에서 네 플랫폼의 압축 파일, 공백과 한글 인자, 오프라인 캐시와 종료 코드, 잘못된 해시·중복·누락 거절, 다운로드 실패 시 빌드와 설치 안내를 확인했습니다.
- Windows x64는 MSVC 대상으로 전체 Rust 코드를 형 검사했습니다. Windows, macOS x64, Linux x64의 네이티브 실행과 GitHub Actions 실행은 하지 않았습니다. 태그와 릴리스도 만들지 않았습니다.
