# Temporary: starts the shell many times and tells about every process that names it as its parent.
$exe = (Get-ChildItem target/debug/deps/dotcrew-*.exe | Sort-Object LastWriteTime | Select-Object -Last 1).FullName
$bad = 0
foreach ($i in 1..22) {
    $t = Measure-Command { $script:o = & $exe a_real_shell_answers_and_ends --nocapture 2>&1 | Out-String }
    if ($LASTEXITCODE) { $bad++ ; Write-Host $o }
    Write-Host ("{0}: {1:N1} s, {2} {3}" -f $i, $t.TotalSeconds, $LASTEXITCODE, (($o -split "`n" | Select-String '^shell \d+|below it') -join ' '))
}
Write-Host "failed: $bad"
$all = Get-CimInstance Win32_Process; $ids = @{}; $all | ForEach-Object { $ids[$_.ProcessId] = $_ }
$all | Where-Object { $p = $ids[$_.ParentProcessId]; $p -and $p.CreationDate -gt $_.CreationDate } | ForEach-Object { Write-Host "stale: $($_.Name) $($_.ProcessId) of $($_.ParentProcessId) $($ids[$_.ParentProcessId].Name)" }
Write-Host "orphans: $(($all | Where-Object { -not $ids[$_.ParentProcessId] }).Count) of $($all.Count)"
if ($bad) { exit 1 }
