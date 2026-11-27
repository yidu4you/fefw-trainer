# FEFW Trainer

[fefw-recomp](https://github.com/metrist38/fefw-recomp)와 [ObeliskChamber](https://github.com/xinthefreefallxai/ObeliskChamber)에서 동작하는 Windows용 비공식 메모리 트레이너입니다. [EmblemWeave](https://github.com/XiONDiGiTaL/EmblemWeave)의 치트 기능을 단독 프로그램으로 분리하고 수정했습니다.

> **비공식 팬 프로젝트입니다.** Nintendo, Intelligent Systems, 각 게임·포트 제작자 및 EmblemWeave 원작자와 관련이 없고, 이들의 보증을 받지 않았습니다. 이 저장소에는 게임 코드, 에셋, 롬, 키, 치트 코드가 포함되어 있지 않습니다. 정품으로 직접 소유한 게임에서 싱글플레이 용도로만 사용하세요.

## 기능

- **맵의 유닛**: 전투 맵의 유닛 후보를 메모리에서 찾아 현재 HP와 레벨을 표시합니다.
  - HP 유지(지정한 목표 HP로 고정)
  - 빠른 레벨업(0.25초마다 +1, 최대 40)
  - 능력치 보정 200
- **아이템 · 시간**: 현재 세이브 폴더와 슬롯을 지정해 사용합니다. 세이브 파일은 읽기만 하고 쓰지 않습니다.
  - 아이템 획득 배수
  - 자유시간 시계 고정
- **치트 코드**: Atmosphere 형식 TXT를 가져오거나 직접 붙여 넣습니다. 데이터, 포인터, 조건 코드를 지원합니다.
- **CT 테이블**: Cheat Engine `.CT` 파일을 불러와 값을 검색, 편집, 고정합니다.

## 사용법

1. [Releases](../../releases)에서 ZIP을 받아 새 폴더에 풉니다.
2. 게임을 실행하고 `FEFW-Trainer.exe`를 실행합니다. 기본 대상은 `fefw.exe`이며 ObeliskChamber는 드롭다운에서 고를 수 있습니다.
3. 전투 맵을 불러온 뒤 **유닛 검색**을 누릅니다. 검색은 최대 120초까지 걸릴 수 있습니다.
4. 후보의 HP와 레벨을 게임 화면과 대조해 대상을 고르고, 원하는 기능을 켭니다.
5. 맵 이동이나 로드 전에는 **모든 치트 해제**를 누르고, 이동한 뒤 다시 검색합니다.

주의할 점:

- 검색 결과에는 적, NPC, 복사본도 포함될 수 있습니다.
- 이미 바뀐 능력치, 레벨, 수량은 기능을 꺼도 되돌아가지 않습니다. **사용 전에 세이브를 백업하세요.**
- 게임 프로세스 메모리를 읽고 쓰므로 백신 프로그램이 경고할 수 있습니다.
- 검색에 문제가 있으면 **문제 해결 정보 → 검색 진단 파일 열기**로 `diagnostics/unit-scan-last.txt`를 확인합니다.

실행 파일 옆에 `trainer-settings.json`, `cheats/`, `diagnostics/`가 생성됩니다.

## 빌드

Rust(MSVC 툴체인)와 Visual Studio C++ Build Tools가 필요합니다.

```powershell
cargo test --release --locked
cargo build --release --locked
# 결과: target\release\fefw-cheats-standalone.exe
```

배포용 바이너리를 직접 빌드할 때는 PC의 사용자 경로가 실행 파일에 남지 않도록 경로를 치환하세요.

```powershell
$env:RUSTFLAGS = "--remap-path-prefix=$env:USERPROFILE=~"
cargo build --release --locked
```

개발용 모의 프로세스 검사와 화면 캡처 도구는 `--features dev-tools`를 붙였을 때만 포함됩니다. `tools/`의 C# 파일은 테스트용 모의 프로세스입니다.

GitHub Actions(`.github/workflows/build.yml`)는 push마다 테스트와 빌드를 실행합니다. `v*` 태그를 push하면 릴리스 ZIP을 만듭니다.

## 문서

- [NOTICE.md](NOTICE.md): 원본 대비 수정 내역
- [docs/CHANGELOG.md](docs/CHANGELOG.md): 버전별 변경 사항
- [docs/COMPATIBILITY.txt](docs/COMPATIBILITY.txt): 대상 메모리 레이아웃 근거
- [docs/VALIDATION.txt](docs/VALIDATION.txt): 공개 전 내부 빌드 테스트 결과
- [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md): 서드파티 고지

## 라이선스

[GPL-3.0-only](LICENSE)

- 원본: EmblemWeave, Copyright (c) 2026 XiON (commit `c48c940`)
- 수정: etree, 2026-11

이 프로그램은 어떠한 보증도 없이 제공됩니다. 자세한 내용은 라이선스 15–16조를 참고하세요.
