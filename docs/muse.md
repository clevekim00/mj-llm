# Muse Inference 선택형 로컬 Provider

기존 LiteRT 경로는 그대로 사용합니다. 데스크톱에서 별도로 실행한 Muse에 텍스트 한 건을 보내려면 아래 Rust CLI를 선택하세요. 서버 설치와 모델 다운로드는 자동으로 진행되지 않습니다.

## 서버 준비

[공식 설치 안내](https://pypi.org/project/muse-inference/)에 따라 Apple Silicon macOS 26.2 이상에서 저장소 밖의 별도 작업 폴더에 설치합니다. 16GB 기기에서 30B 모델 실행은 검증되지 않았습니다. 메모리 여유를 확인한 뒤 진행하세요.

```sh
uv venv --python 3.12 .venv
source .venv/bin/activate
uv pip install muse-inference
muse-inference pull glimmer_1_5
muse-inference serve
```

## 연결 확인과 번역

다른 터미널에서 mj-llm 루트로 이동합니다. 첫 명령 결과에 glimmer_1_5가 있을 때 두 번째 명령을 실행합니다.

```sh
cargo run --locked -p mj-llm-muse -- models
printf '%s' '한국어로 번역해 주세요. 今日は晴れです。' | cargo run --locked -p mj-llm-muse -- chat glimmer_1_5
```

Rust에서는 작업 스레드에서 `mj_llm_muse::Muse::local(8000)?.chat("glimmer_1_5", prompt)?`를 호출합니다. CLI는 표준 입력 끝까지 읽습니다. 직접 입력하면 Ctrl+D로 마칩니다.

- 접속 실패 시 서버가 127.0.0.1의 8000번 포트에서 실행 중인지 확인하세요. 신뢰하는 서버만 사용하세요. 모델 ID 확인은 가중치 해시 검증을 대체하지 않습니다.
- 모델이 없으면 본문을 보내지 않습니다. 프록시, 리디렉션, 다른 Provider로 재전송을 사용하지 않습니다.
- 요청당 120초, 출력 500토큰, 응답 1MiB 제한입니다. 길이 초과 시 원문을 짧게 나눠 다시 시도하세요.
- 이미지·임베딩·스트리밍은 지원하지 않습니다. 실제 모델 성능은 별도 검증 대상입니다.

[영상에서 추린 로컬 추론 개선 후보](local-inference-notes.md)

로컬 포트 바인딩이 허용된 환경에서는 `cargo test --locked -p mj-llm-muse -- --ignored discover_then_generate`로 모의 서버와의 통신을 확인합니다.
