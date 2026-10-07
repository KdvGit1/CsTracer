param(
  [Parameter(Mandatory = $true)][string]$InputJson,
  [Parameter(Mandatory = $true)][string]$OutputPng
)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
# T stratejisi görseli: oyuncu başına renkli rota, utility simgeleri, CT açıları
# ve altta oyuncu görev listesi. Yalnız yerel çizim yapılır.
$model = Get-Content -LiteralPath $InputJson -Raw -Encoding UTF8 | ConvertFrom-Json
$players = @($model.players)
$width = 1100
$mapSize = 1000
$mapX = 50
$mapY = 150
$rowHeight = 62
$listY = $mapY + $mapSize + 26
$height = $listY + 40 + ($players.Count * $rowHeight) + 70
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
function Draw-Text([string]$Text, [single]$X, [single]$Y, [int]$Size, [string]$Hex = '#EEF3F0', [bool]$Bold = $false, [single]$MaxWidth = 1000, [single]$MaxHeight = 0) {
  $font = Font $Size $Bold
  $brush = New-Object System.Drawing.SolidBrush (Color $Hex)
  $format = New-Object System.Drawing.StringFormat
  if ($MaxHeight -le 0) { $format.FormatFlags = [System.Drawing.StringFormatFlags]::NoWrap; $MaxHeight = [single]($Size * 1.6) }
  $format.Trimming = [System.Drawing.StringTrimming]::EllipsisCharacter
  try { $graphics.DrawString(($Text -replace '[\r\n\t]+', ' '), $font, $brush, (New-Object System.Drawing.RectangleF $X, $Y, $MaxWidth, $MaxHeight), $format) }
  finally { $font.Dispose(); $brush.Dispose(); $format.Dispose() }
}
function Disc([single]$X, [single]$Y, [single]$Radius, [string]$Fill, [int]$Alpha, [string]$Stroke, [single]$StrokeWidth = 2.5) {
  $brush = New-Object System.Drawing.SolidBrush (Color $Fill $Alpha)
  $pen = New-Object System.Drawing.Pen (Color $Stroke), $StrokeWidth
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
function Label([string]$Text, [single]$X, [single]$Y, [string]$Hex = '#EEF3F0', [single]$IconRadius = 0) {
  $font = Font 14 $true
  try {
    $size = $graphics.MeasureString($Text, $font)
    # Sağ kenara yakın etiketler simgenin soluna yazılır; harita dışına taşmaz.
    if ($X + $size.Width + 8 -gt $mapX + $mapSize) { $X = $X - $size.Width - 10 - 2 * $IconRadius }
    # Önceki etiketlerle çakışıyorsa aşağı kaydır.
    $rect = New-Object System.Drawing.RectangleF $X, ($Y - $size.Height / 2), ($size.Width + 4), $size.Height
    $guard = 0
    while ($guard -lt 8 -and ($script:placedLabels | Where-Object { $_.IntersectsWith($rect) })) { $Y += 22; $rect.Y += 22; $guard++ }
    $script:placedLabels += $rect
    $background = New-Object System.Drawing.SolidBrush (Color '#070A09' 220)
    $graphics.FillRectangle($background, $X, ($Y - $size.Height / 2), ($size.Width + 4), $size.Height)
    $background.Dispose()
  } finally { $font.Dispose() }
  Draw-Text $Text ($X + 2) ($Y - 11) 14 $Hex $true 320
}
function Px($Item) { return @(([single]($mapX + $Item.left * $mapSize)), ([single]($mapY + $Item.top * $mapSize))) }

try {
  $graphics.Clear((Color '#090C0C'))
  Draw-Text ([string]$model.kicker) 50 26 17 '#C8F54D' $true
  Draw-Text ([string]$model.title) 50 50 34 '#F4F5F0' $true
  Draw-Text ([string]$model.subtitle) 50 96 17 '#A6B3AD' $false 1000 44

  $frame = New-Object System.Drawing.SolidBrush (Color '#070A09')
  $graphics.FillRectangle($frame, $mapX, $mapY, $mapSize, $mapSize)
  $frame.Dispose()
  if ($model.mapImage -and (Test-Path -LiteralPath $model.mapImage)) {
    $radar = [System.Drawing.Image]::FromFile($model.mapImage)
    try {
      $attributes = New-Object System.Drawing.Imaging.ImageAttributes
      $matrix = New-Object System.Drawing.Imaging.ColorMatrix
      $matrix.Matrix33 = 0.7
      $attributes.SetColorMatrix($matrix)
      $graphics.DrawImage($radar, (New-Object System.Drawing.Rectangle $mapX, $mapY, $mapSize, $mapSize), 0, 0, $radar.Width, $radar.Height, [System.Drawing.GraphicsUnit]::Pixel, $attributes)
      $attributes.Dispose()
    } finally { $radar.Dispose() }
  }

  # CT açıları: mavi daire ve yüzde.
  foreach ($angle in @($model.angles)) {
    $p = Px $angle
    $radius = 18 + [Math]::Min(26, [double]$angle.share * 0.45)
    Disc $p[0] $p[1] $radius '#4682FF' 70 '#6EAAFF' 2
    Center-Text ('CT %' + [string]$angle.share) $p[0] $p[1] 12 '#DCE8FF'
  }

  # Oyuncu rotaları: her oyuncu kendi renginde, uçta numaralı rozet.
  $index = 0
  foreach ($player in $players) {
    $points = @($player.path)
    $offset = ($index - ($players.Count - 1) / 2) * 5
    if ($points.Count -ge 2) {
      $pen = New-Object System.Drawing.Pen (Color ([string]$player.color) 235), 4.5
      $pen.CustomEndCap = New-Object System.Drawing.Drawing2D.AdjustableArrowCap 4, 5
      $pen.LineJoin = [System.Drawing.Drawing2D.LineJoin]::Round
      try {
        $pts = New-Object 'System.Collections.Generic.List[System.Drawing.PointF]'
        foreach ($point in $points) { $xy = Px $point; $pts.Add((New-Object System.Drawing.PointF ($xy[0] + $offset), ($xy[1] + $offset))) }
        $graphics.DrawLines($pen, $pts.ToArray())
      } finally { $pen.Dispose() }
    }
    $last = Px $points[$points.Count - 1]
    Disc ($last[0] + $offset) ($last[1] + $offset) 14 ([string]$player.color) 255 '#070A09'
    Center-Text ([string]($index + 1)) ($last[0] + $offset) ($last[1] + $offset) 13 '#0A0D0C'
    $index++
  }

  # Utility: smoke gri, molotov turuncu, flash sarı; yanında saniye ve atan kişi.
  $script:placedLabels = @()
  foreach ($item in @($model.utility)) {
    $p = Px $item
    switch ([string]$item.kind) {
      'smoke' { Disc $p[0] $p[1] 26 '#C9D1D3' 150 '#F2F5F5' 2; Center-Text 'S' $p[0] $p[1] 15 '#1B2224' }
      'molotov' { Disc $p[0] $p[1] 20 '#FF6A2A' 170 '#FFB36D' 2; Center-Text 'M' $p[0] $p[1] 14 '#FFFFFF' }
      'flash' { Disc $p[0] $p[1] 16 '#FFE45C' 220 '#FFFFFF' 2; Center-Text 'F' $p[0] $p[1] 13 '#2A2400' }
      default { Disc $p[0] $p[1] 16 '#9AA6A0' 200 '#FFFFFF' 2 }
    }
  }
  # Etiketler simgelerin üstüne ikinci geçişte yazılır.
  foreach ($item in @($model.utility)) {
    $p = Px $item
    Label ("{0} sn · {1}" -f $item.time, $item.thrower) ($p[0] + 28) $p[1] ([string]$item.throwerColor) 28
  }

  if ($model.plant) {
    $p = Px $model.plant
    Disc $p[0] $p[1] 15 '#FF9C4D' 255 '#070A09'
    Center-Text 'C4' $p[0] $p[1] 12 '#160A02'
  }

  # Oyuncu listesi.
  Draw-Text 'OYUNCULAR VE GÖREVLER' 50 ($listY) 15 '#C8F54D' $true
  $y = $listY + 34
  $index = 0
  foreach ($player in $players) {
    Disc 66 ($y + 14) 13 ([string]$player.color) 255 '#070A09'
    Center-Text ([string]($index + 1)) 66 ($y + 14) 13 '#0A0D0C'
    Draw-Text ("{0} · {1}" -f $player.name, $player.role) 92 ($y) 18 ([string]$player.color) $true 960
    Draw-Text ([string]$player.task) 92 ($y + 25) 15 '#C4CEC9' $false 960 36
    $y += $rowHeight
    $index++
  }
  Draw-Text ([string]$model.footer) 50 ($y + 12) 14 '#6F7A74' $false 1000 40

  $bitmap.Save($OutputPng, [System.Drawing.Imaging.ImageFormat]::Png)
} finally {
  $graphics.Dispose()
  $bitmap.Dispose()
}
