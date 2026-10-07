import assert from "node:assert/strict";
import test from "node:test";
import { attachTSideReports, buildRoundTimeline, buildTSideStats, mergeTSideStats, summarizeTSide } from "../companion/tside.mjs";
import { siteOfZone, zoneLane } from "../companion/squad/maps.mjs";
import { buildPhasedPlans, buildTacticalMap, buildTeamTSide } from "../companion/squad/tactics.mjs";
import { reconcileLiveSession, startLiveSession } from "../companion/squad/live.mjs";

const TICK = 64;
const T_IDS = Array.from({ length: 5 }, (_, index) => `7656119800000030${index}`);
const CT_IDS = Array.from({ length: 5 }, (_, index) => `7656119800000040${index}`);
const name = (id) => (T_IDS.includes(id) ? `T${T_IDS.indexOf(id) + 1}` : `CT${CT_IDS.indexOf(id) + 1}`);

// [saniye, bölge, x, y] durakları; her saniye son durağın konumu örneklenir.
function points(startTick, stops, endSec) {
  const result = [];
  for (let second = 0; second <= endSec; second++) {
    const stop = [...stops].reverse().find((item) => item[0] <= second) || stops[0];
    result.push({ tick: startTick + second * TICK, zone: stop[1], x: stop[2], y: stop[3], z: 0 });
  }
  return result;
}

const ROUNDS = [
  {
    round: 1, start: 1000, end: 60, winnerSide: "T", reason: "bomb_exploded",
    t: [[0, "T Spawn", -1500, 400], [10, "Second Mid", -400, 300], [18, "Apartments", 900, -200], [40, "A Site", 2000, 200]],
    ct: { "A Site": [2000, 250], Arch: [1700, 1200], Banana: [500, 1900], "B Site": [600, 2700], "Top Mid": [1400, 700] },
    deaths: [
      { victim: T_IDS[1], killer: CT_IDS[4], sec: 10, zone: "Second Mid", traded: false, nearestTeammate: 1200 },
      { victim: CT_IDS[4], killer: T_IDS[2], sec: 12, zone: "Top Mid", traded: false, nearestTeammate: 800 },
    ],
    plant: { sec: 45, x: 2010, y: 210 },
  },
  {
    round: 2, start: 6000, end: 50, winnerSide: "CT", reason: "t_killed",
    t: [[0, "T Spawn", -1500, 400], [10, "Banana", 450, 1700], [30, "B Site", 620, 2650]],
    ct: { "A Site": [2000, 250], Arch: [1700, 1200], Banana: [500, 1900], "B Site": [600, 2700], "Top Mid": [1400, 700] },
    deaths: [{ victim: T_IDS[0], killer: CT_IDS[2], sec: 25, zone: "Banana", traded: true, nearestTeammate: 300 }],
  },
  {
    round: 3, start: 11000, end: 115, winnerSide: "CT", reason: "time_ran_out",
    t: [[0, "T Spawn", -1500, 400], [15, "Second Mid", -400, 300]],
    ct: { "A Site": [2000, 250], Arch: [1700, 1200], Banana: [500, 1900], "B Site": [600, 2700], "Top Mid": [1400, 700] },
    deaths: [],
  },
];

function fullAnalysis() {
  const reports = [...T_IDS, ...CT_IDS].map((id, index) => {
    const isT = T_IDS.includes(id);
    const ctZone = Object.keys(ROUNDS[0].ct)[index - 5];
    return {
      player: { steamid: id, name: name(id) },
      map: "de_inferno",
      roundPaths: ROUNDS.map((round) => {
        const death = round.deaths.find((item) => item.victim === id);
        const endSec = death ? death.sec : round.end;
        const stops = isT ? round.t : [[0, ctZone, ...round.ct[ctZone]]];
        return { round: round.round, side: isT ? "T" : "CT", winnerSide: round.winnerSide, winReason: round.reason, points: points(round.start, stops, endSec) };
      }),
      deathDetails: ROUNDS.flatMap((round) => round.deaths.filter((item) => item.victim === id).map((item) => ({
        round: round.round - 1,
        tick: round.start + item.sec * TICK,
        zone: item.zone,
        x: 0,
        y: 0,
        killer: name(item.killer),
        traded: item.traded,
        nearestTeammate: item.nearestTeammate,
        side: isT ? "T" : "CT",
      }))),
      killDetails: ROUNDS.flatMap((round) => round.deaths.filter((item) => item.killer === id).map((item) => ({
        tick: round.start + item.sec * TICK,
        zone: item.zone,
        x: 100,
        y: 100,
        victim: name(item.victim),
        side: isT ? "T" : "CT",
      }))),
    };
  });
  return {
    tickRate: TICK,
    header: { map_name: "de_inferno" },
    players: reports.map((report) => report.player),
    reports,
    roundEvents: ROUNDS.map((round) => ({
      round: round.round,
      startTick: round.start,
      endTick: round.start + round.end * TICK,
      winnerSide: round.winnerSide,
      reason: round.reason,
      plant: round.plant ? { tick: round.start + round.plant.sec * TICK, site: "A", zone: "A Site", x: round.plant.x, y: round.plant.y, planter: T_IDS[0] } : null,
    })),
  };
}

