<p align="center">
  <a href="https://jihooni97.github.io/DotCrew/"><img src="docs/images/banner.png" alt="DotCrew" width="100%"></a>
</p>
<p align="center">
  <strong>AI 코딩 에이전트가 나를 기다릴 때 불러주는 작은 앱</strong><br>
  DotCrew는 Claude Code와 Codex가 지금 뭘 하는지, 언제 내 차례인지 메뉴 막대에서 보여줘요.<br>
  무료이고 소스도 공개돼 있어요.
</p>
<p align="center">
  <a href="https://jihooni97.github.io/DotCrew/"><b>홈페이지 열기 ↗</b></a> &nbsp;·&nbsp; <b>한국어</b> · <a href="README.en.md">English</a> &nbsp;·&nbsp; <a href="#설치-방법">설치 방법</a> &nbsp;·&nbsp; <a href="https://github.com/Jihooni97/DotCrew/releases">전체 다운로드 목록</a>
</p>

<p align="center">
  <a href="https://github.com/Jihooni97/DotCrew/releases/latest"><strong>↓ Mac용 DMG 다운로드</strong></a> &nbsp;&nbsp;|&nbsp;&nbsp; <a href="https://jihooni97.github.io/DotCrew/#windows"><strong>↓ Windows 시험판 설치 파일 받기</strong></a><br>
  <sub>Mac은 Apple 칩(M1 이후), macOS 11 이상이 필요해요.<br>초기 버전이에요. macOS 27에서 확인했고, 더 오래된 macOS에서 문제가 있으면 <a href="https://github.com/Jihooni97/DotCrew/issues">알려 주세요</a>.</sub>
</p>

## 10초로 보는 DotCrew

<p align="center">
  <img src="docs/images/demo-ko.webp" alt="메모를 쓰는 동안 명령을 돌려도 되는지 묻는 알림이 떠요. 메뉴 막대의 달을 눌러 카드를 열고, 명령을 읽고 허락을 누르면 에이전트가 다시 일해요." width="100%"><br>
  <sub><a href="docs/images/demo-win-ko.webp">Windows에서는 이렇게 보여요</a>. 예시 세션으로 만든 장면이에요. 카드에서 답하는 기능은 설정에서 켜고, Codex는 따로 켜요.</sub>
</p>

## 난롯가 방에서 한눈에

<p align="center">
  <img src="docs/images/window-ko.png" alt="DotCrew 창. 위에는 난로가 있는 방에 픽셀 캐릭터들이 있고, 아래에는 세션 목록이 있어요." width="100%">
</p>

캐릭터 하나가 세션 하나예요. 어디서 뭘 하고 있는지만 봐도 상태를 알 수 있어요. 창밖 풍경은 계절마다 바뀌고, 성탄절 무렵에는 트리가 놓여요. 끝낸 일이 쌓이면 방에 화분, 책 선반, 고양이가 하나씩 생겨요.

| 방 안의 모습 | 뜻 |
|---|---|
| 난로 앞에서 손을 들고 있어요 | **내 차례.** 허락이나 대답을 기다려요 |
| 난로 앞에 넘어져 있어요 | 에러로 멈췄어요 |
| 책상에 앉아 있어요 | 일하는 중이에요 |
| 창가 러그에 있어요 | 일을 끝냈거나 쉬고 있어요 |

## 이런 걸 해줘요

<table>
<tr>
<td align="center" width="44%">
  <img width="340" src="docs/images/card-ko.png" alt="메뉴 막대 카드. 기다리는 세션이 맨 위에 있어요."><br>
  <sub>메뉴 막대 아이콘을 누르면 뜨는 카드</sub>
