import assert from "node:assert/strict";
import { EventEmitter } from "node:events";
import test from "node:test";
import { SteamQrLogin, parseWebCookies, refreshSteamWebCookies, steamLoginSecureExpiry } from "../companion/steam_qr_login.mjs";
import { protectSecret, unprotectSecret } from "../companion/secret_store.mjs";
import { mergeSteamSession } from "../companion/steam_downloader.mjs";

const STEAM_ID = "76561198000000123";

function fakeModule(sessions) {
  class LoginSession extends EventEmitter {
    constructor(platform) {
      super();
      this.platform = platform;
      this.cancelled = false;
      this.refreshToken = "";
      sessions.push(this);
    }
    async startWithQR() { return { qrChallengeUrl: "https://s.team/q/1/123456789" }; }
    cancelLoginAttempt() { this.cancelled = true; }
    async getWebCookies() { return [`steamLoginSecure=${STEAM_ID}%7C%7Ceyabc; Path=/; Secure`, "sessionid=deadbeef"]; }
    get steamID() { return { getSteamID64: () => STEAM_ID }; }
    get accountName() { return "oyuncu"; }
  }
  return async () => ({ LoginSession, EAuthTokenPlatformType: { WebBrowser: 2 } });
}

const tick = () => new Promise((resolve) => setImmediate(resolve));

test("QR girişi okutma, onay ve oturum kaydı aşamalarından geçer", async () => {
  const sessions = [];
  const saved = [];
  const login = new SteamQrLogin({ loadModule: fakeModule(sessions), onAuthenticated: async (result) => { saved.push(result); } });
  const waiting = await login.start();
  assert.equal(waiting.status, "waiting");
  assert.match(waiting.qrDataUrl, /^data:image\/png;base64,/);
  assert.equal(sessions[0].platform, 2, "web tarayıcı oturumu istenir");

  sessions[0].refreshToken = "refresh-token";
  sessions[0].emit("remoteInteraction");
  assert.equal(login.state().status, "scanned");
  sessions[0].emit("authenticated");
  await tick();
  await tick();
  assert.equal(login.state().status, "success");
  assert.equal(login.state().qrDataUrl, "", "başarıdan sonra QR görünmez");
  assert.deepEqual(saved[0], { steamLoginSecure: `${STEAM_ID}%7C%7Ceyabc`, sessionid: "deadbeef", steamId: STEAM_ID, accountName: "oyuncu", refreshToken: "refresh-token" });
});

test("yeni QR eski denemeyi iptal eder, eski olaylar durumu bozmaz", async () => {
  const sessions = [];
  const login = new SteamQrLogin({ loadModule: fakeModule(sessions), onAuthenticated: async () => {} });
  await login.start();
  await login.start();
  assert.equal(sessions[0].cancelled, true);
  sessions[0].emit("timeout");
  assert.equal(login.state().status, "waiting");
  sessions[1].emit("timeout");
  assert.equal(login.state().status, "expired");
});

test("çerez ayrıştırma, JWT bitiş zamanı ve yenileme anahtarıyla çerez alma", async () => {
  assert.equal(parseWebCookies(["steamLoginSecure=x; Path=/"]).sessionid.length, 24, "sessionid yoksa üretilir");
  const payload = Buffer.from(JSON.stringify({ exp: 1_800_000_000 })).toString("base64url");
  assert.equal(steamLoginSecureExpiry(`${STEAM_ID}%7C%7Ch.${payload}.s`), 1_800_000_000_000);
  assert.equal(steamLoginSecureExpiry("bozuk"), null);
  const sessions = [];
  const cookies = await refreshSteamWebCookies("kayitli-anahtar", { loadModule: fakeModule(sessions) });
  assert.equal(sessions[0].refreshToken, "kayitli-anahtar");
  assert.equal(cookies.sessionid, "deadbeef");
});

test("elle başka çerez yapıştırılınca QR yenileme anahtarı silinir, yenilemede korunur", () => {
  const current = { steamLoginSecure: `${STEAM_ID}%7C%7Ceski`, refreshTokenProtected: "dpapi:abc", loginMethod: "qr" };
  const manual = mergeSteamSession(current, { steamLoginSecure: "76561198000000999%7C%7Cyeni" });
  assert.equal(manual.refreshTokenProtected, "");
  assert.equal(manual.loginMethod, "cookie");
  const renewed = mergeSteamSession(current, { steamLoginSecure: `${STEAM_ID}%7C%7Ctaze`, refreshTokenProtected: "dpapi:abc", loginMethod: "qr" });
  assert.equal(renewed.refreshTokenProtected, "dpapi:abc");
  const settingsOnly = mergeSteamSession(current, { autoScanEnabled: false });
  assert.equal(settingsOnly.refreshTokenProtected, "dpapi:abc");
});

test("gizli anahtar Windows kullanıcısına bağlı şifrelenir ve geri çözülür", async () => {
  const sealed = await protectSecret("gizli-ğüş");
  assert.ok(sealed.startsWith(process.platform === "win32" ? "dpapi:" : "plain:"));
  assert.ok(!sealed.includes("gizli"));
  assert.equal(await unprotectSecret(sealed), "gizli-ğüş");
  await assert.rejects(() => unprotectSecret("bilinmeyen"), /tanınmadı/);
});
