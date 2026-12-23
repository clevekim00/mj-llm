# 로컬 추론에 참고할 GitHub 프로젝트

[토큰탕진의 12월 2주차 GitHub 트렌딩](https://www.youtube.com/shorts/eX9YfGohp-A) 한국어 자동 자막 기준. 이름은 자막 표기를 따랐다. 아래 실험은 mj-llm에 대한 제안이며 영상에서 소개한 절감률이나 호환성을 직접 검증하지 않았다.

| 시점과 주제 | 영상에서 소개한 방식 | mj-llm 적용 제안 |
|---|---|---|
| [1:02 스트라타](https://www.youtube.com/watch?v=eX9YfGohp-A&t=62s) | 기기별 모델 팩과 간단한 설치 | 최우선. 다운로드 전에 통합 메모리와 여유 디스크를 표시하고 실측한 모델만 추천한다. 미측정 조합은 구분한다. |
| [0:09 컨텍스트 모드](https://www.youtube.com/watch?v=eX9YfGohp-A&t=9s) | 원본을 로컬에 보관하고 필요한 부분만 전달 | 번역 시 이전 페이지 전체 대신 인물명·용어와 인접 대사만 넣어 입력 토큰과 호칭 오류를 비교한다. |
| [2:05 매그니튜드](https://www.youtube.com/watch?v=eX9YfGohp-A&t=125s) | GPU·메모리·SSD 분산 적재 | 별도 런타임 실험으로 격리한다. 같은 모델과 입력으로 첫 토큰 시간, 처리량, 스왑, 종료 후 RSS를 반복 측정한다. 기존 C09 기준을 유지한다. |
| [1:55 바솔트](https://www.youtube.com/watch?v=eX9YfGohp-A&t=115s) | Blackwell에서 시스템 RAM 활용 | NVIDIA 실기기 후보로 보류한다. M1 통합 메모리에서 GPU와 RAM 용량을 합산하지 않는다. |
| [0:47 오픈 워커](https://www.youtube.com/watch?v=eX9YfGohp-A&t=47s) | 앱과 모델 선택 분리 | 실행 전에 처리 위치와 모델 ID를 표시한다. 로컬 연결 실패 시 원문을 보관하고 사용자가 재시도하도록 한다. |
| [1:11 OpenUI](https://www.youtube.com/watch?v=eX9YfGohp-A&t=71s) | 구조화된 답을 표나 폼으로 표시 | 번역 비교 화면에서 허용된 원문·번역·검토 사유 필드만 표시하고 형식 오류 시 일반 텍스트로 전환한다. |

첫 실험은 동일한 일본어 대사에 대해 전체 문맥과 선별 문맥을 비교한다. 인명과 존댓말 일관성이 유지되면서 입력량과 지연이 감소하는지 확인한다. 서버가 직접 관리하는 가중치 배치는 [Muse HTTP 클라이언트](muse.md)에서 제어할 수 없다.
