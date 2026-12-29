DotCrew for Windows - trial

1. With the setup program: open DotCrew from the start menu. With the zip: unpack all of it into a folder
   where it can stay, then start DotCrew.exe.
2. Windows may say "Windows protected your PC", because this trial is not signed.
   Check that you downloaded it from github.com/Jihooni97/DotCrew. Then: More info, Run anyway.
3. Closing the window leaves DotCrew running next to the clock, at first behind the ^. Drag the icon from
   there to the taskbar, and you always see how many sessions wait for you.
   Left click: the window. Right click: a card with the sessions, limits and Quit.

Claude's 5-hour and weekly limits show up by themselves: DotCrew asks Claude Code with its command
/usage every 5 to 30 minutes. This uses no tokens. You need a login with a subscription such as Pro or
Max. If the limits are missing, the usage page says why. The settings can turn this off.

Once a day DotCrew asks GitHub whether there is a new version, and tells you. It sends nothing about
your work. The settings can turn this off.

It sees Claude Code and Codex on Windows itself and inside of WSL. A Linux that sleeps is not woken up, so it
can take up to 40 seconds until the first session in it shows up. Claude's limits, answering permission
questions and going to the terminal only work for sessions on Windows itself. In a terminal that runs as an
administrator it sees Claude Code, but not whether a Codex session is still open.

"Allow and answer here" in the settings is off at first. If you turn it on, Claude Code asks
DotCrew as well when it needs a permission or has a question, and a click counts like an answer in the terminal.
For this a hook goes into .claude\settings.json. Turning it off or uninstalling takes it out again.

The button at the top right of a chat opens PowerShell in the folder of the project, or the shell of the Linux for a
session inside of WSL, and a browser for the page you are making. The browser needs the WebView2 Runtime of
Microsoft, which Windows 11 has and most computers with Windows 10 as well. On sites that you allow above the page,
Claude can read it, click and type there.

To remove it after using the setup program: Windows settings, Apps, Installed apps, DotCrew, Uninstall.
If you unpacked the zip: turn off "Start at login", "Show Claude's limits" and "Allow and answer here" in the settings, quit, and delete DotCrew.exe and the folder %APPDATA%\DotCrew.

------------------------------------------------------------------------------------------

DotCrew Windows 시험판

1. 설치 파일로 설치했다면 시작 메뉴에서 DotCrew를 여세요. zip을 받았다면 계속 둘 폴더에 모두 푼 다음
   DotCrew.exe를 실행하세요.
2. 이 시험판은 서명이 없어서 "Windows의 PC 보호" 창이 뜰 수 있어요.
   github.com/Jihooni97/DotCrew 에서 받은 파일이 맞는지 확인한 뒤 "추가 정보", "실행"을 누르세요.
3. 창을 닫아도 시계 옆에서 계속 돌아요. 처음에는 ^ 안에 숨어 있어요. 아이콘을 작업 표시줄로 끌어다 놓으면
   몇 개가 기다리는지 늘 보여요.
   왼쪽 클릭: 창 열기. 오른쪽 클릭: 세션, 한도, 종료가 있는 카드.

Claude의 5시간, 주간 한도는 저절로 나와요. DotCrew가 5~30분마다 Claude Code의 /usage 명령으로 물어봐요.
토큰은 쓰지 않아요. Pro나 Max 같은 구독으로 로그인되어 있어야 해요. 한도가 안 나오면 사용량 화면에
이유가 나와요. 설정에서 끌 수 있어요.

하루에 한 번 GitHub에 새 버전이 있는지 물어보고 알려 줘요. 기록이나 사용량은 보내지 않아요.
설정에서 끌 수 있고, 설정의 앱에서 "업데이트 확인"을 누르면 바로 물어봐요.

Windows에서 직접 실행한 Claude Code와 Codex, WSL 안에서 실행한 것 모두 보여요. 잠든 Linux는 깨우지 않아서
WSL의 첫 세션은 나타나기까지 40초쯤 걸릴 수 있어요. Claude 한도, 여기서 허락하는 기능, 대화에서 말 보내기,
터미널로 가기는 Windows에서 직접 실행한 세션에서만 돼요. 관리자 권한 터미널에서는 Claude Code는 보이지만, Codex는 켜져 있는지 알 수 없어요.

설정의 "여기서 허락하고 답하기"는 처음에 꺼져 있어요. 켜면 Claude Code가 허락을 묻거나 질문할 때 DotCrew에도 물어보고,
여기서 답하면 터미널에서 답한 것과 같아요. 이를 위해 .claude\settings.json에 훅을 하나 넣어요.
끄거나 제거하면 다시 빼요.

목록에서 세션을 누르면 나눈 말이 메신저처럼 나와요. 거기서 말을 보내는 기능은 처음에 꺼져 있어요.
처음 안내, 대화 아래의 "켜기", 설정의 "여기서 다음 할 일 보내기"로 켜면 적은 말을 Claude Code 세션이 받아서 시작해요.
일하는 중에 적은 말은 줄에 들어가고, 하나가 잘 끝날 때마다 다음 것이 나가요. 에러가 나거나 직접 멈추면 줄도 멈춰요.
한도 때문에 멈춘 줄은 "한도가 풀리면 저절로 이어서 보내기"를 켜 두면 한도가 풀렸을 때 이어져요.
이를 위해 .claude\skills\dotcrew에 작은 mod를 넣고, 끄거나 제거하면 다시 빼요.
열려 있던 세션에는 그 세션이 열린 곳에서 /reload-plugins를 한 번 입력하거나, 다시 열어 주세요.

대화 오른쪽 위의 버튼을 누르면 그 프로젝트 폴더에서 PowerShell이(WSL 안의 세션은 그 Linux의 셸이) 열리고, 만들고 있는
페이지를 보는 브라우저도 쓸 수 있어요. 브라우저에는 Microsoft의 WebView2 런타임이 필요해요. Windows 11에는 들어 있고,
Windows 10에도 대부분 있어요. 페이지 위에서 허락한 사이트에서는 Claude가 읽고, 누르고, 입력할 수 있어요.

설치 파일로 설치한 것을 지우려면: Windows 설정, 앱, 설치된 앱, DotCrew, 제거.
zip을 풀어서 썼다면: 설정에서 "로그인하면 바로 시작", "Claude 한도 보기", "여기서 허락하고 답하기",
"여기서 다음 할 일 보내기"를 끄고, 종료한 뒤,
DotCrew.exe와 %APPDATA%\DotCrew 폴더를 지우세요.
