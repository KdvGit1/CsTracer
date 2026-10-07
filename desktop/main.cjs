// TRACER masaüstü uygulaması: Velopack ile kurulur ve güncellenir, yerel servisleri
// (demo analiz servisi + arayüz sunucusu) Electron'un kendi Node çalışma ortamıyla
// başlatır ve arayüzü gerçek bir Windows penceresinde açar.
"use strict";

// Velopack kurulum/kaldırma/güncelleme kancaları her şeyden önce çalışmalı.
let velopack = null;
try {
  velopack = require("velopack");
  velopack.VelopackApp.build().run();
} catch (error) {
  velopack = null;
  console.warn("[DESKTOP] Velopack yüklenemedi; güncellemeler kapalı:", error?.message || error);
}

const { app, BrowserWindow, Menu, dialog, ipcMain, nativeTheme, screen: electronScreen, shell } = require("electron");
const { execFile, spawn } = require("node:child_process");
const fs = require("node:fs");
const net = require("node:net");
const os = require("node:os");
const path = require("node:path");
const policy = require("./policy.cjs");

const APP_ROOT = path.resolve(__dirname, "..");
const DATA_ROOT = path.join(process.env.LOCALAPPDATA || app.getPath("appData"), "TRACER");
const DATA_DIR = path.join(DATA_ROOT, "data");
const AI_DIR = path.join(DATA_ROOT, "ai");
const LOG_DIR = path.join(DATA_ROOT, "logs");
const DESKTOP_DIR = path.join(DATA_ROOT, "desktop");
const WINDOW_STATE_FILE = path.join(DESKTOP_DIR, "window-state.json");
const ICON_PATH = path.join(__dirname, "icon.ico");
const BACKGROUND = "#090c0c";
const UPDATE_CHECK_INTERVAL_MS = 4 * 60 * 60 * 1000;

for (const dir of [DATA_DIR, LOG_DIR, DESKTOP_DIR]) fs.mkdirSync(dir, { recursive: true });
app.setPath("userData", DESKTOP_DIR);
nativeTheme.themeSource = "dark";

if (!app.requestSingleInstanceLock()) {
  app.quit();
  process.exit(0);
}

const services = new Map();
let mainWindow = null;
let quitting = false;
let updateManager = null;
let pendingUpdate = null;
let updateDownloaded = false;
let updateDownloadPromise = null;

function log(message) {
  const line = `[${new Date().toISOString()}] ${message}\n`;
  try { fs.appendFileSync(path.join(LOG_DIR, "desktop.log"), line); } catch { /* log yazılamazsa uygulama devam eder */ }
}

function portOpen(port, timeoutMs = 300) {
  return new Promise((resolve) => {
    const socket = net.connect({ host: "127.0.0.1", port });
    const done = (value) => { socket.destroy(); resolve(value); };
    socket.setTimeout(timeoutMs, () => done(false));
    socket.once("connect", () => done(true));
    socket.once("error", () => done(false));
  });
}

async function waitForPort(port, timeoutMs, child) {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    if (await portOpen(port)) return true;
    if (child && child.exitCode !== null) return false;
    await new Promise((resolve) => setTimeout(resolve, 250));
  }
  return false;
}

function run(command, args) {
  return new Promise((resolve) => {
    execFile(command, args, { windowsHide: true, timeout: 10_000 }, (error, stdout) => resolve(error ? "" : String(stdout)));
  });
}

// Eski taşınabilir TRACER açık kalmışsa portları yalnız Node/TRACER süreçlerinden geri alır.
async function releasePort(port) {
  if (!(await portOpen(port))) return;
  if (port === policy.COMPANION_PORT) {
    try {
      await fetch(`http://127.0.0.1:${port}/shutdown`, { method: "POST", headers: { Origin: policy.APP_ORIGIN }, signal: AbortSignal.timeout(2_000) });
    } catch { /* yanıt vermeyen eski servis aşağıda kapatılır */ }
    if (await waitForPortClosed(port, 3_000)) return;
  }
  const netstat = await run("netstat.exe", ["-ano", "-p", "TCP"]);
  const pids = new Set();
  for (const line of netstat.split(/\r?\n/)) {
    const match = line.match(new RegExp(`127\\.0\\.0\\.1:${port}\\s+\\S+\\s+LISTENING\\s+(\\d+)`)) || line.match(new RegExp(`0\\.0\\.0\\.0:${port}\\s+\\S+\\s+LISTENING\\s+(\\d+)`));
    if (match) pids.add(Number(match[1]));
  }
  for (const pid of pids) {
    if (!pid || pid === process.pid) continue;
    const info = await run("tasklist.exe", ["/FI", `PID eq ${pid}`, "/FO", "CSV", "/NH"]);
    if (/"(node|tracer|electron)\.exe"/i.test(info)) await run("taskkill.exe", ["/PID", String(pid), "/T", "/F"]);
  }
  await waitForPortClosed(port, 3_000);
}

