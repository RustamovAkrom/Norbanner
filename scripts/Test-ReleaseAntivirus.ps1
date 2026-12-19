# Offline regression tests: no real scan, malware, network or Defender changes.
$ErrorActionPreference = 'Stop'
$root = Join-Path ([IO.Path]::GetTempPath()) ("norbanner-antivirus-test-" + [guid]::NewGuid())
New-Item -ItemType Directory -Path $root | Out-Null
$fixture = Join-Path $root 'fixture.exe'
$reportDir = Join-Path $root 'report'
Set-Content -LiteralPath $fixture -Value 'test-owned inert bytes'
$verifier = Join-Path $PSScriptRoot 'Assert-ReleaseAntivirus.ps1'
. $verifier -Path $fixture -ReportDirectory $reportDir
$state = @{ enabled = $true; age = 0; scan = 'clean'; calls = 0; offFor = 0; looks = 0; updates = 0; updateFailures = 0; refreshOnUpdate = $false }
function Get-MpComputerStatus {
    $state.looks++
    $on = $state.enabled -and $state.looks -gt $state.offFor
    [pscustomobject]@{ AMServiceEnabled = $on; AntivirusEnabled = $on; AMRunningMode = 'Normal'
        AntivirusSignatureAge = $state.age; AMEngineVersion = 'test-engine'; AntivirusSignatureVersion = 'test-definitions' }
}
function Get-ReleaseDefenderScanner { 'test-only scanner' }
function Get-Service { [pscustomobject]@{ Status = 'Running' } }
function Start-Service { throw 'Offline tests never start services.' }
function Start-Sleep { }
# Keep the orchestration test offline: this mock exercises retry behavior,
# while the production helper's MpCmdRun fallback is checked structurally below.
function Invoke-ReleaseDefenderSignatureUpdate {
    Update-MpSignature -ErrorAction Stop
}
function Update-MpSignature {
    $state.updates++
    if ($state.updateFailures -gt 0) {
        $state.updateFailures--
        throw 'Transient Defender update service error.'
    }
    if ($state.refreshOnUpdate) { $state.age = 0 }
}
function Invoke-ReleaseDefenderScan([string]$Scanner, [string]$File) {
    if ($Scanner -ne 'test-only scanner') { throw 'A real scanner must never run in offline tests.' }
    $state.calls++
    switch ($state.scan) {
        'detected' { throw 'Fixture threat detected.' }
        'error' { throw 'Fixture scanner could not finish.' }
        'changed' { Add-Content -LiteralPath $File -Value 'changed bytes' }
        'removed' { Remove-Item -LiteralPath $File }
    }
}
function Read-Report { Get-Content -LiteralPath (Join-Path $reportDir 'antivirus-report.json') -Raw | ConvertFrom-Json }
function Assert-Rejected([string]$Name, [scriptblock]$Action) {
    $rejected = $false
    try { & $Action } catch { $rejected = $true }
    if (-not $rejected -or (Read-Report).passed) { throw "Failed to reject: $Name" }
    Write-Host "PASS: $Name"
}
try {
    foreach ($file in @($verifier, $PSCommandPath)) {
        $tokens = $null; $errors = $null
        $null = [Management.Automation.Language.Parser]::ParseFile($file, [ref]$tokens, [ref]$errors)
        if ($errors) { throw ($errors | Out-String) }
    }
    $verifierSource = Get-Content -LiteralPath $verifier -Raw
    if ($verifierSource -notmatch '(?s)function Invoke-ReleaseDefenderSignatureUpdate.*?-SignatureUpdate -MMPC') {
        throw 'The independent MpCmdRun signature-update fallback is missing.'
    }
    Write-Host 'PASS: production updater includes the independent MpCmdRun fallback'
    Assert-ReleaseAntivirus -Path $fixture -ReportDirectory $reportDir
    $report = Read-Report
    if (-not $report.passed -or $report.files[0].sha256 -ne (Get-FileHash -LiteralPath $fixture).Hash -or
        $report.signatureVersion -ne 'test-definitions' -or $state.calls -ne 1) { throw 'Clean report is incomplete.' }
    Write-Host 'PASS: completed scan records the exact bytes and definition version'
    foreach ($mode in @('detected', 'error', 'changed', 'removed')) {
        $state.scan = $mode
        Assert-Rejected $mode { Assert-ReleaseAntivirus -Path $fixture -ReportDirectory $reportDir }
        Set-Content -LiteralPath $fixture -Value 'test-owned inert bytes'
    }
    $state.scan = 'clean'
    $state.enabled = $false
    $calls = $state.calls
    Assert-Rejected 'disabled antivirus cannot pass' { Assert-ReleaseAntivirus -Path $fixture -ReportDirectory $reportDir }
    if ($state.calls -ne $calls) { throw 'A disabled engine was used.' }
    $state.enabled = $true
    # Defender still starting on a fresh runner: wait, then scan.
    $state.looks = 0
    $state.offFor = 3
    Assert-ReleaseAntivirus -Path $fixture -ReportDirectory $reportDir -ReadyAttempts 5 -ReadyDelaySeconds 0
    if (-not (Read-Report).passed -or $state.looks -lt 4) { throw 'A Defender that becomes ready was not waited for.' }
    Write-Host 'PASS: waits for Defender to finish starting'
    $state.looks = 0
    $state.offFor = 10
    $calls = $state.calls
    Assert-Rejected 'Defender that never starts cannot pass' { Assert-ReleaseAntivirus -Path $fixture -ReportDirectory $reportDir -ReadyAttempts 3 -ReadyDelaySeconds 0 }
    if ($state.calls -ne $calls) { throw 'A Defender that never started was used.' }
    $state.offFor = 0
    $state.age = 2
    $updates = $state.updates
    Assert-Rejected 'stale definitions cannot pass' { Assert-ReleaseAntivirus -Path $fixture -ReportDirectory $reportDir }
    if ($state.updates -le $updates) { throw 'Stale definitions were not updated before rejecting.' }
    # A transient update-service failure must be retried; a later successful
    # update is accepted only after Defender reports fresh definitions.
    $state.age = 2
    $state.updateFailures = 1
    $state.refreshOnUpdate = $true
    $updates = $state.updates
    Assert-ReleaseAntivirus -Path $fixture -ReportDirectory $reportDir
    if ($state.updates -ne ($updates + 2) -or -not (Read-Report).passed) {
        throw 'Defender did not retry a transient signature-update failure.'
    }
    Write-Host 'PASS: retries transient signature-update failures and accepts fresh definitions'
    $state.refreshOnUpdate = $false
    $state.age = $null
    Assert-Rejected 'unknown definitions cannot pass' { Assert-ReleaseAntivirus -Path $fixture -ReportDirectory $reportDir }
    $state.age = 0
    Assert-Rejected 'missing release file cannot pass' { Assert-ReleaseAntivirus -Path (Join-Path $root 'missing.exe') -ReportDirectory $reportDir }
    $workflow = Get-Content (Join-Path $PSScriptRoot '../.github/workflows/release.yml') -Raw
    $scan = $workflow.IndexOf('- name: Analyze the final release files with Microsoft Defender')
    $prepare = $workflow.IndexOf('- name: Prepare release files')
    $publish = $workflow.IndexOf('- name: Publish release')
    if ($scan -lt 0 -or $scan -ge $prepare -or $prepare -ge $publish) { throw 'Scan must precede updater manifest and release creation.' }
    Write-Host 'PASS: rejected files cannot reach updater metadata or a release'
} finally {
    # Only this test's newly created absolute temp directory may be removed.
    $resolved = [IO.Path]::GetFullPath($root)
    $temp = [IO.Path]::GetFullPath([IO.Path]::GetTempPath())
    if (-not $resolved.StartsWith($temp, [StringComparison]::OrdinalIgnoreCase) -or
        [IO.Path]::GetFileName($resolved) -notlike 'norbanner-antivirus-test-*') { throw 'Unsafe test cleanup path.' }
    Remove-Item -LiteralPath $resolved -Recurse -Force
}
