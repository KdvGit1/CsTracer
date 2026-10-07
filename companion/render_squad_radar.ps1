param(
  [Parameter(Mandatory = $true)][string]$InputJson,
  [Parameter(Mandatory = $true)][string]$OutputPng
)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
# Yalnız yerel çizim: harita görseli diskten okunur, uzak kaynak kullanılmaz.
$model = Get-Content -LiteralPath $InputJson -Raw -Encoding UTF8 | ConvertFrom-Json
$width = 1100
$mapSize = 1000
$mapX = 50
$mapY = 132
$height = $mapY + $mapSize + 96
$bitmap = New-Object System.Drawing.Bitmap $width, $height
$graphics = [System.Drawing.Graphics]::FromImage($bitmap)
$graphics.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
$graphics.TextRenderingHint = [System.Drawing.Text.TextRenderingHint]::AntiAliasGridFit
$graphics.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic

function Color([string]$Hex, [int]$Alpha = 255) {
  $base = [System.Drawing.ColorTranslator]::FromHtml($Hex)
  return [System.Drawing.Color]::FromArgb($Alpha, $base.R, $base.G, $base.B)
}
function Font([int]$Size, [bool]$Bold = $false) {
  $style = if ($Bold) { [System.Drawing.FontStyle]::Bold } else { [System.Drawing.FontStyle]::Regular }
  return New-Object System.Drawing.Font 'Segoe UI', $Size, $style, ([System.Drawing.GraphicsUnit]::Pixel)
}
function Draw-Text([string]$Text, [single]$X, [single]$Y, [int]$Size, [string]$Hex = '#EEF3F0', [bool]$Bold = $false, [single]$MaxWidth = 1000) {
  $font = Font $Size $Bold
  $brush = New-Object System.Drawing.SolidBrush (Color $Hex)
  $format = New-Object System.Drawing.StringFormat
  $format.FormatFlags = [System.Drawing.StringFormatFlags]::NoWrap
  $format.Trimming = [System.Drawing.StringTrimming]::EllipsisCharacter
  try { $graphics.DrawString(($Text -replace '[\r\n\t]+', ' '), $font, $brush, (New-Object System.Drawing.RectangleF $X, $Y, $MaxWidth, ([single]($Size * 1.6))), $format) }
  finally { $font.Dispose(); $brush.Dispose(); $format.Dispose() }
}
function Label([string]$Text, [single]$X, [single]$Y) {
  $font = Font 15 $true
  try {
    $size = $graphics.MeasureString($Text, $font)
    $background = New-Object System.Drawing.SolidBrush (Color '#070A09' 215)
    $graphics.FillRectangle($background, $X, ($Y - $size.Height / 2), ($size.Width + 4), $size.Height)
    $background.Dispose()
  } finally { $font.Dispose() }
  Draw-Text $Text ($X + 2) ($Y - 12) 15 '#EEF3F0' $true 260
}
function Disc([single]$X, [single]$Y, [single]$Radius, [string]$Fill, [int]$Alpha, [string]$Stroke) {
  $brush = New-Object System.Drawing.SolidBrush (Color $Fill $Alpha)
  $pen = New-Object System.Drawing.Pen (Color $Stroke), 2.5
  try {
    $graphics.FillEllipse($brush, ($X - $Radius), ($Y - $Radius), ($Radius * 2), ($Radius * 2))
    $graphics.DrawEllipse($pen, ($X - $Radius), ($Y - $Radius), ($Radius * 2), ($Radius * 2))
  } finally { $brush.Dispose(); $pen.Dispose() }
}
function Center-Text([string]$Text, [single]$X, [single]$Y, [int]$Size, [string]$Hex) {
  $font = Font $Size $true
  $brush = New-Object System.Drawing.SolidBrush (Color $Hex)
  $format = New-Object System.Drawing.StringFormat
  $format.Alignment = [System.Drawing.StringAlignment]::Center
  $format.LineAlignment = [System.Drawing.StringAlignment]::Center
  try { $graphics.DrawString($Text, $font, $brush, (New-Object System.Drawing.RectangleF ($X - 40), ($Y - 20), 80, 40), $format) }
  finally { $font.Dispose(); $brush.Dispose(); $format.Dispose() }
}
function Px($Item) { return @(([single]($mapX + $Item.left * $mapSize)), ([single]($mapY + $Item.top * $mapSize))) }

