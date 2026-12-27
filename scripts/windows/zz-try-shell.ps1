$bad = 0
foreach ($i in 1..3) {
    $o = cargo test --locked -- --nocapture 2>&1 | Out-String
    if ($LASTEXITCODE) { $bad++ }
    Write-Host "== $i exit $LASTEXITCODE"
    $o -split "`n" | Select-String 'shell \d+ at|FAILED|panicked|still busy|test result' | ForEach-Object { Write-Host $_.Line.Trim() }
}
if ($bad) { exit 1 }
