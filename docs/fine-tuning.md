# 작업별 파인튜닝 모델 선택

[README](../README.md) · [아키텍처](architecture.md) · [로드맵](roadmap.md)

## 목표와 현재 범위

번역 앱에서 모델과 작업 프로필을 선택하면 그 조합으로 평가한 가중치를 사용한다. 첫 대상은 일본어 만화의 한국어 번역이다. 사용자가 지정한 프로필을 사용할 수 없으면 이유를 알리고 기본 모델 사용은 별도로 선택하게 한다.

| 구분 | 상태 |
|---|---|
| Rust 코어 | 생성 모델 메타데이터 매칭, 중복 거부, 지정한 결과 파일 크기·SHA-256 검사 구현 |
| 개발 예제 | N0의 Qwen3-0.6B와 LiteRT-LM 0.18.0 고정 정보로 선택. 테스트 데이터만 포함 |
| 실기기 | 기존 N0 macOS CPU 기본 모델 검증과 별개로, 튜닝 가중치 로드·추론은 미검증 |
| 후속 | 학습, 변환, 런타임 연동, 앱 모델 선택 화면, 기기별 자동 추천 |

## Rust를 주 언어로 쓰는 범위

공통 Rust 코어가 카탈로그, 무결성, 선택 규칙, 향후 메모리 정책과 버전 복구를 담당한다. 플랫폼 UI와 SDK 호출은 분리한다. 학습과 변환은 별도 개발 환경에서 모델별 도구를 사용한다. 제품에 Python이나 Ollama 설치를 요구하지 않는다.

## 개발 예제

저장소 루트에서 아래 명령을 실행한다. [예시 카탈로그](../catalog/tuning.example.json)의 가중치 자리는 세 바이트 문자열로 대체했다. 실제 모델 다운로드나 추론은 없다.

```bash
fixture=$(mktemp)
printf abc > "$fixture"
cargo run --locked -p mj-llm-core --example select_profile -- \
  catalog/tuning.example.json manga-ja-ko-demo "$fixture"
rm "$fixture"
```

[선택 코드](../crates/app-core/src/tuning.rs)는 스키마 버전 1에서 프로필 ID, 기본 모델 저장소·revision·SHA-256, SDK 버전이 모두 일치하는 항목 하나만 선택한다. LoRA는 양수 rank가 필요하며 병합본은 rank를 생략한다. 선택 예제는 prompt_profile 식별자만 기록한다. 파일 경로는 호출자가 전달한다. tuned_file_hash_matched는 전달한 파일과 카탈로그의 일치만 뜻한다. 카탈로그 서명, 기본 모델 파일, 실제 형식, 기기 호환성은 이 예제가 확인하지 않는다. 신뢰하는 로컬 카탈로그로만 사용한다.

## 학습과 배포 계획

1. 사용 권한이 있는 원문과 교정 번역문을 수집한다. 작품별로 학습·평가 세트를 분리하고 사용자 자료를 자동 전송하지 않는다.
2. 기본 모델과 전용 프롬프트로 기준 성능을 측정한다. 동일 입력으로 LoRA 또는 QLoRA 학습 결과와 비교한다. OCR 정답과 실제 OCR 출력을 따로 평가해 인식 오류와 번역 오류를 구분한다.
3. 의미 누락, 화자별 말투, 고유명사 일관성, 의성어, 줄바꿈 보존을 평가한다. 양자화 및 변환 후에도 같은 평가를 반복한다.
4. 동적 LoRA를 지원하는 조합은 기본 모델과 어댑터를 각각 검증해 로드한다. 미지원 조합은 개발 환경에서 가중치를 병합하고 변환 가능성을 시험한다. 병합본은 독립 모델로 로드한다. 두 경로 모두 미검증이면 배포하지 않는다.
5. 제품 카탈로그 v2에 기본 모델 계보, 학습 결과 revision·해시, 프롬프트, 전처리, 양자화, 라이선스, 서명, 플랫폼·가속기별 검증 결과를 연결한다. 실기기에서 로드 시간, 생성 속도, 최대 메모리와 반복 교체 후 잔류 메모리를 측정한다. 이전 정상 버전으로 복구할 수 있게 한다.

N0 고정 파일과 기존 검증 경로는 유지한다. C09 잔류 메모리 기준 실패가 해결되기 전에는 반복 교체를 제품 지원으로 표시하지 않는다. 모델별 자동 선택은 품질과 기기 예산을 모두 통과한 후보에 한정한다.

