$exe = cargo test --locked --no-run --message-format=json 2>$null | ForEach-Object { $_ | ConvertFrom-Json } | Where-Object { $_.reason -eq 'compiler-artifact' -and $_.target.name -eq 'dotcrew' -and $_.profile.test } | Select-Object -Last 1 -ExpandProperty executable
if (-not $exe) { throw 'no test program' }
# Processes whose parent has ended, so that its number is free again.
foreach ($i in 1..150) { Start-Process cmd.exe -ArgumentList '/c start /b ping -n 400 127.0.0.1 >nul' -WindowStyle Hidden }
Start-Sleep 5
$all = Get-CimInstance Win32_Process; $ids = $all.ProcessId
Write-Host "orphans: $(($all | Where-Object { $_.ParentProcessId -notin $ids }).Count) of $($all.Count)"
$bad = 0; $met = 0; $until = (Get-Date).AddSeconds(150); $n = 0
while ((Get-Date) -lt $until -and $met -lt 5) {
    $n++
    $o = & $exe a_real_shell_answers_and_ends --nocapture 2>&1 | Out-String
    $code = $LASTEXITCODE
    $line = ($o -split "`n" | Select-String 'shell \d+ at') -join ' '
    if ($code) { $bad++; Write-Host "$n FAILED $line"; Write-Host $o }
    if ($line -match 'PING|ping') { $met++; Write-Host "$n exit $code $line" }
}
Write-Host "starts: $n, number given again: $met, failed: $bad"
if ($bad) { exit 1 }
