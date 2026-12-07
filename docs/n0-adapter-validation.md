# N0 adapter 공통 검증·측정 계약

2026-12-07 · 설계 확정 범위. capability 타입과 기록 v2 serializer/validator를 구현했다. macOS 동기 probe에 공통 단계 계측 runner와 atomic 파일 exporter를 연결했고, cold process 3회·warmup 1회 후 warm model 5회 프로토콜을 실제 모델로 검증했다. 순수 native open·필수 재검증·경로/cache 준비의 시간을 분리하고 RSS sampling window를 실제 모델로 검증했다. 전체 conformance runner는 남아 있다.
기존 macOS CPU smoke의 실제 구현과 실측은 [N0 기록](n0-feasibility.md)을 따른다.

## 적용 단위와 책임

한 검증 조합은 adapter revision × SDK/library hash × artifact revision/hash × 전처리/prefix profile × OS/architecture × backend × 실기기다. 각 조합에 독립 run_id를 부여한다. embedding과 generation은 별도 artifact와 profile을 기록하고 순차 교체 시험에서 연결한다.

공통 runner는 case ID, 입력 fixture, 기대 결과, event 검사, 측정 경계를 소유한다. 플랫폼 harness는 native 호출, 단조 시계, 자원 계측, lifecycle/pressure 전달을 담당한다. runner는 HTTP/UI에 의존하지 않는다. Android/iOS는 앱 내부 시험 harness에서 같은 논리 case를 실행한다. simulator·cross-build 결과에는 해당 실행 종류를 표시한다.

fixture manifest에는 revision, 각 파일 SHA-256, 합성/공개 허가 출처, 입력 순서, 예상 차원, 고정 profile, case별 tolerance와 timeout을 넣는다. 품질 corpus에는 정답 source ID와 metric별 합격 한계를 실행 전에 고정한다. 다른 backend의 벡터를 golden으로 무조건 복사하지 않는다. 새 artifact/profile에는 별도 embedding-space를 부여한다.

## Capability 선언과 관측

각 조합은 다음 capability를 선언한다. 각 항목은 supported/unsupported/unverified와 근거를 가진다.

- load, unload, embed_text, embed_image, generate, stream_tokens, cancel, deadline.
- N0 이후 확장인 embed_audio/embed_video는 별도 항목으로 유지한다.
- dimensions, context/input/output limit, 지원 backend, thread 정책, unsupported operation의 오류 코드.

SDK 문서상 지원은 declared에, 이 프로젝트의 실기기 시험 결과는 observed에 기록한다. unsupported operation은 실행 전에 명시 오류로 거부해야 한다. N0 필수 capability가 unsupported여도 해당 case를 생략해 accepted로 만들 수 없다. 현재 취소·streaming은 unverified이며 동기 probe의 지원으로 선언하지 않는다.

## 공통 case와 종료 조건

| ID | 시험 | 통과 증거 |
|---|---|---|
| C01 | SDK/artifact 무결성·미지원 조합 | hash 일치만 load 허용, 변조·잘림·backend/operation 불일치의 명시 오류 |
| C02 | load → unload → reload | 3회 순차 반복 성공, 각 handle은 사용 종료 후 해제, native 오류 후 재로드 가능 |
| C03 | text/image embedding | 입력별 차원·finite·nonzero norm·정규화 tolerance 일치, 반복 similarity 허용 범위, item/content 순서 보존 |
| C04 | prefix/processor golden retrieval | 한국어 query/document prefix 대조, text→text·text→image 정답 순위, corpus metric과 사전 고정 한계 충족 |
| C05 | 잘못된 입력·회복 | 손상 이미지, token 초과, 미지원 modality/space를 거부한 뒤 정상 요청 성공; 묵시 자르기 없음 |
| C06 | generation·stream | 고정 요청의 비어 있지 않은 출력, output limit 준수, 첫 토큰과 완료 관측, terminal 정확히 1회 |
| C07 | cancel·deadline·경합 | queued/loading/generating 중 취소, 완료와 취소의 경합·반복 취소, SDK 중지 확인 후 lease 해제, terminal 뒤 token 없음 |
| C08 | 두 모델 순차 교체 | embed unload → generate unload → embed 재로드 3회, 메모리 예약/lease 일관성, busy handle 강제 해제 없음 |
| C09 | 자원·lifecycle | 제한 메모리·pressure·background 중 동작/회복, thermal 정보와 플랫폼 제한 기록, 검증 CPU fallback만 사용 |
| C10 | 패키징·offline | 서명/패키지 hash와 native library 연결 확인, 모델 준비 후 네트워크 차단 상태에서 실기기 load/embed/generate |

C07은 각 단계별 timeout과 중지 확인 방법을 fixture에 고정한다. 중단 불가능한 SDK면 blocked 사유를 남긴다. 별도 시험 프로세스를 종료해 시험을 회수한 경우 취소 통과로 계산하지 않는다. C09의 pressure 주입 방법과 미지원 관측은 기록하며, N2의 장시간·강제 종료 복구 제품 시험은 추가로 수행한다.

case 결과는 passed/failed/blocked/not_run/not_applicable이다. not_applicable은 선택 기능에만 허용하며 이유가 필수다. 누락·skip을 passed로 해석하지 않는다. 필수 C01~C10과 사전 확정 품질·자원 예산이 실기기에서 통과해야 해당 조합을 accepted로 승격한다. 품질/성능 예산이 미확정이면 smoke 결과만 기록하고 accepted를 보류한다. 정식 제품 Verified는 N1/N2 gate가 추가로 필요하다.

## 측정 절차와 지표 정의

Release 빌드에서 고정 입력·thread·sampler·context/output limit·동시성 1로 측정한다. 전원 상태, background 부하, thermal 상태, compiler와 측정 도구 버전을 기록한다. 모델 다운로드·빌드는 측정에서 제외한다.