## 확장 후보

| 용도 | 후보와 검증 과제 |
|---|---|
| 만화 번역 | Qwen 및 Gemma 4 후보별 일본어 구어체·한국어 자연스러움 비교 |
| mj-dialog | 학습자 수준에 맞는 회화와 문법 교정 |
| mj-call / mj-sign | 인식된 문장을 의미 변경 없이 다듬기. 음향·수어 동작 인식은 별도 평가 |
| mj-hermes | 도구 선택과 인자 형식 정확도 |
| mj-fav / 문서 검색 | EmbeddingGemma 2의 한국어 검색 품질과 재색인 비용 |

임베딩은 생성 프로필에서 제외한다. 가중치·전처리·prefix가 달라지면 별도 embedding space로 관리한다. 같은 차원이라도 벡터를 섞지 않는다. 새 색인을 구축하고 검색 품질을 확인한 뒤 질의 모델과 색인을 함께 전환한다.

## macOS CPU 번역 비교 실험

[translation.rs](../crates/n0-probe/examples/translation.rs)는 동일한 ja-ko-v1 지시문과 합성 대사 한 문장을 사용한다. 출력 한도는 32토큰이다. [N0 준비 절차](n0-feasibility.md)에 따라 SDK와 모델을 설치한 뒤 저장소 루트에서 실행한다.

```bash
export MJ_LITERT_SDK_DIR="$PWD/downloads/n0/sdk/CLiteRTLM_mac.xcframework/macos-arm64_x86_64"
export DYLD_LIBRARY_PATH="$MJ_LITERT_SDK_DIR"
cargo build --release --locked -p mj-llm-n0 --features native-macos --example translation
probe=target/release/examples/translation
base=models/Qwen3-0.6B.litertlm
cache=$(mktemp -d)
"$probe" "$base" "$cache"
```

학습 결과를 확보한 뒤 신뢰하는 로컬 카탈로그와 파일 경로를 지정한다. 아래 두 명령은 각각 해당 배포 형식의 프로필이 필요하다.

```bash
"$probe" "$base" "$cache" "$catalog" "$lora_id" "$adapter"
"$probe" - "$cache" "$catalog" "$merged_id" "$merged_model"
```

- LoRA 경로는 기본 파일과 어댑터를 검증한 뒤 엔진에 rank를, 세션에 경로를 전달한다. 고정 SDK 헤더와 dylib에서 두 API를 확인했다. 같은 엔진 안에서 교체하는 기능은 없다.
- 병합 경로는 기본 모델의 계보만 확인하고 지정한 병합본 파일을 검증해 단독 로드한다. 병합이나 변환을 수행하지 않는다.
- 캐시는 결과 파일 해시별로 분리한다. SDK 오류 시 기본 모델로 재시도하지 않는다. 요청 프로필과 원시 응답을 기록하며 tuning_verified는 항상 false다. 동일한 출력만으로 가중치 적용을 판단할 수 없다.

### 2026-12-13 macOS CPU 실측

Qwen3-0.6B 기본 모델에서 처음에는 영어 추론 도중 32토큰 한도에 도달했다. 번역 예제에만 `/no_think`를 넣자 빈 think 태그 뒤에 “그렇구나.”를 출력했다. “しょうがないなぁ。”의 체념이나 마지못한 수락을 보존하지 못한 사례다. 단일 입력이므로 전체 품질 지표로 사용하지 않는다.

릴리스 빌드에서 예시 카탈로그와 3바이트 파일을 사용하면 해시 검사를 통과하고 SDK의 lora_data.cc에서 유효한 FlatBuffer가 아니라는 오류로 대화 생성이 실패한다(Native(2), 종료 코드 1). 기본 모델 응답으로 대체하지 않았다. 재현 명령은 위 환경 설정 후 다음과 같다.

```bash
printf abc > "$cache/fixture.bin"
"$probe" "$base" "$cache" catalog/tuning.example.json manga-ja-ko-demo "$cache/fixture.bin"
```

이 결과는 SDK가 어댑터를 읽으려 했다는 증거다. 유효한 Qwen3용 LoRA와 병합본이 없어 정상 적용, 품질 향상, 반복 교체 메모리는 검증하지 못했다. 다음 검증에는 같은 기본 revision으로 학습하고 대상 런타임 형식으로 변환한 파일과 기준 출력이 필요하다.
