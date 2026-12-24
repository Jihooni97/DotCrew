DotCrew for Windows - trial

1. With the setup program: open DotCrew from the start menu. With the zip: unpack all of it into a folder
   where it can stay, then start DotCrew.exe.
2. Windows may say "Windows protected your PC", because this trial is not signed.
   Check that you downloaded it from github.com/Jihooni97/DotCrew. Then: More info, Run anyway.
3. Closing the window leaves DotCrew running next to the clock (maybe behind the ^).
   Left click: the window. Right click: a card with the sessions, limits and Quit.

Claude's 5-hour and weekly limits show up by themselves: DotCrew asks Claude Code with its command
/usage every 5 to 30 minutes. This uses no tokens. You need a login with a subscription such as Pro or
Max. If the limits are missing, the usage page says why. The settings can turn this off.

Once a day DotCrew asks GitHub whether there is a new version, and tells you. It sends nothing about
your work. The settings can turn this off.

It sees Claude Code and Codex that run on Windows itself, not inside of WSL.
To remove it after using the setup program: Windows settings, Apps, Installed apps, DotCrew, Uninstall.
If you unpacked the zip: turn off "Start at login" and "Show Claude's limits" in the settings, quit, and delete
DotCrew.exe and the folder %APPDATA%\DotCrew.

------------------------------------------------------------------------------------------

DotCrew Windows 시험판

1. 설치 파일로 설치했다면 시작 메뉴에서 DotCrew를 여세요. zip을 받았다면 계속 둘 폴더에 모두 푼 다음
   DotCrew.exe를 실행하세요.
2. 이 시험판은 서명이 없어서 "Windows의 PC 보호" 창이 뜰 수 있어요.
   github.com/Jihooni97/DotCrew 에서 받은 파일이 맞는지 확인한 뒤 "추가 정보", "실행"을 누르세요.
3. 창을 닫아도 시계 옆에서 계속 돌아요(^ 안에 숨어 있을 수 있어요).
   왼쪽 클릭: 창 열기. 오른쪽 클릭: 세션, 한도, 종료가 있는 카드.

Claude의 5시간, 주간 한도는 저절로 나와요. DotCrew가 5~30분마다 Claude Code의 /usage 명령으로 물어봐요.
토큰은 쓰지 않아요. Pro나 Max 같은 구독으로 로그인되어 있어야 해요. 한도가 안 나오면 사용량 화면에
이유가 나와요. 설정에서 끌 수 있어요.

하루에 한 번 GitHub에 새 버전이 있는지 물어보고 알려 줘요. 기록이나 사용량은 보내지 않아요.
설정에서 끌 수 있어요.

Windows에서 직접 실행한 Claude Code와 Codex만 보여요. WSL 안에서 실행한 것은 보이지 않아요.
설치 파일로 설치한 것을 지우려면: Windows 설정, 앱, 설치된 앱, DotCrew, 제거.
zip을 풀어서 썼다면: 설정에서 "로그인하면 바로 시작"과 "Claude 한도 보기"를 끄고, 종료한 뒤, DotCrew.exe와
%APPDATA%\DotCrew 폴더를 지우세요.
