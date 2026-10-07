param(
  [string]$OutputDirectory = "",
  [switch]$SkipModel,
  [switch]$SkipBuild,
  [switch]$CreateRar,
  [string]$ExpectedVersion = ''
)

$ErrorActionPreference = "Stop"
$tracerRoot = [System.IO.Path]::GetFullPath((Split-Path -Parent $PSScriptRoot))
$releaseRoot = if ($OutputDirectory) { [System.IO.Path]::GetFullPath($OutputDirectory) } else { Join-Path $tracerRoot "release\TRACER-Portable" }
$expectedReleaseParent = [System.IO.Path]::GetFullPath((Join-Path $tracerRoot "release"))
$version = (Get-Content -LiteralPath (Join-Path $tracerRoot 'version.json') -Raw -Encoding UTF8 | ConvertFrom-Json).version
if ($version -notmatch '^\d+\.\d+\.\d+$') { throw 'Geçersiz portable sürümü.' }
if ($ExpectedVersion -and $ExpectedVersion -ne $version) { throw 'Derlenen sürüm ile portable sürümü farklı.' }
$rarPath = Join-Path $expectedReleaseParent "TRACER-Portable-v$version.rar"
if ($CreateRar -and (Test-Path -LiteralPath $rarPath)) { throw "Portable arşivi zaten var; korunuyor: $rarPath" }

if (-not $releaseRoot.StartsWith($expectedReleaseParent, [System.StringComparison]::OrdinalIgnoreCase) -and -not $OutputDirectory) {
  throw "Güvensiz paket hedefi reddedildi: $releaseRoot"
}

$nodePath = (Get-Command node.exe -ErrorAction Stop).Source
Set-Location $tracerRoot
if (-not $SkipBuild) {
  & npm.cmd run build
  if ($LASTEXITCODE -ne 0) { throw "Üretim derlemesi başarısız." }
}

$standaloneRoot = Join-Path $tracerRoot "dist\standalone"
if (-not (Test-Path -LiteralPath (Join-Path $standaloneRoot "server.js"))) {
  throw "dist\standalone\server.js oluşturulmadı. next.config.ts içindeki standalone çıktısını kontrol et."
}

if (Test-Path -LiteralPath $releaseRoot) {
  $resolvedTarget = [System.IO.Path]::GetFullPath($releaseRoot)
  if ($resolvedTarget -eq $tracerRoot -or $resolvedTarget.Length -lt ($expectedReleaseParent.Length + 2)) { throw "Paket hedefi güvenli değil." }
  Get-ChildItem -LiteralPath $resolvedTarget -Force -ErrorAction SilentlyContinue | Remove-Item -Recurse -Force -ErrorAction SilentlyContinue
}

New-Item -ItemType Directory -Path $releaseRoot -Force | Out-Null
New-Item -ItemType Directory -Path (Join-Path $releaseRoot "app-runtime") -Force | Out-Null
New-Item -ItemType Directory -Path (Join-Path $releaseRoot "runtime") -Force | Out-Null
New-Item -ItemType Directory -Path (Join-Path $releaseRoot "model") -Force | Out-Null
New-Item -ItemType Directory -Path (Join-Path $releaseRoot "node_modules\@laihoe") -Force | Out-Null

Get-ChildItem -LiteralPath $standaloneRoot -Force | Copy-Item -Destination (Join-Path $releaseRoot "app-runtime") -Recurse -Force
$appNodeModules = Join-Path $releaseRoot "app-runtime\node_modules"
$essentialModules = @("react", "react-dom", "react-server-dom-webpack", "scheduler")
foreach ($module in $essentialModules) {
  $moduleSrc = Join-Path $tracerRoot "node_modules\$module"
  if (Test-Path -LiteralPath $moduleSrc) {
    Copy-Item -LiteralPath $moduleSrc -Destination $appNodeModules -Recurse -Force
  }
}

Copy-Item -LiteralPath (Join-Path $tracerRoot "companion") -Destination $releaseRoot -Recurse -Force
Copy-Item -LiteralPath (Join-Path $tracerRoot "launcher") -Destination $releaseRoot -Recurse -Force
Copy-Item -LiteralPath (Join-Path $tracerRoot "shared") -Destination $releaseRoot -Recurse -Force

