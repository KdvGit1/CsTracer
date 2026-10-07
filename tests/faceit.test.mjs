import assert from "node:assert/strict";
import test from "node:test";
import { mkdtempSync, readFileSync, rmSync, existsSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { Readable } from "node:stream";
import { gzipSync } from "node:zlib";
import { FaceitClient, normalizeFaceitMatches } from "../companion/faceit.mjs";
import { downloadFaceitDemo, isFaceitDownloadUrl, writeFaceitDemo } from "../companion/faceit_demo.mjs";
import { latestUnanalyzedScannedMatch, MatchAutomationStore } from "../companion/match_automation.mjs";
import { filterMatchLibrary } from "../shared/experience.mjs";

const player = { player_id: "player-a", nickname: "Tester", games: { cs2: { game_player_id: "76561198000000001" } } };
const id = "1-12345678-1234-1234-1234-123456789abc";
const match = {
  match_id: id, game: "cs2", status: "FINISHED", started_at: 1700000000, finished_at: 1700001800,
  teams: { faction1: { faction_id: "team-a", name: "Alpha", roster: [{ player_id: player.player_id, nickname: "Tester", game_player_id: player.games.cs2.game_player_id }] },
    faction2: { faction_id: "team-b", name: "Beta", roster: [{ player_id: "player-b", nickname: "Enemy", game_player_id: "76561198000000002" }] } },
  results: { score: { faction1: 13, faction2: 9 }, winner: "faction1" },
  voting: { map: { pick: ["de_mirage"] } }, demo_url: [`https://demos.faceit.com/cs2/${id}-1-1.dem.gz`],
};
const stats = { rounds: [{ round_stats: { Map: "de_mirage" }, teams: [
  { team_id: "team-a", team_stats: { "Final Score": "13" }, players: [{ player_id: player.player_id, player_stats: { Kills: "24", Deaths: "12", Assists: "7", "Headshots %": "50", ADR: "98.5" } }] },
  { team_id: "team-b", team_stats: { "Final Score": "9" }, players: [] },
] }] };
function temporary(t) {
  const dir = mkdtempSync(join(tmpdir(), "tracer-faceit-test-"));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  return dir;
}
function fixtureClient(t) {
  const calls = [];
  let failure = 0;
  const fetchImpl = async (url, options) => {
    calls.push({ url, options });
    if (failure) return new Response("{}", { status: failure });
    const u = new URL(url);
    const body = u.pathname.endsWith("/history") ? { items: [{ ...match, game: undefined, game_id: "cs2" }] }
      : u.pathname.endsWith("/stats") ? stats : u.pathname.endsWith(id) ? match
        : u.pathname.includes("/download/") ? { payload: { download_url: "https://demos.faceit.com/demo.dem.gz?signature=secret" } } : player;
    return Response.json(body);
  };
  const dir = temporary(t);
  const client = new FaceitClient(dir, { fetchImpl });
  return { client, calls, dir, fetchImpl, fail: (status) => { failure = status; } };
}

test("FACEIT scores, roster and actual timestamp join Steam history without fake measurements", () => {
  const [row] = normalizeFaceitMatches(match, stats, player);
  assert.equal(row.timestamp, 1700000000000);
  assert.equal(row.source, "faceit");
  assert.equal(row.userStats.kd, 2);
  assert.equal(row.score.rawScore, "13 - 9");
  assert.equal(row.players.length, 2);
  const [missing] = normalizeFaceitMatches({ ...match, game: undefined, game_id: "cs2" }, null, player);
  assert.equal(missing.userStats.kills, null);
  assert.equal(missing.statsAvailable, false);
  assert.deepEqual(normalizeFaceitMatches({ ...match, status: "ONGOING" }, stats, player), []);
  assert.deepEqual(normalizeFaceitMatches(match, stats, { ...player, player_id: "stranger" }), []);
  const steam = { ...row, id: "steam", source: "steam_gcpd", timestamp: row.timestamp + 1 };
  assert.deepEqual(filterMatchLibrary([row, steam], { sort: "newest" }).map((m) => m.id), ["steam", row.id]);
  assert.deepEqual(filterMatchLibrary([row, steam], { sort: "oldest" }).map((m) => m.id), [row.id, "steam"]);
});

test("FACEIT multi-map series produces distinct rows and uses per-map round scores", () => {
  const second = structuredClone(stats.rounds[0]);
  second.round_stats.Map = "de_nuke";
  second.teams[0].team_stats["Final Score"] = "8";
  second.teams[1].team_stats["Final Score"] = "13";
  const rows = normalizeFaceitMatches({ ...match, results: { score: { faction1: 1, faction2: 1 } } }, { rounds: [stats.rounds[0], second] }, player);
  assert.equal(rows.length, 2);
  assert.notEqual(rows[0].id, rows[1].id);
  assert.equal(rows[1].map, "nuke");
  assert.equal(rows[1].score.rawScore, "8 - 13");
  assert.equal(rows[1].score.isWin, false);
});

test("FACEIT credentials persist locally, blanks preserve secrets, scans dedupe and failures preserve history", async (t) => {
  const { client, calls, dir, fetchImpl, fail } = fixtureClient(t);
  client.save({ nickname: "Tester", apiKey: "data-secret", downloadToken: "downloads-secret" });
  const one = client.scan();
  assert.equal(client.scan(), one);
  assert.equal((await one).ok, true);
  assert.equal(client.getMatches().length, 1);
  assert.ok(calls.find((c) => c.url.includes("from=0")));
  assert.equal(calls[0].options.headers.Authorization, "Bearer data-secret");
  await client.scan();
  assert.equal(client.getMatches().length, 1);
  const restored = new FaceitClient(dir, { fetchImpl });
  restored.save({ apiKey: "", downloadToken: "", autoScanEnabled: false });
  assert.equal(restored.config.apiKey, "data-secret");
  assert.equal(restored.status().hasDownloadToken, true);
  assert.equal(restored.status().autoScanEnabled, false);
  assert.doesNotMatch(JSON.stringify(restored.status()), /data-secret|downloads-secret/);
  assert.doesNotMatch(readFileSync(join(dir, "faceit_matches.json"), "utf8"), /data-secret|downloads-secret/);
  for (const status of [401, 403, 404, 429, 503]) {
    fail(status);
    assert.equal((await client.scan()).ok, false);
    assert.equal(client.getMatches().length, 1);
    assert.equal(client.scanState.running, false);
  }
  restored.disconnect();
  assert.equal(restored.status().configured, false);
  assert.equal(restored.getMatches().length, 1);
  assert.equal(restored.getMatches()[0].replayUrl, "");
});

test("FACEIT Downloads API uses a separate token; data-only keys allow manual analysis", async (t) => {
  const { client, calls } = fixtureClient(t);
  client.save({ nickname: "Tester", apiKey: "data-secret" });
  await client.scan();
  assert.equal(client.getMatches()[0].replayUrl, "");
  await assert.rejects(client.demoUrl(client.getMatches()[0]), /Downloads API/);
  client.save({ downloadToken: "downloads-secret" });
  const url = await client.demoUrl(client.getMatches()[0]);
  assert.match(url, /signature=/);
  const download = calls.find((c) => c.url.includes("/download/v2"));
  assert.equal(download.options.headers.Authorization, "Bearer downloads-secret");
  assert.equal(JSON.parse(download.options.body).resource_url, match.demo_url[0]);
  client.save({ clearDownloadToken: true });
  assert.equal(client.status().hasDownloadToken, false);
});

test("FACEIT without download access does not block Steam automation or create fake queued notifications", (t) => {
  const [faceit] = normalizeFaceitMatches(match, stats, player);
  const steam = { ...faceit, id: "steam", source: "steam_gcpd", timestamp: faceit.timestamp - 1, replayUrl: "https://replay1.valve.net/demo.dem.bz2" };
  assert.equal(latestUnanalyzedScannedMatch([faceit, steam], []).id, "steam");
  const store = new MatchAutomationStore(temporary(t));
  store.saveSettings({ autoDownloadLatestMatch: true });
  const [notification] = store.discover([faceit]);
  assert.equal(notification.auto, false);
  assert.equal(notification.status, "detected");
});

test("FACEIT gzip and raw demos validate CS2 signature, size and remove partial files", async (t) => {
  const dir = temporary(t), target = join(dir, "demo.dem");
  const demo = Buffer.from("PBDEMS2\0test-demo-payload");
  await writeFaceitDemo(Readable.from([gzipSync(demo)]), target, { gzip: true });
  assert.deepEqual(readFileSync(target), demo);
  await writeFaceitDemo(Readable.from([demo]), target);
  await assert.rejects(writeFaceitDemo(Readable.from([Buffer.from("<html>error</html>")]), target), /geçerli/);
  assert.deepEqual(readFileSync(target), demo);
  await assert.rejects(writeFaceitDemo(Readable.from([demo]), target, { maxBytes: 8 }), /800 MB/);
  await assert.rejects(writeFaceitDemo(Readable.from([gzipSync(demo)]), target, { gzip: true, maxBytes: 8 }), /800 MB/);
  assert.equal(existsSync(`${target}.part`), false);
});

test("FACEIT downloads validate every redirect and never forward API credentials", async (t) => {
  const target = join(temporary(t), "demo.dem");
  for (const url of ["http://demos.faceit.com/a.dem.gz", "https://127.0.0.1/a", "https://demos.faceit.com.evil.test/a", "https://user:pass@demos.faceit.com/a", "https://random-bucket.s3.eu-west-1.amazonaws.com/a"]) assert.equal(isFaceitDownloadUrl(url), false);
  assert.equal(isFaceitDownloadUrl("https://demos-europe-central-faceit-cdn.s3.eu-central-003.backblazeb2.com/a.dem.gz"), true);
  let calls = 0;
  await assert.rejects(downloadFaceitDemo("https://demos.faceit.com/a.dem.gz", target, undefined, async (_url, options) => {
    calls++;
    assert.equal(options.headers, undefined);
    return new Response(null, { status: 302, headers: { location: "https://127.0.0.1/private" } });
  }), /sunucusu/);
  assert.equal(calls, 1);
  await downloadFaceitDemo("https://demos.faceit.com/a.dem.gz?signature=test", target, undefined, async (_url, options) => {
    assert.equal(options.headers, undefined);
    return new Response(gzipSync(Buffer.from("PBDEMS2\0test")));
  });
  assert.equal(readFileSync(target).toString(), "PBDEMS2\0test");
});