async function waitForPortClosed(port, timeoutMs) {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    if (!(await portOpen(port))) return true;
    await new Promise((resolve) => setTimeout(resolve, 200));
  }
  return false;
}

function startService(name, script, extraEnv = {}) {
  const logFile = fs.openSync(path.join(LOG_DIR, `${name}.log`), "a");
  const child = spawn(process.execPath, [script], {
    cwd: path.dirname(script),
    env: {
      ...process.env,
      ELECTRON_RUN_AS_NODE: "1",
      TRACER_DATA_DIR: DATA_DIR,
      TRACER_AI_DIR: AI_DIR,
      TRACER_DESKTOP: "1",
      ...extraEnv,
    },
    stdio: ["ignore", logFile, logFile],
    windowsHide: true,
  });
  fs.closeSync(logFile);
  // CS2 ile aynı anda çalışırken oyunun önüne geçmesin.
  try { os.setPriority(child.pid, os.constants.priority.PRIORITY_BELOW_NORMAL); } catch { /* izin yoksa normal öncelik */ }
  const entry = { name, script, extraEnv, child, restarts: services.get(name)?.restarts || 0 };
  services.set(name, entry);
  child.once("exit", (code) => {
    log(`${name} servisi kapandı (kod ${code}).`);
    if (quitting || services.get(name)?.child !== child) return;
    if (entry.restarts >= 3) {
      log(`${name} servisi 3 kez yeniden başlatıldı; vazgeçildi.`);
      return;
    }
    entry.restarts += 1;
    setTimeout(() => { if (!quitting) startService(name, script, extraEnv); }, 2_000 * entry.restarts);
  });
  log(`${name} servisi başlatıldı (pid ${child.pid}).`);
  return child;
}

function killTree(child) {
  if (!child || child.exitCode !== null) return Promise.resolve();
  return run("taskkill.exe", ["/PID", String(child.pid), "/T", "/F"]);
}

async function stopServices() {
  quitting = true;
  try {
    await fetch(`http://127.0.0.1:${policy.COMPANION_PORT}/shutdown`, { method: "POST", headers: { Origin: policy.APP_ORIGIN }, signal: AbortSignal.timeout(1_500) });
  } catch { /* zaten kapanmış olabilir */ }
  await new Promise((resolve) => setTimeout(resolve, 600));
  await Promise.all([...services.values()].map((entry) => killTree(entry.child)));
}

function readWindowState() {
  try {
    return JSON.parse(fs.readFileSync(WINDOW_STATE_FILE, "utf8"));
  } catch {
    return null;
  }
}

function saveWindowState(window) {
  if (!window || window.isDestroyed()) return;
  const bounds = window.getNormalBounds();
  try {
    fs.writeFileSync(WINDOW_STATE_FILE, JSON.stringify({ ...bounds, maximized: window.isMaximized() }));
  } catch { /* konum kaydedilemezse bir sonraki açılış varsayılanı kullanır */ }
}

const webPreferences = {
  preload: path.join(__dirname, "preload.cjs"),
  contextIsolation: true,
  sandbox: true,
  nodeIntegration: false,
  spellcheck: false,
};

function wireWindow(window) {
  window.webContents.setWindowOpenHandler(({ url }) => {
    const decision = policy.windowOpenDecision(url);
    if (decision.action === "external") void shell.openExternal(url);
    if (decision.action !== "allow") return { action: "deny" };
    return {
      action: "allow",
      overrideBrowserWindowOptions: {
        width: decision.secondScreen ? 620 : 1200,
        height: decision.secondScreen ? 980 : 860,
        backgroundColor: BACKGROUND,
        icon: ICON_PATH,
        autoHideMenuBar: true,
        title: decision.secondScreen ? "TRACER · Yan ekran" : "TRACER",
        webPreferences,
      },
    };
  });
  window.webContents.on("did-create-window", (child) => wireWindow(child));
  window.webContents.on("will-navigate", (event, url) => {
    if (policy.isAppUrl(url)) return;
    event.preventDefault();
    if (policy.isExternalWebUrl(url)) void shell.openExternal(url);
  });
}