# Companion, Steam'in .dem.bz2 dosyalarını açarken unbzip2-stream kullanır.
# Kök node_modules güncelleyici tarafından bilinçli olarak korunduğu için küçük
# çalışma zamanı bağımlılık kümesini companion altına koyuyoruz. Node çözümleyici
# bu klasörü önce arar; aynı yer hafif patch ile eski portable kurulumlara da taşınır.
$companionNodeModules = Join-Path $releaseRoot "companion\node_modules"
New-Item -ItemType Directory -Path $companionNodeModules -Force | Out-Null
$companionRuntimeModules = @("unbzip2-stream", "buffer", "through", "ieee754")
foreach ($module in $companionRuntimeModules) {
  $moduleSource = Join-Path $tracerRoot "node_modules\$module"
  if (-not (Test-Path -LiteralPath $moduleSource)) {
    throw "Companion çalışma zamanı bağımlılığı bulunamadı: node_modules\$module"
  }
  Copy-Item -LiteralPath $moduleSource -Destination (Join-Path $companionNodeModules $module) -Recurse -Force
}

# Geliştiriciye özel betikler oyuncu paketine girmemeli
$excludedLauncherFiles = @("publish-release.ps1", "create-patch.ps1", "create-updater-hotfix.ps1", "download-embedded-ai.ps1", "package-portable.ps1", "sync-version-files.mjs", "verify-and-package.ps1", "package-version.mjs", "check-portable.mjs", "release-receipt.mjs", "install-geometry.ps1", "update-maps.mjs", "build-desktop.mjs", "publish-desktop.ps1")
foreach ($devScript in $excludedLauncherFiles) {
  $devScriptPath = Join-Path $releaseRoot "launcher\$devScript"
  if (Test-Path -LiteralPath $devScriptPath) { Remove-Item -LiteralPath $devScriptPath -Force }
}

# Dynamically copy ALL root files (*.cmd, *.bat, *.ps1, *.json, *.md, *.png, *.ico, etc.) into portable release
$excludedRootPatterns = @('^\.env', '\.tsbuildinfo$', 'package-lock\.json$', '^\.git', 'tsconfig\.json$', 'drizzle\.config\.ts$', 'next\.config\.ts$', 'vite\.config\.ts$', 'eslint\.config\.mjs$', 'postcss\.config\.mjs$', '^next-env\.d\.ts$', '^TRACER-Patch-Yayinla\.cmd$', '^TRACER-(Sadece-Test|Test-ve-Paketle)\.cmd$', '^TEST-VE-PAKET\.md$', '^cs-tracker-.*\.png$')
$excludedRootPatterns += '^(faceit_config|faceit_matches)\.json$'
Get-ChildItem -LiteralPath $tracerRoot -File | ForEach-Object {
  $fileName = $_.Name
  $shouldExclude = $false
  foreach ($pattern in $excludedRootPatterns) {
    if ($fileName -match $pattern) { $shouldExclude = $true; break }
  }
  if (-not $shouldExclude) {
    Copy-Item -LiteralPath $_.FullName -Destination (Join-Path $releaseRoot $fileName) -Force
  }
}
try {
  Copy-Item -LiteralPath $nodePath -Destination (Join-Path $releaseRoot "runtime\node.exe") -Force -ErrorAction Stop
} catch {
  if (-not (Test-Path -LiteralPath (Join-Path $releaseRoot "runtime\node.exe"))) { throw $_ }
}
try {
  Copy-Item -LiteralPath (Join-Path $tracerRoot "node_modules\@laihoe\demoparser2") -Destination (Join-Path $releaseRoot "node_modules\@laihoe") -Recurse -Force -ErrorAction Stop
  Copy-Item -LiteralPath (Join-Path $tracerRoot "node_modules\@laihoe\demoparser2-win32-x64-msvc") -Destination (Join-Path $releaseRoot "node_modules\@laihoe") -Recurse -Force -ErrorAction Stop
} catch {
  if (-not (Test-Path -LiteralPath (Join-Path $releaseRoot "node_modules\@laihoe\demoparser2-win32-x64-msvc\demoparser2.win32-x64-msvc.node"))) { throw $_ }
}

