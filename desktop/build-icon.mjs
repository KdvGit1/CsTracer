// TRACER uygulama simgesini (kenar sidebar'daki "TR" logosu) çok boyutlu ICO olarak üretir.
// Kullanım: node desktop/build-icon.mjs
import { execFileSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const sizes = [16, 24, 32, 48, 64, 128, 256];
const work = mkdtempSync(join(tmpdir(), "tracer-icon-"));

const script = `
Add-Type -AssemblyName System.Drawing
foreach ($size in @(${sizes.join(",")})) {
  $bitmap = New-Object System.Drawing.Bitmap $size, $size
  $g = [System.Drawing.Graphics]::FromImage($bitmap)
  $g.SmoothingMode = 'AntiAlias'; $g.TextRenderingHint = 'AntiAliasGridFit'
  $g.Clear([System.Drawing.Color]::Transparent)
  $r = [Math]::Max(3, [int]($size * 0.22)); $d = $r * 2; $m = [Math]::Max(0, [int]($size * 0.04)); $w = $size - 2 * $m
  $path = New-Object System.Drawing.Drawing2D.GraphicsPath
  $path.AddArc($m, $m, $d, $d, 180, 90); $path.AddArc($m + $w - $d, $m, $d, $d, 270, 90)
  $path.AddArc($m + $w - $d, $m + $w - $d, $d, $d, 0, 90); $path.AddArc($m, $m + $w - $d, $d, $d, 90, 90); $path.CloseFigure()
  $g.FillPath((New-Object System.Drawing.SolidBrush ([System.Drawing.ColorTranslator]::FromHtml('#C8F54D'))), $path)
  $font = New-Object System.Drawing.Font 'Segoe UI Black', ([single]($size * 0.42)), ([System.Drawing.FontStyle]::Bold), ([System.Drawing.GraphicsUnit]::Pixel)
  $format = New-Object System.Drawing.StringFormat; $format.Alignment = 'Center'; $format.LineAlignment = 'Center'
  $g.DrawString('TR', $font, (New-Object System.Drawing.SolidBrush ([System.Drawing.ColorTranslator]::FromHtml('#0A0D0C'))), (New-Object System.Drawing.RectangleF 0, ([single]($size * 0.03)), $size, $size), $format)
  $bitmap.Save((Join-Path '${work.replace(/'/g, "''")}' "$size.png"), [System.Drawing.Imaging.ImageFormat]::Png)
  $g.Dispose(); $bitmap.Dispose()
}`;

try {
  execFileSync("powershell.exe", ["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", script], { stdio: "inherit" });
  const images = sizes.map((size) => readFileSync(join(work, `${size}.png`)));
  // ICO: 6 baytlık başlık + her görüntü için 16 baytlık dizin + PNG verileri.
  const header = Buffer.alloc(6);
  header.writeUInt16LE(0, 0);
  header.writeUInt16LE(1, 2);
  header.writeUInt16LE(images.length, 4);
  const entries = [];
  let offset = 6 + 16 * images.length;
  images.forEach((image, index) => {
    const size = sizes[index];
    const entry = Buffer.alloc(16);
    entry.writeUInt8(size >= 256 ? 0 : size, 0);
    entry.writeUInt8(size >= 256 ? 0 : size, 1);
    entry.writeUInt16LE(1, 4);
    entry.writeUInt16LE(32, 6);
    entry.writeUInt32LE(image.length, 8);
    entry.writeUInt32LE(offset, 12);
    offset += image.length;
    entries.push(entry);
  });
  writeFileSync(join(here, "icon.ico"), Buffer.concat([header, ...entries, ...images]));
  writeFileSync(join(here, "icon.png"), images.at(-1));
  console.log("desktop/icon.ico ve desktop/icon.png oluşturuldu.");
} finally {
  rmSync(work, { recursive: true, force: true });
}
