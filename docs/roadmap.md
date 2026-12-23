# mj-llm 구현 로드맵

[한국어](roadmap.md) | [English](roadmap.en.md) | [日本語](roadmap.ja.md)

체크되지 않은 항목은 미구현입니다.

- [x] 독립 저장소, 설계서, Rust workspace 골격 준비
- [x] N0 부분: SDK/artifact pin, macOS CPU load·text/image embed·generate·unload probe와 자동 테스트
- [ ] N0: LiteRT-LM SDK·artifact 고정, PC 3 OS/Android/iOS load·text/image embedding feasibility
- [ ] N0: 공식 문서 간 prefix 차이와 전처리 정합성을 golden fixture로 검증
- [ ] N1: 모델 다운로드·검증·import, runtime registry, 메모리 admission
- [ ] N1: PC 문서·사진 색인, 검색, 근거 대화, SQLite 저장·복구
- [ ] N2: Android/iOS/iPadOS 앱, 휴대폰·태블릿, 권한·background·열·강제 종료 복구, 첫 공통 출시
- [ ] N3: 음성·영상 구간 색인, 검색·재생 위치 인용
- [ ] N4: 추가 모델·adapter, 선택형 개발자 API, MCP, 신뢰 노드와 프로젝트 이동

## 첫 구현 작업

N0에서 플랫폼별 SDK/빌드/실기기와 정확한 artifact revision을 선정한다.
이미 사용 가능한 Python 임베딩 비교 도구를 native 지원 증거로 사용하지 않는다.
PC 기능을 크게 구현하기 전에 Android/iOS의 feasibility를 확인한다.

첫 실험은 load → text/image embedding → unload다. 이어서 소형 생성 모델의 load·첫 토큰·완료·취소와 두 모델의 순차 교체를 확인한다. Rust 골격 확장이나 PC UI 구현이 이 판단을 앞서지 않게 한다.

## N0 공통 검증의 다음 구현 순서

2026-12-07 설계 반영. 완료 표시는 라이브러리 구현 범위이며 실제 플랫폼 검증 완료와 구분한다. [공통 검증·측정 계약](n0-adapter-validation.md)이 종료 조건이다.