- cold_process는 모델 미로드 새 프로세스 3회다. OS page cache 초기화를 뜻하지 않으며 page_cache_state를 warm/cold/unknown으로 별도 기록한다.
- warm_model은 load된 모델에서 warmup 1회 후 동일 case 5회다. warmup 원시값은 남기고 요약 통계에서 제외한다. 캐시 종류와 비활성화/활성화 설정을 기록한다.
- 각 시도는 attempt_id와 성공/실패를 남긴다. 재시도는 새 시도이며 실패를 덮어쓰지 않는다. 성공 표본의 median/min/max와 전체 시도·성공·실패 수를 함께 보고한다. 3~5회 표본에 p95를 붙이지 않는다.
- before/after 비교는 같은 기기·artifact·fixture·측정 모드로 A/B를 번갈아 3회 이상 실행한다. baseline 변동 범위와 모든 원시값을 보존한다. SDK/profile 변경은 별도 실험군으로 명시한다.

| 지표 | 단위·경계 |
|---|---|
| verify_ms | load 전 artifact hash 검증 시작~종료 |
| load_ms | C ABI open 진입~반환; SDK create 포함, Rust의 SHA-256 재검증·경로/cache 준비 제외 |
| reverify_ms | native load 직전 canonical path·size·SHA-256 재검증 |
| load_prepare_ms | Rust cache 준비·canonicalization·C string 변환 |
| load_and_reverify_ms | 재검증·준비·C ABI open을 감싼 기존 aggregate; v1 출력 호환 유지 |
| embed_ms | 한 item의 adapter 호출 진입~검증 가능한 벡터 반환; modality·입력 token/pixel 수 포함 |
| generation_ttft_ms | load된 모델의 generate 호출 진입~첫 비어 있지 않은 token callback; 비stream SDK는 null |
| generation_total_ms | generate 진입~terminal 및 SDK 작업 종료 확인 |
| decode_tokens_per_second | (output_tokens - 1) / 첫 토큰 이후 마지막 토큰까지 초; 2 tokens 미만 또는 tokenizer 계수 불가면 null |
| cancel_ack_ms | 취소 요청~SDK 중지 및 callback 종료 확인; 단순 취소 접수와 구분 |
| unload_ms | unload 시작~in-flight 종료·handle 해제 확인 |
| baseline/peak/post_unload memory | bytes; RSS/footprint/GPU allocation 각각 별도 metric, OS 도구·샘플 주기·관측 범위 포함 |

end-to-end latency는 queue/asset decode/preprocessing을 포함하는 별도 scope다. prefill 속도는 SDK가 prefill 종료와 token 수를 노출할 때만 기록한다. SDK가 작업을 합산하면 scope에 명시하고 나눠 추정하지 않는다. memory 미관측은 0 대신 null과 reason으로 기록한다. RSS·footprint·GPU 값을 합산하지 않는다. 3회 반복만으로 leak 부재를 판정하지 않고 baseline/post_unload 변화량을 보고한다.

## 기계 판독 기록 v2

최상위 schema_version은 2다. 한 run은 한 검증 조합을 담고 아래 필드를 필수로 둔다. 이 표는 `mj_llm_n0::report::RecordV2`의 라이브러리 계약이다. 현재 CLI 출력 형식은 그대로다.

| 필드 | 내용 |
|---|---|
| run_id, recorded_at, execution_kind | 고유 ID, UTC RFC3339, device/simulator/host_test/cross_build |
| source | commit, dirty 여부, dirty이면 patch hash와 영향 소스 hash, Cargo.lock hash, binary hash |
| environment | OS/build, arch, hardware, RAM bytes, CPU/GPU, power/thermal, toolchain/compiler, build profile/features |
| adapter | ID/revision, SDK version/commit, library/header hash, backend, threads, bridge ABI revision |
| artifacts | role별 repository/revision/file SHA-256/bytes/license 참조 |
| profiles | preprocessing/prefix/template/sampler 설정과 hash, embedding-space ID, dimension, context/output limit |
| fixtures | manifest revision/hash, case별 fixture ID와 hash, tolerance/timeout/품질 한계 참조 |
| capabilities | declared와 observed, 항목별 상태 및 evidence case ID |
| protocol | cold/warm mode, warmup 횟수, 목표 반복 수, cache 설정/page cache 상태, concurrency, metrics 정의 revision |
| cases | case ID, 필수 여부, 상태, reason/error code, evidence 상대경로/hash, attempts |
| attempts | attempt ID, monotonic duration metrics, metric별 scope/unit/tool, null의 reason, 품질 요약, terminal count, SDK 중지 확인 |
| summary | 성공 표본 median/min/max, 전체/성공/실패 횟수, 제외 사유, baseline 비교 |
| decision | unverified/building/device-tested/accepted/blocked, 미완료 case ID, blocker 사유, 검토자·근거 |
| reproduction | 비밀값·개인 경로 제거한 명령/설정, package hash, 측정 도구 버전, 로그 상대경로/hash |

runner는 case별 attempts를 직접 포함하고 summary에서 case ID를 참조한다. null 필드는 {value: null, reason: "not_instrumented"}처럼 원인을 가진다. reason은 unsupported/not_instrumented/permission_denied/failed/not_applicable 등으로 구분한다. 필수 지표가 null이면 accepted를 보류한다. 미실행 record는 cases와 attempts를 빈 배열로 저장할 수 있으나 decision은 accepted가 될 수 없다. raw event trace에는 내용 대신 event 종류·sequence·상대시각·request ID만 저장한다.

실행 산출물의 권장 위치는 gitignore된 `.mj-llm/n0/runs/<run_id>/`다. 현재 CLI는 사용자가 지정한 report 파일만 저장한다. 같은 디렉터리의 임시 파일을 완전히 write·sync한 뒤 atomic publish로 확정한다. 기존 경로를 보호하기 위해 no-clobber publish를 사용한다. 반환된 실행 오류는 실패 시도로 저장한다. 프로세스 강제 종료의 중단 시도 회수는 후속 작업이다. 공유할 증거만 검토 후 `docs/n0-results/`에 추가한다. 가중치·원시 벡터·사용자 문서·비밀값·개인 경로는 넣지 않는다. 합성 fixture의 응답은 명시 허가한 case에서만 남긴다.