test("Inferno bölgeleri doğru saldırı koridoruna ayrılır", () => {
  assert.equal(zoneLane("inferno", "Banana"), "B");
  assert.equal(zoneLane("inferno", "Second Mid"), "mid");
  assert.equal(zoneLane("inferno", "Apartments"), "A");
  assert.equal(zoneLane("de_inferno", "A Site"), "A");
  assert.equal(zoneLane("inferno", "CT Spawn"), "ct");
  assert.equal(zoneLane("inferno", "T Spawn"), "t");
  assert.equal(siteOfZone("Bombsite B"), "B");
  assert.equal(zoneLane("inferno", "Bilinmeyen bölge"), null);
});

test("zaman çizelgesi site girişini, kesin kurulumu ve kill taraflarını kurar", () => {
  const timeline = buildRoundTimeline(fullAnalysis());
  assert.equal(timeline.map, "inferno");
  assert.equal(timeline.rounds.length, 3);
  const [first, second, third] = timeline.rounds;
  assert.deepEqual(first.hit, { site: "A", sec: 40 });
  assert.equal(first.plant.exact, true);
  assert.equal(first.plant.sec, 45);
  assert.equal(first.firstKillSide, "CT");
  assert.equal(first.kills[0].killerSide, "CT");
  assert.equal(first.kills[1].killerSide, "T");
  assert.ok(first.snapshots[20].some((item) => item.side === "CT" && item.zone === "A Site"));
  assert.equal(first.ctOnSiteAt20.A, 2, "A Site + Arch A koridorunda");
  assert.deepEqual(second.hit, { site: "B", sec: 30 });
  assert.equal(third.hit, null);
  assert.deepEqual(first.players[T_IDS[0]].visits.map((visit) => visit.zone), ["Second Mid", "Apartments"]);
});

test("oyuncu istatistiği erken ölümü, izole ölümü ve post-plant sonucunu sayar", () => {
  const timeline = buildRoundTimeline(fullAnalysis());
  const victim = buildTSideStats(timeline, [T_IDS[1]]);
  assert.equal(victim.tRounds, 3);
  assert.equal(victim.early.deaths, 1);
  assert.equal(victim.early.untraded, 1);
  assert.equal(victim.early.openingDeaths, 1);
  assert.equal(victim.trade.isolated, 1);

  const team = buildTSideStats(timeline, T_IDS);
  assert.equal(team.tRounds, 3, "takım metrikleri round başına bir kez sayılır");
  assert.equal(team.timing.timeRanOut, 1);
  assert.equal(team.timing.exactPlants, 1);
  assert.equal(team.postPlant.plants, 1);
  assert.equal(team.postPlant.plantWins, 1);
  assert.equal(team.numbers.disRounds, 2);
  assert.equal(team.tempo.siteA, 1);
  assert.equal(team.tempo.siteB, 1);

  const merged = mergeTSideStats([team, team]);
  assert.equal(merged.tRounds, 6);
  assert.equal(merged.matches, 2);
});

test("özet on kural kartı üretir ve örnek azsa veri yok der", () => {
  const timeline = buildRoundTimeline(fullAnalysis());
  const summary = summarizeTSide(buildTSideStats(timeline, [T_IDS[0]]));
  assert.deepEqual(summary.cards.map((item) => item.order), [1, 2, 3, 4, 5, 6, 7, 8, 9, 10]);
  assert.equal(summary.cards.find((item) => item.id === "utility").status, "nodata");
  const big = summarizeTSide(mergeTSideStats(Array.from({ length: 6 }, () => buildTSideStats(timeline, T_IDS))), { scope: "team" });
  assert.equal(big.scope, "team");
  assert.notEqual(big.cards.find((item) => item.id === "timing").status, "nodata");
  assert.ok(big.score >= 0 && big.score <= 100);
});

