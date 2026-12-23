[CmdletBinding()]
param(
    [Parameter(Mandatory)][ValidateNotNullOrEmpty()][string]$Publisher,
    [Parameter(Mandatory)][ValidatePattern('\A(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)\z')][string]$Version,
    [Parameter(Mandatory)][ValidateNotNullOrEmpty()][string]$OutputDirectory
)

$ErrorActionPreference = 'Stop'
if ($Publisher -match '[\r\n]' -or $Publisher.Length -gt 512) {
    throw 'The package Publisher must be a single-line certificate subject.'
}

$root = [IO.Path]::GetFullPath((Split-Path -Parent $PSScriptRoot))
$identityDir = [IO.Path]::GetFullPath($OutputDirectory)
$allowed = $false
foreach ($parent in @((Join-Path $root 'target'), (Join-Path $root 'sign'))) {
    $prefix = [IO.Path]::GetFullPath($parent).TrimEnd('\', '/') + [IO.Path]::DirectorySeparatorChar
    if ($identityDir.StartsWith($prefix, [StringComparison]::OrdinalIgnoreCase)) {
        $allowed = $true
        break
    }
}
if (-not $allowed) {
    throw 'OutputDirectory must be a dedicated subdirectory of this repository target/ or sign/.'
}
if (Test-Path -LiteralPath $identityDir) {
    $existing = Get-Item -LiteralPath $identityDir -Force
    if (($existing.Attributes -band [IO.FileAttributes]::ReparsePoint) -ne 0) {
        throw 'OutputDirectory must not be a reparse point.'
    }
    Remove-Item -LiteralPath $identityDir -Recurse -Force
}
New-Item -ItemType Directory -Force -Path $identityDir | Out-Null

$sourceLogo = Join-Path $root 'assets/brand/norbanner-1024.png'
$registrationScript = Join-Path $PSScriptRoot 'Register-IdentityPackage.ps1'
if (-not (Test-Path -LiteralPath $sourceLogo -PathType Leaf)) {
    throw "Norbanner package logo was not found: $sourceLogo"
}
if (-not (Test-Path -LiteralPath $registrationScript -PathType Leaf)) {
    throw "Identity registration helper was not found: $registrationScript"
}

$escapedPublisher = [Security.SecurityElement]::Escape($Publisher)
$packageVersion = "$Version.0"
$tempDirectory = Join-Path ([IO.Path]::GetTempPath()) "norbanner-sparse-$([guid]::NewGuid())"
New-Item -ItemType Directory -Force -Path $tempDirectory | Out-Null
try {
    # Package-relative assets must exist in the MakeAppx content directory.
    $assetsDir = Join-Path $tempDirectory 'Assets'
    New-Item -ItemType Directory -Force -Path $assetsDir | Out-Null
    Copy-Item -LiteralPath $sourceLogo -Destination (Join-Path $assetsDir 'StoreLogo.png')
    Copy-Item -LiteralPath $sourceLogo -Destination (Join-Path $assetsDir 'Square150x150Logo.png')
    Copy-Item -LiteralPath $sourceLogo -Destination (Join-Path $assetsDir 'Square44x44Logo.png')

    $manifest = @"
<?xml version="1.0" encoding="UTF-8"?>
<Package
  xmlns="http://schemas.microsoft.com/appx/manifest/foundation/windows10"
  xmlns:uap="http://schemas.microsoft.com/appx/manifest/uap/windows10"
  xmlns:uap3="http://schemas.microsoft.com/appx/manifest/uap/windows10/3"
  xmlns:uap6="http://schemas.microsoft.com/appx/manifest/uap/windows10/6"
  xmlns:uap10="http://schemas.microsoft.com/appx/manifest/uap/windows10/10"
  xmlns:uap11="http://schemas.microsoft.com/appx/manifest/uap/windows10/11"
  xmlns:rescap="http://schemas.microsoft.com/appx/manifest/foundation/windows10/restrictedcapabilities"
  IgnorableNamespaces="uap uap3 uap6 uap10 uap11 rescap">
  <Identity Name="NobodyNot543.Norbanner" Publisher="$escapedPublisher" Version="$packageVersion" ProcessorArchitecture="neutral" />
  <Properties>
    <DisplayName>Norbanner</DisplayName>
    <PublisherDisplayName>Norbanner</PublisherDisplayName>
    <Description>Norbanner Windows desktop shell</Description>
    <Logo>Assets\StoreLogo.png</Logo>
    <uap10:AllowExternalContent>true</uap10:AllowExternalContent>
  </Properties>
  <Dependencies>
    <TargetDeviceFamily Name="Windows.Desktop" MinVersion="10.0.19041.0" MaxVersionTested="10.0.26100.0" />
  </Dependencies>
  <Resources><Resource Language="en-us" /></Resources>
  <Applications>
    <Application Id="Norbanner" Executable="norbanner.exe" uap10:TrustLevel="mediumIL" uap10:RuntimeBehavior="win32App">
      <uap:VisualElements DisplayName="Norbanner" Description="Norbanner Windows desktop shell" BackgroundColor="transparent"
        Square150x150Logo="Assets\Square150x150Logo.png" Square44x44Logo="Assets\Square44x44Logo.png" AppListEntry="none" />
    </Application>
  </Applications>
  <Capabilities>
    <rescap:Capability Name="runFullTrust" />
    <rescap:Capability Name="unvirtualizedResources" />
    <uap3:Capability Name="userNotificationListener" />
    <uap6:Capability Name="graphicsCapture" />
    <uap11:Capability Name="graphicsCaptureProgrammatic" />
  </Capabilities>
</Package>
"@
    Set-Content -LiteralPath (Join-Path $tempDirectory 'AppxManifest.xml') -Value $manifest -Encoding UTF8

    $programFilesX86 = [Environment]::GetEnvironmentVariable('ProgramFiles(x86)')
    if ([string]::IsNullOrWhiteSpace($programFilesX86)) {
        throw 'ProgramFiles(x86) is unavailable; cannot locate the Windows SDK.'
    }
    $sdkRoot = Join-Path $programFilesX86 'Windows Kits\10\bin'
    if (-not (Test-Path -LiteralPath $sdkRoot -PathType Container)) {
        throw "Windows SDK was not found at $sdkRoot."
    }

    $makeAppxCandidates = foreach ($directory in Get-ChildItem -LiteralPath $sdkRoot -Directory) {
        try {
            $sdkVersion = [version]$directory.Name
            $candidate = Join-Path $directory.FullName 'x64\MakeAppx.exe'
            if (Test-Path -LiteralPath $candidate -PathType Leaf) {
                [pscustomobject]@{ Version = $sdkVersion; Path = $candidate }
            }
        } catch {
            continue
        }
    }
    $makeAppx = ($makeAppxCandidates | Sort-Object Version -Descending | Select-Object -First 1).Path
    if (-not $makeAppx) {
        throw 'MakeAppx.exe was not found in the installed Windows SDK.'
    }

    $packagePath = Join-Path $identityDir 'Norbanner.Identity.msix'
    # /nv skips executable existence validation for the sparse external binary.
    & $makeAppx pack /d $tempDirectory /p $packagePath /o /nv
    if ($LASTEXITCODE -ne 0) {
        throw "MakeAppx failed with exit code $LASTEXITCODE."
    }
    if (-not (Test-Path -LiteralPath $packagePath -PathType Leaf)) {
        throw 'MakeAppx completed without producing Norbanner.Identity.msix.'
    }

    Copy-Item -LiteralPath $registrationScript -Destination (Join-Path $identityDir 'Register-IdentityPackage.ps1')
    Write-Host "Created sparse identity package and helper in $identityDir"
} finally {
    if (Test-Path -LiteralPath $tempDirectory) {
        Remove-Item -LiteralPath $tempDirectory -Recurse -Force
    }
}