필수 latency·메모리 예산은 플랫폼별 fixture profile에 수치와 근거를 사전 기록한다. 최초 측정은 budget 미확정 상태로 남기고 결과 검토 후 profile revision을 올려 재실행한다. 기존 표본에 사후 한계를 적용해 합격시키지 않는다. schema validator는 필드·타입·상태 전이와 필수 증거를 검사하며 실기기 성공 여부는 원본 실행 증거와 함께 검토한다.

기존 `n0-results/macos-arm64-cpu.json`은 legacy smoke 증거로 보존한다. 중첩 schema_version 1과 단회 memory 관찰을 v2 반복 측정으로 재해석하지 않는다. 새 record가 legacy 경로/hash를 참조할 수 있지만 누락된 TTFT·취소·load 분리 시간은 null이다. 기존 결과를 새 계약의 통과로 소급 승격하지 않는다.

## 구현 순서와 현재 차이

1. capability 기술 타입, fixture manifest, v2 serializer/validator를 구현한다. 누락 필수 case·null 필수 지표·unknown schema version으로 accepted가 되는 것을 막는다.
2. macOS 동기 probe에 단계별 공통 runner와 `--report REPORT_PATH` 파일 exporter를 연결했다. v1 stdout은 유지하며 v2는 지정 파일로만 저장한다. cold/warm 반복 benchmark를 구현·검증했다. 전체 C01~C10 conformance는 후속 작업이다.
3. 현재 동기 load/embed/generate/unload 측정부터 분리하고 반복 측정한다. streaming/cancel은 SDK 지원 확인과 좁은 ABI 검토 후 구현한다.
4. Android/iOS host harness와 Windows/Linux adapter에 같은 case ID/기록 계약을 적용한다. 모바일 feasibility 확인을 PC UI 구현보다 앞세운다.
5. golden corpus, 두 모델 교체, pressure·패키징·offline 증거를 채워 조합별 acceptance를 판단한다.

## mlx-serve에서 채택한 원칙

capability 선언과 conformance/golden 검증, 실행 조건을 고정한 반복 벤치마크를 채택했다. 모델 상태·실제 context/메모리 제한 조회는 N1 Registry와 N4 API에서 구체화한다. 동적 플러그인, 추측 디코딩, 자체 GPU kernel은 후속 평가다. 현재 Rust/내장 LiteRT-LM 방향과 모바일 AppService 직접 호출을 따른다.

설계 참고 자료이며 외부 프로젝트의 실행 성능을 이 프로젝트의 실측으로 사용하지 않는다. 참고한 main은 변경 가능하므로 실제 코드 도입 시 source commit과 라이선스를 다시 고정한다.

