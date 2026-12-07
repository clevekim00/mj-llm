# N0 네이티브 검증 구현·실행 기록

[한국어](n0-feasibility.md) | [English](n0-feasibility.en.md) | [日本語](n0-feasibility.ja.md)

2026-10-08. 제품 전체가 아닌 첫 native feasibility 구현이다. Ollama/Python 프로세스 없이 Rust CLI → 자체 C bridge → 공식 LiteRT-LM C API를 호출한다. 자동 다운로드·사용자 자료 전송 코드는 없다.

## 구현 범위

| 위치 | 실제 구현 |
|---|---|
| `catalog/n0.lock.json` | SDK commit, macOS 라이브러리·헤더·zip hash, 검색/생성 모델 revision·크기·SHA-256 |
| `crates/app-core` | 스트리밍 SHA-256 검증, 모델별 proof 타입, 고정 text prefix, 벡터 차원·finite·norm 검증, 다른 space 비교 거부 |
| `crates/runtime-litert` | thread-confined safe wrapper, C++ 예외 차단 C ABI, 입력/출력 복사, RAII 해제, CPU embedding·동기 generation |
| `crates/n0-probe` | `pin`, `verify`, `probe`, `generate-probe`; 기존 stdout과 명시적 `--report` v2 파일·실패 exit code |
| `fixtures/n0` | 직접 만든 64×64 빨간 PNG; 고정 한국어 입력·생성 prompt와 image hash는 `smoke.json`에 기록 |
| `scripts/test-n0-macos.sh` | native 빌드·일반 테스트·실모델 테스트·Clippy 재현 |
| `.github/workflows/rust.yml` | Windows/Linux/macOS 공통 Rust 검사 정의; native/device 시험은 아님 |

공통 코어는 `unsafe_code=forbid`다. unsafe는 `runtime-litert/src/native.rs`에 한정하며 ABI 호출마다 소유권·버퍼 수명 근거를 적었다. bridge는 C++ exception을 상태 코드로 바꾸고 외국 allocator의 메모리를 Rust에서 해제하지 않는다. 엔진은 `!Send/!Sync`, 추론은 `&mut self`를 요구한다. 동기 호출 종료 전에 unload할 수 없으며 callback은 아직 사용하지 않는다.

SDK·가중치는 저장소에 포함하지 않는다. 빌드 시 SDK 라이브러리와 사용 헤더를 해시 검증하고, 실행 전 모델 크기·해시를 검증한다. native load 직전에도 모델을 재검증한다. N0는 개발자가 소유한 **변경하지 않는 로컬 파일**을 전제로 하며, 다른 프로세스의 검증 후 파일 교체까지 막는 제품 ModelStore는 미구현이다. 빌드 이후 SDK 파일도 교체하지 않는다.

## 고정 입력과 출처

