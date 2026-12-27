use crate::model::{MatchRecord, PlayerMatchStats, SquadReport, SquadStrat, TeamSide};
use image::{ImageFormat, Rgba, RgbaImage};
use std::io::Cursor;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use ureq::Agent;

const BG_OBSIDIAN: Rgba<u8> = Rgba([11, 13, 17, 255]); // #0B0D11
const SURFACE_CARD: Rgba<u8> = Rgba([18, 22, 30, 255]); // #12161E
const SURFACE_ROW_ALT: Rgba<u8> = Rgba([22, 27, 36, 255]);
const SURFACE_HIGHLIGHT: Rgba<u8> = Rgba([30, 34, 24, 255]);
const BORDER_HAIRLINE: Rgba<u8> = Rgba([39, 47, 62, 255]);
const GOLD_PRIMARY: Rgba<u8> = Rgba([234, 179, 8, 255]); // #EAB308
const TEXT_PRIMARY: Rgba<u8> = Rgba([241, 245, 249, 255]);
const TEXT_MUTED: Rgba<u8> = Rgba([148, 163, 184, 255]);
const GREEN_WIN: Rgba<u8> = Rgba([34, 197, 94, 255]);
const RED_LOSS: Rgba<u8> = Rgba([239, 68, 68, 255]);
const AMBER_WARN: Rgba<u8> = Rgba([245, 158, 11, 255]);
const CYAN_ACCENT: Rgba<u8> = Rgba([56, 189, 248, 255]);

pub fn normalize_webhook_url(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Discord webhook adresi boş.".to_string());
    }
    let Some(rest) = trimmed.strip_prefix("https://") else {
        return Err("Yalnız Discord'un HTTPS webhook adresleri kabul edilir.".to_string());
    };
    let rest_no_query = rest.split(['?', '#']).next().unwrap_or(rest);
    let Some((authority, path)) = rest_no_query.split_once('/') else {
        return Err("Discord webhook adresi geçersiz.".to_string());
    };
    if authority.contains('@') || authority.contains(':') {
        return Err("Discord webhook adresi geçersiz port veya kimlik bilgisi içeriyor.".to_string());
    }
    let host = authority.to_ascii_lowercase();
    if host != "discord.com" && host != "discordapp.com" {
        return Err("Yalnız discord.com veya discordapp.com adresleri kabul edilir.".to_string());
    }

    let trimmed_path = path.trim_end_matches('/');
    let segments: Vec<&str> = trimmed_path.split('/').collect();
    // Accept api/webhooks/{id}/{token} or api/v{N}/webhooks/{id}/{token}
    let (id, token) = match segments.as_slice() {
        ["api", "webhooks", id, token] => (*id, *token),
        ["api", ver, "webhooks", id, token]
            if ver.starts_with('v') && ver[1..].bytes().all(|b| b.is_ascii_digit()) =>
        {
            (*id, *token)
        }
        _ => {
            return Err(
                "Webhook adresi /api/webhooks/<KIMLIK>/<ANAHTAR> biçiminde olmalıdır.".to_string(),
            )
        }
    };

    if !(16..=22).contains(&id.len()) || !id.bytes().all(|b| b.is_ascii_digit()) {
        return Err("Discord webhook kimliği geçersiz.".to_string());
    }
    if token.len() < 20
        || !token
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
    {
        return Err("Discord webhook anahtarı geçersiz.".to_string());
    }

    Ok(format!("https://discord.com/api/webhooks/{id}/{token}"))
}

