import assert from "node:assert/strict";
import { existsSync } from "node:fs";
import { createRequire } from "node:module";
import { join } from "node:path";
import test from "node:test";
import { RUNTIME_PACKAGES, runtimePackageClosure } from "../launcher/build-desktop.mjs";

const require = createRequire(import.meta.url);
const policy = require("../desktop/policy.cjs");

test("uygulama içi bağlantılar pencerede, web adresleri varsayılan tarayıcıda açılır", () => {
  assert.deepEqual(policy.windowOpenDecision("http://127.0.0.1:43118/yan-ekran?squad=abc"), { action: "allow", secondScreen: true });
  assert.deepEqual(policy.windowOpenDecision("http://127.0.0.1:43118/"), { action: "allow", secondScreen: false });
  assert.deepEqual(policy.windowOpenDecision("https://steamcommunity.com/my/gcpd/730"), { action: "external" });
  assert.deepEqual(policy.windowOpenDecision("file:///C:/Windows/system.ini"), { action: "deny" });
  assert.deepEqual(policy.windowOpenDecision("javascript:alert(1)"), { action: "deny" });
  assert.equal(policy.isAppUrl("http://127.0.0.1:43119/shutdown"), false, "yerel servis portu uygulama sayfası sayılmaz");
});

test("Velopack güncelleme bilgisi arayüz biçimine çevrilir", () => {
  const info = policy.updateInfoForRenderer({
    currentVersion: "0.52.0",
    update: {
      TargetFullRelease: { Version: "0.53.0", Size: 140 * 1024 * 1024, NotesMarkdown: "# TRACER v0.53.0\n\n- Steam QR girişi\n- Masaüstü uygulaması\n" },
      DeltasToTarget: [{ Size: 12 * 1024 * 1024 }],
    },
    downloaded: true,
  });
  assert.equal(info.desktop, true);
  assert.equal(info.hasUpdate, true);
  assert.equal(info.latestVersion, "0.53.0");
  assert.deepEqual(info.changelog, ["Steam QR girişi", "Masaüstü uygulaması"]);
  assert.equal(info.sizeMb, "~12 MB", "fark paketi varsa indirme boyutu onu gösterir");
  assert.equal(info.downloaded, true);
  const none = policy.updateInfoForRenderer({ currentVersion: "0.53.0" });
  assert.equal(none.hasUpdate, false);
  assert.equal(none.latestVersion, "0.53.0");
  const dev = policy.updateInfoForRenderer({ currentVersion: "0.53.0", configured: false });
  assert.match(dev.message, /kurulu/);
});

test("kayıtlı pencere konumu ekran dışındaysa düzeltilir", () => {
  const displays = [{ x: 0, y: 0, width: 1920, height: 1040 }];
  assert.deepEqual(policy.sanitizeWindowState(null, displays), { width: 1440, height: 900, maximized: false });
  assert.deepEqual(policy.sanitizeWindowState({ x: 100, y: 50, width: 1500, height: 950, maximized: true }, displays), { x: 100, y: 50, width: 1500, height: 950, maximized: true });
  const offscreen = policy.sanitizeWindowState({ x: 4000, y: 50, width: 800, height: 400 }, displays);
  assert.equal(offscreen.x, undefined, "çıkarılmış ikinci monitördeki konum kullanılmaz");
  assert.equal(offscreen.width, 1100, "en küçük pencere boyutu korunur");
});

test("çalışma zamanı paket kapanışı tüm bağımlılıkları içerir", () => {
  const dirs = runtimePackageClosure(RUNTIME_PACKAGES);
  const names = dirs.map((dir) => dir.replace(/\\/g, "/"));
  for (const name of ["@laihoe/demoparser2", "steam-session", "qrcode", "unbzip2-stream", "velopack"]) {
    assert.ok(names.some((dir) => dir.endsWith(`node_modules/${name}`)), name);
  }
  // Her bağımlılığın package.json'ı gerçekten mevcut olmalı.
  assert.ok(dirs.every((dir) => existsSync(join(dir, "package.json"))));
  assert.ok(!names.some((dir) => /node_modules\/(electron|react|next|vite)$/.test(dir)), "arayüz/derleme paketleri yerel servise girmez");
});