# Yalnızca koç sunucusu için gerekli dosyalar: llama-server.exe + tüm DLL'ler.
# llama-bench, llama-perplexity vb. geliştirme araç exe'leri pakete girmemeli.
function Copy-LlamaRuntime([string]$sourceDir, [string]$targetDir) {
  if (-not (Test-Path -LiteralPath $sourceDir)) { return }
  New-Item -ItemType Directory -Path $targetDir -Force | Out-Null
  Get-ChildItem -LiteralPath $sourceDir -File | Where-Object {
    $_.Name -ieq "llama-server.exe" -or $_.Extension -ieq ".dll"
  } | Copy-Item -Destination $targetDir -Force
}
Copy-LlamaRuntime (Join-Path $tracerRoot "runtime\llama") (Join-Path $releaseRoot "runtime\llama")
Copy-LlamaRuntime (Join-Path $tracerRoot "runtime\llama-cuda") (Join-Path $releaseRoot "runtime\llama-cuda")

$sourceModel = Join-Path $tracerRoot "model\coach.gguf"
if ((-not $SkipModel) -and (Test-Path -LiteralPath $sourceModel)) {
  Copy-Item -LiteralPath $sourceModel -Destination (Join-Path $releaseRoot "model\coach.gguf") -Force
}

$missing = @()
if (-not (Test-Path -LiteralPath (Join-Path $releaseRoot "runtime\llama\llama-server.exe"))) { $missing += "runtime\llama\llama-server.exe" }
if (-not (Test-Path -LiteralPath (Join-Path $releaseRoot "runtime\llama-cuda\llama-server.exe"))) { $missing += "runtime\llama-cuda\llama-server.exe" }
if (-not (Test-Path -LiteralPath (Join-Path $releaseRoot "runtime\llama-cuda\ggml-cuda.dll"))) { $missing += "runtime\llama-cuda\ggml-cuda.dll" }
if (-not (Get-ChildItem -LiteralPath (Join-Path $releaseRoot "runtime\llama-cuda") -Filter "cudart64_*.dll" -File -ErrorAction SilentlyContinue | Select-Object -First 1)) { $missing += "runtime\llama-cuda\cudart64_*.dll" }
if ((-not $SkipModel) -and -not (Test-Path -LiteralPath (Join-Path $releaseRoot "model\coach.gguf"))) { $missing += "model\coach.gguf" }

# GÜVENLİK DOĞRULAMASI: Oyuncu verileri (data\) asla pakete girmemeli.
# Paketleme yalnızca açık include listesiyle çalışır (data\ listede yoktur); burada sonucu da doğruluyoruz.
# Oyuncu verileri %LOCALAPPDATA%\TRACER altında tutulur.
if (Test-Path -LiteralPath (Join-Path $releaseRoot "data")) {
  throw "GÜVENLİK HATASI: Pakete 'data' klasörü kopyalanmış! Oyuncu verileri pakete girmemeli. Paketleme durduruldu."
}
$leakedSession = @(Get-ChildItem -LiteralPath $releaseRoot -Recurse -Filter "steam_session.json" -File -Force -ErrorAction SilentlyContinue)
if ($leakedSession.Count -gt 0) {
  throw "GÜVENLİK HATASI: Pakete Steam oturum dosyası sızmış: $($leakedSession[0].FullName). Paketleme durduruldu."
}
$leakedDiscordSecrets = @(
  Get-ChildItem -LiteralPath $releaseRoot -Recurse -File -Force -ErrorAction SilentlyContinue |
    Where-Object { $_.Name -in @("discord_config.json", "discord_outbox.json") }
)
if ($leakedDiscordSecrets.Count -gt 0) {
  throw "GÜVENLİK HATASI: Pakete Discord bağlantı verisi sızmış: $($leakedDiscordSecrets[0].FullName). Paketleme durduruldu."
}

