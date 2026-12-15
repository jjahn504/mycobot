# MyCobot 280 M5Stack Controller

MyCobot 280 M5Stack 로봇 암을 시리얼 통신으로 제어하는 Rust 네이티브 GUI 애플리케이션입니다.

## 기능

- **관절 제어** — 6개 관절 각도를 슬라이더로 개별/일괄 설정 (±170°)
- **좌표 제어** — 카테시안 좌표 (X/Y/Z mm, RX/RY/RZ°) 직접 입력, Angular/Linear 모드 선택
- **그리퍼 제어** — 열기/닫기 및 0–100 범위 세밀 조절
- **LED 제어** — Atom LED RGB 색상 실시간 변경
- **전원/모션** — Power On/Off, Pause/Resume, 긴급 Stop, 서보 릴리즈
- **속도 조절** — 1–100 범위 전역 속도 설정
- **이벤트 로그** — 하단 패널에 명령 결과 실시간 출력

## 스크린샷

> 애플리케이션을 빌드 후 실행하면 아래 레이아웃이 나타납니다.
>
> - 상단: 포트 선택 / Baud 입력 / 연결 버튼 / 상태 표시
> - 중앙: 접을 수 있는 제어 패널 (Power, Joint Angles, Coordinates, Gripper, LED)
> - 하단: 명령 로그

## 요구 사항

| 항목 | 버전 |
|------|------|
| Rust | stable (rustup `stable` 채널) |
| OS | Windows / macOS / Linux |
| 로봇 | MyCobot 280 M5Stack |
| 연결 | USB-C 시리얼 (기본 Baud: 115200) |

## 빌드 및 실행

```powershell
cargo build --release
cargo run --release
```

또는 디버그 빌드:

```powershell
cargo run
```

## 의존성

| 크레이트 | 용도 |
|----------|------|
| `eframe 0.31` / `egui 0.31` | 네이티브 GUI 프레임워크 |
| `serialport 4` | 시리얼 포트 열기 / 읽기 / 쓰기 |
| `thiserror 1` | 에러 타입 정의 |

## 프로토콜

MyCobot 280 M5Stack 바이너리 시리얼 프로토콜을 구현합니다.

```
[0xFE][0xFE][LEN][CMD][DATA...][0xFA]
```

| 필드 | 설명 |
|------|------|
| `0xFE 0xFE` | 헤더 (2바이트) |
| `LEN` | CMD + DATA 길이 |
| `CMD` | 명령 ID |
| `DATA` | 페이로드 |
| `0xFA` | 푸터 |

**인코딩 규칙**

- 관절 각도 (°) → `i16 = round(deg × 100)`, big-endian
- 위치 (mm) → `i16 = round(mm × 10)`, big-endian
- 자세 각도 (°) → `i16 = round(deg × 100)`, big-endian

명령 ID는 [pymycobot](https://github.com/elephantrobotics/pymycobot) 레퍼런스 구현을 기준으로 합니다.

## 프로젝트 구조

```
src/
├── main.rs       — 진입점, 창 설정
├── app.rs        — GUI 레이아웃, 백그라운드 워커 스레드
├── robot.rs      — MyCobot API (get/send angles, coords, gripper, LED…)
├── protocol.rs   — 프레임 빌드/파싱, 인코딩/디코딩 함수
└── error.rs      — 에러 타입
```

## 사용법

1. MyCobot 280 M5Stack을 USB-C 케이블로 연결합니다.
2. 애플리케이션을 실행합니다.
3. 상단 드롭다운에서 포트를 선택하고 **Connect**를 누릅니다.
4. 각 패널에서 원하는 동작을 설정한 뒤 버튼을 클릭합니다.
   - **Read Angles / Read Coords** — 현재 상태를 읽어 슬라이더에 반영합니다.
   - **Copy Current → Target** — 현재 값을 목표값으로 복사합니다.
   - **Send All Angles / Send Coords** — 설정한 목표값으로 이동합니다.

## 라이선스

MIT
