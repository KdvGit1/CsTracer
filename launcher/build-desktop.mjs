// TRACER masaüstü uygulamasını derler ve Velopack kurulum paketini üretir.
//
//   node launcher/build-desktop.mjs                 → derle + paketle (release/desktop/velopack)
//   node launcher/build-desktop.mjs --skip-build    → mevcut dist/standalone ile paketle
//   node launcher/build-desktop.mjs --no-pack       → yalnız Electron uygulama klasörünü hazırla
//   node launcher/build-desktop.mjs --download-previous → GitHub'daki önceki sürümü indirip fark paketi üret
//
// Çıktı: TracerCS2-win-Setup.exe (kurulum), *.nupkg (tam/fark güncellemesi), releases.win.json.
import { cpSync, existsSync, mkdirSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync } from "node:fs";
import { spawnSync } from "node:child_process";
import { dirname, join, relative, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const OUT = join(ROOT, "release", "desktop");
const STAGE = join(OUT, "stage");
const PACKAGED = join(OUT, "packaged");
const VELOPACK_OUT = join(OUT, "velopack");
export const PACK_ID = "TracerCS2";
export const GITHUB_REPO_URL = "https://github.com/KdvGit1/CsTracer";
// Yerel servisin çalışma zamanında yüklediği paketler (bağımlılıklarıyla birlikte kopyalanır).
export const RUNTIME_PACKAGES = ["@laihoe/demoparser2", "steam-session", "qrcode", "unbzip2-stream", "velopack"];
// Arayüz sunucusunun (vinext standalone) çalışma zamanında yüklediği paketler.
export const APP_RUNTIME_PACKAGES = ["react", "react-dom", "react-server-dom-webpack", "scheduler"];

const args = new Set(process.argv.slice(2));

function step(message) {
  console.log(`\n>>> ${message}`);
}

function runOrThrow(command, commandArgs, options = {}) {
  const result = spawnSync(command, commandArgs, { stdio: "inherit", shell: process.platform === "win32", cwd: ROOT, ...options });
  if (result.status !== 0) throw new Error(`${command} ${commandArgs.join(" ")} başarısız (kod ${result.status}).`);
}

function resolvePackageDir(name, fromDir) {
  let dir = fromDir;
  while (true) {
    const candidate = join(dir, "node_modules", ...name.split("/"));
    if (existsSync(join(candidate, "package.json"))) return candidate;
    const parent = dirname(dir);
    if (parent === dir || !parent.startsWith(ROOT)) return null;
    dir = parent;
  }
}

/** Kök paketlerin bağımlılık kapanışını node_modules içindeki gerçek konumlarıyla bulur. */
export function runtimePackageClosure(roots, rootDir = ROOT) {
  const found = new Map();
  const queue = roots.map((name) => ({ name, from: rootDir, optional: false }));
  while (queue.length) {
    const { name, from, optional } = queue.shift();
    const dir = resolvePackageDir(name, from);
    if (!dir) {
      if (optional) continue;
      throw new Error(`Gerekli paket bulunamadı: ${name}`);
    }
    if (found.has(dir)) continue;
    found.set(dir, name);
    const manifest = JSON.parse(readFileSync(join(dir, "package.json"), "utf8"));
    for (const dep of Object.keys(manifest.dependencies || {})) queue.push({ name: dep, from: dir, optional: false });
    for (const dep of Object.keys(manifest.optionalDependencies || {})) queue.push({ name: dep, from: dir, optional: true });
  }
  return [...found.keys()].sort();
}

function copyRuntimeModules(targetAppDir) {
  const dirs = runtimePackageClosure(RUNTIME_PACKAGES);
  for (const dir of dirs) {
    const target = join(targetAppDir, relative(ROOT, dir));
    cpSync(dir, target, { recursive: true, dereference: true, filter: (source) => !/[\\/](test|tests|__tests__|docs|example|examples|\.github)[\\/]?$/i.test(source) });
  }
  // Velopack tüm platformların yerel kütüphanesini taşır; yalnız Windows x64 kalır.
  const velopackNative = join(targetAppDir, "node_modules", "velopack", "lib", "native");
  if (existsSync(velopackNative)) {
    for (const file of readdirSync(velopackNative)) {
      if (!file.includes("win_x64")) rmSync(join(velopackNative, file), { force: true });
    }
  }
  return dirs.length;
}

function directorySize(dir) {
  let total = 0;
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    const path = join(dir, entry.name);
    total += entry.isDirectory() ? directorySize(path) : statSync(path).size;
  }
  return total;
}

function stageApp(version) {
  const appDir = join(STAGE, "app");
  rmSync(STAGE, { recursive: true, force: true });
  mkdirSync(appDir, { recursive: true });
  const standalone = join(ROOT, "dist", "standalone");
  if (!existsSync(join(standalone, "server.js"))) throw new Error("dist/standalone/server.js yok. Önce derleme gerekli (--skip-build kullanmadan çalıştır).");
  cpSync(standalone, join(appDir, "app-runtime"), { recursive: true, dereference: true });
  // Standalone çıktı React'i paketlemez; taşınabilir sürümdeki gibi yanına konur.
  // Aksi hâlde uygulama yalnız proje klasöründe (üst node_modules'tan) çalışır.
  for (const dir of runtimePackageClosure(APP_RUNTIME_PACKAGES)) {
    const target = join(appDir, "app-runtime", relative(ROOT, dir));
    if (!existsSync(target)) cpSync(dir, target, { recursive: true, dereference: true });
  }
  for (const file of ["main.cjs", "preload.cjs", "policy.cjs", "icon.ico", "icon.png"]) {
    cpSync(join(ROOT, "desktop", file), join(appDir, "desktop", file));
  }
  cpSync(join(ROOT, "companion"), join(appDir, "companion"), { recursive: true, filter: (source) => !source.includes(`${join("companion", "node_modules")}`) });
  cpSync(join(ROOT, "shared"), join(appDir, "shared"), { recursive: true });
  cpSync(join(ROOT, "launcher", "download-embedded-ai.ps1"), join(appDir, "launcher", "download-embedded-ai.ps1"));
  cpSync(join(ROOT, "version.json"), join(appDir, "version.json"));
  writeFileSync(join(appDir, "package.json"), JSON.stringify({
    name: "tracer-desktop",
    productName: "TRACER",
    version,
    description: "TRACER CS2 koçu",
    main: "desktop/main.cjs",
    type: "module",
    private: true,
  }, null, 2));
  const moduleCount = copyRuntimeModules(appDir);
  console.log(`Uygulama klasörü hazır: ${moduleCount} çalışma zamanı paketi, ${Math.round(directorySize(appDir) / 1e6)} MB.`);
  return appDir;
}

