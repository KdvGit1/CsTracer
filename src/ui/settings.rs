use crate::theme::{
    self, ACCENT_GOLD, BG_WELL, BORDER, CT_BLUE, GOOD, TEXT_DIM, TEXT_PRIMARY, TEXT_SECONDARY,
    WARN,
};
use crate::ui::{UiAction, UiContext, UiState};
use eframe::egui::{self, Align, ComboBox, Layout, Slider, TextEdit, Ui};

pub fn render(
    ui: &mut Ui,
    state: &mut UiState,
    uctx: &UiContext<'_>,
    actions: &mut Vec<UiAction>,
) {
    if !state.settings_ui.synced_from_settings {
        state.settings_ui.draft = uctx.settings.clone();
        state.settings_ui.synced_from_settings = true;
    }

    // Top Save / Reload Bar
    theme::compact_card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            ui.label(theme::ui_text("Uygulama ve Entegrasyon Ayarları", 14.5, TEXT_PRIMARY).strong());
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if theme::accent_button(ui, "Ayarları Kaydet").clicked() {
                    actions.push(UiAction::SaveSettings(state.settings_ui.draft.clone()));
                }
                if theme::subtle_button(ui, "Değişiklikleri Geri Al").clicked() {
                    state.settings_ui.draft = uctx.settings.clone();
                }
            });
        });
    });

    ui.add_space(10.0);

    // 1. Player Identity & General Preferences
    theme::card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        theme::section_header(
            ui,
            "Oyuncu Kimliği & Genel Tercihler",
            Some("Ana profil SteamID ve masaüstü davranışı"),
        );
        ui.add_space(8.0);

        ui.horizontal_wrapped(|ui| {
            ui.label(theme::ui_text("Oyuncu Adı:", 12.0, TEXT_SECONDARY));
            ui.add(
                TextEdit::singleline(&mut state.settings_ui.draft.player_name)
                    .hint_text("Örn: KDV")
                    .desired_width(160.0),
            );

            ui.add_space(8.0);
            ui.label(theme::ui_text("SteamID64:", 12.0, TEXT_SECONDARY));
            ui.add(
                TextEdit::singleline(&mut state.settings_ui.draft.player_steam_id)
                    .hint_text("7656119...")
                    .desired_width(190.0),
            );

            if let Some(m) = uctx.selected_match {
                ComboBox::from_id_salt("settings_pick_player_combo")
                    .width(175.0)
                    .selected_text("Maçtan Oyuncu Seç")
                    .show_ui(ui, |ui| {
                        for p in &m.players {
                            let lbl = format!("{} ({})", p.name, p.steam_id);
                            if ui
                                .selectable_label(
                                    state.settings_ui.draft.player_steam_id == p.steam_id,
                                    lbl,
                                )
                                .clicked()
                            {
                                state.settings_ui.draft.player_steam_id = p.steam_id.clone();
                                state.settings_ui.draft.player_name = p.name.clone();
                            }
                        }
                    });
            }
        });

        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(
                &mut state.settings_ui.draft.minimize_to_tray,
                "Kapatınca sistem tepsisine küçült",
            );
            ui.add_space(12.0);
            ui.checkbox(
                &mut state.settings_ui.draft.auto_analyze_demos,
                "Yeni demoları otomatik analiz et",
            );
        });

        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.label(theme::ui_text("Demo Saklama Limiti:", 12.0, TEXT_SECONDARY));
            ui.add(
                Slider::new(&mut state.settings_ui.draft.demo_retention_limit, 3..=50)
                    .suffix(" maç"),
            );
        });
    });

    ui.add_space(10.0);

    // 2. CS2 Path & Live GSI
    theme::card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        theme::section_header(
            ui,
            "CS2 Yolu & Canlı GSI Sunucusu",
            Some(uctx.gsi_status_text),
        );
        ui.add_space(8.0);

        ui.horizontal_wrapped(|ui| {
            ui.label(theme::ui_text("CS2 Klasör Yolu (Opsiyonel):", 12.0, TEXT_SECONDARY));
            ui.add(
                TextEdit::singleline(&mut state.settings_ui.draft.cs2_path_override)
                    .hint_text(r"C:\Program Files (x86)\Steam\steamapps\common\Counter-Strike Global Offensive")
                    .desired_width(360.0),
            );
        });
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            ui.label(theme::ui_text("GSI Dinleme Portu:", 12.0, TEXT_SECONDARY));
            ui.add(
                egui::DragValue::new(&mut state.settings_ui.draft.gsi_port)
                    .range(1024..=65535),
            );
            ui.add_space(8.0);
            if theme::accent_button(ui, "GSI .cfg Kur").clicked() {
                actions.push(UiAction::SaveSettings(state.settings_ui.draft.clone()));
                actions.push(UiAction::InstallGsi);
            }
        });
    });

    ui.add_space(10.0);

    // 3. Demo Watch Folders
    theme::card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            theme::section_header(
                ui,
                "Demo İzleme Klasörleri",
                Some("CS2 replays/ ve özel klasörler"),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if theme::subtle_button(ui, "Şimdi Tara").clicked() {
                    actions.push(UiAction::ScanLocalDemos);
                }
            });
        });
        ui.add_space(8.0);

        let mut remove_idx: Option<usize> = None;
        for (i, dir) in state.settings_ui.draft.demo_watch_dirs.iter().enumerate() {
            ui.horizontal(|ui| {
                ui.label(theme::mono_text(dir, 11.5, TEXT_PRIMARY));
                if theme::danger_button(ui, "Kaldır").clicked() {
                    remove_idx = Some(i);
                }
            });
        }
        if let Some(idx) = remove_idx {
            state.settings_ui.draft.demo_watch_dirs.remove(idx);
        }

        if state.settings_ui.draft.demo_watch_dirs.is_empty() {
            ui.label(theme::ui_text(
                "Ek özel klasör tanımlanmadı (varsayılan CS2 replays + data/recent_demos taranır).",
                11.5,
                TEXT_DIM,
            ));
        }

        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.add(
                TextEdit::singleline(&mut state.settings_ui.new_watch_dir)
                    .hint_text(r"D:\CS2Demos")
                    .desired_width(300.0),
            );
            if theme::subtle_button(ui, "Klasör Ekle").clicked() {
                let trimmed = state.settings_ui.new_watch_dir.trim();
                if !trimmed.is_empty()
                    && !state
                        .settings_ui
                        .draft
                        .demo_watch_dirs
                        .iter()
                        .any(|d| d == trimmed)
                {
                    state
                        .settings_ui
                        .draft
                        .demo_watch_dirs
                        .push(trimmed.to_owned());
                    state.settings_ui.new_watch_dir.clear();
                }
            }
        });
    });

    ui.add_space(10.0);

    // 4. Steam GCPD, FACEIT & DPAPI-Encrypted Secrets
    theme::card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            theme::section_header(
                ui,
                "Steam GCPD, FACEIT & Şifreli Anahtarlar (Windows DPAPI)",
                Some("Anahtarlar şifrelenerek saklanır; asla düz metin geri gösterilmez"),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if theme::subtle_button(ui, "FACEIT Eşitle").clicked() {
                    actions.push(UiAction::SyncFaceit);
                }
                if theme::subtle_button(ui, "Steam GCPD Eşitle").clicked() {
                    actions.push(UiAction::SyncSteam);
                }
            });
        });
        ui.add_space(8.0);

        ui.horizontal_wrapped(|ui| {
            ui.label(theme::ui_text("FACEIT Kullanıcı Adı:", 12.0, TEXT_SECONDARY));
            ui.add(
                TextEdit::singleline(&mut state.settings_ui.draft.faceit_nickname)
                    .hint_text("nickname")
                    .desired_width(150.0),
            );
            ui.add_space(8.0);
            ui.label(theme::ui_text("SteamID64:", 12.0, TEXT_SECONDARY));
            ui.add(
                TextEdit::singleline(&mut state.settings_ui.draft.steam_id_64)
                    .hint_text("7656119...")
                    .desired_width(165.0),
            );
        });
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            ui.label(theme::ui_text("Steam AuthCode:", 12.0, TEXT_SECONDARY));
            ui.add(
                TextEdit::singleline(&mut state.settings_ui.draft.steam_auth_code)
                    .hint_text("XXXX-XXXXX-XXXX")
                    .desired_width(150.0),
            );
            ui.add_space(8.0);
            ui.label(theme::ui_text("Bilinen ShareCode:", 12.0, TEXT_SECONDARY));
            ui.add(
                TextEdit::singleline(&mut state.settings_ui.draft.steam_known_share_code)
                    .hint_text("CSGO-xxxxx-xxxxx-...")
                    .desired_width(210.0),
            );
        });

        ui.add_space(10.0);
        theme::hairline_h(ui);
        ui.add_space(8.0);

        // Password-masked DPAPI secret fields
        secret_row(
            ui,
            "FACEIT API Key",
            "faceit_api_key",
            &mut state.settings_ui.faceit_api_key,
            &mut state.settings_ui.secret_saved_flags[0],
            actions,
        );
        secret_row(
            ui,
            "FACEIT Downloads Token",
            "faceit_downloads_token",
            &mut state.settings_ui.faceit_downloads_token,
            &mut state.settings_ui.secret_saved_flags[1],
            actions,
        );
        secret_row(
            ui,
            "Steam GCPD Cookie",
            "steam_gcpd_cookie",
            &mut state.settings_ui.steam_gcpd_cookie,
            &mut state.settings_ui.secret_saved_flags[2],
            actions,
        );
        secret_row(
            ui,
            "Steam Web API Key",
            "steam_web_api_key",
            &mut state.settings_ui.steam_web_api_key,
            &mut state.settings_ui.secret_saved_flags[3],
            actions,
        );
    });

    ui.add_space(10.0);

    // 5. Discord Webhook & Diagnostics Strip
    theme::card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        theme::section_header(ui, "Discord Webhook & Sistem Tanılama", None);
        ui.add_space(8.0);

        ui.horizontal_wrapped(|ui| {
            ui.label(theme::ui_text("Webhook URL:", 12.0, TEXT_SECONDARY));
            ui.add(
                TextEdit::singleline(&mut state.settings_ui.draft.discord_webhook_url)
                    .password(true)
                    .hint_text("https://discord.com/api/webhooks/...")
                    .desired_width(340.0),
            );
            ui.checkbox(
                &mut state.settings_ui.draft.discord_auto_post,
                "Maç sonrası otomatik gönder",
            );
            if theme::subtle_button(ui, "Test Gönder").clicked() {
                actions.push(UiAction::SaveSettings(state.settings_ui.draft.clone()));
                actions.push(UiAction::SendDiscordTest);
            }
        });

        ui.add_space(10.0);
        theme::hairline_h(ui);
        ui.add_space(8.0);

        ui.horizontal_wrapped(|ui| {
            theme::mono_badge(
                ui,
                &format!("RAM: {:.1} MB", uctx.ram_mb),
                CT_BLUE,
                BG_WELL,
            );
            theme::mono_badge(
                ui,
                &format!("Analiz Edilmiş Maç: {}", uctx.matches.len()),
                TEXT_PRIMARY,
                BG_WELL,
            );
            theme::mono_badge(
                ui,
                &format!("Keşfedilen Demo: {}", uctx.discovered_demos.len()),
                TEXT_SECONDARY,
                BG_WELL,
            );
            theme::mono_badge(
                ui,
                &format!("Kayıtlı Takım: {}", uctx.squad_reports.len()),
                ACCENT_GOLD,
                BG_WELL,
            );
            theme::mono_badge(ui, "TRACER v2.0 PURE RUST", WARN, BG_WELL);

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if theme::danger_button(ui, "Uygulamadan Çık").clicked() {
                    actions.push(UiAction::Quit);
                }
            });
        });
    });
}

