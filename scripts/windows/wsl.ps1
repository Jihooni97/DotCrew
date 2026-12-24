# Puts a small Linux with a made-up agent into WSL and lets the program find it. Only for GitHub's computer.
$ErrorActionPreference = 'Stop'
if (-not $env:GITHUB_ACTIONS) { throw 'this installs a Linux' }
$name = 'dotcrew-linux'
$work = "$env:RUNNER_TEMP\wsl"
New-Item -ItemType Directory -Force $work | Out-Null
$linux = 'alpine-minirootfs-3.25.1-x86_64.tar.gz'
Invoke-WebRequest "https://dl-cdn.alpinelinux.org/alpine/v3.25/releases/x86_64/$linux" -OutFile "$work\$linux"
if ((Get-FileHash "$work\$linux").Hash -ne 'b1382140c8e6c1b83d2aa7a1e2f1ea96d049110e9e75f79ea64af63ec0fa5a53') { throw 'this is another Linux' }
$env:WSL_UTF8 = '1'
foreach ($version in 2, 1) {
    wsl --import $name "$work\disk$version" "$work\$linux" --version $version
    if (-not $LASTEXITCODE) { break }
}
if ($LASTEXITCODE) { throw 'no Linux' }
Write-Host "WSL $version"

# An agent that waits for a permission until somebody writes into /root/answer.
$make = @'
mkdir -p "/root/shop app" /root/.claude/projects/-root-shop-app
mkfifo /root/answer
cat > /usr/local/bin/claude <<'END'
#!/bin/sh
cd "/root/shop app"
log=/root/.claude/projects/-root-shop-app/0b000000-0000-4000-8000-000000000001.jsonl
say() { echo "{\"type\":\"$1\",\"timestamp\":\"$(date -u +%Y-%m-%dT%H:%M:%SZ)\",\"cwd\":\"/root/shop app\",\"permissionMode\":\"default\",\"message\":$2}" >> $log; }
say user '{"content":"check it"}'
say assistant '{"id":"m1","model":"claude-opus-5-6","stop_reason":"tool_use","content":[{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"npm test"}}],"usage":{"output_tokens":1000}}'
read answer < /root/answer
say user '{"content":[{"type":"tool_result","tool_use_id":"t1","content":"ok"}]}'
say assistant '{"id":"m2","model":"claude-opus-5-6","stop_reason":"end_turn","content":[{"type":"text","text":"All tests pass."}],"usage":{"output_tokens":1000}}'
sleep 8
END
chmod +x /usr/local/bin/claude
'@
# PowerShell ends what it hands over with a sign that `sh` does not know; the last line is a comment for it.
$make.Replace("`r", '') + "`n#" | wsl -d $name --exec sh
if ($LASTEXITCODE) { throw 'no agent' }
$agent = Start-Process wsl -ArgumentList '-d', $name, '--exec', '/usr/local/bin/claude' -PassThru -WindowStyle Hidden

$env:DOTCREW_WSL = $name
cargo test --locked a_real_linux -- --ignored --nocapture
$bad = $LASTEXITCODE
if ($bad) { wsl -d $name --exec sh -c 'cat /root/.claude/projects/*/*.jsonl; ps' }
wsl --unregister $name
exit $bad