test("yanıt eki her rapora T özeti ekler, kaynağı bozmaz", () => {
  const analysis = fullAnalysis();
  attachTSideReports(analysis);
  const report = analysis.reports.find((item) => item.player.steamid === T_IDS[1]);
  assert.equal(report.tSide.cards.length, 10);
  assert.equal(report.tSide.stats.early.deaths, 1);
});

function archiveMatch(id) {
  return {
    id,
    map: "inferno",
    timestamp: 1,
    userStats: { steamid: T_IDS[0], name: "T1" },
    teams: [
      { id: "t", players: T_IDS.map((steamid) => ({ steamid, name: name(steamid), report: {} })) },
      { id: "ct", players: CT_IDS.map((steamid) => ({ steamid, name: name(steamid), report: {} })) },
    ],
    timeline: buildRoundTimeline(fullAnalysis()),
  };
}

test("harita taktiği rakip CT tutuşlarını ve site rotalarını çıkarır", () => {
  const matches = [archiveMatch("a"), archiveMatch("b"), archiveMatch("c")];
  const tactical = buildTacticalMap(matches, "de_inferno", { ownerSteamId: T_IDS[0] });
  assert.equal(tactical.matches, 3);
  assert.ok(tactical.holds.some((hold) => hold.zone === "A Site" && hold.share === 100));
  assert.equal(tactical.sites.A.samples, 3);
  assert.deepEqual(tactical.sites.A.route.map((zone) => zone.zone), ["Second Mid", "Apartments"]);
  assert.ok(!tactical.sites.A.route.some((zone) => zone.zone === "Banana"), "diğer sitenin koridoru A rotasına girmez");
  assert.deepEqual(tactical.sites.B.route.map((zone) => zone.zone), ["Banana"]);
  assert.equal(tactical.sites.A.plant.exact, true);

  const assignments = T_IDS.map((steamid, index) => ({ slot: { id: ["entry", "trader", "awp", "support", "lurker"][index] }, player: { player: { steamid, name: name(steamid) } } }));
  const plans = buildPhasedPlans(tactical, assignments);
  assert.equal(plans.length, 3, "iki site planı + bir fake planı");
  for (const plan of plans) {
    assert.deepEqual(plan.phases.map((phase) => phase.id), ["take", "control", "execute", "plant"]);
    assert.ok(plan.tasks.length > 0);
    assert.ok(!/A'ye|B'ya/.test(JSON.stringify(plan)), "Türkçe yönelme eki doğru");
  }
  const aPlan = plans.find((plan) => plan.id === "data_A");
  assert.ok(aPlan.phases[2].markers.some((marker) => marker.threat && marker.zone === "A Site"));

  const team = buildTeamTSide(matches, T_IDS.map((steamid) => ({ steamid, name: name(steamid) })), T_IDS[0]);
  assert.equal(team.tRounds, 9);
  assert.equal(team.players.length, 5);
  assert.equal(team.players[0].cards.length, 10);
});

test("canlı oturum round saatini ve oyuncu konumunu taşır", () => {
  const session = startLiveSession({ id: "s", map: "inferno", report: { playbook: { roundPlans: [] } } });
  const next = reconcileLiveSession(session, { playbook: { roundPlans: [] } }, {
    connected: true,
    lastPacketTime: 5000,
    map: { name: "de_inferno", round: 3 },
    round: { phase: "live", phaseEndsIn: 80 },
    player: { team: "T", health: 100, position: { x: 120.4, y: -55.6, z: 3 } },
  }, 6000);
  assert.deepEqual(next.clock, { phase: "live", endsIn: 80, bomb: "", at: 5000 });
  assert.deepEqual(next.self, { x: 120, y: -56, z: 3, alive: true });
});

test("analiz round olayları kesin bomba kurulum sitesini ve konumunu kaydeder", async () => {
  const { buildRoundEvents } = await import("../companion/analyze.mjs");
  const events = buildRoundEvents(
    { bomb_planted: [{ tick: 150, user_last_place_name: "BombsiteB", user_X: 10.4, user_Y: 20.6, user_steamid: "76561198000000300" }] },
    [{ tick: 50 }],
    [{ tick: 100 }],
    [{ tick: 400, winner: "T", reason: "bomb_exploded" }],
  );
  assert.equal(events.length, 1);
  assert.equal(events[0].startTick, 100);
  assert.equal(events[0].winnerSide, "T");
  assert.deepEqual(events[0].plant, { tick: 150, zone: "B Site", site: "B", x: 10, y: 21, planter: "76561198000000300" });
});