$requiredPortableFiles = @(
  "app-runtime\server.js",
  "companion\analyze.mjs",
  "companion\analyze-worker.mjs",
  "companion\analysis_version.mjs",
  "companion\duel_analyst.mjs",
  "companion\duel_geometry.mjs",
  "companion\map_geometry.mjs",
  "companion\geometry\manifest.json",
  "companion\geometry\de_cache.mesh.gz",
  "shared\duel_view.mjs",
    "companion\discord_reporter.mjs",
    "companion\render_discord_report.ps1",
  "companion\match_storage.mjs",
  "companion\recent-matches-compactor.mjs",
  "companion\steam_downloader.mjs",
  "companion\faceit.mjs",
  "companion\faceit_demo.mjs",
  "companion\steam_scan_job.mjs",
  "shared\match_dates.mjs",
  "companion\steam_http.mjs",
  "companion\steam_http_bridge.ps1",
  "companion\steam_replay_url.mjs",
  "companion\node_modules\unbzip2-stream\package.json",
  "companion\node_modules\buffer\node_modules\base64-js\package.json",
  "companion\node_modules\through\package.json",
  "companion\node_modules\ieee754\package.json",
  "shared\scoring.mjs",
  "runtime\node.exe",
  "node_modules\@laihoe\demoparser2-win32-x64-msvc\demoparser2.win32-x64-msvc.node",
  "version.json",
  "TRACER-Yerel.cmd"
)
foreach ($requiredFile in $requiredPortableFiles) {
  if (-not (Test-Path -LiteralPath (Join-Path $releaseRoot $requiredFile))) {
    throw "Portable çekirdek dosyası eksik: $requiredFile"
  }
}

# Paket içindeki gerçek Node ile bağımlılık çözümlemesini çalıştır. Böylece yeni
# bir import eklenip paketleme listesi unutulursa RAR üretilmeden hata alınır.
$portableNode = Join-Path $releaseRoot "runtime\node.exe"
Push-Location $releaseRoot
try {
  & $portableNode --input-type=module -e "import { createRequire } from 'node:module'; const require = createRequire(new URL('./companion/steam_downloader.mjs', import.meta.url)); require('unbzip2-stream');"
  if ($LASTEXITCODE -ne 0) {
    throw "Portable companion bağımlılık smoke testi başarısız oldu."
  }
  & $portableNode --input-type=module -e "import { loadMapGeometry } from './companion/map_geometry.mjs'; const g = loadMapGeometry('de_cache'); if (!g.mesh) throw new Error('Portable harita geometrisi eksik veya bozuk: ' + g.status);"
  if ($LASTEXITCODE -ne 0) { throw 'Portable harita geometrisi kontrolü başarısız oldu.' }
} finally {
  Pop-Location
}

# Paket özeti
$allFiles = @(Get-ChildItem -LiteralPath $releaseRoot -Recurse -File -Force)
$totalBytes = ($allFiles | Measure-Object -Property Length -Sum).Sum
if (-not $totalBytes) { $totalBytes = 0 }
$totalMb = [Math]::Round(($totalBytes / 1MB), 2)

Write-Host "TRACER taşınabilir klasörü hazır: $releaseRoot" -ForegroundColor Green
Write-Host ("Paket özeti: {0} dosya, toplam {1} MB" -f $allFiles.Count, $totalMb) -ForegroundColor Cyan
if ($missing.Count -gt 0) {
  if ($CreateRar) { throw ("Tam portable için eksik: " + ($missing -join ', ')) }
  Write-Warning ("Gömülü koç için eksik: " + ($missing -join ", ") + ". PORTABLE.md içindeki indirme bağlantılarını kullan.")
}
if ($CreateRar) {
  $rar = @((Join-Path $env:ProgramFiles 'WinRAR\Rar.exe'), (Join-Path ${env:ProgramFiles(x86)} 'WinRAR\Rar.exe')) | Where-Object { Test-Path -LiteralPath $_ } | Select-Object -First 1
  if (-not $rar) { throw "WinRAR bulunamadı. Portable klasörü hazır: $releaseRoot" }
  $temporaryRar = Join-Path $expectedReleaseParent ('portable-' + [Guid]::NewGuid().ToString('N') + '.tmp.rar')
  Push-Location $releaseRoot
  try {
    & $rar a -r -ep1 -idq $temporaryRar '.\*'
    if ($LASTEXITCODE -ne 0) { throw 'Portable RAR oluşturulamadı.' }
    & $rar t -idq $temporaryRar
    if ($LASTEXITCODE -ne 0) { throw 'Portable RAR bütünlük kontrolü başarısız.' }
  } finally { Pop-Location }
  Move-Item -LiteralPath $temporaryRar -Destination $rarPath
  $hash = (Get-FileHash -LiteralPath $rarPath -Algorithm SHA256).Hash
  Write-Host "Portable RAR: $rarPath"
  Write-Host "SHA256: $hash"
}