</td>
<td width="56%">
  <strong>내 차례를 알려줘요</strong><br>
  질문, 에러, 끝난 일마다 알림이 한 번 와요. 누르면 그 세션의 대화가 열려서 바로 읽고 이어서 말해요. 여기서 답할 수 없는 질문이면 기다리는 터미널이나 앱이 앞으로 와요. 일하던 에이전트가 10분 넘게 조용해도 알려줘요. 프로젝트마다 소리까지, 소리 없이, 안 함 중에 고를 수 있어요. 회의할 때는 카드에서 1시간 조용히를 누르세요. 끝나면 쌓인 내 차례를 한 번에 알려줘요.<br><br>
  <strong>대화가 얼마나 찼는지 보여줘요</strong><br>
  대화가 다 차면 에이전트가 앞 내용을 요약해요. 85%가 되면 미리 알려줘서, 잊으면 안 되는 것을 적어 두게 할 수 있어요.<br><br>
  <strong>기다리는 일이 맨 위에 와요</strong><br>
  터미널, 데스크톱 앱, 에디터에서 돌아가는 세션을 한곳에 모아 보여줘요.<br><br>
  <strong>끝난 일을 한눈에 보여줘요</strong><br>
  Claude Code가 일을 마치면 바뀐 파일과 줄 수, 답의 첫 문장이 나와요. 아직 안 본 일에는 별이 붙어 있어서 놓치지 않아요.<br><br>
  <strong>지난 세션을 찾아 이어 해요</strong><br>
  제목과 프로젝트는 물론 나눈 말까지 찾아요. 누르면 대화가 그 자리에서 열리고, 버튼 하나로 터미널에서 이어서 해요.<br><br>
  <strong>한도를 보여줘요</strong><br>
  Claude Code와 Codex 구독 한도를 몇 % 썼는지 알 수 있어요. 이 속도면 언제쯤 다 쓰는지도 나오고, 80%, 95%를 썼을 때와 다시 풀렸을 때 알려줘요.<br><br>
  <strong>사용량을 보여줘요</strong><br>
  오늘과 최근 7일 동안 쓴 토큰, 그리고 API 가격으로 치면 얼마인지 계산해줘요.<br><br>
  <strong>카드에서 바로 허락해요</strong><br>
  원하면 켜는 기능이에요. Claude Code가 허락을 물을 때 명령을 그대로 보고 허락하거나 거절해요. 자주 쓰는 명령은 이 프로젝트에서 계속 허락할 수도 있어요. Claude의 질문에도 답을 고르거나 직접 써서 답하고, Claude가 세운 계획은 창에서 읽고 진행하거나 고칠 점을 적어 보내요. 단축키를 정해 두면 어디서나 카드가 열려요.<br><br>
  <strong>메신저처럼 대화해요</strong><br>
  세션을 누르면 나눈 말이 대화로 나와요. 에이전트가 한 일과 고친 줄도 볼 수 있어요. 고친 파일을 누르면 세션이 바꾼 파일과 줄을 한곳에 모아 보여줘요. 링크는 눌러서 열고, 답과 코드는 버튼으로 복사해요. 원하면 켜서 이어서 할 말을 보내고, 새 대화도 시작해요. 자주 쓰는 말은 저장해 두고 버튼 한 번으로 보내요. 일하는 중이면 다음 할 일로 줄을 세우고, 하나가 잘 끝날 때마다 다음 것을 보내요. 한도 때문에 멈춘 줄은 한도가 풀리면 저절로 이어지게 할 수 있어요.<br><br>
  <strong>색상 테마를 골라요</strong><br>
  난롯가, 먹색, 밤하늘, 그리고 밝은 종이가 있어요. 설정 맨 위에서 고르면 창과 카드의 색이 바뀌어요.
</td>
</tr>
</table>

### 세션과 메신저처럼 대화해요

<p align="center">
  <img src="docs/images/chat-ko.png" alt="왼쪽에는 세션 목록, 오른쪽에는 나눈 대화가 있어요. 맨 아래에는 명령을 돌려도 되는지 묻는 상자와 글을 적는 칸이 있어요." width="100%">
</p>

세션을 누르면 열려요. 터미널에 켜져 있는 바로 그 세션이라서, 터미널과 창 어디에서 말해도 대화는 하나예요. **새 대화**를 누르면 고른 프로젝트에서 새 터미널이 열리고 Claude Code가 시작돼요. Codex와 WSL 안의 세션은 읽을 수만 있어요.

### 난롯가에서 하루와 한 주를 돌아봐요

<p align="center">
  <img src="docs/images/week-ko.png" alt="난로가 있는 방에 이번 주에 일한 캐릭터들이 앉아 있고, 아래에 끝낸 일의 수, 일한 시간, 나를 기다린 시간, 요일마다 끝낸 일의 수가 있어요." width="100%">
</p>