/// Renders a dark-obsidian CS2 match scorecard PNG (`1200x780`) with crisp pixel text.
pub fn render_match_scorecard_png(
    record: &MatchRecord,
    my_steam_id: &str,
) -> Result<Vec<u8>, String> {
    let width = 1200u32;
    let height = 800u32;
    let mut img = RgbaImage::from_pixel(width, height, BG_OBSIDIAN);

    // Top tactical gold header bar
    fill_rect(&mut img, 0, 0, width, 6, GOLD_PRIMARY);
    fill_rect(&mut img, 32, 24, 6, 30, GOLD_PRIMARY);
    draw_text(&mut img, 48, 28, "TRACER CS2", 3, GOLD_PRIMARY);
    draw_text(
        &mut img,
        width - 360,
        34,
        "MAÇ SONU PERFORMANS RAPORU",
        2,
        TEXT_MUTED,
    );

    // Hero match banner
    draw_bordered_panel(&mut img, 32, 72, width - 64, 120, SURFACE_CARD, BORDER_HAIRLINE);
    fill_rect(&mut img, 32, 72, 4, 120, GOLD_PRIMARY);

    let map_title = record.display_map().to_uppercase();
    let me = record.player_by_steam_id(my_steam_id);
    let my_side = me.map(|p| p.start_team).unwrap_or(TeamSide::CT);
    let (my_score, opp_score) = record.team_scores_for_start_side(my_side);
    let (result_label, result_color) = if my_score > opp_score {
        ("GALİBİYET", GREEN_WIN)
    } else if my_score < opp_score {
        ("MAĞLUBİYET", RED_LOSS)
    } else {
        ("BERABERLİK", GOLD_PRIMARY)
    };

    draw_text(&mut img, 54, 88, "HARİTA", 1, GOLD_PRIMARY);
    draw_text(&mut img, 54, 108, &map_title, 4, TEXT_PRIMARY);

    let mins = (record.duration_secs / 60.0).round() as u32;
    let tick = record.tick_rate.round() as u32;
    let subtitle = format!(
        "{} · {} dk · {} tick",
        source_label_tr(record.source),
        mins.max(1),
        if tick > 0 { tick } else { 64 }
    );
    draw_text(&mut img, 54, 156, &subtitle, 2, TEXT_MUTED);

    // Scorebox on right of hero banner
    draw_bordered_panel(&mut img, 900, 86, 246, 92, BG_OBSIDIAN, BORDER_HAIRLINE);
    let score_str = format!("{my_score} : {opp_score}");
    draw_text_centered(&mut img, 900, 98, 246, &score_str, 4, TEXT_PRIMARY);
    draw_text_centered(&mut img, 900, 148, 246, result_label, 2, result_color);

    // Personal Highlight KPI row (if player found or first player fallback)
    let focus = me.or_else(|| record.players.first());
    draw_text(&mut img, 32, 208, "KİŞİSEL ÖZET", 2, GOLD_PRIMARY);
    if let Some(p) = focus {
        draw_text(&mut img, 220, 208, &p.name, 2, TEXT_PRIMARY);
        let cards = [
            ("RATİNG 2.1", format!("{:.2}", p.rating_2_1), rating_color(p.rating_2_1)),
            ("ADR", format!("{:.1}", p.adr), TEXT_PRIMARY),
            ("K / D / A", format!("{}/{}/{}", p.kills, p.deaths, p.assists), TEXT_PRIMARY),
            ("KAST", format!("%{:.0}", p.kast_pct), pct_color(p.kast_pct)),
            ("HS%", format!("%{:.0}", p.hs_pct), CYAN_ACCENT),
            (
                "C-STRAFE",
                format!("%{:.0}", p.aim.counter_strafe_pct),
                pct_color(p.aim.counter_strafe_pct),
            ),
            (
                "MEDYAN TTD",
                if p.aim.median_ttd_ms > 0.0 {
                    format!("{:.0} ms", p.aim.median_ttd_ms)
                } else {
                    "—".to_string()
                },
                TEXT_PRIMARY,
            ),
        ];
        let card_w = 154u32;
        let gap = 10u32;
        for (i, (label, val, color)) in cards.iter().enumerate() {
            let cx = 32 + (i as u32) * (card_w + gap);
            draw_bordered_panel(&mut img, cx, 234, card_w, 72, SURFACE_CARD, BORDER_HAIRLINE);
            draw_text(&mut img, cx + 12, 246, label, 1, TEXT_MUTED);
            draw_text(&mut img, cx + 12, 270, val, 2, *color);
        }
    } else {
        draw_bordered_panel(&mut img, 32, 234, width - 64, 72, SURFACE_CARD, BORDER_HAIRLINE);
        draw_text(
            &mut img,
            48,
            262,
            "Oyuncu istatistiği bulunamadı.",
            2,
            TEXT_MUTED,
        );
    }

    // Scoreboard split into Own Team & Opponent Team (max 5 rows each)
    let mut team_own: Vec<&PlayerMatchStats> = record
        .players
        .iter()
        .filter(|p| p.start_team == my_side)
        .collect();
    let mut team_opp: Vec<&PlayerMatchStats> = record
        .players
        .iter()
        .filter(|p| p.start_team != my_side)
        .collect();

    team_own.sort_by(|a, b| {
        b.rating_2_1
            .partial_cmp(&a.rating_2_1)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    team_opp.sort_by(|a, b| {
        b.rating_2_1
            .partial_cmp(&a.rating_2_1)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    draw_scoreboard_block(
        &mut img,
        32,
        324,
        width - 64,
        "SENİN TAKIMIN",
        &team_own,
        my_steam_id,
    );
    draw_scoreboard_block(
        &mut img,
        32,
        552,
        width - 64,
        "RAKİP TAKIM",
        &team_opp,
        my_steam_id,
    );

    draw_text(
        &mut img,
        32,
        height - 26,
        "TRACER v2.0 · Saf Rust CS2 Analiz ve Adaptif Koçluk",
        1,
        TEXT_MUTED,
    );

    encode_png(&img)
}

/// Renders a dark-obsidian Squad Strategy & Roster PNG card (`1100x640`).
pub fn render_squad_strat_png(
    report: &SquadReport,
    strat: Option<&SquadStrat>,
) -> Result<Vec<u8>, String> {
    let width = 1100u32;
    let height = 640u32;
    let mut img = RgbaImage::from_pixel(width, height, BG_OBSIDIAN);

    fill_rect(&mut img, 0, 0, width, 6, GOLD_PRIMARY);
    fill_rect(&mut img, 32, 24, 6, 28, GOLD_PRIMARY);
    draw_text(&mut img, 48, 28, "TRACER TAKIM KOÇU", 3, GOLD_PRIMARY);

    let map_name = report
        .map_name
        .strip_prefix("de_")
        .unwrap_or(&report.map_name)
        .to_uppercase();
    draw_text(&mut img, width - 300, 34, &map_name, 2, TEXT_PRIMARY);

    // Header summary
    draw_bordered_panel(&mut img, 32, 72, width - 64, 92, SURFACE_CARD, BORDER_HAIRLINE);
    draw_text(&mut img, 52, 86, &report.name.to_uppercase(), 3, TEXT_PRIMARY);
    let wr_line = format!(
        "CT Kazanma: %{:.0}   |   T Kazanma: %{:.0}   |   İncelenen Maç: {}",
        report.ct_win_rate,
        report.t_win_rate,
        report.match_ids.len()
    );
    draw_text(&mut img, 52, 128, &wr_line, 2, CYAN_ACCENT);

    // Active Strategy card
    draw_bordered_panel(&mut img, 32, 182, 540, 412, SURFACE_CARD, BORDER_HAIRLINE);
    fill_rect(&mut img, 32, 182, 540, 3, GOLD_PRIMARY);
    if let Some(st) = strat.or_else(|| report.strats.first()) {
        draw_text(&mut img, 50, 198, "AKTİF TAKTİK PLANI", 2, GOLD_PRIMARY);
        draw_text(&mut img, 50, 226, &st.label, 2, TEXT_PRIMARY);
        let meta = format!(
            "Bölge: {} · Başarı: {}/{}",
            st.lane, st.times_worked, st.times_used
        );
        draw_text(&mut img, 50, 254, &meta, 1, TEXT_MUTED);
        draw_text(&mut img, 50, 276, &truncate_chars(&st.goal, 44), 2, GREEN_WIN);

        for (i, step) in st.steps.iter().take(5).enumerate() {
            let sy = 314 + (i as u32) * 32;
            let line = format!("{}. {}", i + 1, truncate_chars(step, 44));
            draw_text(&mut img, 50, sy, &line, 2, TEXT_PRIMARY);
        }

        if !st.assigned_roles.is_empty() {
            draw_text(&mut img, 50, 488, "ROL DAĞILIMI", 1, GOLD_PRIMARY);
            for (i, (role, player)) in st.assigned_roles.iter().take(5).enumerate() {
                let ry = 508 + (i as u32) * 18;
                let rline = format!("{} -> {}", role.label_tr(), truncate_chars(player, 24));
                draw_text(&mut img, 50, ry, &rline, 1, TEXT_MUTED);
            }
        }
    } else {
        draw_text(&mut img, 50, 220, "Kayıtlı strateji seçilmedi.", 2, TEXT_MUTED);
    }

    // Squad Roster panel
    draw_bordered_panel(&mut img, 592, 182, 476, 412, SURFACE_CARD, BORDER_HAIRLINE);
    draw_text(&mut img, 610, 198, "KADRO PROFİLLERİ", 2, GOLD_PRIMARY);
    for (i, m) in report.members.iter().take(5).enumerate() {
        let ry = 236 + (i as u32) * 68;
        draw_bordered_panel(&mut img, 608, ry, 444, 58, SURFACE_ROW_ALT, BORDER_HAIRLINE);
        draw_text(
            &mut img,
            622,
            ry + 10,
            &truncate_chars(&m.name, 18),
            2,
            TEXT_PRIMARY,
        );
        draw_text(
            &mut img,
            880,
            ry + 12,
            m.recommended_role.label_tr(),
            1,
            GOLD_PRIMARY,
        );
        let stats_line = format!(
            "R2: {:.2}   ADR: {:.0}   KAST: %{:.0}   Trade: %{:.0}",
            m.avg_rating, m.avg_adr, m.avg_kast, m.trade_kill_pct
        );
        draw_text(&mut img, 622, ry + 36, &stats_line, 1, TEXT_MUTED);
    }

    draw_text(
        &mut img,
        32,
        height - 26,
        "TRACER v2.0 · Takım Sinerji & Taktik Özeti",
        1,
        TEXT_MUTED,
    );

    encode_png(&img)
}

pub fn post_match_report(
    webhook_url: &str,
    record: &MatchRecord,
    my_steam_id: &str,
) -> Result<(), String> {
    let png = render_match_scorecard_png(record, my_steam_id)?;
    let me = record.player_by_steam_id(my_steam_id);
    let my_side = me.map(|p| p.start_team).unwrap_or(TeamSide::CT);
    let (my_score, opp_score) = record.team_scores_for_start_side(my_side);
    let outcome = if my_score > opp_score {
        "Galibiyet"
    } else if my_score < opp_score {
        "Mağlubiyet"
    } else {
        "Beraberlik"
    };

    let summary = if let Some(p) = me {
        format!(
            "**TRACER Maç Raporu — {} ({my_score}:{opp_score} {outcome})**\nOyuncu: `{}` · K/D/A: `{}/{}/{}` · Rating 2.1: `{:.2}` · ADR: `{:.1}` · KAST: `%{:.0}`",
            record.display_map(),
            p.name,
            p.kills,
            p.deaths,
            p.assists,
            p.rating_2_1,
            p.adr,
            p.kast_pct
        )
    } else {
        format!(
            "**TRACER Maç Raporu — {} ({my_score}:{opp_score} {outcome})**",
            record.display_map()
        )
    };

    post_webhook_with_png(webhook_url, &summary, &png, "tracer-match.png")
}

pub fn post_squad_report(
    webhook_url: &str,
    report: &SquadReport,
    strat: Option<&SquadStrat>,
) -> Result<(), String> {
    let png = render_squad_strat_png(report, strat)?;
    let strat_title = strat
        .or_else(|| report.strats.first())
        .map(|s| s.label.as_str())
        .unwrap_or("Genel Takım Özeti");
    let summary = format!(
        "**TRACER Takım Raporu — {} ({})**\nPlan: `{strat_title}` · CT `%{:.0}` / T `%{:.0}`",
        report.name, report.map_name, report.ct_win_rate, report.t_win_rate
    );
    post_webhook_with_png(webhook_url, &summary, &png, "tracer-squad.png")
}

pub fn post_webhook_with_png(
    webhook_url: &str,
    content_text: &str,
    png_bytes: &[u8],
    file_name: &str,
) -> Result<(), String> {
    let normalized = normalize_webhook_url(webhook_url)?;
    let safe_file_name: String = file_name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
        .collect();
    let attachment_name = if safe_file_name.is_empty() {
        "tracer-report.png".to_string()
    } else {
        safe_file_name
    };

    let boundary = format!(
        "----TRACERBoundary{}",
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(123456789)
    );

    let payload_json = serde_json::json!({
        "username": "TRACER CS2 Koç",
        "content": content_text,
    })
    .to_string();

    let mut body = Vec::with_capacity(png_bytes.len() + payload_json.len() + 512);
    body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
    body.extend_from_slice(
        b"Content-Disposition: form-data; name=\"payload_json\"\r\nContent-Type: application/json\r\n\r\n",
    );
    body.extend_from_slice(payload_json.as_bytes());
    body.extend_from_slice(b"\r\n");

    body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
    body.extend_from_slice(
        format!(
            "Content-Disposition: form-data; name=\"files[0]\"; filename=\"{attachment_name}\"\r\nContent-Type: image/png\r\n\r\n"
        )
        .as_bytes(),
    );
    body.extend_from_slice(png_bytes);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());

    let agent = Agent::config_builder()
        .max_redirects(0)
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(12)))
        .build()
        .new_agent();

    let post_url = format!("{normalized}?wait=true");
    let mut resp = agent
        .post(&post_url)
        .header("User-Agent", "TRACER-CS2/2.0")
        .header(
            "Content-Type",
            &format!("multipart/form-data; boundary={boundary}"),
        )
        .send(&body[..])
        .map_err(|e| format!("Discord webhook isteği başarısız: {e}"))?;

    let status = resp.status().as_u16();
    if (200..300).contains(&status) {
        return Ok(());
    }

    let err_body = resp.body_mut().read_to_string().unwrap_or_default();
    match status {
        400 => Err(format!("Discord rapor biçimini kabul etmedi: {err_body}")),
        401 | 403 => Err("Discord webhook yetkisi reddedildi.".to_string()),
        404 => Err("Discord webhook bulunamadı veya silinmiş.".to_string()),
        429 => Err("Discord hız sınırı uyguladı; kısa süre sonra tekrar deneyin.".to_string()),
        _ => Err(format!("Discord gönderimi başarısız (HTTP {status}).")),
    }
}

fn draw_scoreboard_block(
    img: &mut RgbaImage,
    x: u32,
    y: u32,
    w: u32,
    title: &str,
    players: &[&PlayerMatchStats],
    my_steam_id: &str,
) {
    draw_text(img, x, y, title, 2, GOLD_PRIMARY);
    let hdr_y = y + 22;
    draw_bordered_panel(img, x, hdr_y, w, 24, SURFACE_CARD, BORDER_HAIRLINE);
    draw_text(img, x + 14, hdr_y + 7, "OYUNCU", 1, TEXT_MUTED);
    draw_text(img, x + 360, hdr_y + 7, "ROL", 1, TEXT_MUTED);
    draw_text(img, x + 480, hdr_y + 7, "K / D / A", 1, TEXT_MUTED);
    draw_text(img, x + 630, hdr_y + 7, "ADR", 1, TEXT_MUTED);
    draw_text(img, x + 735, hdr_y + 7, "HS%", 1, TEXT_MUTED);
    draw_text(img, x + 835, hdr_y + 7, "KAST%", 1, TEXT_MUTED);
    draw_text(img, x + 950, hdr_y + 7, "RATİNG", 1, TEXT_MUTED);

    for (idx, p) in players.iter().take(5).enumerate() {
        let ry = hdr_y + 26 + (idx as u32) * 32;
        let is_me = !my_steam_id.is_empty() && p.steam_id == my_steam_id;
        let row_bg = if is_me {
            SURFACE_HIGHLIGHT
        } else if idx % 2 == 0 {
            SURFACE_CARD
        } else {
            SURFACE_ROW_ALT
        };
        let border = if is_me { GOLD_PRIMARY } else { BORDER_HAIRLINE };
        draw_bordered_panel(img, x, ry, w, 30, row_bg, border);
        if is_me {
            fill_rect(img, x, ry, 4, 30, GOLD_PRIMARY);
        }

        draw_text(
            img,
            x + 14,
            ry + 8,
            &truncate_chars(&p.name, 20),
            2,
            if is_me { GOLD_PRIMARY } else { TEXT_PRIMARY },
        );
        draw_text(img, x + 360, ry + 10, p.role.label_tr(), 1, TEXT_MUTED);
        draw_text(
            img,
            x + 480,
            ry + 8,
            &format!("{}/{}/{}", p.kills, p.deaths, p.assists),
            2,
            TEXT_PRIMARY,
        );
        draw_text(img, x + 630, ry + 8, &format!("{:.1}", p.adr), 2, TEXT_PRIMARY);
        draw_text(img, x + 735, ry + 8, &format!("%{:.0}", p.hs_pct), 2, CYAN_ACCENT);
        draw_text(
            img,
            x + 835,
            ry + 8,
            &format!("%{:.0}", p.kast_pct),
            2,
            pct_color(p.kast_pct),
        );
        draw_text(
            img,
            x + 950,
            ry + 8,
            &format!("{:.2}", p.rating_2_1),
            2,
            rating_color(p.rating_2_1),
        );
    }
}

fn encode_png(img: &RgbaImage) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let mut cursor = Cursor::new(&mut out);
    img.write_to(&mut cursor, ImageFormat::Png)
        .map_err(|e| format!("PNG kodlama hatası: {e}"))?;
    Ok(out)
}

