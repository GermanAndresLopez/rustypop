# Builds the add-on's zip and its entry for rustyfiles' add-on list, in dist\.
#   .\package.ps1                      for a try on this PC: the list dist\addons.local.json points at the zip on the disk
#   .\package.ps1 -Repo owner/name     as the release workflow does: dist\addons-entry.json points at the release of that repository
param([ValidatePattern('^$|^[\w.-]+/[\w.-]+$')][string]$Repo)
$ErrorActionPreference = 'Stop'
$root = $PSScriptRoot
$cargo = "$env:USERPROFILE\.cargo\bin"
if (Test-Path $cargo) { $env:PATH = "$cargo;$env:PATH" }

# The folders of the sources are named in the program's error texts: not with the name of whoever builds it. The variable takes the place of
# .cargo\config.toml, so the C runtime is said again here. Its parts are divided by 0x1f, because a folder's name may have spaces.
$env:CARGO_ENCODED_RUSTFLAGS = @('-C', 'target-feature=+crt-static', "--remap-path-prefix=$env:USERPROFILE=~", "--remap-path-prefix=$root=rustypop") -join [char]0x1f
$ErrorActionPreference = 'Continue'   # cargo writes its progress to stderr
# A folder of its own: the exe in target\release is locked while it runs.
cargo build --release --locked --manifest-path "$root\Cargo.toml" --target-dir "$root\target\package"
if ($LASTEXITCODE -ne 0) { throw 'cargo build failed' }
$ErrorActionPreference = 'Stop'

$version = [regex]::Match([IO.File]::ReadAllText("$root\Cargo.toml"), '(?m)^version = "(.+?)"').Groups[1].Value
$dist = "$root\dist"
New-Item -ItemType Directory -Force $dist | Out-Null
$exe = "$root\target\package\release\rustypop.exe"
$content = [Text.Encoding]::GetEncoding(28591).GetString([IO.File]::ReadAllBytes($exe))
foreach ($never in 'VCRUNTIME140', $env:USERPROFILE) {
    if ($content.Contains($never)) { throw "$never is in the exe" }
}

$zip = "$dist\rustypop-$version-x64.zip"
Compress-Archive -Force -DestinationPath $zip -Path $exe, "$root\LICENSE", "$root\THIRD-PARTY-NOTICES.md", "$root\README.md"
Copy-Item -Force "$root\assets\rustypop-256.png" $dist

$text = [IO.File]::ReadAllText("$root\addon.json") | ConvertFrom-Json
$release = "https://github.com/$Repo/releases/download/v$version"
$addon = [ordered]@{
    id = 'rustypop'; name = 'RustyPop'; version = $version; license = 'MIT'; by = 'community'
    author = if ($Repo) { $Repo.Split('/')[0] } else { 'local' }
    experimental = $true
    source = if ($Repo) { "https://github.com/$Repo" } else { '' }
    files = [ordered]@{ x64 = [ordered]@{
        url = if ($Repo) { "$release/rustypop-$version-x64.zip" } else { $zip }
        sha256 = (Get-FileHash $zip -Algorithm SHA256).Hash.ToLower(); size = (Get-Item $zip).Length } }
    uninstall = '--uninstall'
}
if ($Repo) { $addon.icon = "$release/rustypop-256.png" }
$addon.summary = $text.summary; $addon.description = $text.description; $addon.usage = $text.usage
if ($Repo) { $addon.screenshots = @('store-cards', 'store-devices', 'store-styles', 'en/new-devices', 'en/settings-premium', 'en/introduction' | ForEach-Object { "https://raw.githubusercontent.com/$Repo/v$version/assets/$_.png" }) }
$addon.locales = $text.locales
$utf8 = New-Object Text.UTF8Encoding $false
if ($Repo) {
    [IO.File]::WriteAllText("$dist\addons-entry.json", ($addon | ConvertTo-Json -Depth 6), $utf8)
} else {
    [IO.File]::WriteAllText("$dist\addons.local.json", (@{ addons = @($addon) } | ConvertTo-Json -Depth 6), $utf8)
}
Get-ChildItem $dist -File | Select-Object Name, Length