- [x] capability declared/observed 타입, 기록 v2 serializer/validator와 fixture 기술 타입을 구현한다. 필수 case 누락·미관측 지표·잘못된 상태 전이의 acceptance를 차단하며 기존 CLI 출력을 유지한다.
- [ ] 플랫폼별 fixture manifest와 C01~C10의 실제 기대 결과·tolerance·timeout·사전 예산을 고정한다.
- [x] macOS 동기 probe의 공통 단계 계측 runner와 명시적 `--report` 경로의 atomic 파일 exporter를 연결한다. 부분 case와 실패 시도를 v2로 저장한다.
- [x] 고정 SDK/모델 hash 확인 후 새 runner의 macOS arm64 CPU native 테스트 3개와 embedding/generation `--report` 실행을 통과했다. [2026-12-07 검증 기록](n0-results/2026-12-07-macos-arm64-cpu/summary.json)을 따른다.
- [x] cold process 3회·warmup 1회 후 warm model 5회 scheduler와 phase별 원시값·min/median/max를 구현하고 두 모델의 macOS native CLI로 검증했다. [반복 측정 증거](n0-results/2026-12-07-macos-arm64-cpu-benchmark/summary.json)를 따른다.
- [x] 필수 hash 재검증·cache/path 준비·native C ABI open 시간을 분리하고 RSS baseline/관측 peak/post-unload와 raw series를 기록했다. [실제 네 조합의 검증](n0-results/2026-12-07-macos-arm64-cpu-load-rss/summary.json)을 따른다.
- [x] 같은 프로세스 E→G→E 순차 교체와 실험용 RSS admission·거부를 공통 runner/v2에 구현했다. 실제 검증 결과는 아래 실행 기록을 따른다.
- [x] 준비 E→G→E 1회 + 측정 10회의 반복 runner와 고정 잔류 RSS 기준을 구현·실측하고 실패 증거를 보존했다. [실행 결과](n0-feasibility.md#2026-12-07-반복-교체-실측-잔류-rss-기준-실패)를 따른다.
- [x] SDK workload·malloc live/reserved·VM residency/압축·대기/relief·fresh process의 실제 대조를 수집하고 거시적 잔류 경로를 분해했다. [대조 결과](n0-feasibility.md#2026-12-07-sdkallocatoros-잔류-대조-결과)를 따른다.
- [ ] allocation stack/empty-region 반환의 정밀 원인과 matched idle-only/allocator-only 대조를 보강하고 고정 자원 기준 개선을 검증한다. 현재 C09 failed다.
- [ ] power/thermal·OS memory pressure, KV/media별 제품 reservation과 기기별 resource budget을 검증한다.
- [ ] streaming·SDK 중지 확인·취소 경합을 검증한다. 두 모델의 동기 순차 교체는 위 단회 검증과 반복 RSS 검증으로 별도 기록한다.
- [ ] Android/iOS host harness와 Windows/Linux adapter에 같은 계약을 적용하고 golden 품질·자원·offline 패키징 증거를 채운다.

기존 macOS 단회 자원 관찰과 smoke 결과는 유지한다. 새 runner 통과나 N0 accepted로 소급 계산하지 않는다. 모바일 feasibility를 PC UI보다 먼저 확인하는 순서는 유지한다.

## 단계별 산출물과 종료 조건

| 단계 | 산출물 | 종료 조건 | 현재 상태 |
|---|---|---|---|
| N0 | SDK/artifact lock, 플랫폼별 PoC, golden fixture, 기준 기기·OS·RAM 표 | Windows x64/macOS arm64/Linux x64/Android arm64/iOS arm64에서 load·embed·generate 및 자원 측정; 차단 항목 해소 | 진행 중: macOS CPU smoke·cold/warm 반복 latency·v2 report 검증 통과; 나머지 플랫폼·취소·품질·자원 gate 미완료 |
| N1 | capability·실제 상한·runtime 상태 조회, 공통 코어, 모델 저장소, PC 앱, 색인·검색·대화, JSON import | PC 3 OS의 설치·offline E2E, G1~G10 해당 범위 통과; PC 미리보기 | 미구현 |
| N2 | Android·iOS/iPadOS 앱과 배포 패키지 | Android 휴대폰·태블릿/iPhone/iPad 실기기 E2E와 PC 회귀 통과; 첫 전체 플랫폼 출시 | 미구현 |
| N3 | audio/video decoder와 구간 검색·인용 | modality별 품질, 시간 위치, 장시간 취소·복구 gate | 미구현 |
| N4 | Axum facade·선택 Protobuf 평가, 모델 확장, API conformance, MCP·신뢰 노드·이동 | 기능별 보안·호환성 gate; 자동 외부 전송 없음 | 미구현 |

정확한 SDK·artifact revision/hash는 조사값을 추측해 적지 않고 N0 결과로 고정한다. 각 플랫폼 결과에는 소스 commit·빌드 도구·기기·OS·backend·fixture·측정치·재현 명령을 기록한다. 한 OS의 성공을 다른 OS 결과로 복제하지 않는다.

## 출시 판단

- 필수 플랫폼에서 공통 기능이 모두 통과해야 전체 플랫폼 지원 완료다. PC만 통과하면 PC 미리보기로 표시한다.
- SDK 미지원 또는 메모리 실패는 `blocked`로 남긴다. 내장 대체 adapter를 검토하되 필수 OS 제거·자동 원격 실행으로 성공 처리하지 않는다.
- Windows ARM64/macOS Intel/Linux arm64 등 추가 조합은 별도 검증 후 지원 표에 승격한다.
- 브라우저 단독 실행은 현재 후속 후보라는 가정이다. 필수로 변경되면 N0에 JS/WASM·저장 한도·WebGPU·오프라인 검증을 추가하고 N2 gate도 갱신한다.

## 계승하되 후속으로 남긴 작업

기존 기획의 Model Lab/Project Arena, Quick RAG, 세션 품질 프로필, 대화 분기, 다중 protocol facade, Portable Workspace, 모델별 agent routing은 확장 backlog다. N0를 이 기능들의 구현 작업으로 확대하지 않는다. [제품 기획서](product-plan.md)의 P01~P10과 [계승 기록](project-separation.md)을 기준으로 우선순위를 관리한다.

## 초기 확인 결과

[작업별 파인튜닝](fine-tuning.md)의 Rust 선택·파일 검증 예제는 N0 실행 경로와 분리했다. macOS CPU에서 LoRA 설정과 병합본 로드 경로를 실험용으로 연결했다. 유효한 학습 결과 적용과 제품 카탈로그 연동은 미검증이다.

공통 코어에 모델 SHA-256 검사·profile·벡터 검증을 구현했고 별도 crate에서 macOS C ABI를 연결했다. CLI로 실제 embedding/generation을 실행할 수 있다. 일반 테스트 12개와 실제 모델 통합 테스트 3개를 로컬에서 통과했고 fmt·Clippy도 통과했다. Windows/Linux/macOS 공통 CI 정의를 추가했으나 원격 실행 결과는 아직 없다.

사용자 앱·색인·검색 저장소는 아직 없다. 현재 CLI의 성공은 전체 N0 종료나 PC/모바일 제품 완성을 의미하지 않는다. [실행 방법·실측·남은 항목](n0-feasibility.md)을 기준으로 다음 작업을 진행한다.


## 2026-12-07 native 재검증

SDK zip/library/header와 두 모델의 고정 SHA-256을 확인한 뒤 native feature 일반 테스트 30개, 실제 모델 테스트 3개, 기본 workspace 테스트 31개와 fmt·기본/native Clippy를 통과했다. 두 모델은 별도 CLI로 순차 실행해 기존 v1 stdout과 atomic v2 report를 보관했다. [실측과 남은 N0](n0-feasibility.md#2026-12-07-새-runner의-실제-native-재검증)을 따른다. report decision은 blocked이며 전체 C01~C10 acceptance와 cold/warm 반복 성능 검증은 계속 미완료다.


## 2026-12-07 반복 benchmark 구현·실측

공통 runner에 fresh process 3회와 resident model의 warmup 1회 후 측정 5회를 구현했다. 실제 두 모델로 네 조합을 실행해 v2 raw/통계를 보관했고, native 테스트 4개와 기본 테스트 38개를 통과했다. [검증 상세](n0-feasibility.md#2026-12-07-coldwarm-반복-benchmark)를 따른다. 이후 순수 load 분리와 RSS 계측을 아래 실행에서 완료했다. 다음 N0 작업은 power/thermal·pressure/admission, streaming·취소·deadline, 품질 corpus, 다른 플랫폼의 실기기 feasibility다. 전체 C01~C10 gate는 계속 미완료다.


## 2026-12-07 load/RSS 구현·실측

mandatory hash 재검증을 유지하고 native open·재검증·준비 시간을 분리했다. 공통 runner가 현재 process RSS를 10ms 목표로 관측하며 cold worker별 3개 window, warm model 전체 상주 1개 window를 v2에 저장한다. 기본 테스트 45개와 실제 모델 테스트 5개를 통과했다. [실측과 sampling 한계](n0-feasibility.md#2026-12-07-native-load-분리rss-실측)를 따른다. RSS peak는 관측 하한이며 C09 전체 pressure/lifecycle gate는 계속 미완료다.

## 2026-12-07 같은 프로세스 순차 교체·admission

공통 runner에 unload 경계의 RSS admission을 연결하고 E→G→E를 같은 PID에서 검증했다. explicit process envelope와 모델별 증분 allowance/reserve를 v2에 기록한다. 실제 모델에서 4GiB 허용, 1byte 초기 거부, 2GiB handover 거부 세 경우를 통과했다. 기본 47개·native 일반 46개·실제 모델 1개(세 시나리오), fmt와 두 Clippy가 통과했다. [실측·한계·남은 gate](n0-feasibility.md#2026-12-07-같은-프로세스-교체admission-실측)를 따른다. 제품 OS pressure/thermal 정책·동시성/KV/media reservation·장기 반복 교체 예산은 미완료이며 전체 N0는 blocked다.


## 2026-12-07 반복 교체 잔류 RSS: 구현·실측 완료, 기준 실패

동일 PID에서 준비 1회 + 측정 10회(33개 model session)를 254.31초 실행했다. v2의 고정 retention 정책·raw checkpoint·계산/판정 검증과 기존 CLI 호환성을 구현했다. 최대 증가 1,038.33MiB·최종 증가 893.41MiB·OLS +104.15MiB/반복으로 세 기준을 모두 초과했다. [증거](n0-results/2026-12-07-macos-arm64-cpu-retention/summary.json)를 보존하고 C09 failed / 전체 N0 blocked를 유지한다. 기본 51개·native 일반 50개·실제 모델 1개와 fmt·두 Clippy는 수집/판정 구현 검증을 통과했다. 잔류 기준은 통과하지 않았다. 우선 후속은 SDK/allocator/OS residency 분해와 같은 고정 정책의 재현·원인 수정 검증이다.


## 2026-12-07 SDK·allocator·OS 대조

8개 실제 process에서 model session 108개를 수행했다. EGE·단일 모델·load-only·harness와 fresh 3회, 개입 전 고정 RSS 판정, VM/malloc/handle raw와 tail 5초 대기·relief·5초 대기를 v2에 연결했다. EGE는 최대 증가 456.19MiB로 기준 실패를 재현했다. load-only와 harness는 통과했다. malloc live 약 1–2MiB 대비 큰 empty/fragmented 구역과 OS 압축/회수 시점을 관측했으며 GiB live SDK 누수로 확정하지 않았다. relief 반환은 모두 0bytes였다. [원인별 근거와 한계](n0-feasibility.md#2026-12-07-sdkallocatoros-잔류-대조-결과)를 따르며 기존 정책·CLI는 유지한다. 기본 53개·native 일반 52개·실제 matrix 1개, fmt·두 Clippy는 통과했으나 C09 failed / N0 blocked는 유지한다.

- [x] [Muse 로컬 텍스트 Provider와 CLI](muse.md) 구현
- [ ] Glimmer 실서버 추론과 [기기별 메모리·문맥 비교](local-inference-notes.md) 검증
