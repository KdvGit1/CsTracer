import assert from "node:assert/strict";
import test from "node:test";
import { applyAssignments, buildPlayerProfiles, buildStrategies, clusterPoints, commonZonePath, siteAngles } from "../companion/squad/strats.mjs";
import { buildStrategyMessage } from "../companion/squad/strat_render.mjs";
import { buildTacticalMap } from "../companion/squad/tactics.mjs";

const T = Array.from({ length: 5 }, (_, index) => `7656119800000050${index}`);
const CT = Array.from({ length: 5 }, (_, index) => `7656119800000060${index}`);
const NAMES = Object.fromEntries([...T, ...CT].map((id, index) => [id, index < 5 ? `T${index + 1}` : `CT${index - 4}`]));

// Banana üzerinden B'ye ve Apartments üzerinden A'ya giden roundlar; CT'ler B'de iki köşede bekler.
function round(index, site) {
  const bRoute = [{ zone: "TRamp", sec: 5 }, { zone: "Banana", sec: 12 }];
  const aRoute = [{ zone: "Second Mid", sec: 8 }, { zone: "Apartments", sec: 18 }];
  const players = {};
  T.forEach((id, playerIndex) => {
    const visits = playerIndex === 4 ? (site === "B" ? aRoute.slice(0, 1) : bRoute) : playerIndex === 3 ? [{ zone: "Middle", sec: 10 }, { zone: "Top Mid", sec: 20 }] : site === "B" ? bRoute : aRoute;
    players[id] = { side: "T", zones: visits.length, visits };
  });
  CT.forEach((id) => { players[id] = { side: "CT", zones: 1 }; });
  const at20 = [
    ...T.map((id, playerIndex) => ({ id, side: "T", zone: playerIndex === 4 ? "Second Mid" : playerIndex === 3 ? "Middle" : site === "B" ? "Banana" : "Apartments", x: site === "B" ? 450 : 1250, y: site === "B" ? 1800 : -200 })),
    { id: CT[0], side: "CT", zone: "B Site", x: 300 + (index % 3) * 10, y: 2900 },
    { id: CT[1], side: "CT", zone: "B Site", x: 900 + (index % 3) * 10, y: 2600 },
    { id: CT[2], side: "CT", zone: "A Site", x: 2040, y: 260 },
    { id: CT[3], side: "CT", zone: "Arch", x: 1720, y: 1190 },
    { id: CT[4], side: "CT", zone: "CT Spawn", x: 1965, y: 2233 },
    { id: CT[4], side: "CT", zone: "Banana", x: 520, y: 1950 },
  ];
  const kills = [
    { sec: 14, victim: CT[4], victimSide: "CT", killer: T[0], killerSide: "T", zone: "Banana", x: 520, y: 1950, kzone: "Banana", kx: 450, ky: 1800, traded: false, nearestTeammate: 300 },
    { sec: 33, victim: T[1], victimSide: "T", killer: CT[0], killerSide: "CT", zone: "B Site", x: 600, y: 2600, kzone: "B Site", kx: 300, ky: 2900, traded: true, nearestTeammate: 250 },
    { sec: 35, victim: CT[0], victimSide: "CT", killer: T[2], killerSide: "T", zone: "B Site", x: 300, y: 2900, kzone: "B Site", kx: 600, ky: 2600, traded: false, nearestTeammate: 200 },
  ];
  return {
    round: index + 1,
    winnerSide: index % 3 === 0 ? "CT" : "T",
    reason: "ct_killed",
    players,
    kills,
    firstKillSide: "T",
    hit: { site, sec: 30 },
    ctAtHit: 1,
    ctOnSiteAt20: { A: 2, B: 2 },
    plant: { site, sec: 40, x: site === "B" ? 600 : 2040, y: site === "B" ? 2700 : 260, planter: T[0], exact: true },
    snapshots: { 12: at20, 20: at20, 40: at20 },
    postPlant: null,
  };
}

function match(id) {
  return {
    id,
    map: "inferno",
    timestamp: 1,
    userStats: { steamid: T[0], name: "T1" },
    teams: [
      { id: "t", players: T.map((steamid) => ({ steamid, name: NAMES[steamid], report: {} })) },
      { id: "ct", players: CT.map((steamid) => ({ steamid, name: NAMES[steamid], report: {} })) },
    ],
    timeline: { map: "inferno", rounds: Array.from({ length: 8 }, (_, index) => round(index, index % 2 ? "A" : "B")) },
  };
}