오늘 끝낸 일, 가장 바빴던 프로젝트, 에이전트가 나를 기다린 시간을 그림 한 장으로 보여줘요. 저녁에 한 번 알려주고, 일요일에는 한 주를 돌아봐요. 프로젝트 이름을 빼고 저장할 수도 있어요.

### 메뉴 막대에 살 친구를 골라요

<p align="center">
  <img src="docs/images/pixels.png" alt="달, 별, 토성, 별똥별, UFO, 로켓, 고양이, 병아리, 유령, 로봇, 하트, 불꽃" width="100%">
</p>

에이전트가 일하면 반짝이고, 나를 기다리면 숫자가 떠요. [홈페이지에서 미리 눌러볼 수 있어요.](https://jihooni97.github.io/DotCrew/)

## 설치 방법

### Mac

1. [최신 버전](https://github.com/Jihooni97/DotCrew/releases/latest)에서 `.dmg` 파일을 받으세요.
2. 파일을 열고 DotCrew를 **Applications** 폴더로 끌어다 놓으세요. DMG 창 안에서 바로 열지는 마세요.
3. 응용 프로그램 폴더에서 DotCrew를 여세요. **‘DotCrew’을(를) 열지 않음**이라고 뜨면 휴지통으로 옮기지 말고 **완료**를 누르세요.
4. **시스템 설정 → 개인정보 보호 및 보안**을 열고 맨 아래로 내려가, DotCrew를 차단했다는 문구 옆의 **그래도 열기**를 누르세요.
5. 한 번 더 물으면 **그래도 열기**를 누르고 암호나 Touch ID로 확인하세요. 직접 받은 버전마다 한 번만 하면 돼요.

> **왜 경고가 뜨나요?** 아직 Apple의 공증을 받지 않은 앱이라서요. Apple이 확인한 적이 없다는 뜻이지, 악성 코드가 발견됐다는 뜻은 아니에요. 이 저장소나 홈페이지에서 받은 파일에만 이렇게 하세요. macOS 14 이하에서는 3~5번 대신 DotCrew를 오른쪽 클릭하고 **열기**를 고르세요.

처음 열면 난로 앞 캐릭터가 세션 보기, 알림, 답하기를 차례로 안내해요. 설정에서 다시 볼 수 있어요.

### Windows 시험판

1. [홈페이지](https://jihooni97.github.io/DotCrew/#windows)에서 설치 파일을 받아 여세요. 관리자 권한은 필요 없어요.
2. 서명이 없는 시험판이라 PC 보호 창이 뜰 수 있어요. 여기서 받은 파일이라면 **추가 정보 → 실행**을 누르고, 이어서 **설치**를 누르세요.
3. 시계 옆 아이콘을 누르면 창이, 오른쪽 클릭하면 카드가 떠요. WSL 안의 세션도 보여요. 한도, 카드에서 허락하기, 대화에서 말 보내기, 터미널로 가기, 지난 세션 찾기는 Windows에서 직접 실행한 세션에서만 돼요.

지울 때는 Windows 설정의 **앱 → 설치된 앱**에서 DotCrew를 제거하세요. 설치하지 않고 쓰고 싶다면 같은 곳에서 ZIP을 받아 계속 둘 폴더에 풀고 `DotCrew.exe`를 실행하세요.

> **업데이트는 버튼 한 번으로.** 0.1.3부터는 새 버전이 나오면 앱이 알려주고, **지금 업데이트**를 누르면 직접 설치해요. 그보다 옛 버전은 DotCrew를 종료하고 새 파일로 바꿔 주세요.

## 내 작업은 밖으로 안 나가요

- 에이전트가 내 컴퓨터에 남긴 기록을 읽어요. 대화 화면도 그 기록으로 그려요. 작업 내용은 어디로도 보내지 않아요.
- 에이전트에게 답이나 할 일을 보내는 건 설정에서 그 기능을 직접 켰을 때, 내가 버튼을 누른 것뿐이에요. 줄에 넣어 둔 할 일은 앞의 일이 잘 끝나면 차례대로 나가요. 스스로 허락하거나, 내가 적지 않은 일을 시키는 일은 없어요.
- 로그인 정보는 읽지 않아요. 로그인했는지는 에이전트의 명령(`claude auth status`, `codex login status`)에 물어봐요.
- DotCrew가 직접 인터넷에 접속하는 건 하루에 한 번 GitHub에 새 버전이 있는지 물어볼 때와 업데이트를 받을 때뿐이에요. 설정에서 끌 수 있어요.

<details>
<summary>Claude 한도는 어떻게 알아내나요?</summary>

Claude Code의 `/usage` 명령에 물어봐요. Claude가 일하는 동안에는 5분마다, 그 밖에는 30분마다 확인해요. 그러면 Claude Code가 내 로그인으로 Anthropic에서 숫자를 받아와요. 모델을 쓰지 않아서 토큰이 들지 않아요. Pro나 Max 같은 구독이 있어야 하고, 설정의 "Claude 한도 보기"에서 끌 수 있어요.

0.1.1까지는 `~/.claude/settings.json`의 `statusLine` 명령으로 숫자를 받았어요. 그때 연결했다면 지금도 그대로 작동해요. 설정을 원래대로 돌리려면 "Claude 한도 보기"를 껐다 켜거나 아래 명령을 실행하세요.

```bash
/Applications/DotCrew.app/Contents/MacOS/DotCrew --disconnect-claude
```

</details>

<details>
<summary>카드에서 허락하기는 어떻게 작동하나요?</summary>

설정에서 "여기서 허락하고 답하기"를 켜면 `~/.claude/settings.json`에 `PermissionRequest` 훅을 하나 넣어요. 그러면 Claude Code가 허락을 묻거나 질문을 할 때 DotCrew에도 같은 질문을 보내요.

- 터미널의 질문도 그대로 있어요. 먼저 답한 쪽이 이기고, 다른 쪽 질문은 사라져요.
- 카드에는 짧은 명령만 전체 그대로 나와요. 길거나 되돌리기 어려울 수 있는 명령은 창에서 끝까지 읽고 정해요.
- 질문이 여러 개면 하나씩 넘어가고, 마지막에 고른 답을 모두 보고 보내요. 직접 쓰는 답은 창에서 적어요.
- 계획은 창에서 읽어요. **진행**은 터미널에서 "직접 확인하며 진행"(manually approve edits)을 고른 것과 같아서, 그 뒤에도 허락이 필요한 일은 그때마다 물어요. 고칠 점을 적으면 Claude가 읽고 계획을 고쳐요.
- **허락**은 그 명령 하나만 허락해요. **계속 허락**은 Claude Code가 제안한 규칙(예: `npm run *`)을 이 프로젝트의 `.claude/settings.local.json`에 적어서 다시 묻지 않게 해요. 터미널에서 "다시 묻지 않기"를 고른 것과 같아요. 무엇이 허락되는지 버튼에 그대로 나오고, 되돌리기 어려울 수 있는 명령에는 이 버튼이 없어요.
- DotCrew가 꺼져 있거나 스크립트로 실행한 Claude Code(`claude -p`)에는 아무 영향이 없어요.
- 스위치를 끄면 훅을 빼요. WSL 안의 세션은 아직 안 돼요.

**Codex**는 "Codex도 여기서 허락하기"를 따로 켜요. `~/.codex/hooks.json`에 훅을 하나 넣어요.

- Codex는 새 훅을 내가 믿는다고 해야 실행해요. Codex를 새로 열고 "Review hooks"에서 한 번만 믿는다고 해 주세요. ChatGPT 앱에서는 설정에 있어요. 그 전에는 원래대로 Codex에서 물어요.
- DotCrew에서 기다리는 동안 Codex 터미널에는 질문 대신 안내 한 줄만 보여요. Codex를 연 앱이 앞으로 오면 바로 원래대로 거기서 물어요. tmux처럼 어느 앱인지 알 수 없으면 30초 뒤에 거기서 물어요.
- **허락**과 **거절**만 있고 **계속 허락**은 없어요. 파일을 고치는 요청은 창에서 읽고 정해요.
- DotCrew가 꺼져 있거나, 스크립트(`codex exec`)이거나, Codex가 스스로 검토하게 해 두었다면 아무 영향이 없어요.

</details>

<details>
<summary>대화에서 말을 보내는 건 어떻게 작동하나요?</summary>

처음 안내, 대화 아래의 "켜기", 설정의 "여기서 다음 할 일 보내기"로 켜면 `~/.claude/skills/dotcrew`에 작은 mod를 하나 넣어요. mod는 Claude Code 안에서 돌아가는 짧은 스크립트예요. 이 mod가 있는 세션은 1초마다 DotCrew 폴더에 보낸 글이 있는지 보고, 있으면 가져가요.

- Claude는 보낸 글을 내가 터미널에 직접 입력한 말로 받아요. 허락이 필요한 일은 원래대로 그때마다 물어요.
- 일하는 중이거나 질문이 떠 있을 때 적은 말은 "다음 할 일" 줄에 들어가요. 하나가 잘 끝나면 다음 것이 나가요. 창은 닫아도 되지만 DotCrew는 켜져 있어야 해요. 터미널에 쓰다 만 글은 그대로 있어요.
- 에러가 나거나, 에이전트를 직접 멈추거나, 한도를 90% 넘게 쓰면 줄도 멈춰요. DotCrew를 껐다 켜도 멈춰 있어요. "이어서 보내기"를 누르면 다시 나가요. 한도는 설정에서 Claude 한도를 켰을 때만 알 수 있어요.
- 할 일 아래의 "한도가 풀리면 저절로 이어서 보내기"를 켜 두면, 한도 때문에 멈춘 줄은 한도가 다시 풀렸을 때 저절로 이어져요. DotCrew와 세션은 열려 있어야 하고, 컴퓨터가 잠들었으면 깨어난 뒤에 이어져요. 에러가 났거나 직접 멈춘 줄은 그대로 기다려요.
- 세션이 받지 못하면 글이 창으로 돌아와요. Esc로 직접 멈춘 세션은 그 세션이 열린 곳에서 한 번 말을 건 다음부터 받아요.
- `/clear`처럼 `/`로 시작하는 명령은 세션이 열린 곳에서만 할 수 있어요.
- 이미 열려 있던 세션에는 그 세션이 열린 곳(터미널이나 Claude 앱)에서 `/reload-plugins`를 한 번 입력해 주세요. 다시 열어도 돼요. Claude Code 2.1.287부터 돼요. 설정에서 훅을 모두 꺼 두었거나(`disableAllHooks`) 회사에서 막아 두었다면 안 돼요.
- 스위치를 끄면 mod를 빼요. DotCrew를 지우기 전에는 스위치를 먼저 꺼 주세요. Codex와 WSL 안의 세션은 안 돼요.

</details>

<details>
<summary>터미널로 갈 때 macOS가 묻는 허락은 뭔가요?</summary>

Terminal과 iTerm에서는 기다리는 바로 그 탭을 앞으로 가져와요. 그러려면 DotCrew가 그 앱에 부탁해야 해서 macOS가 처음 한 번 물어봐요. 허락하지 않으면 프로젝트가 열려요. 다른 터미널과 에디터는 앱만 앞으로 와요. 설정에서 끌 수 있어요.

</details>

<details>
<summary>받은 파일이 맞는지 확인하기</summary>

아래 명령의 결과를 같은 곳에 있는 `.sha256` 파일의 내용과 비교하세요.

```bash
shasum -a 256 <받은 파일>
```

</details>

<details>
<summary>직접 빌드하기</summary>

macOS 11 이상과 [Rust](https://rustup.rs)가 필요해요. 아래 명령은 `DotCrew.app`을 만들어 `/Applications`에 넣어요.

```bash
scripts/install.sh
```

`scripts/make-dmg.sh`는 배포용 DMG를 `target/dmg`에 만들어요. 홈페이지는 `docs`에 있고, `scripts/make-page-art.py`가 앱의 픽셀 그림을 홈페이지로 옮겨요.

누구 차례인지, 토큰을 어떻게 세는지 같은 규칙은 [RULES.md](RULES.md)(영어)에 정리돼 있어요.

</details>

---

[아이디어나 오류 제보](https://github.com/Jihooni97/DotCrew/issues) · [MIT 라이선스](LICENSE)<br>
코드는 MIT 라이선스예요. DotCrew라는 이름과 아이콘, 캐릭터는 여기에 들어가지 않아요. [쓸 수 있는 범위](BRAND.md)를 봐 주세요.<br>
DotCrew는 Anthropic, OpenAI와 관계없는 앱이에요.