fn source_label_tr(source: crate::model::MatchSource) -> &'static str {
    match source {
        crate::model::MatchSource::LocalDemo => "Yerel Demo",
        crate::model::MatchSource::SteamGcpd => "Steam Rekabetçi",
        crate::model::MatchSource::Faceit => "FACEIT",
    }
}

fn rating_color(r: f32) -> Rgba<u8> {
    if r >= 1.15 {
        GREEN_WIN
    } else if r >= 0.95 {
        GOLD_PRIMARY
    } else {
        RED_LOSS
    }
}

fn pct_color(v: f32) -> Rgba<u8> {
    if v >= 75.0 {
        GREEN_WIN
    } else if v >= 62.0 {
        AMBER_WARN
    } else {
        RED_LOSS
    }
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    let count = s.chars().count();
    if count <= max_chars {
        return s.to_string();
    }
    let mut out: String = s.chars().take(max_chars.saturating_sub(1)).collect();
    out.push('…');
    out
}

fn fill_rect(img: &mut RgbaImage, x: u32, y: u32, w: u32, h: u32, color: Rgba<u8>) {
    let x_end = (x + w).min(img.width());
    let y_end = (y + h).min(img.height());
    for py in y..y_end {
        for px in x..x_end {
            img.put_pixel(px, py, color);
        }
    }
}