function splashHtml(message) {
  return `data:text/html;charset=utf-8,${encodeURIComponent(`<!doctype html><html><head><meta charset="utf-8"><style>
    html,body{height:100%;margin:0;background:${BACKGROUND};color:#f4f5f0;font-family:"Segoe UI",system-ui,sans-serif;display:grid;place-items:center}
    .box{display:grid;justify-items:center;gap:14px}.logo{width:64px;height:64px;border-radius:14px;background:#c8f54d;color:#0a0d0c;display:grid;place-items:center;font:900 26px "Segoe UI"}
    p{margin:0;color:#a6b3ad;font-size:14px}.bar{width:180px;height:3px;border-radius:2px;background:#1b2220;overflow:hidden}
    .bar i{display:block;width:40%;height:100%;background:#c8f54d;animation:s 1.1s ease-in-out infinite}@keyframes s{0%{transform:translateX(-100%)}100%{transform:translateX(250%)}}
  </style></head><body><div class="box"><div class="logo">TR</div><p>${message}</p><div class="bar"><i></i></div></div></body></html>`)}`;
}

function createMainWindow() {
  const state = policy.sanitizeWindowState(readWindowState(), electronScreen.getAllDisplays().map((display) => display.workArea));
  mainWindow = new BrowserWindow({
    ...state,
    minWidth: 1100,
    minHeight: 700,
    show: false,
    backgroundColor: BACKGROUND,
    icon: ICON_PATH,
    title: "TRACER",
    autoHideMenuBar: true,
    webPreferences,
  });
  if (state.maximized) mainWindow.maximize();
  wireWindow(mainWindow);
  mainWindow.once("ready-to-show", () => mainWindow.show());
  mainWindow.on("close", () => saveWindowState(mainWindow));
  mainWindow.on("closed", () => { mainWindow = null; });
  void mainWindow.loadURL(splashHtml("TRACER başlatılıyor…"));
  return mainWindow;
}

async function startApplication() {
  createMainWindow();
  await Promise.all([releasePort(policy.COMPANION_PORT), releasePort(policy.APP_PORT)]);
  const companion = startService("companion", path.join(APP_ROOT, "companion", "server.mjs"));
  const appServer = startService("app", path.join(APP_ROOT, "app-runtime", "server.js"), { PORT: String(policy.APP_PORT), HOST: "127.0.0.1" });
  const appReady = await waitForPort(policy.APP_PORT, 90_000, appServer);
  await waitForPort(policy.COMPANION_PORT, 5_000, companion);
  if (!mainWindow) return;
  if (!appReady) {
    dialog.showErrorBox("TRACER başlatılamadı", `Arayüz servisi açılamadı. Ayrıntılar: ${LOG_DIR}`);
    app.quit();
    return;
  }
  await mainWindow.loadURL(policy.APP_ORIGIN);
  // Paket doğrulaması: yalnız bu değişken verildiğinde pencere görüntüsü alınıp çıkılır.
  if (process.env.TRACER_SELFTEST_SCREENSHOT) {
    setTimeout(async () => {
      try {
        const image = await mainWindow.webContents.capturePage();
        fs.writeFileSync(process.env.TRACER_SELFTEST_SCREENSHOT, image.toPNG());
        log(`Kendi testi: ekran görüntüsü kaydedildi, sürüm ${currentVersion()}, köprü ${await mainWindow.webContents.executeJavaScript("Boolean(window.tracerDesktop?.isDesktop)")}.`);
        log(`Kendi testi: güncelleme kontrolü ${JSON.stringify(await checkForUpdate())}`);
      } finally {
        app.quit();
      }
    }, 6_000);
    return;
  }
  setTimeout(() => { void backgroundUpdateCheck(); }, 20_000);
  setInterval(() => { void backgroundUpdateCheck(); }, UPDATE_CHECK_INTERVAL_MS).unref();
}

function getUpdateManager() {
  if (!velopack) return null;
  if (updateManager) return updateManager;
  try {
    updateManager = new velopack.UpdateManager(new velopack.GithubSource(policy.GITHUB_REPO_URL, undefined, false));
    return updateManager;
  } catch (error) {
    // Kurulmamış (geliştirme) çalıştırmada Velopack güncelleme yöneticisi yoktur.
    log(`Güncelleme yöneticisi yok: ${error?.message || error}`);
    return null;
  }
}

function currentVersion() {
  try {
    return getUpdateManager()?.getCurrentVersion() || app.getVersion();
  } catch {
    return app.getVersion();
  }
}

async function checkForUpdate() {
  const manager = getUpdateManager();
  if (!manager) return policy.updateInfoForRenderer({ currentVersion: app.getVersion(), configured: false });
  try {
    const update = await manager.checkForUpdatesAsync();
    if (update && pendingUpdate?.TargetFullRelease?.Version !== update.TargetFullRelease?.Version) {
      pendingUpdate = update;
      updateDownloaded = false;
      updateDownloadPromise = null;
    }
    if (!update) pendingUpdate = null;
    return policy.updateInfoForRenderer({ currentVersion: currentVersion(), update: pendingUpdate, downloaded: updateDownloaded });
  } catch (error) {
    return policy.updateInfoForRenderer({ currentVersion: currentVersion(), error: `Güncelleme sunucusuna ulaşılamadı: ${error?.message || error}` });
  }
}

function downloadPendingUpdate() {
  const manager = getUpdateManager();
  if (!manager || !pendingUpdate) return Promise.resolve(false);
  if (updateDownloaded) return Promise.resolve(true);
  if (!updateDownloadPromise) {
    updateDownloadPromise = manager.downloadUpdateAsync(pendingUpdate, (percent) => {
      for (const window of BrowserWindow.getAllWindows()) window.webContents.send("tracer:update-progress", percent);
    }).then(() => {
      updateDownloaded = true;
      return true;
    }).catch((error) => {
      updateDownloadPromise = null;
      throw error;
    });
  }
  return updateDownloadPromise;
}

// Arka planda kontrol edip sessizce indirir; uygulama kapanınca Velopack uygular.
async function backgroundUpdateCheck() {
  const info = await checkForUpdate();
  if (!info.hasUpdate) return;
  try {
    await downloadPendingUpdate();
    log(`Güncelleme indirildi: v${info.latestVersion}`);
  } catch (error) {
    log(`Arka plan güncelleme indirmesi başarısız: ${error?.message || error}`);
  }
}

ipcMain.handle("tracer:info", () => ({ version: currentVersion(), dataDir: DATA_ROOT, installed: Boolean(getUpdateManager()) }));
ipcMain.handle("tracer:update-check", () => checkForUpdate());
ipcMain.handle("tracer:update-apply", async () => {
  if (!pendingUpdate) {
    const info = await checkForUpdate();
    if (!info.hasUpdate) return { ok: false, error: "Yüklenecek güncelleme yok." };
  }
  try {
    await downloadPendingUpdate();
  } catch (error) {
    return { ok: false, error: `Güncelleme indirilemedi: ${error?.message || error}` };
  }
  await stopServices();
  getUpdateManager().waitExitThenApplyUpdate(pendingUpdate, false, true);
  setTimeout(() => app.exit(0), 300);
  return { ok: true };
});
ipcMain.handle("tracer:quit", async () => {
  await stopServices();
  app.exit(0);
});

app.on("second-instance", () => {
  if (!mainWindow) return;
  if (mainWindow.isMinimized()) mainWindow.restore();
  mainWindow.focus();
});

app.on("window-all-closed", () => {
  app.quit();
});

app.on("before-quit", (event) => {
  if (quitting) return;
  event.preventDefault();
  void stopServices().finally(() => app.exit(0));
});

app.whenReady().then(() => {
  Menu.setApplicationMenu(null);
  try { os.setPriority(process.pid, os.constants.priority.PRIORITY_BELOW_NORMAL); } catch { /* izin yoksa normal öncelik */ }
  void startApplication().catch((error) => {
    log(`Başlatma hatası: ${error?.stack || error}`);
    dialog.showErrorBox("TRACER başlatılamadı", String(error?.message || error));
    app.exit(1);
  });
});
