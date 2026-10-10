// Maç içinde her T roundu için taktik önerisi: sıralama (tempo çeşitliliği ve
// işlemeyen rotaya cooldown) ve taktiğin canlı tahtadaki aşamalara çevrilmesi.

const UTILITY_WORD = { smoke: "Smoke", molotov: "Molotov", flash: "Flash", he: "HE" };

/**
 * Taktikleri bu round için sıralar: cooldown'daki rota sona, bir önceki
 * roundda oynanan taktik geriye; önceki round kaybedildiyse diğer site öne.
 */
export function rankStrategies(strategies, session = {}, roundNumber = 0) {
  const history = Array.isArray(session.history) ? session.history : [];
  const last = history.at(-1) || null;
  const lastSite = last ? (strategies.find((item) => item.id === last.planId)?.site || null) : null;
  const score = (strategy, index) => {
    let value = 100 - index * 10;
    if (Number(session.cooldowns?.[strategy.id] || 0) >= roundNumber) value -= 80;
    if (last?.planId === strategy.id) value -= 25;
    if (last?.outcome === "failed" && lastSite && strategy.site !== lastSite) value += 15;
    // Son üç roundda aynı site üst üste oynandıysa CT okumaya başlamıştır.
    const recentSites = history.slice(-3).map((entry) => strategies.find((item) => item.id === entry.planId)?.site).filter(Boolean);
    if (recentSites.length === 3 && recentSites.every((site) => site === strategy.site)) value -= 20;
    return value;
  };
  return strategies
    .map((strategy, index) => ({ strategy, value: score(strategy, index) }))
    .sort((a, b) => b.value - a.value)
    .map((item) => item.strategy);
}

/** Taktiği canlı yan ekranın aşama biçimine çevirir (oyuncu rotaları ve utility ile). */
export function strategyToLivePlan(strategy, { round = 0, buyState = "full", confirmed = false } = {}) {
  const { timing } = strategy;
  const byTime = [...(strategy.utility || [])].sort((a, b) => a.time - b.time);
  const early = byTime.filter((item) => item.time < 20);
  const execUtility = byTime.filter((item) => item.time >= 20);
  const player = (slot) => strategy.players.find((item) => item.slot === slot);
  const entry = player("entry");
  const trader = player("trader");
  const utilityLine = (item) => `${item.time}. sn ${UTILITY_WORD[item.kind] || item.kind} → ${item.label}`;
  const assignment = (item, text) => (item ? { playerName: item.name, role: item.role, text } : null);
  const siteLane = strategy.site;
  const approach = (item) => {
    const path = (item?.path || []).filter((step) => step.zone);
    return path.slice(1, -1).map((step) => step.zone).join(" → ") || path.map((step) => step.zone).join(" → ");
  };

  const phases = [
    {
      id: "take",
      label: "Alan al",
      window: [0, 20],
      text: `Herkes kendi rotasına: ${strategy.players.map((item) => `${item.name} → ${approach(item) || item.role}`).join(" · ")}.`,
      // Oyuncu rotaları ayrıca çizildiği için bu aşamada ek işaret yok.
      markers: [],
      assignments: [
        ...early.map((item) => ({ playerName: item.thrower, role: "utility", text: utilityLine(item) })),
        ...strategy.players.filter((item) => item.slot === "lurker").map((item) => ({ playerName: item.name, role: item.role, text: item.task })),
      ],
    },
    {
      id: "control",
      label: "Utility hazırla",
      window: [20, timing.execute],
      text: `${timing.utility}. saniyede utility at, ${timing.execute}. saniyede gir. ${strategy.fakeFrom ? `${strategy.fakeFrom} tarafındaki fake sesine CT'nin nasıl tepki verdiğini dinle.` : "Kill alınırsa beklemeden yüklen."}`,
      markers: [],
      assignments: execUtility.map((item) => ({ playerName: item.thrower, role: "utility", text: utilityLine(item) })),
    },
    {
      id: "execute",
      label: strategy.site === "A" ? "A'ya gir" : "B'ye gir",
      window: [timing.execute, timing.plantBy],
      text: `${entry ? `${entry.name} ilk girer` : "Entry ilk girer"}${trader ? `, ${trader.name} 1–2 adım arkadan takaslar` : ""}. CT açıları: ${(strategy.angles || []).map((angle) => `${angle.zone} ${angle.side} (%${angle.share})`).join(", ") || "site köşeleri"}.`,
      markers: (strategy.angles || []).map((angle) => ({ zone: `${angle.zone} ${angle.side}`, x: angle.x, y: angle.y, threat: true, share: angle.share, lane: siteLane })),
      assignments: strategy.players.filter((item) => item.slot !== "lurker").map((item) => assignment(item, item.task)).filter(Boolean),
    },
    {
      id: "plant",
      label: "Kur ve tut",
      window: [timing.plantBy, 115],
      text: "Bombayı kur; kill aramadan bombayı gören, birbirini takaslayan çapraz pozisyonlar al.",
      markers: strategy.plant ? [{ zone: `${strategy.site} kurulum`, x: strategy.plant.x, y: strategy.plant.y, lane: siteLane }] : [],
      assignments: [],
    },
  ];

  return {
    id: strategy.id,
    side: "T",
    buy: buyState,
    buyState,
    round,
    title: strategy.title,
    lane: strategy.site,
    goal: strategy.summary,
    evidence: { historicalScore: strategy.evidence?.winRate ?? 50, confidence: 70, sampleRounds: strategy.evidence?.samples || 0 },
    tasks: strategy.players.map((item) => ({ role: item.role, playerName: item.name, text: item.task })),
    phases,
    playerPaths: strategy.players.map((item) => ({ name: item.name, color: item.color, points: item.path.filter((step) => Number.isFinite(step.x)) })),
    utility: strategy.utility,
    strategyId: strategy.id,
    confirmed,
    adaptation: confirmed ? "Taktik onaylandı." : "Önerilen taktik; yan ekrandan onayla ya da alternatif seç.",
    selectedAt: Date.now(),
  };
}