async function packageElectron(appDir, version) {
  const { packager } = await import("@electron/packager");
  const electronVersion = JSON.parse(readFileSync(join(ROOT, "node_modules", "electron", "package.json"), "utf8")).version;
  rmSync(PACKAGED, { recursive: true, force: true });
  const [outputDir] = await packager({
    dir: appDir,
    out: PACKAGED,
    name: "TRACER",
    executableName: "TRACER",
    platform: "win32",
    arch: "x64",
    electronVersion,
    icon: join(ROOT, "desktop", "icon.ico"),
    asar: false,
    prune: false,
    overwrite: true,
    appVersion: version,
    buildVersion: version,
    appCopyright: "TRACER",
    win32metadata: { CompanyName: "TRACER", FileDescription: "TRACER CS2 Koçu", ProductName: "TRACER", InternalName: "TRACER" },
  });
  console.log(`Electron uygulaması: ${outputDir} (${Math.round(directorySize(outputDir) / 1e6)} MB)`);
  return outputDir;
}

function findVpk() {
  const candidates = [
    process.env.VPK_PATH,
    join(process.env.LOCALAPPDATA || "", "TRACER-build", "vpk", "vpk.exe"),
  ].filter(Boolean);
  const found = candidates.find((path) => existsSync(path));
  if (found) return found;
  const toolPath = join(process.env.LOCALAPPDATA || ROOT, "TRACER-build", "vpk");
  step(`Velopack aracı (vpk) kuruluyor: ${toolPath}`);
  runOrThrow("dotnet", ["tool", "install", "vpk", "--version", "1.2.161", "--tool-path", toolPath]);
  return join(toolPath, "vpk.exe");
}

function releaseNotes(version) {
  const info = JSON.parse(readFileSync(join(ROOT, "version.json"), "utf8"));
  const lines = [`# ${info.title || `TRACER v${version}`}`, "", ...(info.changelog || []).map((item) => `- ${item}`)];
  const path = join(OUT, "release-notes.md");
  writeFileSync(path, `${lines.join("\n")}\n`, "utf8");
  return path;
}

async function main() {
  const version = JSON.parse(readFileSync(join(ROOT, "version.json"), "utf8")).version;
  if (!/^\d+\.\d+\.\d+$/.test(version)) throw new Error(`version.json sürümü geçersiz: ${version}`);
  mkdirSync(OUT, { recursive: true });
  if (!args.has("--skip-build")) {
    step("Arayüz derleniyor (npm run build)");
    runOrThrow("npm", ["run", "build"]);
  }
  step("Uygulama dosyaları hazırlanıyor");
  const appDir = stageApp(version);
  step("Electron ile Windows uygulaması paketleniyor");
  const packagedDir = await packageElectron(appDir, version);
  if (args.has("--no-pack")) return;

  const vpk = findVpk();
  // Yerel çıktı geçicidir; yayınlanmış önceki sürüm gerekirse GitHub'dan indirilir.
  rmSync(VELOPACK_OUT, { recursive: true, force: true });
  mkdirSync(VELOPACK_OUT, { recursive: true });
  if (args.has("--download-previous")) {
    step("Önceki sürüm indiriliyor (fark paketi için)");
    const token = process.env.GITHUB_TOKEN ? ["--token", process.env.GITHUB_TOKEN] : [];
    const result = spawnSync(vpk, ["download", "github", "--repoUrl", GITHUB_REPO_URL, "--outputDir", VELOPACK_OUT, ...token], { stdio: "inherit" });
    if (result.status !== 0) console.warn("Önceki Velopack sürümü bulunamadı; yalnız tam paket üretilecek.");
  }
  step(`Velopack paketi oluşturuluyor (v${version})`);
  runOrThrow(vpk, [
    "pack",
    "--packId", PACK_ID,
    "--packVersion", version,
    "--packDir", packagedDir,
    "--mainExe", "TRACER.exe",
    "--packTitle", "TRACER",
    "--packAuthors", "TRACER",
    "--icon", join(ROOT, "desktop", "icon.ico"),
    "--releaseNotes", releaseNotes(version),
    "--outputDir", VELOPACK_OUT,
  ], { shell: false });
  console.log(`\nHazır: ${VELOPACK_OUT}`);
  for (const file of readdirSync(VELOPACK_OUT)) console.log(`  ${file}  ${Math.round(statSync(join(VELOPACK_OUT, file)).size / 1e6)} MB`);
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  main().catch((error) => {
    console.error(`\n[HATA] ${error?.message || error}`);
    process.exit(1);
  });
}
