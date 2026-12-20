# Сборка Windows x64. Независимые рабочие пространства сохраняют свои Cargo.lock.
[CmdletBinding()]
param(
    [string]$Output,
    [string]$GpuiTarget,
    [string]$EguiTarget,
    [string]$ExpectedVersion,
    [switch]$BuildOnly
)
$ErrorActionPreference = 'Stop'
if ($env:OS -ne 'Windows_NT' -or $env:PROCESSOR_ARCHITECTURE -ne 'AMD64') {
    throw 'Windows x64 required'
}
$repo = Split-Path $PSScriptRoot
$gpui = Join-Path $repo 'crates/anvil-gpui'
if (!$Output) { $Output = Join-Path $repo 'target/dist' }
if (!$GpuiTarget) { $GpuiTarget = Join-Path $gpui 'target' }
if (!$EguiTarget) { $EguiTarget = Join-Path $repo 'target' }
$Output = [IO.Path]::GetFullPath($Output)
$GpuiTarget = [IO.Path]::GetFullPath($GpuiTarget)
$EguiTarget = [IO.Path]::GetFullPath($EguiTarget)
if ($env:CARGO_BUILD_TARGET) {
    throw 'Unset CARGO_BUILD_TARGET for a native Windows x64 build'
}
function Build-Client($Dir, $Package, $Target, $Bin) {
    Push-Location $Dir
    try {
        $compiler = & rustc -vV
        if ($LASTEXITCODE -or $compiler -notcontains 'host: x86_64-pc-windows-msvc') {
            throw "Expected Windows x64 MSVC for $Package"
        }
        & cargo build --release --locked -j 2 --target-dir $Target -p $Package --bin $Bin
        if ($LASTEXITCODE) { throw "Build failed: $Package" }
        $exe = Get-Item -LiteralPath (Join-Path $Target "release/$Bin.exe")
        if (!$exe.VersionInfo.FileVersion -or $exe.VersionInfo.ProductName -ne 'Anvil') {
            throw "Missing Anvil resources: $Bin"
        }
        return $exe
    } finally { Pop-Location }
}
$main = Build-Client $gpui 'anvil-gpui-shell' $GpuiTarget 'anvil'
$reserve = Build-Client $repo 'anvil-egui' $EguiTarget 'anvil-egui'
$version = $main.VersionInfo.FileVersion
if ($reserve.VersionInfo.FileVersion -ne $version -or ($ExpectedVersion -and $version -ne $ExpectedVersion)) {
    throw 'Anvil versions do not match'
}
New-Item -ItemType Directory -Force -Path $Output | Out-Null
if ($BuildOnly) {
    foreach ($exe in $main,$reserve) {
        $dest = Join-Path $Output $exe.Name
        if ($dest -ne $exe.FullName) { Copy-Item -LiteralPath $exe.FullName -Destination $dest -Force }
    }
    return
}
$name = "anvil-$version-windows-x64.zip"
$archive = Join-Path $Output $name
Compress-Archive -LiteralPath @($main.FullName,$reserve.FullName) -DestinationPath $archive -Force
$hash = (Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash.ToLowerInvariant()
[IO.File]::WriteAllText((Join-Path $Output 'SHA256SUMS'), "$hash  $name`n")
Write-Host $archive
