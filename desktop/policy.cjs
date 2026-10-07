// Masaüstü kabuğunun saf karar fonksiyonları; Electron olmadan test edilir.
"use strict";

const APP_ORIGIN = "http://127.0.0.1:43118";
const APP_PORT = 43118;
const COMPANION_PORT = 43119;
const GITHUB_REPO_URL = "https://github.com/KdvGit1/CsTracer";

function isAppUrl(url) {
  try {
    return new URL(url).origin === APP_ORIGIN;
  } catch {
    return false;
  }
}

function isExternalWebUrl(url) {
  try {
    const parsed = new URL(url);
    return (parsed.protocol === "https:" || parsed.protocol === "http:") && parsed.origin !== APP_ORIGIN;
  } catch {
    return false;
  }
}

/** window.open isteği: uygulama içi sayfa yeni pencere, web adresi varsayılan tarayıcı. */
function windowOpenDecision(url) {
  if (isAppUrl(url)) {
    const secondScreen = new URL(url).pathname.startsWith("/yan-ekran");
    return { action: "allow", secondScreen };
  }
  if (isExternalWebUrl(url)) return { action: "external" };
  return { action: "deny" };
}

function notesToLines(markdown) {
  return String(markdown || "")
    .split(/\r?\n/)
    .map((line) => line.trim().replace(/^[-*•]\s*/, ""))
    .filter((line) => line && !line.startsWith("#"));
}

/** Velopack güncelleme bilgisini arayüzün beklediği biçime çevirir. */
function updateInfoForRenderer({ currentVersion, update = null, downloaded = false, configured = true, error = "" }) {
  const target = update?.TargetFullRelease || null;
  const size = Number(target?.Size) || 0;
  const delta = (update?.DeltasToTarget || []).reduce((sum, item) => sum + (Number(item?.Size) || 0), 0);
  const bytes = delta > 0 ? delta : size;
  return {
    desktop: true,
    configured,
    hasUpdate: Boolean(target),
    currentVersion: String(currentVersion || ""),
    latestVersion: target ? String(target.Version) : String(currentVersion || ""),
    title: target ? `TRACER v${target.Version}` : "",
    changelog: target ? notesToLines(target.NotesMarkdown) : [],
    sizeMb: bytes ? `~${Math.max(1, Math.round(bytes / (1024 * 1024)))} MB` : "",
    downloaded: Boolean(downloaded),
    ...(error ? { error } : {}),
    ...(!configured ? { message: "Güncellemeler yalnız kurulu TRACER uygulamasında çalışır." } : {}),
  };
}

/** Ekran dışında kalmış kayıtlı pencere konumunu düzeltir. */
function sanitizeWindowState(state, displays) {
  const defaults = { width: 1440, height: 900, maximized: false };
  if (!state || typeof state !== "object") return defaults;
  const width = Math.max(1100, Math.min(4000, Number(state.width) || defaults.width));
  const height = Math.max(700, Math.min(3000, Number(state.height) || defaults.height));
  const result = { width, height, maximized: state.maximized === true };
  if (Number.isFinite(state.x) && Number.isFinite(state.y)) {
    const visible = (displays || []).some((area) => state.x + 80 > area.x && state.x < area.x + area.width - 80 && state.y >= area.y - 10 && state.y < area.y + area.height - 80);
    if (visible) Object.assign(result, { x: state.x, y: state.y });
  }
  return result;
}

module.exports = {
  APP_ORIGIN,
  APP_PORT,
  COMPANION_PORT,
  GITHUB_REPO_URL,
  isAppUrl,
  isExternalWebUrl,
  windowOpenDecision,
  notesToLines,
  updateInfoForRenderer,
  sanitizeWindowState,
};
