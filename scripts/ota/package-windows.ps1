param(
    [Parameter(Mandatory = $true)] [string] $Version,
    [Parameter(Mandatory = $true)] [string] $Publisher,
    [Parameter(Mandatory = $true)] [string] $SigningThumbprint,
    [Parameter(Mandatory = $true)] [string] $TimestampUrl,
    [Parameter(Mandatory = $true)] [string] $Output,
    [ValidateSet('x64', 'arm64')] [string] $Architecture = 'x64',
    [switch] $WebView2
)

$ErrorActionPreference = 'Stop'
if ($Version -notmatch '^\d+\.\d+\.\d+\.\d+$' -or ($Version -split '\.' | Where-Object { [int64]$_ -gt 65535 })) {
    throw 'Specify a four-component MSIX version, with each component from 0 to 65535.'
}
if ($Output -notlike '*.msix') { throw 'Output must end in .msix.' }
if (([Uri]$TimestampUrl).Scheme -ne 'https') { throw 'Use an HTTPS signing timestamp server.' }

$outputPath = [IO.Path]::GetFullPath($Output)
$makeAppx = (Get-Command MakeAppx.exe -ErrorAction Stop).Source
$signTool = (Get-Command SignTool.exe -ErrorAction Stop).Source
$target = if ($Architecture -eq 'arm64') { 'aarch64-pc-windows-msvc' } else { 'x86_64-pc-windows-msvc' }
$repo = (Resolve-Path (Join-Path $PSScriptRoot '../..')).Path
$stage = Join-Path $repo ('target/ota-msix-' + [Guid]::NewGuid().ToString('N'))
$previousVersion = $env:FFCRATE_OTA_VERSION
Push-Location $repo
try {
    $env:FFCRATE_OTA_VERSION = $Version
    $buildArguments = @('build', '--locked', '--offline', '--release', '--no-default-features', '-p', 'ffcrate-gallery', '--target', $target)
    if ($WebView2) { $buildArguments += @('--features', 'webview2') }
    & cargo @buildArguments
    if ($LASTEXITCODE -ne 0) { throw 'Cargo build failed.' }

    New-Item -Type Directory -Path "$stage/layout/assets" -Force | Out-Null
    Copy-Item "target/$target/release/ffcrate-gallery.exe" "$stage/layout"
    Copy-Item apps/storybook/assets/press.png, apps/storybook/assets/ffcrate-display.ttf, apps/storybook/assets/ffcrate-nav.ttf, apps/storybook/assets/ffcrate-controls.ttf "$stage/layout/assets"
    Copy-Item apps/storybook/assets/sample-report.pdf, apps/storybook/assets/sample-motion.mp4, apps/storybook/assets/sample-tone.wav "$stage/layout/assets"

    New-Item -Type Directory -Path "$stage/layout/assets/brand" -Force | Out-Null
    Copy-Item assets/brand/ffcrate-64.png "$stage/layout/assets/brand"
    foreach ($size in @(44, 50, 150)) {
        Copy-Item "assets/brand/ffcrate-$size.png" "$stage/layout/assets/logo-$size.png"
    }

    $publisherXml = [Security.SecurityElement]::Escape($Publisher)
    @"
<?xml version="1.0" encoding="utf-8"?>
<Package xmlns="http://schemas.microsoft.com/appx/manifest/foundation/windows10"
         xmlns:uap="http://schemas.microsoft.com/appx/manifest/uap/windows10"
         xmlns:uap3="http://schemas.microsoft.com/appx/manifest/uap/windows10/3"
         xmlns:desktop="http://schemas.microsoft.com/appx/manifest/desktop/windows10"
         xmlns:rescap="http://schemas.microsoft.com/appx/manifest/foundation/windows10/restrictedcapabilities"
         IgnorableNamespaces="uap uap3 desktop rescap">
  <Identity Name="local.factory.ffcrate.storybook" Publisher="$publisherXml" Version="$Version" ProcessorArchitecture="$Architecture" />
  <Properties>
    <DisplayName>FFCrate Storybook</DisplayName>
    <PublisherDisplayName>FFCrate</PublisherDisplayName>
    <Logo>assets\logo-50.png</Logo>
  </Properties>
  <Dependencies>
    <TargetDeviceFamily Name="Windows.Desktop" MinVersion="10.0.19041.0" MaxVersionTested="10.0.26100.0" />
  </Dependencies>
  <Resources><Resource Language="en-us" /></Resources>
  <Applications>
    <Application Id="Storybook" Executable="ffcrate-gallery.exe" EntryPoint="Windows.FullTrustApplication">
      <uap:VisualElements DisplayName="FFCrate Storybook" Description="Native FFCrate component gallery"
          BackgroundColor="transparent" Square44x44Logo="assets\logo-44.png" Square150x150Logo="assets\logo-150.png" />
      <Extensions>
        <uap:Extension Category="windows.shareTarget">
          <uap:ShareTarget>
            <uap:SupportedFileTypes><uap:FileType>.pdf</uap:FileType></uap:SupportedFileTypes>
            <uap:DataFormat>Text</uap:DataFormat>
            <uap:DataFormat>WebLink</uap:DataFormat>
            <uap:DataFormat>StorageItems</uap:DataFormat>
          </uap:ShareTarget>
        </uap:Extension>
        <uap3:Extension Category="windows.protocol">
          <uap3:Protocol Name="local.factory.ffcrate.storybook" Parameters="--ffcrate-link &quot;%1&quot;" />
        </uap3:Extension>
        <uap3:Extension Category="windows.appExecutionAlias" EntryPoint="Windows.FullTrustApplication">
          <uap3:AppExecutionAlias><desktop:ExecutionAlias Alias="ffcrate-storybook.exe" /></uap3:AppExecutionAlias>
        </uap3:Extension>
      </Extensions>
    </Application>
  </Applications>
  <Capabilities>
    <rescap:Capability Name="runFullTrust" />
    <DeviceCapability Name="webcam" />
  </Capabilities>
</Package>
"@ | Set-Content -Path "$stage/layout/AppxManifest.xml" -Encoding UTF8

    $signed = "$stage/FFCrate-Storybook.msix"
    & $makeAppx pack /d "$stage/layout" /p $signed
    if ($LASTEXITCODE -ne 0) { throw 'MSIX package creation failed.' }
    & $signTool sign /sha1 $SigningThumbprint /fd SHA256 /tr $TimestampUrl /td SHA256 $signed
    if ($LASTEXITCODE -ne 0) { throw 'MSIX signing failed.' }
    & $signTool verify /pa $signed
    if ($LASTEXITCODE -ne 0) { throw 'MSIX signature verification failed.' }
    New-Item -Type Directory -Path ([IO.Path]::GetDirectoryName($outputPath)) -Force | Out-Null
    Move-Item $signed $outputPath -Force
} finally {
    $env:FFCRATE_OTA_VERSION = $previousVersion
    Pop-Location
    if (Test-Path -LiteralPath $stage) { Remove-Item -LiteralPath $stage -Recurse -Force }
}
