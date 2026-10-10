import assert from "node:assert/strict";
import test from "node:test";
import { rankStrategies, strategyToLivePlan } from "../companion/squad/live_strats.mjs";
import { chooseRoundPlan, confirmStrategy, reconcileLiveSession, startLiveSession } from "../companion/squad/live.mjs";

function strategy(id, site) {
  return {
    id,
    site,
    title: `${site} execute`,
    summary: `${site}'ye gir`,
    fakeFrom: null,
    timing: { take: [0, 20], utility: 31, execute: 35, plantBy: 53 },
    players: [
      { slot: "entry", role: "Entry", name: "P1", color: "#C8F54D", task: "İlk gir.", path: [{ zone: "T Spawn", x: 0, y: 0 }, { zone: "Banana", x: 400, y: 1800 }, { zone: "B Site", x: 600, y: 2700 }] },
      { slot: "trader", role: "Trader", name: "P2", color: "#4FD1FF", task: "Takasla.", path: [{ zone: "T Spawn", x: 0, y: 0 }, { zone: "Banana", x: 400, y: 1800 }] },
    ],
    utility: [
      { kind: "molotov", x: 500, y: 1900, label: "Banana: agresif CT", thrower: "P2", time: 10 },
      { kind: "smoke", x: 900, y: 2700, label: "CT rotasyon yolu", thrower: "P2", time: 31 },
    ],
    angles: [{ zone: "B Site", side: "sol", share: 40, x: 300, y: 2900 }],
    plant: { x: 600, y: 2700 },
    evidence: { winRate: 60, samples: 30 },
  };
}

const A = strategy("exec_A", "A");
const B = strategy("exec_B", "B");
const FAKE = { ...strategy("fake_B_A", "A"), fakeFrom: "B" };

test("taktik sırası tekrarı, cooldown'u ve kaybedilen siteyi hesaba katar", () => {
  assert.deepEqual(rankStrategies([A, B, FAKE], { history: [] }, 1).map((item) => item.id), ["exec_A", "exec_B", "fake_B_A"]);
  const afterA = rankStrategies([A, B, FAKE], { history: [{ planId: "exec_A", outcome: "success" }] }, 2);
  assert.equal(afterA[0].id, "exec_B", "aynı taktik üst üste önerilmez");
  const failedA = rankStrategies([A, B, FAKE], { history: [{ planId: "exec_A", outcome: "failed" }], cooldowns: { exec_A: 4 } }, 3);
  assert.equal(failedA[0].id, "exec_B", "kaybedilen sitenin tersi öne çıkar");
  assert.equal(failedA.at(-1).id, "exec_A", "cooldown'daki taktik sona düşer");
});

test("taktik canlı plana dört aşama, oyuncu rotası ve utility ile çevrilir", () => {
  const plan = strategyToLivePlan(B, { round: 7, buyState: "full" });
  assert.deepEqual(plan.phases.map((phase) => phase.id), ["take", "control", "execute", "plant"]);
  assert.deepEqual(plan.phases[2].window, [35, 53]);
  assert.ok(plan.phases[0].assignments.some((item) => /10\. sn Molotov/.test(item.text)), "erken molotov alan alma aşamasında");
  assert.ok(plan.phases[1].assignments.some((item) => /31\. sn Smoke/.test(item.text)));
  assert.equal(plan.playerPaths.length, 2);
  assert.equal(plan.strategyId, "exec_B");
  assert.equal(plan.confirmed, false);
  assert.equal(plan.phases[2].markers[0].threat, true);
});

test("T roundunda taktik önerilir, onaylanınca plan değişir; CT'de şablon plan kalır", () => {
  const report = { playbook: { roundPlans: [{ id: "ct_default", side: "CT", buy: "full", title: "CT", lane: "", goal: "", tasks: [] }] } };
  const session = { ...startLiveSession({ id: "s", map: "inferno", report }), strategies: [A, B] };
  const tPlan = chooseRoundPlan(session, report, { map: { round: 4 }, player: { team: "T", money: 5000 }, team: { allies: [] } });
  assert.equal(tPlan.strategyId, "exec_A");
  assert.deepEqual(session.strategyOptions, ["exec_A", "exec_B"]);
  const ctPlan = chooseRoundPlan(session, report, { map: { round: 14 }, player: { team: "CT", money: 5000 }, team: { allies: [] } });
  assert.equal(ctPlan.id, "ct_default");

  const live = reconcileLiveSession(session, report, { connected: true, map: { name: "de_inferno", round: 4 }, round: { phase: "live", phaseEndsIn: 100 }, player: { team: "T", health: 100, money: 5000 } }, 1_000);
  assert.equal(live.currentPlan.strategyId, "exec_A");
  const picked = confirmStrategy(live, B, 2_000, { confirmed: false });
  assert.equal(picked.currentPlan.strategyId, "exec_B");
  assert.equal(picked.currentPlan.confirmed, false, "seçenek düğmesi henüz onay değildir");
  const confirmed = confirmStrategy(picked, B, 3_000);
  assert.equal(confirmed.currentPlan.confirmed, true);
  assert.equal(confirmed.currentPlan.round, 5);
});
