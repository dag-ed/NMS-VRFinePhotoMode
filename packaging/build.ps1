param(
    [string]$Cargo = 'cargo',
    [switch]$Offline,
    [switch]$Asi
)

$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot
Push-Location -LiteralPath $repo
try {
    $cargoPath = (Get-Command $Cargo -CommandType Application).Source
    $manifest = 'rust/Cargo.toml'
    $metadataFlags = @('--manifest-path', $manifest, '--locked', '--format-version', '1', '--filter-platform', 'x86_64-pc-windows-msvc')
    if ($Offline) { $metadataFlags += '--offline' }
    $metadata = & $cargoPath metadata @metadataFlags | ConvertFrom-Json
    if ($LASTEXITCODE) { throw 'Could not read Cargo dependency metadata.' }
    $targetDirectory = $metadata.target_directory

    $flags = @('--manifest-path', $manifest, '--locked', '--target', 'x86_64-pc-windows-msvc')
    if ($Offline) { $flags += '--offline' }
    if ($Asi) {
        $targetDirectory = Join-Path $targetDirectory 'asi'
        $flags += @('--features', 'asi', '--target-dir', $targetDirectory)
    }
    & $cargoPath test @flags
    if ($LASTEXITCODE) { throw 'Rust tests failed.' }
    & $cargoPath build @flags --release
    if ($LASTEXITCODE) { throw 'Rust packaging build failed.' }

    $staging = Join-Path $repo ('build/rust-package-' + [guid]::NewGuid().ToString('N'))
    $name = 'NMSVR_FinePhotoMode_Rust'
    $zipName = if ($Asi) { 'NMSVR_FinePhotoMode_ASI' } else { $name }
    $moduleName = if ($Asi) { 'photo-plugin.asi' } else { 'photo-proxy.dll' }
    $checksumName = if ($Asi) { 'photo-plugin.sha256' } else { 'photo-proxy.sha256' }
    $guide = if ($Asi) { 'install-asi' } else { 'install' }
    $userDocs = @("$guide.md", "$guide.en.md", 'Photo-Settings.md', 'Photo-Settings.en.md')
    $package = Join-Path $staging $name
    $licenses = Join-Path $package 'licenses'
    New-Item -ItemType Directory -Path $licenses, (Join-Path $package 'vr_photo') -Force | Out-Null
    $output = Join-Path $targetDirectory 'x86_64-pc-windows-msvc/release'
    $module = Join-Path $output 'xinput9_1_0.dll'
    $moduleHash = (Get-FileHash -LiteralPath $module -Algorithm SHA256).Hash
    Copy-Item -LiteralPath $module -Destination (Join-Path $package $moduleName)
    Set-Content -LiteralPath (Join-Path $package $checksumName) -Value $moduleHash -Encoding ascii
    Copy-Item -LiteralPath (Join-Path $output 'prepare_renderer.exe') -Destination (Join-Path $package 'SetupPhoto.exe')
    @"
# No Man’s Sky VR Photo Mode

- [Installation guide]($guide.en.md) · [Controls and settings](Photo-Settings.en.md)
- [導入ガイド]($guide.md) · [操作と設定](Photo-Settings.md)
"@ | Set-Content -LiteralPath (Join-Path $package 'README.md') -Encoding UTF8
    foreach ($doc in $userDocs) {
        Copy-Item -LiteralPath (Join-Path 'docs/user' $doc) -Destination $package
    }
    Copy-Item -LiteralPath 'packaging/Install.cmd' -Destination (Join-Path $package 'Install.cmd')
    Copy-Item -LiteralPath 'LICENSE' -Destination $package
    Copy-Item -LiteralPath 'packaging/photo_settings.json' -Destination (Join-Path $package 'vr_photo/photo_settings.json')

    $dependencies = @($metadata.packages | Where-Object source | Sort-Object name,version)
    $dependencies | ForEach-Object { '{0} {1} - {2}' -f $_.name, $_.version, $_.license } |
        Set-Content -LiteralPath (Join-Path $licenses 'Cargo-dependencies.txt') -Encoding UTF8
    foreach ($dependency in $dependencies) {
        $source = Split-Path -LiteralPath $dependency.manifest_path
        $target = Join-Path $licenses ("{0}-{1}" -f $dependency.name, $dependency.version)
        $notices = @(Get-ChildItem -LiteralPath $source -File | Where-Object Name -Match '^(LICEN[CS]E|COPYING|COPYRIGHT|UNLICENSE|NOTICE)')
        if ($dependency.license_file) {
            $notices += Get-Item -LiteralPath (Join-Path $source $dependency.license_file)
        }
        if ($dependency.name -eq 'minhook-sys') {
            $notices += Get-Item -LiteralPath (Join-Path $source 'minhook/LICENSE.txt')
        }
        if ($dependency.name -eq 'bcdec_rs' -and $dependency.version -eq '0.2.1') {
            $notices += Get-Item -LiteralPath 'rust/licenses/bcdec_rs-0.2.1-MIT.txt','rust/licenses/bcdec-original.txt'
        }
        if (!$notices) { throw "Missing license for $($dependency.name)." }
        New-Item -ItemType Directory -Path $target | Out-Null
        Copy-Item -LiteralPath ($notices | Select-Object -ExpandProperty FullName -Unique) -Destination $target
    }
    $rustc = Join-Path (Split-Path -LiteralPath $cargoPath) 'rustc.exe'
    $sysroot = & $rustc --print sysroot
    if ($LASTEXITCODE) { throw 'Could not locate the Rust standard-library notices.' }
    $rustDocuments = Join-Path $sysroot 'share/doc/rust'
    $rustNotices = Join-Path $licenses 'Rust-standard-library'
    New-Item -ItemType Directory -Path $rustNotices | Out-Null
    Copy-Item -LiteralPath (Join-Path $rustDocuments 'COPYRIGHT-library.html') -Destination $rustNotices
    Copy-Item -LiteralPath (Join-Path $rustDocuments 'licenses') -Destination $rustNotices -Recurse

    $dist = Join-Path $repo 'dist'
    New-Item -ItemType Directory -Path $dist -Force | Out-Null
    $zip = Join-Path $dist "$zipName.zip"
    $temporaryZip = "$staging.zip"
    [System.IO.Compression.ZipFile]::CreateFromDirectory($staging, $temporaryZip)
    $archive = [System.IO.Compression.ZipFile]::OpenRead($temporaryZip)
    try {
        $requiredFiles = @($moduleName, $checksumName, 'SetupPhoto.exe', 'Install.cmd', 'README.md', 'vr_photo/photo_settings.json', 'LICENSE') + $userDocs
        foreach ($file in $requiredFiles) {
            if (!$archive.GetEntry("$name/$file")) { throw "ZIP entry missing: $file" }
        }
        $checksumReader = [System.IO.StreamReader]::new(
            $archive.GetEntry("$name/$checksumName").Open(), [System.Text.UTF8Encoding]::new($false, $true), $false
        )
        try {
            $archivedHash = $checksumReader.ReadToEnd().Trim()
            if (![string]::Equals($archivedHash, $moduleHash, [StringComparison]::OrdinalIgnoreCase)) {
                throw 'The packaged checksum does not match the built module.'
            }
        } finally {
            $checksumReader.Dispose()
        }
        $moduleEntry = $archive.GetEntry("$name/$moduleName").Open()
        try {
            $archivedModuleHash = (Get-FileHash -InputStream $moduleEntry -Algorithm SHA256).Hash
            if (![string]::Equals($archivedModuleHash, $archivedHash, [StringComparison]::OrdinalIgnoreCase)) {
                throw 'The packaged module does not match its SHA-256 checksum.'
            }
        } finally {
            $moduleEntry.Dispose()
        }
        if ($archive.Entries.Name -match '^(python.*|pymhf|NMS.exe)$') {
            throw 'The Rust ZIP includes an unexpected runtime or game executable.'
        }
    } finally {
        $archive.Dispose()
    }
    Move-Item -LiteralPath $temporaryZip -Destination $zip -Force
    Write-Output $zip
} finally {
    Pop-Location
}
