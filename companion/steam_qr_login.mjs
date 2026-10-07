// Steam mobil uygulamasıyla QR kod okutarak giriş. Steam istemcisinin kullandığı
// resmî kimlik doğrulama servisi (IAuthenticationService) kullanılır; şifre
// TRACER'a hiç girilmez. Sonuçta web çerezleri ve onları yenilemeye yarayan
// uzun ömürlü anahtar alınır.
import { randomBytes } from "node:crypto";
import QRCode from "qrcode";

const LOGIN_TIMEOUT_MS = 150_000;

const loadSteamSessionModule = () => import("steam-session");

export function parseWebCookies(cookies) {
  const values = {};
  for (const cookie of Array.isArray(cookies) ? cookies : []) {
    const [pair] = String(cookie).split(";", 1);
    const separator = pair.indexOf("=");
    if (separator > 0) values[pair.slice(0, separator).trim()] = pair.slice(separator + 1).trim();
  }
  return {
    steamLoginSecure: values.steamLoginSecure || "",
    // sessionid istemci tarafında üretilen bir CSRF değeridir; Steam vermezse üretilir.
    sessionid: values.sessionid || randomBytes(12).toString("hex"),
  };
}

/** steamLoginSecure içindeki JWT'nin bitiş zamanı (ms); okunamazsa null. */
export function steamLoginSecureExpiry(value) {
  const decoded = decodeURIComponent(String(value || ""));
  const token = decoded.split("||")[1] || "";
  const payload = token.split(".")[1];
  if (!payload) return null;
  try {
    const data = JSON.parse(Buffer.from(payload.replace(/-/g, "+").replace(/_/g, "/"), "base64").toString("utf8"));
    return Number.isFinite(data.exp) ? data.exp * 1000 : null;
  } catch {
    return null;
  }
}

/** Kayıtlı yenileme anahtarıyla yeni web çerezleri alır. */
export async function refreshSteamWebCookies(refreshToken, { loadModule = loadSteamSessionModule } = {}) {
  const { LoginSession, EAuthTokenPlatformType } = await loadModule();
  const session = new LoginSession(EAuthTokenPlatformType.WebBrowser);
  session.refreshToken = refreshToken;
  return parseWebCookies(await session.getWebCookies());
}

export class SteamQrLogin {
  constructor({ onAuthenticated, loadModule = loadSteamSessionModule, now = () => Date.now() } = {}) {
    this.onAuthenticated = onAuthenticated;
    this.loadModule = loadModule;
    this.now = now;
    this.session = null;
    this.attempt = 0;
    this.current = { status: "idle", message: "", qrDataUrl: "", expiresAt: 0, steamId: "", accountName: "" };
  }

  state() {
    const { status, message, qrDataUrl, expiresAt, steamId, accountName } = this.current;
    return { status, message, qrDataUrl: status === "waiting" || status === "scanned" ? qrDataUrl : "", expiresAt, steamId, accountName };
  }

  set(patch) {
    this.current = { ...this.current, ...patch };
  }

  cancel() {
    this.attempt += 1;
    try { this.session?.cancelLoginAttempt(); } catch { /* zaten bitmiş olabilir */ }
    this.session = null;
    if (["waiting", "scanned", "starting"].includes(this.current.status)) this.set({ status: "idle", message: "", qrDataUrl: "" });
  }

  async start() {
    this.cancel();
    const attempt = this.attempt;
    this.set({ status: "starting", message: "Steam'den QR kodu alınıyor…", qrDataUrl: "", steamId: "", accountName: "" });
    try {
      const { LoginSession, EAuthTokenPlatformType } = await this.loadModule();
      const session = new LoginSession(EAuthTokenPlatformType.WebBrowser);
      session.loginTimeout = LOGIN_TIMEOUT_MS;
      const stale = () => attempt !== this.attempt;
      session.on("remoteInteraction", () => {
        if (!stale()) this.set({ status: "scanned", message: "QR okundu. Telefonundaki Steam uygulamasında girişi onayla." });
      });
      session.on("timeout", () => {
        if (!stale()) this.set({ status: "expired", message: "QR kodunun süresi doldu. Yeni kod oluştur.", qrDataUrl: "" });
      });
      session.on("error", (error) => {
        if (!stale()) this.set({ status: "error", message: `Steam girişi tamamlanamadı: ${error?.message || error}`, qrDataUrl: "" });
      });
      session.on("authenticated", () => { void this.finish(session, attempt); });
      this.session = session;
      const started = await session.startWithQR();
      if (stale()) return this.state();
      const qrDataUrl = await QRCode.toDataURL(started.qrChallengeUrl, { margin: 1, width: 300, errorCorrectionLevel: "M", color: { dark: "#0a0d0c", light: "#ffffff" } });
      if (stale()) return this.state();
      this.set({ status: "waiting", message: "QR kodu hazır. Steam mobil uygulamasında alttaki kalkan (Steam Guard) simgesine dokunup okut.", qrDataUrl, expiresAt: this.now() + LOGIN_TIMEOUT_MS });
    } catch (error) {
      if (attempt === this.attempt) this.set({ status: "error", message: `Steam'e bağlanılamadı: ${error?.message || error}`, qrDataUrl: "" });
    }
    return this.state();
  }

  async finish(session, attempt) {
    if (attempt !== this.attempt) return;
    this.set({ status: "finishing", message: "Giriş onaylandı, oturum kaydediliyor…", qrDataUrl: "" });
    try {
      const cookies = parseWebCookies(await session.getWebCookies());
      const steamId = session.steamID?.getSteamID64?.() || "";
      if (!cookies.steamLoginSecure || !steamId) throw new Error("Steam web oturumu alınamadı.");
      await this.onAuthenticated?.({ ...cookies, steamId, accountName: session.accountName || "", refreshToken: session.refreshToken });
      if (attempt === this.attempt) this.set({ status: "success", message: "Steam hesabın bağlandı. Maç geçmişin taranıyor.", steamId, accountName: session.accountName || "" });
    } catch (error) {
      if (attempt === this.attempt) this.set({ status: "error", message: `Oturum kaydedilemedi: ${error?.message || error}` });
    } finally {
      if (attempt === this.attempt) this.session = null;
    }
  }
}
