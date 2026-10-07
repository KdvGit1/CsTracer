param([switch]$SkipBuild, [switch]$Draft)
# TRACER masaüstü sürümünü derler, önceki sürüme göre fark paketi üretir ve
# Velopack dosyalarını GitHub Release olarak yayınlar. Kurulu uygulamalar bu
# sürümü otomatik bulur, arka planda indirir ve kapanışta uygular.
$ErrorActionPreference = "Stop"
$root = [System.IO.Path]::GetFullPath((Join-Path $PSScriptRoot ".."))
$repoUrl = "https://github.com/KdvGit1/CsTracer"
$version = (Get-Content -LiteralPath (Join-Path $root "version.json") -Raw -Encoding UTF8 | ConvertFrom-Json).version
$outputDir = Join-Path $root "release\desktop\velopack"

$token = $env:GITHUB_TOKEN
if (-not $token) {
  try { $token = (& gh auth token 2>$null) } catch { }
}
if (-not $token) { throw "GitHub'a yüklemek için GITHUB_TOKEN ortam değişkeni ya da 'gh auth login' gerekli." }
$env:GITHUB_TOKEN = $token

$buildArgs = @((Join-Path $root "launcher\build-desktop.mjs"), "--download-previous")
if ($SkipBuild) { $buildArgs += "--skip-build" }
& node.exe @buildArgs
if ($LASTEXITCODE -ne 0) { throw "Masaüstü derlemesi başarısız." }

$vpk = if ($env:VPK_PATH) { $env:VPK_PATH } else { Join-Path $env:LOCALAPPDATA "TRACER-build\vpk\vpk.exe" }
if (-not (Test-Path -LiteralPath $vpk)) { throw "vpk bulunamadı: $vpk" }

$uploadArgs = @("upload", "github", "--repoUrl", $repoUrl, "--outputDir", $outputDir, "--token", $token, "--releaseName", "TRACER v$version", "--tag", "v$version")
if (-not $Draft) { $uploadArgs += "--publish" }
& $vpk @uploadArgs
if ($LASTEXITCODE -ne 0) { throw "GitHub yüklemesi başarısız." }
Write-Host "TRACER v$version yayınlandı. Kurulum: $repoUrl/releases/latest/download/$("TracerCS2-win-Setup.exe")" -ForegroundColor Green