- LiteRT-LM `0.18.0`, commit `b2f686e2ed4718fb84ec398a61dd59ca0f0aff27`: [공식 패키지와 zip checksum](https://github.com/google-ai-edge/LiteRT-LM/blob/b2f686e2ed4718fb84ec398a61dd59ca0f0aff27/Package.swift).
- 검색: [고정 EmbeddingGemma 2 text-vision 배포](https://huggingface.co/litert-community/embeddinggemma-2-text-vision-440m-litert-lm/tree/e301f74d5551b0c2641bd5cb4652a76239d5c5f8), 387,710,976 bytes. SHA-256은 lock에 기록했다.
- 생성: [고정 Qwen3-0.6B 배포](https://huggingface.co/litert-community/Qwen3-0.6B/tree/a3c5d805ae362dff7f580bc25f2dfb9a5a7eaa76), 614,236,160 bytes. 첫 제품 모델 확정이 아닌 작은 N0 생성 후보다.
- 모델·SDK 라이선스는 각 배포 원본을 따른다. 이 저장소의 MIT가 가중치 라이선스를 대체하지 않는다.

검색 profile은 CPU float32, 2 threads, text signature 128~512, vision 70 tokens/image, SDK special tokens, L2 normalize, output 768, overflow error다. SDK가 이미지를 decode/resize한다. N0의 합성 PNG에는 EXIF가 없다. 제품 EXIF·픽셀 상한·권한 asset adapter는 아직 미구현이므로 사용자 이미지 수집 기능으로 사용하지 않는다.

prefix는 `task: search query | text: `와 `task: search result | text: `를 사용하는 **실험 profile**이다. 문자열 회귀 테스트와 한국어 smoke 순위는 통과했지만 모델 카드의 다른 prefix와 비교하는 품질 corpus 검증은 남았다. 프로덕션 검색 최적값으로 확정하지 않는다. SDK/model/profile·OS/architecture 변경은 embedding-space ID를 바꾸며 생성 모델의 변경만으로 검색 space를 바꾸지는 않는다.

생성은 CPU, context 512, output 최대 32 tokens, top-p sampler(k=1, p=1, temperature=1, seed=0), artifact 내장 template, `enable_thinking=false` 요청을 사용한다. SDK CPU sampler에서 GREEDY와 TOP_K는 실제로 `UNIMPLEMENTED`를 반환해 [고정 소스의 지원 경로](https://github.com/google-ai-edge/LiteRT-LM/blob/b2f686e2ed4718fb84ec398a61dd59ca0f0aff27/runtime/components/sampler_factory.cc)를 확인하고 TOP_P로 수정했다. 응답의 빈 think tag는 제거하지 않고 raw SDK 결과로 기록한다.

## 준비·실행

개발 도구는 Rust 1.95.0, macOS C++ compiler/Xcode command-line tools를 사용했다. 제품 사용자에게 요구하는 의존성이 아니다. SDK가 없는 기본 Rust 빌드는 네이티브 호출을 `Unavailable`로 거부한다.

저장소 루트에서 아래 파일을 받는다. 약 1.05GB 다운로드와 추론 메모리가 필요하다. 다운로드를 원치 않으면 동일 hash의 기존 파일을 직접 지정한다.

```bash
mkdir -p downloads/n0 models .mj-llm/n0
curl -fL https://github.com/google-ai-edge/LiteRT-LM/releases/download/v0.18.0/CLiteRTLM_mac.xcframework.zip -o downloads/n0/sdk.zip
shasum -a 256 downloads/n0/sdk.zip
# 예상: 5f6ee68d95eeccb084c6e66d5ee47255e3020fa0fb29696dd0301ae26d6cfb4f
unzip -q downloads/n0/sdk.zip -d downloads/n0/sdk
curl -fL https://huggingface.co/litert-community/embeddinggemma-2-text-vision-440m-litert-lm/resolve/e301f74d5551b0c2641bd5cb4652a76239d5c5f8/embeddinggemma-2-text-vision-440m.litertlm -o models/embeddinggemma-2-text-vision-440m.litertlm
curl -fL https://huggingface.co/litert-community/Qwen3-0.6B/resolve/a3c5d805ae362dff7f580bc25f2dfb9a5a7eaa76/Qwen3-0.6B.litertlm -o models/Qwen3-0.6B.litertlm
```

zip hash가 다르면 압축을 풀지 않는다. native build는 압축 해제된 라이브러리와 헤더도 lock과 대조해 불일치 시 중단한다. 모델은 CLI가 해시를 검사한다.

```bash
cargo run -p mj-llm-n0 --locked -- pin
cargo run -p mj-llm-n0 --release --locked -- verify models/embeddinggemma-2-text-vision-440m.litertlm
bash scripts/test-n0-macos.sh downloads/n0/sdk/CLiteRTLM_mac.xcframework/macos-arm64_x86_64 models/embeddinggemma-2-text-vision-440m.litertlm models/Qwen3-0.6B.litertlm
```

CLI만 실행할 때:

```bash
export MJ_LITERT_SDK_DIR="$PWD/downloads/n0/sdk/CLiteRTLM_mac.xcframework/macos-arm64_x86_64"
export DYLD_LIBRARY_PATH="$MJ_LITERT_SDK_DIR"
cargo build -p mj-llm-n0 --release --features native-macos --locked
target/release/mj-llm-n0 probe models/embeddinggemma-2-text-vision-440m.litertlm .mj-llm/n0/embedding-cache
target/release/mj-llm-n0 generate-probe models/Qwen3-0.6B.litertlm .mj-llm/n0/generation-cache
```

stdout은 성공 JSON이고 stderr에는 SDK 진단이 추가될 수 있다. 실패는 exit 1이며 성공 JSON을 내지 않는다. `verify`는 무결성만 검사한다. `probe`는 2회 load → 한국어 text embedding 4회 + image embedding 1회 → unload를 실행한다. `generate-probe`는 고정 산술 질문의 비어 있지 않은 답변을 확인한다. 모델 준비 후 추론 경로에 네트워크·Python·Ollama는 필요 없다.

## 테스트와 결과

- 일반 테스트 12개: SHA-256 표준 벡터·변조·잘림, short read/Interrupted/실제 I/O 오류, 잘못된 모델, lock pin, vector dimension/NaN/Inf/zero norm, space 혼합 거부, cosine, prefix, CLI 오류, native 비활성 시 가짜 결과 방지.
- 실제 모델 테스트 3개: text/image·repeat·reload, 손상 이미지·1509-token overflow 오류 후 복구, 소형 모델 생성·해제. `#[ignore]`로 일반 CI와 분리하며 위 shell script가 명시적으로 실행한다. 환경 변수가 없으면 실행을 성공으로 건너뛰지 않고 실패한다.
- `cargo fmt --all -- --check`, `cargo test --workspace --locked`, `cargo clippy --workspace --all-targets --locked -- -D warnings` 통과. native feature 포함 release 테스트와 Clippy도 통과.
- GitHub CI는 작성만 했으며 원격 실행·다른 OS 통과를 주장하지 않는다.

로컬 장비: MacBookPro17,1 (arm64), RAM 16GiB, macOS 27.0 (26A428). 검색 질의의 positive cosine은 약 0.893, negative는 약 0.665, 반복 cosine은 0.9999999999999999, 이미지 norm은 약 0.99999985였다. 생성 응답에는 `2 + 2 = 4`가 포함되었다. 샘플 한 개의 기능 확인이며 검색/답변 정확도 보장이 아니다.

[기계 판독 검증 기록](n0-results/macos-arm64-cpu.json)에 최종 소스 파일 hash·toolchain·SDK/artifact·결과를 기록했다. `time -l`로 두 probe를 순차 실행한 단회 관찰값은 다음과 같다. RSS와 footprint는 다른 OS 지표이므로 합산하지 않는다.

| probe | 최대 RSS (bytes) | peak memory footprint (bytes) |
|---|---:|---:|
| text/image embedding + reload | 654,360,576 | 311,657,576 |
| Qwen3 생성 | 1,700,397,056 | 1,072,269,616 |

처음 sandbox 안의 `time -l`은 자원 계측용 sysctl 권한 때문에 실패했고 추론 자체는 성공했다. 위 값은 계측 권한을 확보한 순차 재실행 결과다. 추론 검증 테스트는 sandbox 안에서도 별도로 통과했다.

`load_and_reverify_ms`에는 모델 해시 재검사 시간이 포함된다. `inference_ms`는 다섯 embedding 호출의 합이며 단일 질의 latency나 p95가 아니다. OS cache·개발 중 부하가 있는 단회 측정을 정식 성능 기준으로 사용하지 않는다. 원시 벡터·사용자 자료는 보고서에 저장하지 않는다.

## 플랫폼 상태와 다음 gate

| 조합 | 구현·검증 상태 |
|---|---|
| macOS arm64 CPU | native adapter 구현, 실제 embedding/generation smoke 통과; N0 전체 accepted는 아님 |
| macOS Intel | universal SDK에 slice 존재; 이 프로젝트의 실행 미검증 |
| Windows x64 / Linux x64 | 공통 Rust CI 정의만 있음; native adapter·실행 미검증 |
| Android arm64 | native host adapter·실기기 미검증 |
| iOS/iPadOS arm64 | native host adapter·실기기 미검증; 로컬 장치 목록의 iPad가 unavailable 상태여서 실기기 실행하지 않음 |

남은 N0: 다른 OS SDK/host bridge의 고정·실기기 실행, streaming 첫 토큰·취소·중복 terminal 방지, 자원·발열·메모리 pressure, 두 모델을 같은 앱에서 순차 교체하는 admission, prefix 대조 corpus와 검색 품질, 서명 패키지 설치. N1 UI·SQLite·자료 색인 구현은 이 gate와 분리해 관리한다. 현재 동기 probe는 강제 취소 API·deadline·GPU fallback을 제공하지 않는다.


## 공통 검증 계약 추가

2026-12-07에 [adapter 공통 검증·측정 계약](n0-adapter-validation.md)을 설계했다. C01~C10과 기록 v2는 다음 구현 기준이며 현재 CLI가 생성하는 형식과 구분한다. 이 문서의 기존 실측·legacy JSON은 그대로 보존한다. capability 타입과 기록 v2 serializer/validator, fixture 기술 타입은 라이브러리로 구현했다. macOS 동기 probe의 공통 단계 계측 runner와 atomic 파일 exporter를 연결했다. 기존 probe 출력은 v1이며 `--report REPORT_PATH`를 지정하면 별도 v2 파일을 저장한다. 2026-12-07에 새 runner의 실제 macOS native smoke와 report 저장을 재검증했다. cold/warm 반복 benchmark는 아래 최신 절에 구현·실측을 기록했다. RSS와 load 분리는 아래 최신 절에 기록했다. streaming·취소·pressure/thermal은 후속 작업이다.


## 선택형 기록 v2 저장

SDK 준비·native 빌드 후 실행한다. 부모 디렉터리는 생성하며 기존 report 파일은 보호한다.

```bash
target/release/mj-llm-n0 probe models/embeddinggemma-2-text-vision-440m.litertlm .mj-llm/n0/embedding-cache --report .mj-llm/n0/runs/embedding-001/result.json
target/release/mj-llm-n0 generate-probe models/Qwen3-0.6B.litertlm .mj-llm/n0/generation-cache --report .mj-llm/n0/runs/generation-001/result.json
```

성공 stdout은 기존 v1 구조다. report 옵션은 probe 실패 시에도 시도와 오류를 저장하며 파일 저장 실패는 exit 1이다. 측정된 하위 연산과 전체 conformance를 구분해 decision은 blocked로 기록한다. 하드웨어 조회 권한이 없으면 RAM은 null/사유로 기록한다. 원자적 공개·동시 writer·symlink 보호·세부 지표는 [공통 계약](n0-adapter-validation.md)의 구현 절을 따른다. 실제 모델을 사용하는 기존 native 테스트에 report 검증을 추가했으며 SDK/모델이 준비된 환경에서 명시 실행해야 한다.


## 2026-12-07 새 runner의 실제 native 재검증

[검증 요약](n0-results/2026-12-07-macos-arm64-cpu/summary.json)에 준비·실행·검사 결과를 연결했다. 기존 2026-10-08 단회 관찰과 별도 기록이다. 이 절은 앞선 동기 smoke 재검증 기록이다. 당시 Rust 구현 변경 없이 준비된 SDK와 실제 모델로 실행했다. 이후 반복 benchmark의 Rust 구현과 실행은 아래 별도 절에 기록했다.

### 준비와 무결성

`catalog/n0.lock.json`의 SDK 0.18.0과 두 고정 model revision을 사용했다. [준비 검증 기록](n0-results/2026-12-07-macos-arm64-cpu/preparation.json)에 zip·추출된 library/4개 header·모델의 실제 SHA-256과 byte 수를 저장했다. zip 검증 후 macOS slice의 필요한 파일만 추출하고 각 파일을 다시 검증했다. build.rs도 library/header를, 두 probe는 load 전에 모델을 재검증했다.

| 입력 | 실제 bytes | SHA-256 |
|---|---:|---|
| SDK zip | 45,143,303 | `5f6ee68d95eeccb084c6e66d5ee47255e3020fa0fb29696dd0301ae26d6cfb4f` |
| macOS SDK dylib | 137,802,416 | `9526db9ee35e7eb4a5a58ac1e53330032f22a13890bd4ee01818fb380a57a362` |
| EmbeddingGemma 2 text-vision | 387,710,976 | `92dcbea108899e5d6e30d919b0744f90d9967e80c67a4ab5503ac16d54f62eb0` |
| Qwen3-0.6B | 614,236,160 | `555579ff2f4fd13379abe69c1c3ab5200f7338bc92471557f1d6614a6e5ab0b4` |

다운로드한 SDK·가중치는 gitignore된 downloads/models에 보관했다. 공유 기록에는 hash와 실행 증거만 담았다.

### 실제 실행과 검사

장비는 MacBookPro17,1, Apple M1 arm64, RAM 17,179,869,184 bytes(16GiB), macOS 27.0.1 build 26A434다. Rust 1.95.0, Apple clang 21.0.0, native-macos release CPU·2 threads로 실행했다. 빌드 시 source commit은 `46bc705238b10ff0cebcd359d15b14a9ee73abf5`, dirty=true다. 각 report의 전체 source hash와 실행 binary hash를 실제 파일과 다시 대조했고 모두 일치했다.

- `bash scripts/test-n0-macos.sh ...`가 native feature release 일반 테스트 30개와 명시적 실제 모델 테스트 3개를 통과했다. 3개 native 시험은 30.04초에 완료했다.
- native 시험은 text/image·repeat·reload와 v2 report 검증, 손상 이미지·token 초과 오류 후 정상 요청 회복, Qwen3 생성·unload와 v2 report 검증이다. embedding native 시험은 CLI의 `--report` 진입점을 사용한다.
- 별도로 fmt, SDK 없는 기본 workspace 테스트 31개, 기본/native Clippy를 통과했다. 빌드 공간을 줄이기 위해 CARGO_INCREMENTAL=0, dev/test debug=0을 해당 검사 명령의 환경에만 적용했다.
- native 테스트는 sandbox에서 수행했다. 영구 report 2개는 하드웨어 조회 권한이 있는 로컬 실행에서 embedding 후 generation 순서로 저장해 RAM/CPU를 관측했다. 모델 입력은 저장소의 합성 PNG와 고정 prompt다.

동일 release CLI의 재현 명령은 다음과 같다. export와 SDK/model 준비는 앞 절을 따른다. 이미 있는 report 경로에는 새 run 이름을 사용한다.

```bash
target/release/mj-llm-n0 probe models/embeddinggemma-2-text-vision-440m.litertlm .mj-llm/n0/runs/2026-12-07-native/embedding-cache --report .mj-llm/n0/runs/2026-12-07-native/embedding-v2.json
target/release/mj-llm-n0 generate-probe models/Qwen3-0.6B.litertlm .mj-llm/n0/runs/2026-12-07-native/generation-cache --report .mj-llm/n0/runs/2026-12-07-native/generation-v2.json
```

[Embedding v2](n0-results/2026-12-07-macos-arm64-cpu/embedding-v2.json)와 [generation v2](n0-results/2026-12-07-macos-arm64-cpu/generation-v2.json)는 실제 exporter가 검증·atomic publish한 파일의 동일 byte 사본이다. [Embedding v1 stdout](n0-results/2026-12-07-macos-arm64-cpu/embedding-stdout.json)과 [generation v1 stdout](n0-results/2026-12-07-macos-arm64-cpu/generation-stdout.json)도 보관했다. report 복사본 hash는 요약에 기록했다. 원본 report와 SDK 진단·검사 로그는 `.mj-llm/n0/runs/2026-12-07-native/`에 있으며 공유 문서에 개인 경로·원시 벡터를 넣지 않았다.

### 관측 결과와 해석 범위

embedding은 2회 load/unload, cycle마다 text 4회·image 1회로 총 10개 embedding 호출을 통과했다. 차원은 768, positive cosine 0.8929744743500209, negative 0.6651899161838934, 반복 cosine 0.9999999999999999, image norm 0.9999998536515331이다. generation의 비어 있지 않은 답에는 `2 + 2 = 4`가 포함됐으며 빈 think tag를 포함한 원래 응답은 v1 stdout에 보존했다.

아래 시간은 v2의 단조 시계 측정값을 ms로 반올림한 것이다. embedding은 같은 프로세스 내 두 load cycle의 관찰이며 generation은 한 번 실행했다.

| 연산 | 표본 수 | 관측 ms |
|---|---:|---|
| embedding artifact verify | 1 | 2,603.11 |
| embedding load + reverify | 2 | 1,843.15 / 1,344.48 |
| 최초 query embedding/cycle | 2 | median 103.38 |
| image embedding/cycle | 2 | median 602.81 |
| generation artifact verify | 1 | 3,662.70 |
| generation load + reverify | 1 | 7,420.84 |
| generation 동기 호출 | 1 | 8,767.62 |

v1 정수 시간은 기존 외부 계측 경계를 유지하므로 v2의 개별 연산 시간과 약간 다를 수 있다. OS page cache·background 부하·전원·발열은 통제하지 않았다. 정식 latency 기준·p95·이전 버전 대비 성능 개선으로 판정하지 않는다. 이번 실행의 peak memory와 TTFT는 미관측이며 과거 단회 memory 값을 새 실행에 복사하지 않았다.

두 report의 decision은 blocked다. C01/C02/C03/C06의 하위 연산 성공을 기록했으며 전체 case 통과로 승격하지 않았다. 오류 후 복구는 별도 native 테스트에서 확인했지만 report runner의 C05 전체 증거 수집은 남아 있다.

### 당시 남은 N0 (후속 완료 항목은 아래 실측 기록 참조)

- C01~C10별 실제 fixture·사전 예산·허용 오차를 고정하고 전체 공통 conformance 증거를 수집한다. C02의 3회 반복과 C03의 item/content 순서 검증도 포함한다.
- cold process 3회와 warmup 1회 후 warm model 5회 측정, 순수 native load 분리, 메모리 baseline/peak/post-unload 계측을 구현·실행한다.
- streaming 첫 토큰, cancel/deadline, 완료·취소 경합과 단일 terminal, SDK 중지 확인을 검증한다.
- prefix/processor 대조 corpus와 golden retrieval·답변 품질을 확인한다. 현재 prefix는 experimental 상태다.
- 같은 앱 내 두 모델 순차 교체·메모리 admission, pressure·발열·background, 서명 패키지 설치와 offline E2E를 검증한다.
- Windows/Linux/Android/iOS/iPadOS의 고정 SDK·host bridge·실기기 feasibility를 완료한다. 이번 결과의 플랫폼 범위는 macOS arm64 CPU다.


## 2026-12-07 cold/warm 반복 benchmark

공통 runner에 `--benchmark cold_process|warm_model`을 추가하고 고정 SDK/library/header·두 모델의 hash를 다시 확인한 뒤 실제 macOS CPU CLI로 실행했다. [검증 요약](n0-results/2026-12-07-macos-arm64-cpu-benchmark/summary.json)에 네 v2 report와 대표 v1 stdout의 파일 hash·검사 결과를 기록했다. 이전 smoke 기록은 보존했다.

| 모델 | cold process 3회 | warmup 1회 + warm model 5회 |
|---|---|---|
| EmbeddingGemma 2 | [v2 원시값·통계](n0-results/2026-12-07-macos-arm64-cpu-benchmark/embedding-cold_process-v2.json) | [v2 원시값·통계](n0-results/2026-12-07-macos-arm64-cpu-benchmark/embedding-warm_model-v2.json) |
| Qwen3-0.6B | [v2 원시값·통계](n0-results/2026-12-07-macos-arm64-cpu-benchmark/generation-cold_process-v2.json) | [v2 원시값·통계](n0-results/2026-12-07-macos-arm64-cpu-benchmark/generation-warm_model-v2.json) |

실행 장비는 같은 MacBookPro17,1/Apple M1/16GiB, macOS build 26A434, Rust 1.95.0, CPU 2 threads, native-macos release다. SDK cache는 이전 실행의 모델별 cache를 재사용했고 OS page cache는 unknown이다. background 부하·전원·발열을 통제하지 않은 개발 환경의 관찰값이다.

각 cold worker는 verify/load/fixture/unload를 한 번 수행하며 서로 다른 실제 PID 3개를 확인했다. warm은 모델을 한 번 로드하고 같은 process/residency에서 warmup 1회와 measured 5회를 확인했다. embedding의 한 fixture는 고정된 5개 embedding 호출이고 generation은 새 bounded conversation 1회다. warm setup/teardown 비용과 warmup latency는 raw에 남기고 통계에서 제외했다.

아래 값은 저장된 raw에서 독립 재계산해 일치 여부를 확인한 ms다. min/median/max를 순서대로 표시했다.

| 연산 | cold n=3 min / median / max | warm n=5 min / median / max |
|---|---|---|
| query embedding | 102.27 / 102.95 / 378.54 | 87.77 / 98.80 / 107.01 |
| image embedding | 575.35 / 592.03 / 1,016.82 | 566.60 / 604.68 / 783.36 |
| 동기 generation | 2,858.66 / 4,024.90 / 6,672.23 | 2,895.01 / 3,906.86 / 4,545.76 |

기존 stdout의 v1 schema는 유지한다. benchmark 옵션에서는 마지막 측정 fixture의 결과 한 개를 대표로 출력하며 embedding runs 배열은 한 개다. 기존 benchmark 옵션 없는 smoke의 두 load cycle과 stdout 형식은 유지한다. 전체 원시값·실패·phase·통계는 명시한 report 경로에 atomic no-clobber로 저장한다.

실제 실행과 같은 CLI 사용 예는 다음과 같다. 준비·native 빌드와 SDK 환경 변수는 앞 절을 따른다. generation도 같은 두 옵션을 사용한다.

```bash
target/release/mj-llm-n0 probe models/embeddinggemma-2-text-vision-440m.litertlm .mj-llm/n0/runs/2026-12-07-native/embedding-cache --benchmark cold_process --report .mj-llm/n0/runs/new-benchmark/embedding-cold.json
target/release/mj-llm-n0 probe models/embeddinggemma-2-text-vision-440m.litertlm .mj-llm/n0/runs/2026-12-07-native/embedding-cache --benchmark warm_model --report .mj-llm/n0/runs/new-benchmark/embedding-warm.json
```

기본 workspace 테스트 38개, native feature release 일반 테스트 37개, 실제 모델 테스트 4개와 fmt·기본/native Clippy가 통과했다. 실제 모델 테스트 4개 전체는 212.75초에 완료했다. 새 benchmark native 테스트는 CLI의 네 조합을 실행하며 process 수·상주 세션·warmup 제외·raw 통계를 직접 검증한다. 보관된 report의 source hash와 release binary hash도 실행한 파일과 일치했다. 이 실행은 하드웨어 metadata 조회 권한이 있는 로컬 환경에서 수행했다.

일반 테스트에는 worker 생성 실패·report 없이 조기 종료·손상 모델의 세 cold 실패, warm setup 실패, warmup 실패 시 중단, 측정 실패 후 남은 시도 보존, setup/warmup/teardown 및 실패 metric의 통계 제외를 포함했다. 기존 v2에는 선택 필드 기본값을 적용해 읽기를 유지한다. phase/worker 필드와 세부 실패 정책은 [공통 계약](n0-adapter-validation.md#cold-processwarm-model-반복-benchmark)을 따른다.

이 절의 실행에서는 cold/warm 반복 latency 수집을 완료했다. 이후 load 구간 분리와 RSS 관측은 아래 별도 실행에서 검증했다. pressure·thermal, TTFT/streaming·취소·deadline, 품질 corpus, 두 모델 admission, 서명/offline 패키징과 다른 OS 실기기 gate는 남아 있다. 네 report의 전체 decision은 blocked이며 prefix profile은 experimental이다.


## 2026-12-07 native load 분리·RSS 실측

[검증 요약과 파일 hash](n0-results/2026-12-07-macos-arm64-cpu-load-rss/summary.json)에 구간별 시간, baseline/관측 peak/post-unload, raw sampling series와 통계 검증을 기록했다. 고정 SDK library/header와 두 모델의 size/hash를 다시 확인했다. SDK/model/prefix는 이전 실행과 같으며 Apple M1·16GiB·macOS build 26A434·CPU 2 threads·release에서 실행했다. source/binary hash도 실제 실행 파일과 대조해 일치했다.

### Load 경계

필수 SHA-256 재검증을 유지하면서 `reverify_ms`와 Rust cache/path 준비 `load_prepare_ms`, C ABI open만의 `load_ms`를 직접 계측했다. 기존 aggregate `load_and_reverify_ms`와 v1 stdout 구조를 유지했다. 아래 cold 값은 독립 process 3회의 중위수이며 warm은 한 번의 setup load 값이다.

| 모델·protocol | 재검증 ms | 준비 ms | native C ABI open ms |
|---|---:|---:|---:|
| embedding cold n=3 | 2,999.96 | 0.16 | 628.82 |
| embedding warm setup n=1 | 3,644.88 | 0.07 | 1,200.19 |
| generation cold n=3 | 4,087.08 | 0.14 | 496.13 |
| generation warm setup n=1 | 5,456.02 | 1.03 | 461.48 |

`load_ms`는 C bridge의 SDK create를 포함한 open 호출의 반환까지다. 모델 호출·응답 생성은 별도 workload timer에 기록했다. 재검증 실패를 실제 native API로 시험해 `failed_phase=Reverify`, native_load/prepare=None과 cache 미생성을 확인했다. 원본 파일을 변조하지 않고 임시 hard link 경로를 검증 후 교체했으며, 시험 후 원본 두 모델의 hash도 다시 일치했다.

### RSS window

10ms 목표의 현재 프로세스 RSS 조회를 시작해 모델 verify/load부터 모든 inference와 unload까지 관측했다. 아래 단위는 MiB(1,048,576 bytes)다. cold는 각 지표의 독립적인 n=3 중위수, warm은 warmup과 5회 측정을 포함하는 한 상주 window다.

| 모델·protocol | baseline MiB | 관측 peak MiB | post-unload MiB |
|---|---:|---:|---:|
| embedding cold n=3 | 15.30 | 546.89 | 160.62 |
| embedding warm window n=1 | 15.25 | 439.48 | 150.92 |
| generation cold n=3 | 15.28 | 1,499.28 | 51.98 |
| generation warm window n=1 | 15.28 | 1,545.53 | 51.72 |

| 원시 report | 관측 window | RSS 표본 합계 |
|---|---:|---:|
| [embedding cold](n0-results/2026-12-07-macos-arm64-cpu-load-rss/embedding-cold_process-v2.json) | 3 | 2,475 |
| [embedding warm](n0-results/2026-12-07-macos-arm64-cpu-load-rss/embedding-warm_model-v2.json) | 1 | 1,638 |
| [generation cold](n0-results/2026-12-07-macos-arm64-cpu-load-rss/generation-cold_process-v2.json) | 3 | 8,191 |
| [generation warm](n0-results/2026-12-07-macos-arm64-cpu-load-rss/generation-warm_model-v2.json) | 1 | 13,038 |

모든 window에서 조회 오류·표본 한도 도달 없이 baseline/peak/post를 관측했다. 실제 최대 sample 간격은 223.33ms였으므로 이 구간 사이의 순간 peak가 누락될 수 있다. raw 시간·최대 간격을 함께 보관했고 peak를 관측 하한으로 해석한다. RSS에는 sampler thread·저장 표본·Rust/SDK allocator와 cache가 포함된다. post-unload는 동기 동작이 반환해 engine handle이 해제된 뒤 첫 endpoint이며 장시간 안정화 값은 아직 측정하지 않았다.

page cache는 unknown이며 기존 per-model SDK cache를 재사용했다. background·power·thermal은 통제하지 않았다. footprint/GPU allocation과 합산하지 않고 RSS bytes를 독립 기록했다. 이 표를 최소 RAM이나 leak 부재 판단으로 승격하지 않았다.

### 검증과 남은 gate

기본 workspace 테스트 45개, native feature release 일반 테스트 44개, 실제 모델 테스트 5개와 fmt·기본/native Clippy가 통과했다. native 통합 suite는 377.78초에 완료했다. 새 native 검증은 stale proof 거부, 실제 네 cold/warm 조합의 직접 계측 시간 합산 관계, raw RSS peak·양 endpoint·process 연결·표본 수를 확인했다. 별도 재계산으로 모든 성공 표본의 min/median/max와 saved file hash를 대조했다.

sampler stop/join, permission failure의 null 처리, 표본 한도 시 incomplete peak, raw metric 변조 검출, 과거 v2 읽기 회귀도 통과했다. RSS FFI는 runtime-litert/native.rs와 기존 C bridge 안에 두고 sampler에 SDK handle을 넘기지 않았다. 예외·panic을 ABI 밖으로 전달하는 경로를 추가하지 않았다. 실행 원본과 로그는 `.mj-llm/n0/runs/2026-12-07-load-rss/`에 보관했다. v2는 atomic exporter가 공개한 동일 byte 사본이며 v1 stdout도 함께 보존했다.

load/RSS 관찰을 구현했으며 네 report의 전체 decision은 blocked다. power/thermal·memory pressure·두 모델 admission, C01~C10 사전 예산/전체 conformance, streaming·취소·deadline, 품질 corpus, 서명/offline 패키징과 다른 OS 실기기 검증은 남아 있다. [측정 계약과 한계](n0-adapter-validation.md#native-load-구간-분리와-현재-프로세스-rss)를 따른다.

## 같은 프로세스 순차 교체 실행

고정 SDK와 모델을 준비하고 native feature로 빌드한 뒤 실행한다. 기존 probe 명령은 그대로 유지된다.

```bash
MJ_LITERT_SDK_DIR="$PWD/downloads/n0/sdk/CLiteRTLM_mac.xcframework/macos-arm64_x86_64" \
  cargo build -p mj-llm-n0 --release --features native-macos --locked
DYLD_LIBRARY_PATH="$PWD/downloads/n0/sdk/CLiteRTLM_mac.xcframework/macos-arm64_x86_64" \
  target/release/mj-llm-n0 sequential-probe \
  models/embeddinggemma-2-text-vision-440m.litertlm models/Qwen3-0.6B.litertlm \
  .mj-llm/n0/sequential-cache --report .mj-llm/n0/sequential-v2.json \
  --rss-limit-bytes 4294967296
```

report 목적지는 기존 파일을 덮어쓰지 않는다. `--rss-limit-bytes 1`이면 모델 파일을 열거나 cache를 만들기 전에 거부하고 v2 판정 기록을 저장한다. 한도·모델별 allowance·sampling 한계는 [공통 계약](n0-adapter-validation.md#같은-프로세스-순차-교체와-admission-v1)을 따른다. 이 값은 제품 최소 RAM이나 OS memory-pressure 판정을 대신하지 않는다.

### 2026-12-07 같은 프로세스 교체·admission 실측

[검증 요약](n0-results/2026-12-07-macos-arm64-cpu-sequential/summary.json)과 [허용 실행 v2](n0-results/2026-12-07-macos-arm64-cpu-sequential/allowed-v2.json)를 보관했다. 고정 SDK 0.18.0 library/header와 두 모델의 size/SHA-256을 확인한 뒤 Apple M1·16GiB·macOS build 26A434·CPU 2 threads·release에서 실행했다. 기존 SDK cache를 재사용했으며 OS page cache·전원·발열·background 부하는 통제하지 않았다.

4GiB process envelope에서 세 단계 모두 PID 39672로 실행됐다. embedding query/document/image·반복 일치와 generation의 nonempty 응답을 확인했고, 마지막 embedding query는 첫 단계 벡터와 고정 fixture의 cosine 허용 기준으로 대조했다. 단계마다 native handle을 동기 해제한 뒤 다음 admission을 수행했다.

| 순서 | admission projected MiB | baseline RSS MiB | 관측 peak RSS MiB | post-unload RSS MiB |
|---|---:|---:|---:|---:|
| embedding | 1,551.23 | 15.30 | 554.19 | 164.34 |
| generation | 2,724.52 | 164.53 | 1,492.92 | 400.09 |
| embedding 재진입 | 1,936.33 | 400.39 | 525.16 | 149.52 |

projected는 현재 RSS + embedding 1GiB/generation 2GiB + reserve 512MiB이며 pending은 0이다. 4GiB 안에서 사전 허용됐고 관측 peak도 한도 이하였다. RSS 표본은 각각 724/1,518/808개, 전체 최대 간격은 169.13ms였다. peak는 sampling 관측 하한이다. unload 직후에도 SDK/allocator/cache·앞선 raw 표본·첫 embedding 벡터 등이 남을 수 있으며 generation 후 약 400MiB라는 잔류 값을 baseline으로 실제 다음 admission에 포함했다. 단회 교체에서 누수가 없다고 판정하거나 제품 최소 RAM을 확정하지 않는다.

- [1byte 거부 v2](n0-results/2026-12-07-macos-arm64-cpu-sequential/denied-v2.json): 첫 admission에서 거부돼 C01~C10의 모델 연산 attempt는 전혀 생성되지 않았다.
- [2GiB handover 거부 v2](n0-results/2026-12-07-macos-arm64-cpu-sequential/handover-denied-v2.json): 첫 embedding만 완료하고 generation admission에서 거부됐다. generation verify/load/inference는 실행하지 않았다.
- 두 거부 경로 모두 v2 파일을 atomic 저장하고 nonzero exit을 반환했다. 이전 probe v1 stdout·오류 JSON 형태는 유지했다.

기본 workspace 테스트 47개, native feature 일반 테스트 46개, 실제 모델 통합 테스트 1개(위 세 시나리오, 48.94초), fmt·기본/native Clippy가 통과했다. 경계값·overflow·RSS 미관측/permission failure·변조 거부와 과거 v2 읽기 회귀를 포함한다. 처음 실행에서는 혼합 모델의 동일 지표에 서로 다른 scope를 붙여 validator가 저장을 거부했으며, 순차 모드의 공통 경계로 통일한 최종 코드에서 다시 통과했다. 보관한 raw는 최종 실행의 동일 byte 사본이고 source/binary hash·admission 합계·RSS endpoint/peak·통계는 독립 재계산해 대조했다.

이로써 N0의 동기 순차 교체·실험용 process-envelope admission은 구현·실측했다. 제품 RuntimeRegistry/동시성 reservation, OS memory pressure·power/thermal, 반복 교체의 장기 잔류 예산, streaming·cancel/deadline·품질 corpus와 다른 플랫폼의 실기기 검증은 남아 있다. 모든 report의 전체 N0 decision은 blocked다.

## E→G→E 반복 잔류 RSS 실행

같은 고정 SDK와 두 모델을 사용한다. `sequential-probe`는 이전의 단회 검증을 유지하며, 아래 별도 명령이 준비 1회 + 측정 10회를 실행한다. 실행마다 새 report 경로를 지정한다.

```bash
DYLD_LIBRARY_PATH="$PWD/downloads/n0/sdk/CLiteRTLM_mac.xcframework/macos-arm64_x86_64" \
  target/release/mj-llm-n0 sequential-soak \
  models/embeddinggemma-2-text-vision-440m.litertlm models/Qwen3-0.6B.litertlm \
  .mj-llm/n0/sequential-cache --report .mj-llm/n0/retention-v2.json \
  --rss-limit-bytes 4294967296
```

새 소스로 native feature release를 빌드한 뒤 실행해야 한다. [고정 잔류 RSS 계약](n0-adapter-validation.md#반복-교체의-잔류-rss-기준-v1)의 세 기준을 모두 만족해야 이 측정 범위의 `retention.evaluation.verdict`가 passed다. 전체 N0 acceptance와 별개다. 기준 초과·미관측은 v2를 atomic 저장하고 실패 JSON/nonzero exit을 반환한다. 새 명령의 성공 stdout도 schema_version=1이며 마지막 E/G/E의 3개 결과만 담는다. 이전 명령 출력은 유지된다.

### 2026-12-07 반복 교체 실측: 잔류 RSS 기준 실패

[실행 요약](n0-results/2026-12-07-macos-arm64-cpu-retention/summary.json) · [원시 v2](n0-results/2026-12-07-macos-arm64-cpu-retention/retention-v2.json) · [CLI 실패 JSON](n0-results/2026-12-07-macos-arm64-cpu-retention/failure.json)

고정 SDK 0.18.0 library/header와 두 artifact의 size/SHA-256을 확인하고 Apple M1·16GiB·macOS build 26A434·CPU 2 threads·release에서 실행했다. 이전 SDK cache를 재사용했으며 page cache·전원·발열·background 부하는 통제하지 않았다. 동일 PID 43448에서 준비 1회 + 측정 10회, 총 33회 model session을 254.31초 동안 완료했다. 각 단계의 embedding/이미지 smoke·재진입 query 일치 또는 generation 응답 확인을 통과하고 동기 unload 경로가 반환됐다.

**잔류 RSS 판정은 failed다.** 모든 단계의 사전 admission과 관측 peak는 4GiB envelope 안에 있었지만, 잔류 증가의 세 허용 기준을 모두 초과했다. 측정 결과를 보고 baseline이나 기준을 바꾸지 않았다. 첫 측정부터 최대 증가 기준을 초과했으며, 사전 계약대로 전체 10개의 곡선을 수집한 뒤 실패 JSON/nonzero exit을 반환했다. 원시 v2는 atomic 저장됐고 C09는 failed, 전체 N0 decision은 blocked다.

| 항목 | 사전 허용 상한 | 실측 |
|---|---:|---:|
| 준비 baseline 대비 최대 증가 | 128MiB | **1,038.33MiB** |
| 마지막 − 첫 측정 잔류 증가 | 64MiB | **893.41MiB** |
| 측정 반복 번호에 대한 OLS 기울기 | +4MiB/반복 | **+104.15MiB/반복** |

고정 대기 뒤 세 snapshot의 최대 RSS는 다음과 같다. 준비 반복은 기준점이며 아래 10개 측정의 통계에 포함하지 않는다.

| 반복 | 잔류 RSS MiB |
|---|---:|
| 준비 | 160.61 |
| 측정 1 | 305.11 |
| 측정 2 | 310.47 |
| 측정 3 | 316.27 |
| 측정 4 | 1,104.88 |
| 측정 5 | 1,180.05 |
| 측정 6 | 1,095.03 |
| 측정 7 | 640.95 |
| 측정 8 | 1,198.94 |
| 측정 9 | 1,197.33 |
| 측정 10 | 1,198.52 |

phase RSS raw 표본은 총 20,423개이며 실제 최대 간격은 180.31ms였다. peak는 관측 하한이다. 준비 단계의 3개 RSS attempt와 연산 attempt는 warmup으로 보존·제외해, 측정 C09의 endpoint 통계는 30개 model window를 사용한다. 별도의 retention 곡선은 각 전체 E/G/E round 종료 후 10개 값을 사용한다.

runner에 남은 RSS 표본 Vec capacity 진단값은 준비 후 131,072bytes에서 최종 933,888bytes로 증가했다(증가 약 0.77MiB). 이는 이 진단 항목만으로 약 1GiB RSS 증가를 설명할 수 없음을 보여준다. 다만 allocator 전체 overhead를 측정한 값은 아니며 RSS에서 빼지 않았다. stdout 결과는 매 반복 3개로 제한했고 v2의 JSON 직렬화/파일 저장은 마지막 checkpoint 뒤에 수행했다.

현재 safe wrapper의 소유권 종료는 NativeEngine/NativeGenerator Drop → C close → handle delete 경로를 호출한다. 실제 33회 unload 시간도 남겼지만, 이 사실은 SDK 내부 allocator/cache가 OS에 resident page를 반환했다는 증거가 아니다. 중간 감소와 재증가가 있어 **순수 heap leak·SDK cache·allocator retention·OS residency 중 어느 원인인지 아직 확정하지 않았다.** allocator 강제 trim이나 허용 기준 완화로 결과를 숨기지 않았다. 다음 조사는 동일 profile의 반복 재현, memory region/allocation 분해, 더 긴 unload 후 대기와 SDK reclamation 동작을 별도 control로 비교하는 것이다.

구현 검증은 기본 테스트 51개·native feature 일반 테스트 50개·실제 모델 통합 테스트 1개(254.74초), fmt·기본/native Clippy가 통과했다. 실제 모델 테스트의 통과는 33개 단계 수집·validator의 원시값 대조·판정/exit 일치와 변조 거부를 검증했다는 뜻이며, **잔류 허용 기준의 통과를 뜻하지 않는다.** 이전 v2 읽기와 CLI 호환성도 통과했다. 원시 기록의 source/binary hash, admission 합계, RSS endpoint/peak, phase 통계와 잔류 지표는 독립 재계산해 대조했다. 원본/로그는 `.mj-llm/n0/runs/2026-12-07-retention/`에 보관했다.

이번 범위는 약 4분의 고정 small fixture 반복이다. 수시간 endurance·누수 없음·제품 최소 RAM을 보장하지 않는다. **반복 교체 자원 gate는 실패로 남긴다.** 원인 조사·기준 통과 재검증, OS pressure/thermal, 제품 KV/media/concurrency reservation, streaming·cancel/deadline·품질 corpus와 다른 플랫폼의 실기기 검증이 남아 있다.

## 2026-12-07 SDK·allocator·OS 잔류 대조 결과

[대조 요약·근거 파일 hash](n0-results/2026-12-07-macos-arm64-cpu-attribution/summary.json)를 보관했다. **큰 잔류는 SDK 추론 workload가 만든 할당 이후 allocator의 빈 영역/단편화와 OS의 압축·회수 시점에서 관측됐다. GiB 단위의 SDK live malloc 누수로 확정할 근거는 없다.** 정확한 SDK allocation stack·kernel deferred-reclaim 경로는 아직 확정하지 않았다. 기존 RSS 정책은 유지했고 E→G→E의 C09는 계속 failed / 전체 N0는 blocked다.

### 실행과 비교 조건

동일한 고정 SDK 0.18.0 library/header와 두 model의 size/SHA-256을 확인했다. Apple M1·16GiB·macOS **27.0.1 (26A434)**·CPU 2 threads·release·동일 SDK cache에서 8개 child process를 순차 실행했다. 총 **108개 실제 model load/fixture 또는 load-only/unload**, 별도 noop slot 66개를 수행했다. native matrix 테스트는 1,161.13초(약 19분 21초) 걸렸다. page cache·power/thermal·다른 앱 부하는 통제하지 않았고, 대조군 순서는 무작위화하지 않았다.

모든 프로세스는 같은 native binary/SDK를 사용하므로 harness에도 SDK library의 정적 초기화는 포함된다. 모델 호출만 제외한 대조다. 모델별 대조는 EGE의 노출 수에 맞춰 embedding 22회 또는 generation 11회를 수행하며 빠진 slot은 noop이다. load-only는 같은 E/G/E 33개 엔진을 생성/해제하고 embedding/generation API 호출만 생략한다. 원래 250ms+3회 snapshot의 잔류 판정은 끝까지 유지했고, allocator 개입은 이 판정 **이후**에만 수행했다.

| control / v2 원시 기록 | 실제 model load 수 | 원래 수치 기준의 최대 증가 MiB | 최종 증가 MiB | 추세 MiB/round | 비교 판정 |
|---|---:|---:|---:|---:|---|
| [harness](n0-results/2026-12-07-macos-arm64-cpu-attribution/harness-v2.json) | 0 | 0.22 | -2.33 | -0.34 | passed |
| [EGE 재현](n0-results/2026-12-07-macos-arm64-cpu-attribution/ege-v2.json) | 33 | **456.19** | 8.56 | -4.29 | **failed** |
| [embedding만](n0-results/2026-12-07-macos-arm64-cpu-attribution/embedding-v2.json) | 22 | **149.31** | 18.44 | **5.68** | failed |
| [generation만](n0-results/2026-12-07-macos-arm64-cpu-attribution/generation-v2.json) | 11 | **945.73** | **587.34** | **45.97** | failed |
| [load-only](n0-results/2026-12-07-macos-arm64-cpu-attribution/load_only-v2.json) | 33 | 15.25 | 0.03 | 0.02 | passed |
| fresh EGE [1](n0-results/2026-12-07-macos-arm64-cpu-attribution/fresh_ege-1-v2.json) / [2](n0-results/2026-12-07-macos-arm64-cpu-attribution/fresh_ege-2-v2.json) / [3](n0-results/2026-12-07-macos-arm64-cpu-attribution/fresh_ege-3-v2.json) | 각 3 | — | — | — | 각 1 round, 10회 판정 불가 |

상한은 이전 그대로 128MiB / 64MiB / +4MiB/round다. EGE는 이번에도 최대 증가 기준을 넘었다. 직전 실행의 +104MiB/round와 달리 이번 EGE의 추세는 음수였으므로 **동일한 단조 증가가 매번 재현된다고 판단하지 않는다.** RSS 자체의 변동과 allocator/OS 상태를 분해할 필요가 실제로 확인됐다. 단일 모델·load-only·harness 판정은 같은 수식을 적용한 진단 비교이며 전체 C09 acceptance가 아니다.

### 원인별 근거

각 값은 모든 모델이 unload된 마지막 round 직후의 process snapshot이다. `malloc live`는 등록된 malloc zone들의 현재 사용량이며 SDK 전체의 독점 소유량이 아니다. malloc reserved, footprint, RSS는 서로 다른 값이므로 합산하거나 서로 빼서 SDK 누수량으로 계산하지 않는다.

| control | RSS MiB | physical footprint MiB | compressed MiB | malloc live MiB | malloc reserved MiB |
|---|---:|---:|---:|---:|---:|
| harness | 13.17 | 4.36 | 2.59 | 0.28 | 24 |
| EGE | 319.83 | **1,206.24** | **894.77** | **2.29** | 204 |
| embedding만 | 304.25 | 302.09 | 6.12 | 1.34 | 196 |
| generation만 | 955.23 | **1,023.61** | 73.45 | **1.20** | 88 |
| load-only | 158.70 | 152.75 | 5.02 | 1.24 | 184 |
| fresh EGE 3회 범위 | 129.08–154.03 | **27.00–31.39** | 5.03–8.03 | 0.48–0.56 | 196–208 |

1. **SDK workload와 handle 수명:** 모델 없는 경우와 load-only는 고정 수치 기준 안에 있었고, 추론을 포함한 세 종류에서 초과가 나타났다. 모든 108개 bridge handle의 open/close 수가 맞았고 각 round 후 미종료 handle은 0이었다. 이는 추론 경로의 큰 일시 할당을 지지하며, 단순히 엔진 handle을 drop하지 않은 문제가 아님을 보여준다. SDK 내부 cache·작은 live 할당·특정 allocation stack의 소유권까지 증명한 것은 아니다.

2. **allocator 잔류:** 마지막 round의 잔류 판정을 끝낸 뒤 `vmmap -summary`로 따로 확인했다. [embedding 구역](n0-results/2026-12-07-macos-arm64-cpu-attribution/embedding-vmmap-summary.txt)에는 `Malloc Large (empty)` 가상 구역 약 145.6MiB와 Small/Small(empty) 구역이 있었다. [generation 구역](n0-results/2026-12-07-macos-arm64-cpu-attribution/generation-vmmap-summary.txt)의 Large(empty)는 **가상 크기** 약 975.4MiB였고 DefaultMallocZone은 약 1.2MiB만 allocated인데 dirty+swapped 대비 fragmentation을 약 98%로 표시했다. [load-only 구역](n0-results/2026-12-07-macos-arm64-cpu-attribution/load_only-vmmap-summary.txt)의 Large(empty)는 약 16.7MiB였다. 이 가상 구역 크기는 RSS나 live bytes가 아니다. 빈 대형 구역과 낮은 live 사용량 대비 큰 dirty/swapped 구역이 남는 allocator/VM 경로를 지지한다. `malloc_zone_statistics` reserved 합계만으로 모든 empty 구역을 설명할 수도 없었다.

3. **OS residency와 압축:** EGE는 마지막 snapshot의 RSS 319.83MiB에서 5초 뒤 87.17MiB, relief 직후 87.97MiB, 추가 5초 뒤 **3.50MiB**로 바뀌었다. 같은 네 시점의 footprint는 **1,206.24MiB로 유지**됐고 compressed는 894.77→1,126.73→1,125.94→1,204.94MiB였다. 이 EGE tail에는 vmmap observer도 없었다. 따라서 이 RSS 감소는 메모리가 모두 해제됐다는 증거가 아니며 OS 압축과 상주 상태 변화가 RSS를 크게 바꾼 직접 근거다. generation 대조에서는 마지막 round 후 footprint가 1,023.61MiB였지만 첫 5초 뒤 약 17.95MiB로 낮아져 반환/회수 시점의 큰 변동도 관측했다.

4. **명시적 allocator 반환:** 여덟 `malloc_zone_pressure_relief(NULL,0)` 호출의 반환값은 모두 0bytes였다. 호출 직후 malloc reserved 감소와 footprint 감소는 관측하지 못했다. 즉 이 API를 unload에 추가하면 문제가 해결된다는 근거는 없다. 일부 후속 대기에서 footprint가 줄었지만, 별도의 10초 idle-only arm이 없으므로 늦은 API 효과와 자연 회수·background 효과를 완전히 분리하지 못했다. 더구나 embedding/generation/load-only의 tail 구간에는 vmmap observer가 있어 그 구간의 residency를 건드렸을 수 있다. primary retention checkpoint는 observer 이전에 끝났다.

5. **프로세스 수명:** fresh 3회의 시작 RSS는 약 15.23–15.28MiB였으며 한 EGE round 뒤 footprint는 약 27–31MiB였다. 모두 마지막 E2/G1 handle이 닫혔다. 이전 프로세스의 잔류 상태가 새 process baseline으로 전달되지 않는 대조 근거이며, product worker 재시작 전략이나 장기 안정성의 검증 완료는 아니다.

현 단계의 판정은 **SDK 추론이 큰 할당을 촉발하고, allocator의 빈/단편화 구역과 OS의 압축·반환 시점이 큰 잔류 관측에 관여한다**는 것이다. GiB 단위 SDK live malloc 누수 가설은 이번 등록 zone/VM 구역 관측으로 지지되지 않는다. 커스텀 allocator·allocation reachability·정확한 kernel deferred-reclaim 구현은 별도 stack/region 실험이 필요하므로 leak-free라고 결론내리지 않는다. readonly file-backed resident를 나타내는 external gauge도 EGE에서 약 9.5MiB였고 시작보다 증가하지 않아 큰 잔류를 전부 모델 파일 page-in으로 설명할 근거도 없다.

### 구현·검증과 재현

v2의 optional `attribution`에 control/PID/slot별 admission·고정 retention·VM/malloc raw snapshot·bridge handle 수·tail 대기·relief 결과/null 사유·계산한 차이를 연결했다. 원시값에서 정책 판정과 효과를 재계산하며 control 노출 수·동일 PID·측정 전후 경계·5초 대기·null 사유를 검증한다. C FFI의 writable 13×u64 배열/길이와 동기 lifetime을 확인했고, own-process 통계/allocator 호출 외에 새 unsafe나 모델 포인터 전달을 추가하지 않았다. 기본 probe·단회/반복 sequential stdout은 유지했다.

```bash
DYLD_LIBRARY_PATH="$PWD/downloads/n0/sdk/CLiteRTLM_mac.xcframework/macos-arm64_x86_64" \
  target/release/mj-llm-n0 memory-control \
  models/embeddinggemma-2-text-vision-440m.litertlm models/Qwen3-0.6B.litertlm \
  .mj-llm/n0/sequential-cache --report .mj-llm/n0/ege-attribution-v2.json \
  --control ege
```

native feature로 새 소스를 빌드한 뒤 실행한다. 다른 CONTROL 값은 각 report의 `attribution.control`에 기록한 snake_case(`embedding`, `generation`, `load_only`, `harness`, `fresh_ege`)를 사용한다. 기존 목적지는 덮어쓰지 않는다. `ege`의 criterion 실패는 v2를 저장하고 nonzero exit을 반환한다. 다른 arm의 `memory_control_completed`는 진단 수집 완료이며 N0 통과가 아니다. API relief는 이 새 진단 명령에서만 호출한다.

기본 workspace 테스트 **53개**, native feature 일반 테스트 **52개**, 실제 native matrix 테스트 **1개(8 process/108 model sessions)**, fmt·기본/native Clippy가 통과했다. 이 테스트 통과는 수집·판정/exit 일치·정책/효과/handle/시간 변조 거부를 검증한 결과이며 EGE의 기준 실패를 덮지 않는다. fresh control의 0회 measured 표기와 미지원 플랫폼의 null·거부 기록, 과거 v2 읽기도 확인했다. source/binary hash·SDK/model hash·raw admission/RSS·phase 통계·retention·차이를 독립 대조했고 v2는 exporter 원본과 같은 byte로 보존했다.

최초 시험은 fresh의 0회 measured 표현을 검증기에 추가하며 중단했고, 최종 8개 대조는 같은 수정된 바이너리로 모두 다시 실행했다. 이전 중단 로그는 개발용 `.mj-llm/n0/runs/2026-12-07-attribution/`에 남겼으며 위 결과에는 섞지 않았다. vmmap 원본도 그 경로에 보관하고, 문서용 사본에서는 주소와 경로를 제외한 구역 요약만 보존했다. 세 vmmap은 traversal 중 대상 상태가 변하므로 다른 시점의 task_info와 합산해 정밀한 bytes 분해로 해석하지 않는다.

남은 작업은 allocation stack/empty-region/deferred-reclaim 원인의 정밀 분해, allocator-only 대표 할당 대조와 10초 idle-only matched control, 다른 OS build/기기에서의 재현이다. 현재 원래 RSS 기준을 바꾸거나 실패를 통과로 승격하지 않는다. C09 개선 검증과 pressure/thermal·KV/media reservation·취소/품질·다른 플랫폼 gate는 계속 남아 있다.