- [mlx-serve 플러그인 capability·검증](https://github.com/ddalcu/mlx-serve/blob/main/docs/plugins.md)
- [mlx-serve 반복 성능 측정 스크립트](https://github.com/ddalcu/mlx-serve/blob/main/tests/bench.sh)
- [mlx-serve 모델 상태·context 제한](https://github.com/ddalcu/mlx-serve/blob/main/docs/cli.md)


## 구현된 라이브러리 경계

`mj_llm_core::capability`는 Operation 10종, Support, 선언/관측 근거와 한계·backend·thread 정책을 제공한다. `mj_llm_n0::report`는 metadata, fixture, case/attempt, 지표·예산, summary, decision을 명시적 Rust 타입으로 직렬화한다. 추가 외부 의존성 없이 workspace의 serde/serde_json을 사용한다. 소수 측정값과 짝수 표본 median의 정확한 JSON 왕복을 위해 serde_json의 float_roundtrip 기능을 켠다.

- `RecordV2::from_json`은 역직렬화 후 검증하고, `to_json`은 검증 후 JSON을 반환한다. 직접 serde를 호출하면 구조 파싱만 수행하므로 수신/발행 경계는 이 메서드를 사용한다. SHA-256은 64자리 hex로 검사하고 소문자로 정규화한다.
- `validate`는 schema version 2, 필수 metadata/역할별 artifact/profile, capability·case 참조, 필수 지표, 예산·단위·유한값, terminal/중지 확인, summary 원시값 일치와 acceptance를 검사한다. observed 근거는 operation에 대응하는 case를 포함해야 한다.
- `validate_successor`는 같은 run의 설정 고정, 순차 상태 전이, 기존 case와 attempt 보존을 검사한다. 상태 전이는 unverified → building → device-tested → accepted, 중간 상태 → blocked이며, 같은 상태의 진행 기록을 허용한다. accepted/blocked는 확정 후 변경할 수 없고 새 run으로 재시험한다. 단일 JSON만으로 이전 기록의 존재를 확인할 수 없으므로 지속 runner가 이전 기록을 전달해야 한다.
- `CaseResult::summarize`는 non-warmup 성공 시도의 median/min/max와 표본 수를 계산한다. total은 전체, successful은 non-warmup 성공 수, failed는 warmup을 포함한 failed/blocked 수, warmup은 전체 warmup 수다. 실패한 warmup은 failed와 warmup에 모두 포함된다. 제외 attempt ID·사유를 함께 기록한다.

UTC timestamp는 `YYYY-MM-DDTHH:MM:SSZ` 정규 형식만 받는다. attempts는 case 안에만 존재하며 최상위 attempts 필드는 없다. C01~C10은 모두 필수이며 선택 case 확장은 후속 schema 변경으로 다룬다. 각 record의 protocol은 cold_process 또는 warm_model 하나다. 전체 성능 검토에는 두 모드의 record를 함께 제출한다.

accepted를 위한 최소 필수 지표는 C01 verify_ms, C02/C08 load_ms·unload_ms, C03 embed_ms, C04 retrieval_score, C06 generation_ttft_ms·generation_total_ms, C07 cancel_ack_ms, C09 baseline_rss_bytes·peak_rss_bytes·post_unload_rss_bytes다. 각 필수 지표는 fixture에서 required_metrics와 사전 budget을 모두 선언해야 한다. retrieval_score는 corpus에서 고정한 비음수 retrieval metric이며 정의와 단위는 manifest/지표 scope에 기록한다. 측정 도구 버전은 reproduction.measurement_tools, 메모리 관측 방식·범위·샘플 주기는 metric scope에 명시한다. 미관측 선택 지표에는 null/reason을 허용한다.

validator는 증거 파일의 실제 존재·hash 일치, 측정 사실, 사전 예산 확정 시점을 자동 입증하지 않는다. 정제 로그·fixture 원본의 검토가 필요하다. macOS 동기 smoke의 단계별 계측과 명시적 report 파일 저장을 구현했다. 전체 conformance·pressure/thermal은 후속 작업이며 반복 benchmark·load 구간 분리·RSS는 아래 구현 절을 따른다. 이 단계의 acceptance 테스트 자료는 합성 데이터이며 실제 플랫폼 accepted 기록을 생성하지 않았다.


## macOS 동기 probe runner와 파일 exporter

2026-12-07 구현. 다음처럼 기존 명령 뒤에 `--report REPORT_PATH`를 명시한다. report 옵션이 없는 기존 명령도 같은 입력과 v1 출력 구조를 사용한다.

```bash
target/release/mj-llm-n0 probe models/embeddinggemma-2-text-vision-440m.litertlm .mj-llm/n0/embedding-cache --report .mj-llm/n0/runs/embedding-001/result.json
target/release/mj-llm-n0 generate-probe models/Qwen3-0.6B.litertlm .mj-llm/n0/generation-cache --report .mj-llm/n0/runs/generation-001/result.json
```

`Runner::measure`는 실제 연산 closure를 단조 시계로 계측한다. artifact verification은 C01, load/reverify와 unload는 C02, embedding 개별 호출은 C03, 동기 generation은 C06의 부분 시도로 기록한다. 연산 실패 전의 시도도 보존하며 미실행 case에는 not_run 사유를 남긴다. 현재 수행한 하위 연산이 성공해도 전체 case는 blocked로 남고 decision도 blocked다. observed capability는 full-case 증거가 생길 때까지 unverified다. C06의 부분 성공 attempt는 terminal count/SDK callback 증거를 null로 둘 수 있지만 C06 전체 passed에는 기존 단일 terminal·중지 확인 검증이 적용된다.

표준 출력은 기존 성공 JSON 또는 기존 실패 envelope이며 report 전용 내용은 추가하지 않는다. 요청한 report의 저장이 실패하면 exit 1과 실패 envelope를 반환한다. 실제 probe도 실패했으면 두 오류를 함께 설명한다. 실패 report 저장이 성공하면 원래 probe 오류를 그대로 반환한다. 경로/metadata 초기화 실패는 추론 전에 중단하며 유효한 v2 record를 생성할 수 없으면 최종 report를 만들지 않는다.

측정 구간은 verify_ms, load_and_reverify_ms, unload_ms, generation_total_ms다. text/image 호출은 query_embed_ms, positive_document_embed_ms, negative_document_embed_ms, image_embed_ms, repeat_query_embed_ms로 나누어 modality와 입력 역할이 다른 latency를 한 median에 혼합하지 않는다. C03 attempt ID에 load cycle과 입력 역할을 기록한다. 초기 smoke 기록의 load_ms는 null/reason이었으며 최신 구현은 아래 load 분리 절을 따른다. TTFT·decode 속도는 동기 API에서 계속 null/reason이다. 원시 벡터·사용자 경로·생성 응답 본문은 report에 넣지 않는다.

이 실행은 새 프로세스 1회의 cold_process smoke이며, embedding의 2회 load는 같은 프로세스 내 reload다. cold 3회·warmup 1회 후 warm 5회의 성능 기준을 충족했다고 표시하지 않는다. 이전 smoke 실행에는 RSS 계측이 없었다. 최신 RSS sampling은 아래 절을 따르며 footprint/GPU allocation, power/thermal, event trace, SDK deadline은 남아 있다. fixture timeout_ms는 계획 예산이며 동기 native 호출에 강제 적용하지 않는다.

`fixtures/n0/smoke.json`은 기존 고정 한국어 입력·생성 prompt·반복 허용 범위·PNG hash를 담는다. report에는 해당 manifest hash와 revision을 기록한다. C01~C10 fixture 항목의 required_metrics/budgets는 전체 fixture가 준비될 때까지 비어 있으며 acceptance를 통과할 수 없다. artifacts/profiles에는 양 역할의 고정 카탈로그 후보가 들어가지만 실제로 여는 파일은 선택한 probe의 한 모델뿐이다. 사용하지 않은 역할의 검증을 주장하지 않는다.

build.rs는 빌드 시 source commit/dirty, 입력 소스·Cargo.lock hash, diff와 source manifest의 결합 hash, Rust 및 host CXX 식별값을 캡처한다. 실행 시 binary SHA-256과 macOS OS build·hardware·RAM·CPU·UTC 시각을 수집한다. 빌드 후 checkout 변경을 현재 실행 binary의 source로 재해석하지 않는다. 네트워크나 Python은 사용하지 않는다. metadata 명령은 모델 추론 계측 밖에서 실행한다.

`environment.ram_bytes`는 기존 양의 정수 또는 null이다. null에는 ram_bytes_reason이 필수이며 permission_denied/failed를 구분한다. 기존 숫자형 v2 기록은 계속 읽을 수 있다. 하드웨어 문자열 조회 실패는 not_observed 사유로 표시한다. RAM null은 acceptance를 차단한다. 다른 OS의 metadata provider는 아직 미구현이다.

exporter는 부모 디렉터리를 만들고 기존 최종 파일·디렉터리·정상/끊어진 symlink를 사전 거부한다. tempfile의 같은 디렉터리 임시 파일에 검증한 JSON을 write_all·sync_all한 뒤 persist_noclobber로 공개하고 Unix에서는 부모 디렉터리를 sync한다. 같은 경로에 경쟁한 writer 중 하나만 성공한다. 기존 evidence 파일을 갱신하려면 새 경로를 지정한다. 공개 이전 오류와 일반 drop은 임시 파일을 정리한다. 강제 종료에서는 임시 파일이 남을 수 있으나 최종 이름으로 부분 JSON이 노출되지 않는다. 공개 후 directory sync 실패는 이미 공개됐음을 오류로 알리며 기존 파일을 지우지 않는다. 파일시스템의 원자적 publish 지원이 필요하다.

2026-12-07에 고정 SDK·모델의 hash를 확인하고 실제 native 테스트 3개와 embedding/generation `--report` 실행을 통과했다. [새 실행 증거](n0-results/2026-12-07-macos-arm64-cpu/summary.json)에 두 v2 report와 v1 stdout을 연결했다. 이전 두 report는 부분 smoke 범위의 blocked다. 새 반복 benchmark와 RSS 증거는 아래 절을 따르며 전체 conformance·pressure/thermal은 남아 있다. 기존 2026-10-08 기록은 별도 보존한다.


## cold process·warm model 반복 benchmark

2026-12-07 구현·실기기 검증. `--benchmark cold_process|warm_model`과 `--report REPORT_PATH`를 함께 지정한다. 각 모드는 별도 v2 report를 만든다. `probe`와 `generate-probe`가 같은 scheduler·phase 기록·통계 계산을 사용한다.

```bash
target/release/mj-llm-n0 probe MODEL CACHE_DIR --benchmark cold_process --report cold.json
target/release/mj-llm-n0 probe MODEL CACHE_DIR --benchmark warm_model --report warm.json
```

- cold_process는 coordinator가 동일 CLI의 내부 worker를 순차 3회 시작한다. 각 worker는 모델 verify → load → 고정 fixture 1회 → unload 후 종료한다. PID·반복 번호·exit code를 `protocol.workers`에 저장하고 source/binary·adapter·artifact·profile·fixture 일치를 확인한 뒤 시도를 합친다. 프로세스 생성·대기·report 누락/파손·비정상 종료도 worker 실패로 보존하며 나머지 worker를 실행한다. coordinator는 모델을 로드하지 않는다.
- warm_model은 한 프로세스에서 verify/load를 한 번 수행한다. 같은 engine에 고정 fixture warmup 1회와 측정 5회를 전달하고 마지막에 unload한다. warmup 실패는 측정 시작을 중단한다. 측정 중 실패는 시도를 보존하며 남은 측정을 진행하고 전체 명령은 실패를 반환한다. 연산 오류 후에도 로드된 handle을 소유한 범위에서 teardown을 수행한다.
- embedding fixture 1회는 query·positive document·negative document·image·repeat query의 5회 호출이다. warmup을 포함한 6회 fixture에서 총 30회 embedding을 호출한다. 생성 fixture는 context/output limit를 고정한 새 conversation 1회이며 모델 engine은 상주한다.

기존 옵션 없는 명령과 `--report` 단독 smoke는 이전 v1 stdout 구조와 실행 횟수를 유지한다. benchmark 옵션의 stdout은 마지막 성공한 측정 fixture의 v1 결과 한 개다. embedding의 runs 배열은 이 대표 fixture 한 개를 담는다. 모든 원시값과 통계는 v2 report에 저장한다. benchmark가 실패하거나 요청한 파일 저장에 실패하면 성공 stdout을 출력하지 않고 exit 1을 반환한다. 기존 report를 보호하는 atomic no-clobber 저장 정책을 사용한다.

### v2의 선택 필드와 통계

기존 v2 record를 계속 읽도록 다음 필드를 optional/default로 추가했다. 필드가 없는 이전 record는 기존 warmup bool 기반 통계를 사용한다.

| 위치 | 필드·의미 |
|---|---|
| protocol.workers | cold worker별 iteration, 실제 process_id 또는 null, passed/failed, exit_code, error_code |
| attempt.sample | process_id, iteration, phase, residency_id |
| sample.phase | setup/warmup/measured/teardown |
| summary.setup·teardown | 통계에서 제외한 해당 phase의 attempt 수; 0이면 생략 |

cold sample iteration은 0~2이며 모두 measured다. warm은 setup iteration 0, warmup iteration 0, measured iteration 1~5, teardown iteration 6이다. residency_id는 한 번의 모델 load를 식별하는 runner의 논리 ID이며 native handle 주소를 노출하지 않는다. validator는 phase와 warmup bool·iteration 범위, 같은 warm process/residency, cold worker PID 중복과 sample 연결, 원시값에서 재계산한 summary를 검사한다.

warm의 C01 verify와 C02 load는 setup, C02 unload는 teardown이다. C03/C06은 warmup 1개와 measured 5개의 attempt로 묶는다. C03의 한 attempt에 5개 역할별 latency를 담아 각 metric의 표본 수를 동일하게 유지한다. raw warmup 값은 보존하며 measured 성공 표본만 min/median/max에 사용한다. 실패 attempt의 부분 metric도 raw에 남고 통계에서는 제외한다. 선택 지표의 null/reason도 유지한다.

summary.total은 모든 phase를 포함한다. successful은 통계 대상 성공 수, failed는 warmup/setup/teardown을 포함한 실패 수다. warmup/setup/teardown은 phase별 수이므로 실패 수와 겹칠 수 있다. exclusions에 제외 attempt ID와 사유를 남긴다. warm setup/teardown은 raw에 비용을 기록하고 summary.metrics는 비어 있다. 측정 표본이 3~5개인 이번 결과의 요약은 min/median/max다.

SDK disk cache는 호출자가 지정한 경로를 반복 간 공유하고 OS page cache는 unknown으로 기록한다. model process가 새로 시작하는 cold 조건을 검증했다. page cache purge·power/thermal 제어는 후속 작업이며 순수 load 분리와 sampled RSS는 아래 최신 구현 절을 따른다. load_and_reverify_ms에는 native wrapper의 필수 재검증이 계속 포함된다. TTFT/decode 속도는 현재 동기 SDK wrapper에서 null/reason이다.

### 실제 검증 증거

[반복 benchmark 검증 요약](n0-results/2026-12-07-macos-arm64-cpu-benchmark/summary.json)에 두 모델 × 두 protocol의 v2 파일 4개와 대표 v1 stdout을 연결했다. 실제 native 테스트 4개, native feature 일반 테스트 37개, 기본 workspace 테스트 38개, fmt·기본/native Clippy가 통과했다. native 통합 테스트는 프로세스 수·상주 세션·원시값·제외 표본·통계를 직접 검증한다. 별도 재계산으로 저장된 min/median/max와 source/binary hash 일치도 확인했다. 전체 N0 decision은 blocked다.

native 테스트의 `MJ_N0_BENCHMARK_DIR`은 테스트에서 실행한 CLI의 report/stdout/log 보관 위치, `MJ_N0_BENCHMARK_CACHE_ROOT`는 테스트용 두 모델 cache의 부모 경로다. 설정하지 않으면 테스트 임시 디렉터리를 사용한다. 이 변수는 테스트 harness에서만 읽으며 제품 CLI는 명시적 CACHE_DIR/REPORT_PATH를 사용한다. 보관 경로를 지정해 재실행할 때는 새 run 디렉터리를 사용한다.


## Native load 구간 분리와 현재 프로세스 RSS

2026-12-07 구현·실제 macOS 검증. 공개 `load`는 `load_profiled`에 위임하며 둘 다 고정 artifact 재검증을 수행한다. profiling이 hash 검사를 생략하는 경로를 추가하지 않는다. `LoadTimings`는 시도한 구간의 Duration과 failed_phase를 반환하고, 실패 전에 측정한 시간도 보존한다.

| C02 지표 | 실제 경계 |
|---|---|
| reverify_ms | `VerifiedModel`/`VerifiedGenerationModel::open`의 canonical path·file size·SHA-256 재검증 |
| load_prepare_ms | cache 디렉터리 생성·canonicalization·C string 준비 |
| load_ms | 기존 `mj_embedding_open`/`mj_generation_open` C ABI 호출 직전~반환 직후; C bridge 설정·SDK create 포함 |
| load_and_reverify_ms | 위 작업을 감싼 기존 aggregate; 직접 관측값 유지 |

native open 시간은 다른 구간을 빼서 추정하지 않는다. C ABI가 반환한 handle 검사는 타이머 종료 뒤 수행한다. `load_profiled`는 호출 시작 시 기존 timings를 초기화하고 시도하지 못한 구간을 None으로 남긴다. N0 runner는 이를 Unsupported/Failed 사유의 null로 기록한다. 실제 native 테스트에서 검증 후 다른 파일로 바꾼 경우 Reverify에서 거부되고 cache 준비·SDK open에 도달하지 않음을 확인했다. 원본 고정 모델은 변경하지 않았다.

RSS는 C bridge의 `task_info(mach_task_self(), MACH_TASK_BASIC_INFO, ...)`에서 현재 프로세스의 resident_size(bytes)를 읽는다. Rust unsafe 호출은 기존 native.rs 경계 안에 두었다. sampler는 안전한 u64 조회 함수만 호출하고 model handle을 소유하거나 호출하지 않는다. 이 API의 task는 한 프로세스에 대응한다. [Apple XNU task_info.h](https://github.com/apple/darwin-xnu/blob/main/osfmk/mach/task_info.h) · [Apple DTS의 task_info 설명](https://developer.apple.com/forums/thread/712940)

명시적 `--report`에서만 RSS sampler를 시작한다. raw RSS와 source metadata를 준비하는 비용은 모델의 native open 타이머 밖에 있다. sampler thread가 첫 baseline을 읽은 뒤 모델 동작을 허용하고, 동기 closure가 반환하여 모든 engine handle이 해제된 뒤 마지막 post-unload 읽기를 요청한다. 일반 반환·오류·Rust unwind에서 sampler를 stop/join한다. sampler stack과 raw sample 저장 비용도 프로세스 RSS에 포함된다.

C09 한 attempt는 전체 프로세스 model window를 담는다. cold는 worker마다 verify/load/fixture/unload 한 구간으로 n=3이다. warm은 setup·warmup·측정 5회·unload를 포함한 상주 구간 하나로 n=1이다. warm C09는 같은 PID/residency의 measured iteration 1에 연결한 전체 window 관찰이며, latency warmup 제외 규칙과 별도로 전체 상주의 peak를 기록한다. 기존 smoke embedding은 한 프로세스의 두 reload cycle을 한 RSS window로 관측한다.

### v2 raw series와 검증

attempt.memory를 optional로 추가했다. 기존 v2의 필드 부재는 None으로 읽으며 과거 smoke/benchmark 파일 읽기 회귀 테스트를 통과했다.

```text
memory {
  process_id, sampling_interval_ms, sample_limit,
  samples[{elapsed_ms, value, reason}], sampler_error
}
```

- baseline_rss_bytes는 첫 읽기, post_unload_rss_bytes는 마지막 읽기다. 각각 실제 관측 bytes를 저장한다.
- peak_rss_bytes는 같은 window의 유효한 raw RSS 표본 최댓값이다. 프로세스 lifetime high-water counter를 재사용하지 않는다.
- rss_sample_count, rss_sampling_interval_ms, rss_max_sample_gap_ms를 함께 기록한다. elapsed_ms는 sampler의 단조 시계 기준이다.
- 목표 주기는 10ms다. CPU 부하·OS 스케줄링·조회 지연 때문에 실제 간격이 늘 수 있으며, 이 사이의 순간 피크는 누락될 수 있다. 따라서 peak는 관측 하한이다.
- raw 표본을 60,000개까지 모으고 종료 후 endpoint 한 개를 추가한다. 한도 도달·thread 실패·조회 오류는 sampler_error 또는 해당 sample의 null/reason으로 기록한다. coverage가 불완전하면 peak를 null/reason으로 남긴다. endpoint가 관측되면 그 값은 유지한다.
- RSS 미관측은 0으로 채우지 않는다. Unsupported/PermissionDenied/Failed를 구분하며 C09 attempt를 blocked로 기록한다. 모델 동작이 실패한 window는 failed로 보존하고 통계에서 제외한다.

validator는 C09 위치·PID 연결·표본 수 한도·단조 timestamp·양의 bytes/null 사유·raw peak/endpoint·표본 수/최대 간격을 대조한다. 완전한 scalar를 만들 수 없는 window의 passed 상태를 거부한다. 모든 값이 관측돼도 C09 전체 pressure/lifecycle gate는 blocked로 유지한다.

순수 load와 RSS를 반영해 측정 정의 revision은 `n0-sync-rss-v2-1`, `n0-benchmark-rss-v2-1`, 프로젝트 C bridge revision은 `n0-sync-c-v2-rss`로 기록한다. SDK/artifact·prefix·embedding-space는 유지했다. 기존 v1 stdout의 aggregate 이름과 구조를 유지하고 새 값은 v2에 저장한다.

[실제 load/RSS 검증 요약](n0-results/2026-12-07-macos-arm64-cpu-load-rss/summary.json)에 네 조합의 raw report와 v1 stdout을 연결했다. 기본 테스트 45개, native feature 일반 테스트 44개, 실제 모델 테스트 5개, fmt·기본/native Clippy가 통과했다. 현재 결과의 최대 sampling 간격은 223.33ms다. 순간 peak 보장, power/thermal·pressure·두 모델 admission은 후속 gate다.

## 같은 프로세스 순차 교체와 admission v1

`sequential-probe EMBEDDING GENERATION CACHE --report REPORT --rss-limit-bytes LIMIT`는 하나의 CLI 프로세스에서 embedding → generation → embedding을 실행한다. 각 단계는 검증·load·고정 fixture·동기 unload를 완료한 뒤 반환한다. 다음 admission은 이전 단계의 엔진 소유권이 해제된 뒤 실행하며 동시 residency를 허용하지 않는다. 마지막 embedding은 첫 query 벡터를 유지해 교체 전후 cosine이 고정 fixture의 repeat_cosine_min 이상인지 확인한다. 벡터는 같은 embedding-space에서만 비교하며 report에 원시 벡터를 저장하지 않는다.

공통 runner의 admission 기준은 `n0-sequential-admission-v1`이다. 현재 프로세스 RSS + 다음 모델의 **증분 작업 allowance** + pending reservations + safety reserve가 명시한 process_limit_bytes 이하일 때만 다음 load를 허용한다. checked arithmetic을 사용하며 overflow·RSS 미관측·0·permission failure는 거부한다. 이 동기 도구는 한 작업만 실행하므로 pending은 0이다. allowance는 embedding 1GiB, generation 2GiB, safety reserve는 512MiB로 고정했다. 이전 macOS CPU의 관측 peak(embedding 약 569MiB, generation 약 1,546MiB)를 올림한 실험용 예산이며 모델 파일 크기로 RAM을 추정한 값이 아니다. 현재 RSS에 잔류 allocator/cache가 이미 포함돼 일부 보수적으로 중복 계산할 수 있다.

한도는 사용자가 명시하며 실제 검증은 4GiB envelope와 1byte 거부를 사용한다. OS free/available memory를 읽거나 기기 전체 RAM에서 여유를 추정하지 않는다. 이 예산은 최소 RAM, OOM 방지, GPU footprint 또는 pressure/thermal 검증을 보장하지 않는다. 제품 scheduler의 KV/media/concurrency별 reservation과 OS pressure gate는 후속이다.

측정 revision은 `n0-sequential-rss-v2-1`이며 각 판정에 policy_revision을 고정한다. v2의 optional `sequential_admission` 배열은 role·PID·한도·allowance·reserve·pending·판정 직전 RSS/null 사유·계산한 projected_bytes·admitted·completed·observed_peak_bytes를 순서대로 저장한다. 기존 v2에서 필드가 없으면 빈 배열로 읽는다. 각 허용 단계는 C09의 별도 raw RSS window에 연결하며 C01/C02/C03/C06도 namespace로 분리한다. validator는 예산과 합계·허용 경계·동일 PID·E/G/E 순서·이전 단계 완료·RSS window와 peak 일치를 대조한다. 중간 실패/거부에서 기록은 멈추며 이후 load를 실행하지 않는다. 거부 기록도 기존 atomic no-clobber exporter로 저장한 뒤 기존 형태의 실패 JSON과 nonzero exit을 반환한다.

성공적인 inference라도 peak 관측이 불완전하거나 관측 peak가 한도를 초과하면 unload 후 다음 교체를 중단한다. admission은 사전 판정이며 실행 중 강제 memory cap은 아니다. 순간 peak를 놓칠 수 있는 sampling 한계는 유지된다. 기존 `probe`/`generate-probe` stdout과 동작은 유지하며 순차 교체는 별도 명령으로만 실행한다. 전체 C09와 N0 decision은 계속 blocked다.

## 반복 교체의 잔류 RSS 기준 v1

실행 전 고정한 `n0-retention-v1`은 `sequential-soak` 전용이다. 같은 프로세스에서 E→G→E 준비 반복 1회 + 측정 반복 10회, 총 33회 load/fixture/unload를 수행한다. 이전 단회 `sequential-probe`와 일반 probe의 CLI 출력은 유지한다. 각 load는 기존 hash 재검증과 admission v1을 그대로 적용한다. 직전 embedding query 벡터를 유지해 같은 embedding-space의 다음 결과와 계속 비교한다.

각 반복의 마지막 embedding이 unload되고 RSS sampler가 join된 뒤, 250ms를 기다리고 100ms 이상 간격의 RSS를 3회 읽는다. 세 유효값의 **최댓값**을 해당 반복의 잔류 RSS로 쓴다. 준비 반복의 잔류값을 conditioning baseline으로 고정하며 결과를 보고 baseline을 다시 선택하지 않는다. 시간과 각 raw 값/null 사유를 v2에 보관한다. 이는 고정 대기 후의 snapshot이며 완전한 allocator 안정화를 뜻하지 않는다.

측정 반복 10개에 다음 세 기준을 모두 적용한다. 경계값과 같은 값은 허용한다.

| 기준 | 사전 허용 상한 |
|---|---:|
| 준비 반복 baseline 대비 측정 반복의 최대 양의 증가 | 128MiB |
| 마지막 측정 반복 − 첫 측정 반복의 잔류 RSS | 64MiB |
| 측정 10개 잔류값의 OLS 직선 기울기 | +4MiB/반복 |

기울기는 경과 시간 대신 반복 번호를 x로 사용하며 음의 기울기·감소량은 그대로 저장한다. 위 예산은 고정 CPU/small fixture의 N0 회귀 감시용이며 leak-free, 최소 RAM, 수시간 endurance 또는 모든 workload에 대한 보장이 아니다. 관측값을 보고 허용 기준을 완화하지 않는다. 잔류 예산 초과만으로는 중간 곡선을 버리지 않고 전체 10개를 수집해 failed로 판정한다. 기존 process admission/peak 한도 초과·모델 실패·RSS 미관측에서는 다음 load를 중단하고 부분 증거를 blocked/failed로 보존한다. 미관측을 0이나 통과로 바꾸지 않는다.

v2 optional `retention`은 고정 정책/대기 시간/상한, round·conditioning flag·PID·after_stage·실제 경과 시간·RSS raw 3개와 계산한 평가를 담는다. 새 `protocol.mode=sequential`, warmup_count=1, repetitions=10, metrics_revision=`n0-soak-rss-v2-1`로 단회 cold/warm benchmark와 구분한다. conditioning 단계의 연산·RSS attempt는 warmup으로 남기고 기존 phase min/median/max에서 제외한다. 측정 raw는 전부 보존하며 stdout은 마지막 반복의 3개 결과만 출력해 응답 축적을 제한한다.

공통 runner가 읽기와 판정을 연결하며, validator는 원시값에서 최대 증가·최종 증가·OLS 기울기·verdict를 재계산한다. 체크포인트 수/순서/시간/PID와 완료된 3개 단계의 연결, 고정 예산과 revision, warmup 제외, incomplete의 passed 승격을 검증한다. RSS 원시 표본은 runner에 계속 보관되므로 이 자체의 메모리 증가도 측정에 포함된다. 체크포인트의 `retained_sample_capacity_bytes`는 당시 표본 Vec capacity × Rust sample 크기의 진단값이다. allocator 전체 footprint가 아니며 RSS에서 빼지 않는다. C09 전체 gate와 전체 N0 acceptance는 별도로 blocked를 유지한다.

## SDK·allocator·OS 잔류 대조 실험 v1

`memory-control E G CACHE --report REPORT --control CONTROL`은 별도 개발 진단 명령이다. 기존 CLI 출력·`n0-retention-v1`의 준비 1회+측정 10회·128MiB/64MiB/+4MiB 기준은 유지한다. 같은 고정 SDK/model/backend/cache에서 다음 세 slot을 11회 실행한다. model admission은 기존 4GiB envelope를 적용한다. `noop`은 runner/RSS sampler만 수행하고 모델을 열지 않는다.

| control | round당 slot | 비교 목적 |
|---|---|---|
| ege | E, G, E | 원래 반복 workload 재현 |
| embedding | E, noop, E | embedding 노출 22회 고정 |
| generation | noop, G, noop | generation 노출 11회 고정 |
| load_only | E load/unload, G load/unload, E load/unload | 추론 없이 모델 생성/파괴 비용 |
| harness | noop, noop, noop | 기록/RSS sampler 자체 대조 |
| fresh_ege | E, G, E를 한 round만 | 별도 process 3회로 lifetime 대조; 10회 기준 판정 불가 |

각 round의 기존 잔류 checkpoint 직후 `TASK_VM_INFO`의 current resident/physical footprint/internal/external/reusable/compressed bytes와 `malloc_zone_statistics(NULL,...)`의 모든 등록 malloc zone live/reserved/blocks를 함께 읽는다. 각 gauge는 별개 의미이므로 RSS와 malloc reserved를 동일시하거나 서로 빼서 SDK 소유 bytes로 단정하지 않는다. 커스텀 mmap allocator는 malloc zone 통계에 포함되지 않을 수 있다. bridge open/close 카운터는 opaque handle 생성과 C close/delete 반환을 추적하며 SDK 내부 allocation 해제를 증명하지 않는다.

모든 예정 round가 끝난 뒤에만 자연 대기 5초 → snapshot → `malloc_zone_pressure_relief(NULL,0)` → 즉시 snapshot → 자연 대기 5초 → snapshot을 수행한다. 이 API는 현재 process의 모든 malloc zone에 최선의 반환을 요청하며 반환 bytes=0도 유효하다. OS 전체에 압력을 만들거나 model handle을 강제 해제하지 않는다. 원래 잔류 criterion은 이 개입 **이전** checkpoint만 사용하고, 개입으로 줄어든 RSS를 원래 기준의 통과로 바꾸지 않는다.

v2 optional `attribution`에 revision/control/PID/slot별 admission·고정 retention/원시 VM+malloc snapshot/5초 대기·relief 반환값 또는 null 사유/원시값에서 계산한 차이를 저장한다. snapshot 미관측은 0으로 채우지 않는다. validator는 plan·노출 수·PID·native handle 카운터·warmup·대기 시간·RSS peak 연결·파생 차이와 원래 정책을 대조한다. metric revision은 `n0-memory-attribution-v1`, 좁은 bridge revision은 `n0-sync-c-v3-memory-diagnostics`다. 새 unsafe는 runtime-litert의 own-process 통계 조회/allocator 호출 경계에만 둔다. SDK나 사용자 자료를 외부로 보내지 않는다.

해석은 (1) model 없음/생성만/추론 포함의 workload 효과, (2) malloc live와 reserved 변화, (3) 자연 대기와 명시적 relief의 차이, (4) VM resident/reusable/compressed/footprint 변화, (5) fresh process 재시작을 결합한다. snapshot만으로 allocation의 SDK call stack 소유권이나 순수 leak을 확정하지 않는다. 원인별 지지 근거와 미확정 범위를 결과 문서에 함께 남긴다.

근거: [Apple malloc header](https://github.com/apple-oss-distributions/libmalloc/blob/main/include/malloc/malloc.h)의 zone 합계·best-effort relief 정의, [Apple XNU task_info.h](https://github.com/apple-oss-distributions/xnu/blob/main/osfmk/mach/task_info.h)의 VM gauge 정의. 실제 빌드는 설치된 macOS SDK header를 사용한다.
