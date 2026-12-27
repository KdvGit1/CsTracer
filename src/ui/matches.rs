use crate::model::MatchSource;
use crate::theme::{
    self, ACCENT_GOLD, BG_WELL, CT_BLUE, DANGER, GOOD, TEXT_DIM, TEXT_PRIMARY, TEXT_SECONDARY,
    T_SAND,
};
use crate::ui::{AnalysisSubTab, MatchResultFilter, NavTab, UiAction, UiContext, UiState};
use eframe::egui::{self, Align, ComboBox, Grid, Layout, Stroke, Ui};
use std::collections::BTreeSet;
use std::path::PathBuf;

pub fn render(
    ui: &mut Ui,
    state: &mut UiState,
    uctx: &UiContext<'_>,
    actions: &mut Vec<UiAction>,
) {
    // 1. Drop-Zone & External Sync Bar
    theme::card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            ui.vertical(|ui| {
                ui.label(theme::ui_text("Demo İçe Aktarma & Eşitleme", 14.0, TEXT_PRIMARY).strong());
                ui.label(theme::ui_text(
                    "Herhangi bir .dem dosyasını pencereye sürükleyip bırakın veya yerel klasörlerden tarayın.",
                    12.0,
                    TEXT_SECONDARY,
                ));
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if theme::subtle_button(ui, "FACEIT Eşitle").clicked() {
                    actions.push(UiAction::SyncFaceit);
                }
                if theme::subtle_button(ui, "Steam GCPD Eşitle").clicked() {
                    actions.push(UiAction::SyncSteam);
                }
                if theme::subtle_button(ui, "Yeniden Tara").clicked() {
                    actions.push(UiAction::ScanLocalDemos);
                }
                if theme::accent_button(ui, "+ .dem Dosyası Seç").clicked() {
                    actions.push(UiAction::OpenDemoDialog);
                }
            });
        });

        ui.add_space(6.0);
        theme::hairline_h(ui);
        ui.add_space(6.0);

        // Quick external sync readiness summary
        ui.horizontal_wrapped(|ui| {
            let steam_ok = !uctx.settings.steam_id_64.is_empty()
                && !uctx.settings.steam_auth_code.is_empty();
            let faceit_ok = !uctx.settings.faceit_nickname.is_empty();
            theme::badge(
                ui,
                if steam_ok {
                    "Steam GCPD: Hazır"
                } else {
                    "Steam GCPD: Ayar Gerekli"
                },
                if steam_ok { GOOD } else { TEXT_DIM },
                BG_WELL,
            );
            let faceit_lbl = if faceit_ok {
                format!("FACEIT: {}", uctx.settings.faceit_nickname)
            } else {
                "FACEIT: Ayar Gerekli".to_owned()
            };
            theme::badge(
                ui,
                &faceit_lbl,
                if faceit_ok { CT_BLUE } else { TEXT_DIM },
                BG_WELL,
            );
            if !steam_ok || !faceit_ok {
                if theme::subtle_button(ui, "Bağlantı Ayarlarına Git").clicked() {
                    state.active_tab = NavTab::Settings;
                }
            }
        });
    });

    ui.add_space(10.0);

    // 2. Filter Bar
    let mut map_options: BTreeSet<String> = BTreeSet::new();
    for m in uctx.matches {
        map_options.insert(m.map_name.clone());
    }

    theme::compact_card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            ui.label(theme::ui_text("Ara:", 12.0, TEXT_SECONDARY));
            ui.add(
                egui::TextEdit::singleline(&mut state.matches_ui.search_query)
                    .hint_text("Harita, dosya adı veya ID...")
                    .desired_width(210.0),
            );

            ui.add_space(6.0);
            ui.label(theme::ui_text("Harita:", 12.0, TEXT_SECONDARY));
            let selected_map_label = if state.matches_ui.map_filter == "Tümü" {
                "Tümü".to_owned()
            } else {
                crate::ui::display_map_name(&state.matches_ui.map_filter)
            };
            ComboBox::from_id_salt("matches_map_filter")
                .width(140.0)
                .selected_text(selected_map_label)
                .show_ui(ui, |ui| {
                    if ui
                        .selectable_label(state.matches_ui.map_filter == "Tümü", "Tümü")
                        .clicked()
                    {
                        state.matches_ui.map_filter = "Tümü".to_owned();
                    }
                    for raw_map in &map_options {
                        let is_sel = state.matches_ui.map_filter == *raw_map;
                        if ui
                            .selectable_label(is_sel, crate::ui::display_map_name(raw_map))
                            .clicked()
                        {
                            state.matches_ui.map_filter = raw_map.clone();
                        }
                    }
                });

            ui.add_space(6.0);
            for rf in [
                MatchResultFilter::All,
                MatchResultFilter::Win,
                MatchResultFilter::Loss,
                MatchResultFilter::Draw,
            ] {
                if theme::tab_chip(ui, rf.label_tr(), state.matches_ui.result_filter == rf)
                    .clicked()
                {
                    state.matches_ui.result_filter = rf;
                }
            }
        });
    });

    ui.add_space(10.0);

    // 3. Analyzed Matches Table
    let query_lower = state.matches_ui.search_query.trim().to_lowercase();
    let filtered: Vec<_> = uctx
        .matches
        .iter()
        .filter(|m| {
            if state.matches_ui.map_filter != "Tümü" && m.map_name != state.matches_ui.map_filter {
                return false;
            }
            match state.matches_ui.result_filter {
                MatchResultFilter::All => {}
                MatchResultFilter::Win => {
                    if m.my_won != Some(true) {
                        return false;
                    }
                }
                MatchResultFilter::Loss => {
                    if m.my_won != Some(false) {
                        return false;
                    }
                }
                MatchResultFilter::Draw => {
                    if m.my_won.is_some() {
                        return false;
                    }
                }
            }
            if !query_lower.is_empty() {
                let disp = crate::ui::display_map_name(&m.map_name).to_lowercase();
                return m.file_name.to_lowercase().contains(&query_lower)
                    || m.map_name.to_lowercase().contains(&query_lower)
                    || disp.contains(&query_lower)
                    || m.id.to_lowercase().contains(&query_lower);
            }
            true
        })
        .collect();

    theme::card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            theme::section_header(
                ui,
                "Analiz Edilmiş Maçlar",
                Some(&format!("{} / {} maç gösteriliyor", filtered.len(), uctx.matches.len())),
            );
        });
        ui.add_space(8.0);

        if filtered.is_empty() {
            ui.label(theme::ui_text(
                "Filtrelerle eşleşen analiz edilmiş maç bulunamadı.",
                12.5,
                TEXT_DIM,
            ));
        } else {
            Grid::new("analyzed_matches_table")
                .num_columns(9)
                .striped(true)
                .spacing([12.0, 7.0])
                .show(ui, |ui| {
                    for h in [
                        "Sonuç", "Harita", "Kaynak", "Tarih", "Skor", "K / D", "ADR", "Rating",
                        "İşlemler",
                    ] {
                        ui.label(theme::ui_text(h, 11.0, TEXT_DIM).strong());
                    }
                    ui.end_row();

                    for entry in filtered {
                        let is_selected = uctx
                            .selected_match
                            .is_some_and(|sm| sm.id == entry.id);

                        let (wl_txt, wl_col) = match entry.my_won {
                            Some(true) => ("GALİBİYET", GOOD),
                            Some(false) => ("MAĞLUBİYET", DANGER),
                            None => ("BERABERE", TEXT_SECONDARY),
                        };
                        theme::badge(ui, wl_txt, wl_col, theme::with_alpha(wl_col, 24));

                        let map_btn = ui.add(
                            egui::Button::new(
                                theme::ui_text(
                                    crate::ui::display_map_name(&entry.map_name),
                                    12.5,
                                    if is_selected { ACCENT_GOLD } else { TEXT_PRIMARY },
                                )
                                .strong(),
                            )
                            .fill(if is_selected {
                                theme::with_alpha(ACCENT_GOLD, 22)
                            } else {
                                egui::Color32::TRANSPARENT
                            })
                            .stroke(Stroke::NONE),
                        );
                        if map_btn
                            .on_hover_text(&entry.file_name)
                            .clicked()
                        {
                            actions.push(UiAction::SelectMatch(entry.id.clone()));
                            state.active_tab = NavTab::Analysis;
                            state.analysis_sub_tab = AnalysisSubTab::Summary;
                        }

                        let (src_lbl, src_col) = match entry.source {
                            MatchSource::LocalDemo => ("Demo", TEXT_SECONDARY),
                            MatchSource::SteamGcpd => ("GCPD", CT_BLUE),
                            MatchSource::Faceit => ("FACEIT", T_SAND),
                        };
                        theme::mono_badge(ui, src_lbl, src_col, BG_WELL);

                        ui.label(theme::mono_text(
                            theme::format_unix_tr(entry.match_timestamp),
                            11.5,
                            TEXT_SECONDARY,
                        ));

                        ui.label(theme::mono_text(
                            format!("{}:{}", entry.ct_score, entry.t_score),
                            12.0,
                            TEXT_PRIMARY,
                        ));

                        let kd = match (entry.my_kills, entry.my_deaths) {
                            (Some(k), Some(d)) => format!("{k} / {d}"),
                            _ => "—".to_owned(),
                        };
                        ui.label(theme::mono_text(kd, 12.0, TEXT_PRIMARY));

                        let adr = entry
                            .my_adr
                            .map(|a| format!("{a:.1}"))
                            .unwrap_or_else(|| "—".to_owned());
                        ui.label(theme::mono_text(adr, 12.0, TEXT_SECONDARY));

                        let r_val = entry.my_rating.unwrap_or(0.0);
                        ui.label(theme::mono_text(
                            if r_val > 0.0 {
                                format!("{r_val:.2}")
                            } else {
                                "—".to_owned()
                            },
                            12.5,
                            if r_val > 0.0 {
                                theme::rating_color(r_val)
                            } else {
                                TEXT_DIM
                            },
                        ));

                        ui.horizontal(|ui| {
                            if theme::accent_button(ui, "İncele").clicked() {
                                actions.push(UiAction::SelectMatch(entry.id.clone()));
                                state.active_tab = NavTab::Analysis;
                                state.analysis_sub_tab = AnalysisSubTab::Summary;
                            }
                            if theme::subtle_button(ui, "Yenile")
                                .on_hover_text("Demoyu baştan analiz et")
                                .clicked()
                            {
                                actions.push(UiAction::ReanalyzeMatch(entry.id.clone()));
                            }
                            if theme::subtle_button(ui, "Discord")
                                .on_hover_text("Maç özetini Discord Webhook'a gönder")
                                .clicked()
                            {
                                actions.push(UiAction::SendDiscordMatch(entry.id.clone()));
                            }

                            if state.matches_ui.confirm_delete_id.as_deref()
                                == Some(entry.id.as_str())
                            {
                                if theme::danger_button(ui, "Onayla").clicked() {
                                    actions.push(UiAction::DeleteMatch(entry.id.clone()));
                                    state.matches_ui.confirm_delete_id = None;
                                }
                                if theme::subtle_button(ui, "Vazgeç").clicked() {
                                    state.matches_ui.confirm_delete_id = None;
                                }
                            } else if theme::danger_button(ui, "Sil").clicked() {
                                state.matches_ui.confirm_delete_id = Some(entry.id.clone());
                            }
                        });

                        ui.end_row();
                    }
                });
        }
    });

    ui.add_space(10.0);

    // 4. Discovered Unanalyzed Local Demos
    theme::card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            let unanalyzed_cnt = uctx.discovered_demos.iter().filter(|d| !d.analyzed).count();
            theme::section_header(
                ui,
                "Keşfedilen Yerel .dem Dosyaları",
                Some(&format!("{unanalyzed_cnt} analiz edilmemiş demo")),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.checkbox(
                    &mut state.matches_ui.show_analyzed_discovered,
                    "Analiz edilenleri de göster",
                );
            });
        });
        ui.add_space(8.0);

        let visible_demos: Vec<_> = uctx
            .discovered_demos
            .iter()
            .filter(|d| state.matches_ui.show_analyzed_discovered || !d.analyzed)
            .collect();

        if visible_demos.is_empty() {
            ui.label(theme::ui_text(
                "Bekleyen yerel demo bulunamadı. CS2 replays klasörünü veya özel izleme dizinlerini Ayarlar'dan düzenleyebilirsiniz.",
                12.0,
                TEXT_DIM,
            ));
        } else {
            Grid::new("discovered_demos_grid")
                .num_columns(5)
                .striped(true)
                .spacing([12.0, 6.0])
                .show(ui, |ui| {
                    for h in ["Dosya Adı", "Harita İpucu", "Boyut", "Değiştirilme", "İşlem"] {
                        ui.label(theme::ui_text(h, 11.0, TEXT_DIM).strong());
                    }
                    ui.end_row();

                    for demo in visible_demos {
                        ui.label(theme::mono_text(&demo.file_name, 11.5, TEXT_PRIMARY))
                            .on_hover_text(&demo.path);
                        if let Some(map) = &demo.map_hint {
                            theme::badge(
                                ui,
                                &crate::ui::display_map_name(map),
                                CT_BLUE,
                                theme::with_alpha(CT_BLUE, 22),
                            );
                        } else {
                            ui.label(theme::ui_text("—", 11.5, TEXT_DIM));
                        }
                        ui.label(theme::mono_text(
                            theme::format_bytes(demo.size_bytes),
                            11.5,
                            TEXT_SECONDARY,
                        ));
                        ui.label(theme::mono_text(
                            theme::format_unix_tr(demo.modified_unix),
                            11.5,
                            TEXT_SECONDARY,
                        ));
                        ui.horizontal(|ui| {
                            if demo.analyzed {
                                theme::badge(ui, "Analiz Edildi", GOOD, theme::with_alpha(GOOD, 20));
                            }
                            let btn_lbl = if demo.analyzed {
                                "Tekrar Analiz Et"
                            } else {
                                "Analiz Et"
                            };
                            if theme::accent_button(ui, btn_lbl).clicked() {
                                actions.push(UiAction::AnalyzeDemoFile(PathBuf::from(&demo.path)));
                            }
                        });
                        ui.end_row();
                    }
                });
        }
    });
}