fn draw_bordered_panel(
    img: &mut RgbaImage,
    x: u32,
    y: u32,
    w: u32,
    h: u32,
    fill: Rgba<u8>,
    border: Rgba<u8>,
) {
    fill_rect(img, x, y, w, h, fill);
    if w == 0 || h == 0 {
        return;
    }
    fill_rect(img, x, y, w, 1, border);
    fill_rect(img, x, y + h - 1, w, 1, border);
    fill_rect(img, x, y, 1, h, border);
    fill_rect(img, x + w - 1, y, 1, h, border);
}

fn draw_text_centered(
    img: &mut RgbaImage,
    box_x: u32,
    y: u32,
    box_w: u32,
    text: &str,
    scale: u32,
    color: Rgba<u8>,
) {
    let chars = text.chars().count() as u32;
    let total_w = chars * 6 * scale;
    let start_x = if box_w > total_w {
        box_x + (box_w - total_w) / 2
    } else {
        box_x
    };
    draw_text(img, start_x, y, text, scale, color);
}

/// Crisp 5x9 pixel bitmap font renderer supporting Turkish UTF-8 & ASCII.
fn draw_text(img: &mut RgbaImage, mut x: u32, y: u32, text: &str, scale: u32, color: Rgba<u8>) {
    let s = scale.max(1);
    for ch in text.chars() {
        if x + 5 * s >= img.width() {
            break;
        }
        let rows = glyph_5x9(ch);
        for (ry, &bits) in rows.iter().enumerate() {
            for rx in 0..5u32 {
                if (bits & (1 << (4 - rx))) != 0 {
                    fill_rect(img, x + rx * s, y + (ry as u32) * s, s, s, color);
                }
            }
        }
        x += 6 * s;
    }
}