fn secret_row(
    ui: &mut Ui,
    label: &str,
    secret_key: &str,
    buf: &mut String,
    saved_flag: &mut bool,
    actions: &mut Vec<UiAction>,
) {
    ui.horizontal_wrapped(|ui| {
        ui.allocate_ui_with_layout(egui::vec2(180.0, 22.0), Layout::left_to_right(Align::Center), |ui| {
            ui.label(theme::ui_text(label, 12.0, TEXT_PRIMARY));
        });
        ui.add(
            TextEdit::singleline(buf)
                .password(true)
                .hint_text("Yeni anahtar girin (kayıtlıysa boş bırakın)")
                .desired_width(290.0),
        );
        let can_save = !buf.trim().is_empty();
        if ui
            .add_enabled(
                can_save,
                egui::Button::new(theme::ui_text("DPAPI Kaydet", 11.5, ACCENT_GOLD))
                    .fill(theme::with_alpha(ACCENT_GOLD, 22))
                    .stroke(egui::Stroke::new(
                        1.0,
                        if can_save { ACCENT_GOLD } else { BORDER },
                    ))
                    .corner_radius(egui::CornerRadius::same(4)),
            )
            .clicked()
        {
            actions.push(UiAction::SaveSecret(secret_key.to_owned(), buf.trim().to_owned()));
            buf.clear();
            *saved_flag = true;
        }
        if *saved_flag {
            theme::badge(
                ui,
                "Şifreli Kaydedildi",
                GOOD,
                theme::with_alpha(GOOD, 22),
            );
        } else {
            ui.label(theme::ui_text("Maskeli", 10.5, TEXT_DIM));
        }
    });
    ui.add_space(4.0);
}