try {
  $graphics.Clear((Color '#090C0C'))
  Draw-Text ([string]$model.kicker) 50 30 17 '#C8F54D' $true
  Draw-Text ([string]$model.title) 50 54 34 '#F4F5F0' $true
  Draw-Text ([string]$model.subtitle) 50 100 17 '#A6B3AD' $false

  $frameBrush = New-Object System.Drawing.SolidBrush (Color '#070A09')
  $graphics.FillRectangle($frameBrush, $mapX, $mapY, $mapSize, $mapSize)
  $frameBrush.Dispose()
  if ($model.mapImage -and (Test-Path -LiteralPath $model.mapImage)) {
    $radar = [System.Drawing.Image]::FromFile($model.mapImage)
    try {
      $attributes = New-Object System.Drawing.Imaging.ImageAttributes
      $matrix = New-Object System.Drawing.Imaging.ColorMatrix
      $matrix.Matrix33 = 0.8
      $attributes.SetColorMatrix($matrix)
      $graphics.DrawImage($radar, (New-Object System.Drawing.Rectangle $mapX, $mapY, $mapSize, $mapSize), 0, 0, $radar.Width, $radar.Height, [System.Drawing.GraphicsUnit]::Pixel, $attributes)
      $attributes.Dispose()
    } finally { $radar.Dispose() }
  }

  foreach ($hold in @($model.holds)) {
    $point = Px $hold
    $radius = 16 + [Math]::Min(34, [double]$hold.share * 0.5)
    Disc $point[0] $point[1] $radius '#4682FF' 80 '#6EAAFF'
    Center-Text ('%' + [string]$hold.share) $point[0] $point[1] 15 '#DCE8FF'
  }

  $route = @($model.route)
  if ($route.Count -ge 2) {
    $pen = New-Object System.Drawing.Pen (Color '#C8F54D' 210), 4
    $pen.DashStyle = [System.Drawing.Drawing2D.DashStyle]::Dash
    $pen.CustomEndCap = New-Object System.Drawing.Drawing2D.AdjustableArrowCap 5, 6
    try {
      for ($index = 1; $index -lt $route.Count; $index++) {
        $from = Px $route[$index - 1]
        $to = Px $route[$index]
        $graphics.DrawLine($pen, $from[0], $from[1], $to[0], $to[1])
      }
    } finally { $pen.Dispose() }
  }

  foreach ($marker in @($model.markers)) {
    $point = Px $marker
    $fill = switch ([string]$marker.kind) { 'threat' { '#FF5660' } 'plant' { '#FF9C4D' } 'post' { '#F0D77F' } default { '#C8F54D' } }
    $textColor = if ([string]$marker.kind -eq 'threat') { '#FFFFFF' } else { '#0A0D0C' }
    Disc $point[0] $point[1] 15 $fill 255 '#070A09'
    Center-Text ([string]$marker.badge) $point[0] $point[1] 14 $textColor
    Label ([string]$marker.label) ($point[0] + 19) $point[1]
  }

  $legendY = $mapY + $mapSize + 22
  Disc 62 ($legendY + 12) 10 '#4682FF' 120 '#6EAAFF'
  Draw-Text 'CT tutuşu (20. sn, round %)' 80 $legendY 17 '#A6B3AD'
  Disc 352 ($legendY + 12) 10 '#C8F54D' 255 '#070A09'
  Draw-Text 'Plan adımı' 370 $legendY 17 '#A6B3AD'
  Disc 512 ($legendY + 12) 10 '#FF5660' 255 '#070A09'
  Draw-Text 'Temizlenecek açı' 530 $legendY 17 '#A6B3AD'
  Disc 722 ($legendY + 12) 10 '#FF9C4D' 255 '#070A09'
  Draw-Text 'Kurulum' 740 $legendY 17 '#A6B3AD'
  Draw-Text ([string]$model.footer) 50 ($legendY + 38) 15 '#6F7A74' $false 1000

  $bitmap.Save($OutputPng, [System.Drawing.Imaging.ImageFormat]::Png)
} finally {
  $graphics.Dispose()
  $bitmap.Dispose()
}
