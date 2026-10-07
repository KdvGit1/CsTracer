import assert from "node:assert/strict";
import { mkdtempSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test from "node:test";
import { DiscordReporter } from "../companion/discord_reporter.mjs";
import { SquadDiscordLive, buildPlanImageModel, buildPlanMessage, buildRoundMessage, roundMessageKey } from "../companion/squad/discord_live.mjs";
import { livePhaseIndex } from "../companion/squad/live.mjs";

const WEBHOOK = "https://discord.com/api/webhooks/123456789012345678/abcdefghijklmnopqrstuvwxyz0123";

const phases = [
  { id: "take", label: "Alan al", window: [0, 20], text: "Banana'yı alın.", markers: [{ zone: "Banana", x: 500, y: 1900, lane: "B" }], assignments: [{ playerName: "P1", role: "entry", text: "İlk teması aç." }] },
  { id: "control", label: "Kontrol et", window: [20, 35], text: "Banana'yı tutun.", markers: [], assignments: [] },
  { id: "execute", label: "B'ye gir", window: [35, 53], text: "Coffins'i temizleyin.", markers: [{ zone: "B Site", x: 600, y: 2700, threat: true, share: 56, lane: "B" }], assignments: [] },
  { id: "plant", label: "Kur ve tut", window: [53, 115], text: "Kurun.", markers: [{ zone: "B kurulum", x: 610, y: 2690, lane: "B" }], assignments: [] },
];
const report = {
  map: "inferno",
  mapLabel: "Inferno",
  tactical: { holdRounds: 40, holds: [{ zone: "B Site", share: 56, x: 600, y: 2700 }, { zone: "Banana", share: 44, x: 500, y: 1900 }] },
  tSide: { cards: [{ id: "trade", status: "problem", title: "Takas mesafesi", value: "%21", action: "Yakın oynayın." }] },
  playbook: { roundPlans: [{ id: "data_B", side: "T", title: "Banana kontrolü → B execute", goal: "B'yi al.", evidence: { winRate: 60, sampleRounds: 30 }, tasks: [], phases }] },
};
const session = (endsIn, extra = {}) => ({
  active: true,
  connected: true,
  score: { CT: 2, T: 3 },
  history: [],
  currentPlan: { ...report.playbook.roundPlans[0], round: 6, buyState: "full" },
  clock: { phase: "live", endsIn, at: 1_000 },
  ...extra,
});

test("aktif aşama GSI saatinden ve bomba durumundan bulunur", () => {
  const plan = report.playbook.roundPlans[0];
  assert.equal(livePhaseIndex(plan, { phase: "live", endsIn: 105, at: 1_000 }, 1_000), 0);
  assert.equal(livePhaseIndex(plan, { phase: "live", endsIn: 90, at: 1_000 }, 1_000), 1);
  assert.equal(livePhaseIndex(plan, { phase: "live", endsIn: 90, at: 1_000 }, 11_000), 2, "paketten sonra geçen süre hesaba katılır");
  assert.equal(livePhaseIndex(plan, { phase: "bomb", endsIn: 30, at: 1_000 }, 1_000), 3);
  assert.equal(livePhaseIndex(plan, { phase: "freezetime", endsIn: 10, at: 1_000 }, 1_000), -1);
});

test("canlı round mesajı aktif aşamayı işaretler, plan yoksa bekleme gösterir", () => {
  const message = buildRoundMessage(report, session(90), 1_000);
  const embed = message.embeds[0];
  assert.equal(embed.title, "R6 · T · Banana kontrolü → B execute");
  assert.match(embed.fields[1].name, /^▶ ŞİMDİ · 2 · Kontrol et/);
  assert.match(embed.fields[0].name, /^✓ 1/);
  assert.match(embed.footer.text, /CT 2 : 3 T/);
  assert.deepEqual(message.allowed_mentions, { parse: [] });
  const waiting = buildRoundMessage(report, session(90, { currentPlan: null, history: [{ round: 5, title: "A", outcome: "failed" }] }), 1_000);
  assert.match(waiting.embeds[0].title, /round bekleniyor/);
  assert.match(waiting.embeds[0].description, /R5 A → işlemedi/);
});

test("mesaj anahtarı yalnız aşama, plan ve sonuç değişince değişir", () => {
  assert.equal(roundMessageKey(session(90), 1_000), roundMessageKey(session(89), 1_000));
  assert.notEqual(roundMessageKey(session(90), 1_000), roundMessageKey(session(70), 1_000));
});

test("plan mesajı CT tutuşlarını, planları ve öncelikleri sınırlar içinde taşır", () => {
  const message = buildPlanMessage(report, [{ name: "P1" }, { name: "P2" }], { withImage: true });
  const embed = message.embeds[0];
  assert.equal(embed.image.url, "attachment://tracer-takim-plani.png");
  assert.match(embed.fields[0].value, /B Site\*\* %56/);
  assert.ok(embed.fields.some((field) => field.name.startsWith("Banana kontrolü → B execute · %60")));
  assert.ok(embed.fields.every((field) => field.value.length <= 1024 && field.name.length <= 256));
  const model = buildPlanImageModel(report, { posX: -2087, posY: 3870, scale: 4.9, imagePath: "" });
  assert.equal(model.holds.length, 2);
  assert.ok(model.markers.every((item) => item.left >= 0 && item.left <= 1 && item.top >= 0 && item.top <= 1));
  assert.equal(model.markers.find((item) => item.kind === "plant").badge, "C4");
});

test("webhook canlı mesajı ilk seferde gönderilir, sonra aynı mesaj düzenlenir", async () => {
  const requests = [];
  const fetchImpl = async (url, init) => {
    requests.push({ url: String(url), method: init.method });
    return new Response(JSON.stringify({ id: "900000000000000001" }), { status: 200, headers: { "Content-Type": "application/json" } });
  };
  const dir = mkdtempSync(join(tmpdir(), "tracer-discord-live-"));
  const reporter = new DiscordReporter(dir, { fetchImpl });
  reporter.saveSettings({ enabled: true, mode: "webhook", webhookUrl: WEBHOOK });
  let clock = 1_000;
  const live = new SquadDiscordLive(dir, reporter, { now: () => clock, imageRenderer: async () => null, schedule: (fn) => { fn(); return null; } });
  const squad = { id: "sq", report, roster: [] };
  await live.setEnabled(squad, true);
  assert.equal(requests[0].method, "POST", "plan mesajı");

  live.notify(squad, session(90));
  await new Promise((resolve) => setImmediate(resolve));
  assert.equal(requests[1].method, "POST", "ilk canlı mesaj yeni gönderilir");
  assert.match(requests[1].url, /\?wait=true$/);

  clock += 20_000;
  live.notify(squad, session(70));
  await new Promise((resolve) => setImmediate(resolve));
  assert.equal(requests[2].method, "PATCH");
  assert.match(requests[2].url, /\/webhooks\/123456789012345678\/[^/]+\/messages\/900000000000000001$/);

  live.notify(squad, session(70));
  await new Promise((resolve) => setImmediate(resolve));
  assert.equal(requests.length, 3, "değişmeyen durum yeniden gönderilmez");
  assert.equal(live.status("sq").enabled, true);
});

test("Discord kapalıyken canlı yayın açılamaz", async () => {
  const dir = mkdtempSync(join(tmpdir(), "tracer-discord-off-"));
  const reporter = new DiscordReporter(dir, { fetchImpl: async () => { throw new Error("çağrılmamalı"); } });
  const live = new SquadDiscordLive(dir, reporter, { imageRenderer: async () => null });
  await assert.rejects(() => live.setEnabled({ id: "sq", report, roster: [] }, true), /webhook/);
});
