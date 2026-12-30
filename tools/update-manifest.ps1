param(
    [Parameter(Mandatory)][string]$Repository,
    [Parameter(Mandatory)][string]$Tag,
    [string]$Bundle = 'target/release/bundle/nsis'
)
$ErrorActionPreference = 'Stop'
$config = Get-Content -Raw tauri.conf.json | ConvertFrom-Json
$version = $config.version
$base = "https://github.com/$Repository/releases"
if ($version -notmatch '^\d+\.\d+\.\d+$' -or $Tag -cne "v$version") {
    throw "Expected stable tag v$version"
}
if ($config.plugins.updater.endpoints[0] -ne "$base/latest/download/latest.json") {
    throw 'Repository does not match the configured updater endpoint'
}
$installer = Join-Path $Bundle "$($config.productName)_${version}_x64-setup.exe"
$signature = (Get-Content -LiteralPath "$installer.sig" -Raw).Trim()
if (!$signature) { throw 'Missing updater signature' }
$output = New-Item -ItemType Directory -Force target/update
Copy-Item -LiteralPath $installer -Destination "$output/setup.exe"
Copy-Item -LiteralPath "$installer.sig" -Destination "$output/setup.exe.sig"
@{
    version = $version
    platforms = @{
        'windows-x86_64' = @{
            url = "$base/download/$Tag/setup.exe"
            signature = $signature
        }
    }
} | ConvertTo-Json -Depth 4 | Set-Content "$output/latest.json" -Encoding utf8NoBOM
