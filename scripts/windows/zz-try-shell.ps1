$exe = cargo test --locked --no-run --message-format=json 2>$null | ForEach-Object { $_ | ConvertFrom-Json } | Where-Object { $_.reason -eq 'compiler-artifact' -and $_.target.name -eq 'dotcrew' -and $_.profile.test } | Select-Object -Last 1 -ExpandProperty executable
if (-not $exe) { throw 'no test program' }
# Processes whose parent has ended, so that its number is free again.
# They have no console, which would hold on to the parent.
Set-Content "$env:TEMP\stay.vbs" 'WScript.Sleep 600000'
Set-Content "$env:TEMP\go.vbs" ('For i = 1 To 2' + "`r`n" + 'CreateObject("WScript.Shell").Run "wscript.exe //B " & Chr(34) & WScript.Arguments(0) & Chr(34), 0, False' + "`r`n" + 'Next')
foreach ($i in 1..200) { Start-Process wscript.exe -ArgumentList '//B', "`"$env:TEMP\go.vbs`"", "`"$env:TEMP\stay.vbs`""; if ($i % 20 -eq 0) { Start-Sleep -Milliseconds 700 } }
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
    if ($line -match 'wscript') { $met++; Write-Host "$n exit $code $line" }
}
$all = Get-CimInstance Win32_Process; $by = @{}; $all | ForEach-Object { $by[$_.ProcessId] = $_ }
$all | Where-Object { $_.Name -eq 'wscript.exe' -and $by[$_.ParentProcessId] } | ForEach-Object { Write-Host "stale: $($_.ProcessId) names $($_.ParentProcessId), now $($by[$_.ParentProcessId].Name)" }
Write-Host "starts: $n, number given again: $met, failed: $bad"
if ($bad) { exit 1 }
