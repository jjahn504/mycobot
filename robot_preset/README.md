# MyCobot 280 프리셋 컨트롤러

MyCobot 280 M5Stack 로봇팔의 자세(관절 각도)를 프리셋으로 저장하고 버튼 한 번으로 실행하는 GUI 앱입니다.

> Made by JJ using Rust

## 주요 기능

- **프리셋 저장**: 6축 관절 각도 + 속도 + 그리퍼 상태를 이름과 함께 저장
- **프리셋 실행**: 버튼 클릭 한 번으로 로봇을 해당 자세로 이동
- **JSON 영속화**: `presets.json`에 자동 저장/불러오기
- **한글 UI**: 맑은 고딕 폰트 적용
- **시리얼 연결**: COM 포트 선택 후 연결, 현재 각도 읽기 가능

## 빌드 & 실행

```bash
# 디버그 빌드
cargo run

# 릴리즈 빌드 (최적화)
cargo run --release
```

## 사용 방법

1. 상단 바에서 COM 포트 선택 후 **연결** 클릭
2. **+ 추가** 버튼으로 새 프리셋 생성 (슬라이더로 각도 조정)
3. 또는 **현재 각도 읽기**로 로봇의 현재 자세를 프리셋으로 저장
4. 프리셋 버튼 클릭 → 로봇이 해당 자세로 이동

## 기술 스택

| 항목 | 버전 |
|------|------|
| Rust | edition 2021 |
| eframe / egui | 0.31 |
| serialport | 4 |
| serde / serde_json | 1 |
| thiserror | 1 |

## 통신 프로토콜

MyCobot 280 M5Stack 시리얼 프레임 형식:

```
0xFE 0xFE LEN CMD [DATA...] 0xFA
```

## 파일 구조

```
src/
├── main.rs       # 진입점, 윈도우 설정
├── app.rs        # UI 로직, 프리셋 관리
├── robot.rs      # MyCobot 연결 & 제어
├── protocol.rs   # 시리얼 프레임 인코딩/디코딩
└── error.rs      # 에러 타입 정의
presets.json      # 저장된 프리셋 (자동 생성)
```
