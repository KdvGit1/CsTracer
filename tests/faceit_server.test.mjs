import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { once } from "node:events";
import { mkdtempSync, rmSync, writeFileSync, readdirSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createServer } from "node:net";
import test from "node:test";

test("FACEIT and Steam share recent history; API hides keys and rejects invalid uploaded demos", { timeout: 20000 }, async () => {
  const dir = mkdtempSync(join(tmpdir(), "tracer-faceit-server-"));
  const probe = createServer();
  await new Promise((resolve) => probe.listen(0, "127.0.0.1", resolve));
  const port = probe.address().port;
  await new Promise((resolve) => probe.close(resolve));
  const faceitId = "faceit_1-12345678-1234-1234-1234-123456789abc_0";
  const faceit = { id: faceitId, source: "faceit", mode: "FACEIT", timestamp: 1700000000000, fileName: `${faceitId}.dem`,
    map: "mirage", faceitMatchId: "1-12345678-1234-1234-1234-123456789abc", faceitPlayerId: "player-a", faceitMapIndex: 0,
    userStats: { steamid: "76561198000000001", name: "Tester" }, score: { userScore: 13, enemyScore: 9 }, demoResource: "https://demos.faceit.com/a.dem.gz" };
  writeFileSync(join(dir, "faceit_config.json"), JSON.stringify({ nickname: "Tester", apiKey: "private-data-key", downloadToken: "private-download-token", player: { player_id: "player-a" }, autoScanEnabled: false }));
  writeFileSync(join(dir, "faceit_matches.json"), JSON.stringify([faceit]));
  writeFileSync(join(dir, "scanned_matches.json"), JSON.stringify([{ ...faceit, id: "steam-old", source: "steam_gcpd", timestamp: faceit.timestamp - 1000 }]));
  const child = spawn(process.execPath, ["companion/server.mjs"], {
    env: { ...process.env, TRACER_DATA_DIR: dir, TRACER_COMPANION_PORT: String(port), TRACER_SKIP_GSI_AUTO_OPTIMIZE: "1" }, windowsHide: true,
    stdio: ["ignore", "pipe", "pipe"],
  });
  let logs = "";
  child.stderr.on("data", (chunk) => { logs += chunk; });
  try {
    const url = await new Promise((resolve, reject) => {
      const timeout = setTimeout(() => reject(new Error(`Companion startup timeout: ${logs}`)), 12000);
      child.once("error", (e) => { clearTimeout(timeout); reject(e); });
      child.stdout.on("data", (chunk) => {
        logs += chunk;
        const found = logs.match(/TRACER yerel parser hazır: (http:\/\/127\.0\.0\.1:\d+)/);
        if (found && !found[1].endsWith(":0")) { clearTimeout(timeout); resolve(found[1]); }
      });
    });
    const request = (path, options = {}) => fetch(`${url}${path}`, { ...options, headers: { Origin: "http://127.0.0.1:43118", ...options.headers } });
    const recent = await (await request("/matches/recent")).json();
    assert.deepEqual(recent.scannedMatches.map((m) => m.id), [faceitId, "steam-old"]);
    assert.equal(recent.faceit.configured, true);
    assert.doesNotMatch(JSON.stringify(recent), /private-data-key|private-download-token/);
    const status = await (await request("/faceit/status")).json();
    assert.equal(status.nickname, "Tester");
    assert.doesNotMatch(JSON.stringify(status), /private-data-key|private-download-token/);
    const forbidden = await fetch(`${url}/faceit/session`, { method: "DELETE", headers: { Origin: "https://untrusted.example" } });
    assert.equal(forbidden.status, 403);
    const upload = await request(`/faceit/matches/${faceitId}/demo`, { method: "POST", headers: { "Content-Type": "application/octet-stream", "X-File-Name": "wrong.dem" }, body: "not a CS2 demo" });
    assert.equal(upload.status, 422);
    assert.match((await upload.json()).error, /geçerli bir CS2 demosu/);
    assert.deepEqual(readdirSync(join(dir, "faceit_uploads")), []);
    assert.deepEqual(readdirSync(join(dir, "recent_demos")), []);
    const queue = await (await request("/steam/download-queue")).json();
    assert.equal(queue.activeMatchId, null);
    const disconnected = await (await request("/faceit/session", { method: "DELETE" })).json();
    assert.equal(disconnected.configured, false);
    const retained = await (await request("/matches/recent")).json();
    assert.equal(retained.scannedMatches.length, 2);
    assert.equal(retained.scannedMatches[0].replayUrl, "");
  } finally {
    const closed = once(child, "exit");
    child.kill();
    if (child.exitCode === null) await closed;
    rmSync(dir, { recursive: true, force: true });
  }
});