const matches = [match("m1"), match("m2"), match("m3")];
const roster = T.map((steamid) => ({ steamid, name: NAMES[steamid] }));

test("k-ortalamalar uzak noktaları ayrı açılara ayırır", () => {
  const clusters = clusterPoints([{ x: 0, y: 0 }, { x: 10, y: 5 }, { x: 900, y: 900 }, { x: 905, y: 890 }], 3);
  assert.equal(clusters.length, 2, "120 birimden yakın noktalar ayrı küme açmaz");
  assert.deepEqual(clusters.map((cluster) => cluster.members.length).sort(), [2, 2]);
});

test("site açıları rakip CT konumlarından, rota bölgeleri hariç bulunur", () => {
  const angles = siteAngles(matches, "inferno", "B", { ownerSteamId: T[0], excludeZones: ["Banana"] });
  assert.equal(angles.length, 2);
  assert.ok(angles.every((angle) => angle.zone === "B Site" && angle.share === 100));
  const aggression = siteAngles(matches, "inferno", "B", { ownerSteamId: T[0], onlyZones: ["Banana"], maxClusters: 1 });
  assert.equal(aggression[0].zone, "Banana");
});

test("en sık rota ve oyuncu profilleri T geçmişinden çıkar", () => {
  assert.deepEqual(commonZonePath(matches, "inferno", "B", (sequence) => sequence.at(-1) === "Banana"), ["TRamp", "Banana"]);
  const profiles = buildPlayerProfiles(matches, roster, "inferno");
  const entry = profiles.find((profile) => profile.steamid === T[0]);
  assert.equal(entry.openingKillRate, 1, "her roundun açılış kill'i T1'de");
  assert.equal(profiles.find((profile) => profile.steamid === T[3]).laneShare.mid, 1);
});

test("strateji rol, rota, utility ve zamanlama üretir; rol değişikliği uygulanır", () => {
  const tactical = buildTacticalMap(matches, "inferno", { ownerSteamId: T[0], roster });
  const strategies = buildStrategies({ matches, roster, map: "inferno", tactical, ownerSteamId: T[0] });
  assert.ok(strategies.length >= 2);
  assert.equal(strategies.filter((item) => item.recommended).length, 1);
  const bExec = strategies.find((item) => item.id === "exec_B");
  assert.deepEqual(bExec.players.map((player) => player.slot), ["entry", "trader", "support", "second", "lurker"]);
  assert.equal(new Set(bExec.players.map((player) => player.steamid)).size, 5, "her oyuncu tek role");
  assert.equal(bExec.players.find((player) => player.slot === "entry").name, "T1", "en çok açılış kill'i alan entry");
  assert.ok(bExec.players.find((player) => player.slot === "entry").path.some((step) => step.zone === "Banana"));
  const kinds = bExec.utility.map((item) => item.kind);
  assert.ok(kinds.includes("smoke") && kinds.includes("molotov") && kinds.includes("flash"));
  assert.ok(bExec.utility.some((item) => /agresif CT/.test(item.label) && item.time === 10), "Banana'daki agresif CT'ye erken molotov");
  assert.ok(bExec.timing.execute >= 35);

  const swapped = applyAssignments(bExec, { entry: T[4] });
  assert.equal(swapped.players.find((player) => player.slot === "entry").steamid, T[4]);
  assert.equal(swapped.players.find((player) => player.steamid === T[0]).slot, bExec.players.find((player) => player.steamid === T[4]).slot);

  const message = buildStrategyMessage(swapped, { mapLabel: "Inferno" });
  const embed = message.embeds[0];
  assert.equal(embed.image.url, "attachment://tracer-t-taktigi.png");
  assert.ok(embed.fields.every((field) => field.value.length <= 1024));
  assert.match(embed.fields.find((field) => field.name === "Kim ne yapacak").value, /Entry/);

  const three = buildStrategies({ matches, roster: roster.slice(0, 3), map: "inferno", tactical, ownerSteamId: T[0] });
  assert.equal(three[0].players.length, 3, "3 kişide yalnız entry, trader, support");
});
