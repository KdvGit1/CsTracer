import { existsSync, mkdirSync, readFileSync, renameSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { cleanPlayer, extractSquadMatch, findPartyCandidates, findSquadCandidates, normalizeMapName, selectionFingerprint } from "./identity.mjs";
import { buildRoundTimeline } from "../tside.mjs";

function readJson(path, fallback) {
  try {
    if (!existsSync(path)) return fallback;
    return JSON.parse(readFileSync(path, "utf8"));
  } catch {
    return fallback;
  }
}

function atomicWrite(path, value, { compact = false } = {}) {
  const tempPath = `${path}.${process.pid}.tmp`;
  writeFileSync(tempPath, compact ? JSON.stringify(value) : JSON.stringify(value, null, 2), "utf8");
  renameSync(tempPath, path);
}

// Tam analizden T tarafı zaman çizelgesini çıkarır. Arşivlenmiş eski kayıtta
// rota noktası kalmadıysa önceki zaman çizelgesi korunur.
function compactMatch(record, metadata, previous) {
  const compact = extractSquadMatch(record, metadata);
  if (!compact) return null;
  let timeline = null;
  if (Array.isArray(record?.fullAnalysis?.reports)) {
    try {
      timeline = buildRoundTimeline(record.fullAnalysis, compact.map);
    } catch {
      timeline = null;
    }
  }
  if (!timeline?.rounds?.length && previous?.timeline?.rounds?.length) timeline = previous.timeline;
  return timeline?.rounds?.length ? { ...compact, timeline } : compact;
}

export class SquadStore {
  constructor(dataDir) {
    if (!dataDir) throw new Error("SquadStore için veri dizini gerekli.");
    this.dir = join(dataDir, "squads");
    this.matchesPath = join(this.dir, "match_archive.json");
    this.squadsPath = join(this.dir, "squads.json");
    this.livePath = join(this.dir, "live_sessions.json");
    mkdirSync(this.dir, { recursive: true });
  }

  listMatches() {
    const value = readJson(this.matchesPath, []);
    return Array.isArray(value) ? value : [];
  }

  ingestMatch(record, metadata = null) {
    const result = this.ingestMatches([record], metadata ? [metadata] : []);
    return result.results[0];
  }

  // Arşiv bir kez okunur ve yalnız değişiklik varsa bir kez yazılır.
  ingestMatches(records, metadataRecords = []) {
    const metadataById = new Map((Array.isArray(metadataRecords) ? metadataRecords : []).map((item) => [String(item?.id || ""), item]));
    const matches = this.listMatches();
    const indexById = new Map(matches.map((match, index) => [match.id, index]));
    const results = [];
    let changed = false;
    for (const record of Array.isArray(records) ? records : []) {
      const id = String(record?.id || record?.matchId || record?.fileName || "").trim();
      const previousIndex = indexById.has(id) ? indexById.get(id) : -1;
      const compact = compactMatch(record, metadataById.get(String(record?.id || "")) || null, previousIndex >= 0 ? matches[previousIndex] : null);
      if (!compact) {
        results.push({ ok: false, reason: "Maçta iki adet doğrulanmış beş kişilik takım bulunamadı." });
        continue;
      }
      const index = indexById.has(compact.id) ? indexById.get(compact.id) : -1;
      if (index >= 0) {
        if (JSON.stringify(matches[index]) !== JSON.stringify(compact)) {
          matches[index] = compact;
          changed = true;
        }
      } else {
        indexById.set(compact.id, matches.length);
        matches.push(compact);
        changed = true;
      }
      results.push({ ok: true, match: compact, updated: index >= 0 });
    }
    if (changed) {
      matches.sort((a, b) => Number(b.timestamp || 0) - Number(a.timestamp || 0));
      atomicWrite(this.matchesPath, matches, { compact: true });
    }
    return {
      ok: true,
      imported: results.filter((result) => result.ok).length,
      skipped: results.filter((result) => !result.ok).length,
      results,
      matches,
    };
  }

  getMatch(matchId) {
    return this.listMatches().find((match) => match.id === String(matchId || "")) || null;
  }

  candidates(roster, map) {
    return findSquadCandidates(this.listMatches(), roster, map);
  }

  partyCandidates(roster, map, ownerSteamId = "") {
    return findPartyCandidates(this.listMatches(), roster, map, ownerSteamId);
  }

  listSquads() {
    const value = readJson(this.squadsPath, []);
    return Array.isArray(value) ? value : [];
  }

  getSquad(squadId) {
    return this.listSquads().find((squad) => squad.id === String(squadId || "")) || null;
  }

  saveSquad({ roster, map, ownerSteamId = "", name = "Takımım", report = null, selectedMatchIds = [] }) {
    const fingerprint = selectionFingerprint(roster);
    const normalizedMap = normalizeMapName(map);
    if (!fingerprint || normalizedMap === "unknown") throw new Error("1–5 arasında geçerli SteamID ve harita gerekli.");
    const id = `${fingerprint}_${normalizedMap}`;
    const squads = this.listSquads();
    const index = squads.findIndex((squad) => squad.id === id);
    const previous = index >= 0 ? squads[index] : null;
    const squad = {
      schemaVersion: 1,
      id,
      name: String(name || previous?.name || "Takımım").slice(0, 300),
      map: normalizedMap,
      roster: Array.isArray(roster) ? roster.map(cleanPlayer) : [],
      ownerSteamId: String(ownerSteamId || previous?.ownerSteamId || ""),
      selectedMatchIds: [...new Set(selectedMatchIds.map(String))],
      notes: previous?.notes || "",
      report: report || previous?.report || null,
      createdAt: previous?.createdAt || Date.now(),
      updatedAt: Date.now(),
    };
    if (index >= 0) squads[index] = squad;
    else squads.push(squad);
    atomicWrite(this.squadsPath, squads);
    return squad;
  }

  updateNotes(squadId, notes) {
    const squads = this.listSquads();
    const index = squads.findIndex((squad) => squad.id === String(squadId || ""));
    if (index < 0) return null;
    squads[index] = { ...squads[index], notes: String(notes || "").slice(0, 12000), updatedAt: Date.now() };
    atomicWrite(this.squadsPath, squads);
    return squads[index];
  }

  listLiveSessions() {
    const value = readJson(this.livePath, {});
    return value && typeof value === "object" && !Array.isArray(value) ? value : {};
  }

  getLiveSession(squadId) {
    return this.listLiveSessions()[String(squadId || "")] || null;
  }

  saveLiveSession(squadId, session) {
    const sessions = this.listLiveSessions();
    sessions[String(squadId)] = session;
    atomicWrite(this.livePath, sessions, { compact: true });
    return session;
  }
}