/// 5x9 pixel glyph bitmap (row 0..1 for Turkish diacritics, rows 2..8 for main glyph,
/// row 8 shared with lower descender/cedilla).
fn glyph_5x9(ch: char) -> [u8; 9] {
    match ch {
        'A' => [0b00000, 0b00000, 0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b00000],
        'B' => [0b00000, 0b00000, 0b11110, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110, 0b00000],
        'C' => [0b00000, 0b00000, 0b01110, 0b10001, 0b10000, 0b10000, 0b10001, 0b01110, 0b00000],
        'Ç' => [0b00000, 0b00000, 0b01110, 0b10001, 0b10000, 0b10000, 0b10001, 0b01110, 0b00100],
        'D' => [0b00000, 0b00000, 0b11100, 0b10010, 0b10001, 0b10001, 0b10010, 0b11100, 0b00000],
        'E' => [0b00000, 0b00000, 0b11111, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111, 0b00000],
        'F' => [0b00000, 0b00000, 0b11111, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000, 0b00000],
        'G' => [0b00000, 0b00000, 0b01110, 0b10000, 0b10111, 0b10001, 0b10001, 0b01110, 0b00000],
        'Ğ' => [0b01110, 0b00000, 0b01110, 0b10000, 0b10111, 0b10001, 0b10001, 0b01110, 0b00000],
        'H' => [0b00000, 0b00000, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001, 0b00000],
        'I' => [0b00000, 0b00000, 0b01110, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110, 0b00000],
        'İ' => [0b00100, 0b00000, 0b01110, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110, 0b00000],
        'J' => [0b00000, 0b00000, 0b00111, 0b00010, 0b00010, 0b10010, 0b10010, 0b01100, 0b00000],
        'K' => [0b00000, 0b00000, 0b10001, 0b10010, 0b11100, 0b10010, 0b10001, 0b10001, 0b00000],
        'L' => [0b00000, 0b00000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111, 0b00000],
        'M' => [0b00000, 0b00000, 0b10001, 0b11011, 0b10101, 0b10001, 0b10001, 0b10001, 0b00000],
        'N' => [0b00000, 0b00000, 0b10001, 0b11001, 0b10101, 0b10011, 0b10001, 0b10001, 0b00000],
        'O' => [0b00000, 0b00000, 0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110, 0b00000],
        'Ö' => [0b01010, 0b00000, 0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110, 0b00000],
        'P' => [0b00000, 0b00000, 0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b00000],
        'Q' => [0b00000, 0b00000, 0b01110, 0b10001, 0b10001, 0b10101, 0b10010, 0b01101, 0b00000],
        'R' => [0b00000, 0b00000, 0b11110, 0b10001, 0b10001, 0b11110, 0b10010, 0b10001, 0b00000],
        'S' => [0b00000, 0b00000, 0b01111, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110, 0b00000],
        'Ş' => [0b00000, 0b00000, 0b01111, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110, 0b00100],
        'T' => [0b00000, 0b00000, 0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00000],
        'U' => [0b00000, 0b00000, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110, 0b00000],
        'Ü' => [0b01010, 0b00000, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110, 0b00000],
        'V' => [0b00000, 0b00000, 0b10001, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100, 0b00000],
        'W' => [0b00000, 0b00000, 0b10001, 0b10001, 0b10001, 0b10101, 0b11011, 0b10001, 0b00000],
        'X' => [0b00000, 0b00000, 0b10001, 0b01010, 0b00100, 0b00100, 0b01010, 0b10001, 0b00000],
        'Y' => [0b00000, 0b00000, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100, 0b00000],
        'Z' => [0b00000, 0b00000, 0b11111, 0b00010, 0b00100, 0b01000, 0b10000, 0b11111, 0b00000],
        'a' => [0b00000, 0b00000, 0b00000, 0b01110, 0b00001, 0b01111, 0b10001, 0b01111, 0b00000],
        'b' => [0b00000, 0b00000, 0b10000, 0b10000, 0b11110, 0b10001, 0b10001, 0b11110, 0b00000],
        'c' => [0b00000, 0b00000, 0b00000, 0b01110, 0b10000, 0b10000, 0b10001, 0b01110, 0b00000],
        'ç' => [0b00000, 0b00000, 0b00000, 0b01110, 0b10000, 0b10000, 0b10001, 0b01110, 0b00100],
        'd' => [0b00000, 0b00000, 0b00001, 0b00001, 0b01111, 0b10001, 0b10001, 0b01111, 0b00000],
        'e' => [0b00000, 0b00000, 0b00000, 0b01110, 0b10001, 0b11111, 0b10000, 0b01110, 0b00000],
        'f' => [0b00000, 0b00000, 0b00110, 0b01000, 0b11100, 0b01000, 0b01000, 0b01000, 0b00000],
        'g' => [0b00000, 0b00000, 0b00000, 0b01111, 0b10001, 0b01111, 0b00001, 0b01110, 0b00000],
        'ğ' => [0b01110, 0b00000, 0b00000, 0b01111, 0b10001, 0b01111, 0b00001, 0b01110, 0b00000],
        'h' => [0b00000, 0b00000, 0b10000, 0b10000, 0b11110, 0b10001, 0b10001, 0b10001, 0b00000],
        'i' => [0b00000, 0b00100, 0b00000, 0b01100, 0b00100, 0b00100, 0b00100, 0b01110, 0b00000],
        'ı' => [0b00000, 0b00000, 0b00000, 0b01100, 0b00100, 0b00100, 0b00100, 0b01110, 0b00000],
        'j' => [0b00000, 0b00010, 0b00000, 0b00110, 0b00010, 0b00010, 0b10010, 0b01100, 0b00000],
        'k' => [0b00000, 0b00000, 0b10000, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b00000],
        'l' => [0b00000, 0b00000, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110, 0b00000],
        'm' => [0b00000, 0b00000, 0b00000, 0b11010, 0b10101, 0b10101, 0b10001, 0b10001, 0b00000],
        'n' => [0b00000, 0b00000, 0b00000, 0b11110, 0b10001, 0b10001, 0b10001, 0b10001, 0b00000],
        'o' => [0b00000, 0b00000, 0b00000, 0b01110, 0b10001, 0b10001, 0b10001, 0b01110, 0b00000],
        'ö' => [0b01010, 0b00000, 0b00000, 0b01110, 0b10001, 0b10001, 0b10001, 0b01110, 0b00000],
        'p' => [0b00000, 0b00000, 0b00000, 0b11110, 0b10001, 0b11110, 0b10000, 0b10000, 0b00000],
        'q' => [0b00000, 0b00000, 0b00000, 0b01111, 0b10001, 0b01111, 0b00001, 0b00001, 0b00000],
        'r' => [0b00000, 0b00000, 0b00000, 0b10110, 0b11001, 0b10000, 0b10000, 0b10000, 0b00000],
        's' => [0b00000, 0b00000, 0b00000, 0b01111, 0b10000, 0b01110, 0b00001, 0b11110, 0b00000],
        'ş' => [0b00000, 0b00000, 0b00000, 0b01111, 0b10000, 0b01110, 0b00001, 0b11110, 0b00100],
        't' => [0b00000, 0b00000, 0b01000, 0b11100, 0b01000, 0b01000, 0b01001, 0b00110, 0b00000],
        'u' => [0b00000, 0b00000, 0b00000, 0b10001, 0b10001, 0b10001, 0b10001, 0b01111, 0b00000],
        'ü' => [0b01010, 0b00000, 0b00000, 0b10001, 0b10001, 0b10001, 0b10001, 0b01111, 0b00000],
        'v' => [0b00000, 0b00000, 0b00000, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100, 0b00000],
        'w' => [0b00000, 0b00000, 0b00000, 0b10001, 0b10001, 0b10101, 0b11011, 0b10001, 0b00000],
        'x' => [0b00000, 0b00000, 0b00000, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b00000],
        'y' => [0b00000, 0b00000, 0b00000, 0b10001, 0b10001, 0b01111, 0b00001, 0b01110, 0b00000],
        'z' => [0b00000, 0b00000, 0b00000, 0b11111, 0b00010, 0b00100, 0b01000, 0b11111, 0b00000],
        '0' => [0b00000, 0b00000, 0b01110, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110, 0b00000],
        '1' => [0b00000, 0b00000, 0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b01110, 0b00000],
        '2' => [0b00000, 0b00000, 0b01110, 0b10001, 0b00010, 0b00100, 0b01000, 0b11111, 0b00000],
        '3' => [0b00000, 0b00000, 0b11110, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110, 0b00000],
        '4' => [0b00000, 0b00000, 0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00000],
        '5' => [0b00000, 0b00000, 0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b11110, 0b00000],
        '6' => [0b00000, 0b00000, 0b01110, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110, 0b00000],
        '7' => [0b00000, 0b00000, 0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b00000],
        '8' => [0b00000, 0b00000, 0b01110, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110, 0b00000],
        '9' => [0b00000, 0b00000, 0b01110, 0b10001, 0b01111, 0b00001, 0b00001, 0b01110, 0b00000],
        ' ' => [0; 9],
        '.' => [0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b00100, 0b00000],
        ',' => [0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b00100, 0b00100, 0b01000],
        ':' => [0b00000, 0b00000, 0b00000, 0b00100, 0b00000, 0b00000, 0b00100, 0b00000, 0b00000],
        ';' => [0b00000, 0b00000, 0b00000, 0b00100, 0b00000, 0b00000, 0b00100, 0b00100, 0b01000],
        '/' => [0b00000, 0b00000, 0b00001, 0b00010, 0b00100, 0b00100, 0b01000, 0b10000, 0b00000],
        '-' | '–' | '—' => [0b00000, 0b00000, 0b00000, 0b00000, 0b01110, 0b00000, 0b00000, 0b00000, 0b00000],
        '+' => [0b00000, 0b00000, 0b00000, 0b00100, 0b01110, 0b00100, 0b00000, 0b00000, 0b00000],
        '%' => [0b00000, 0b00000, 0b11001, 0b11010, 0b00100, 0b00100, 0b01011, 0b10011, 0b00000],
        '|' => [0b00000, 0b00000, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00000],
        '·' => [0b00000, 0b00000, 0b00000, 0b00000, 0b00100, 0b00000, 0b00000, 0b00000, 0b00000],
        '(' => [0b00000, 0b00000, 0b00010, 0b00100, 0b00100, 0b00100, 0b00100, 0b00010, 0b00000],
        ')' => [0b00000, 0b00000, 0b01000, 0b00100, 0b00100, 0b00100, 0b00100, 0b01000, 0b00000],
        '[' => [0b00000, 0b00000, 0b01100, 0b01000, 0b01000, 0b01000, 0b01000, 0b01100, 0b00000],
        ']' => [0b00000, 0b00000, 0b00110, 0b00010, 0b00010, 0b00010, 0b00010, 0b00110, 0b00000],
        '!' => [0b00000, 0b00000, 0b00100, 0b00100, 0b00100, 0b00100, 0b00000, 0b00100, 0b00000],
        '?' => [0b00000, 0b00000, 0b01110, 0b10001, 0b00010, 0b00100, 0b00000, 0b00100, 0b00000],
        '$' => [0b00000, 0b00100, 0b01111, 0b10100, 0b01110, 0b00101, 0b11110, 0b00100, 0b00000],
        '#' => [0b00000, 0b00000, 0b01010, 0b11111, 0b01010, 0b11111, 0b01010, 0b00000, 0b00000],
        '&' => [0b00000, 0b00000, 0b01100, 0b10010, 0b01100, 0b10010, 0b10001, 0b01110, 0b00000],
        '>' => [0b00000, 0b00000, 0b10000, 0b01000, 0b00100, 0b01000, 0b10000, 0b00000, 0b00000],
        '<' => [0b00000, 0b00000, 0b00001, 0b00010, 0b00100, 0b00010, 0b00001, 0b00000, 0b00000],
        '_' => [0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b11111, 0b00000],
        '…' => [0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b10101, 0b00000],
        _ => [0b00000, 0b00000, 0b01110, 0b10001, 0b00110, 0b00000, 0b00100, 0b00000, 0b00000],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{AimMechanics, MatchSource, PlayerRole};

    #[test]
    fn validates_discord_webhook_urls() {
        let valid = normalize_webhook_url(
            "https://discordapp.com/api/v10/webhooks/123456789012345678/abcdefghijklmnopqrstuvwxyz123456/",
        )
        .unwrap();
        assert_eq!(
            valid,
            "https://discord.com/api/webhooks/123456789012345678/abcdefghijklmnopqrstuvwxyz123456"
        );
        assert!(normalize_webhook_url("http://discord.com/api/webhooks/123/abc").is_err());
        assert!(normalize_webhook_url("https://evil.com/api/webhooks/123456789012345678/abcdefghij1234567890").is_err());
    }

    #[test]
    fn renders_valid_match_and_squad_png_scorecards() {
        let sample_player = |sid: &str, name: &str, team: TeamSide, rating: f32| PlayerMatchStats {
            steam_id: sid.into(),
            name: name.into(),
            start_team: team,
            kills: 24,
            deaths: 14,
            assists: 6,
            adr: 92.4,
            kast_pct: 80.0,
            hs_pct: 54.0,
            rating_2_1: rating,
            role: PlayerRole::Entry,
            aim: AimMechanics {
                counter_strafe_pct: 84.0,
                median_ttd_ms: 245.0,
                ..Default::default()
            },
            ..Default::default()
        };

        let record = MatchRecord {
            id: "test_match_1".into(),
            map_name: "de_mirage".into(),
            source: MatchSource::LocalDemo,
            duration_secs: 2100.0,
            tick_rate: 64.0,
            ct_score: 13,
            t_score: 7,
            players: vec![
                sample_player("76561198000000001", "ŞahinTR_ğüşöç", TeamSide::CT, 1.32),
                sample_player("76561198000000002", "Alpha", TeamSide::CT, 1.05),
                sample_player("76561198000000003", "Bravo", TeamSide::T, 0.88),
            ],
            ..Default::default()
        };

        let png = render_match_scorecard_png(&record, "76561198000000001").unwrap();
        assert!(png.len() > 2000);
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");

        let squad = SquadReport {
            id: "sq1".into(),
            name: "TRACER Beşlisi".into(),
            map_name: "de_inferno".into(),
            match_ids: vec!["m1".into(), "m2".into()],
            ct_win_rate: 62.0,
            t_win_rate: 55.0,
            strats: vec![SquadStrat {
                id: "st1".into(),
                map_name: "de_inferno".into(),
                label: "Banana Hızlı Kontrol + B Split".into(),
                lane: "Banana".into(),
                goal: "Car kontrolünü alıp geç B execute kurmak".into(),
                steps: vec![
                    "Car molotov + Anti-flash".into(),
                    "Coffins ve CT smoke".into(),
                ],
                assigned_roles: vec![(PlayerRole::Entry, "ŞahinTR".into())],
                times_used: 4,
                times_worked: 3,
            }],
            ..Default::default()
        };

        let squad_png = render_squad_strat_png(&squad, None).unwrap();
        assert!(squad_png.len() > 2000);
        assert_eq!(&squad_png[..8], b"\x89PNG\r\n\x1a\n");
    }
}
