//! Settings → General: theme, fonts, text size, how the chat looks, and background behavior.

use eframe::egui::{self, Ui};

use crate::theme::*;
use crate::ui::chrome::{
    setting_row, setting_segmented, setting_select, setting_switch, settings_section,
    settings_section_title,
};
use crate::ui::select_menu::SelectOption;

use super::super::OxiApp;

/// Theme ids and bundled font pair that ship with a real semibold prose face.
const PLEX_THEME_IDS: &[&str] = &["antigravity", "zed"];
const PLEX_UI_FONT: &str = "bundled:ibm_plex_sans";
const PLEX_MONO_FONT: &str = "bundled:lilex";

impl OxiApp {
    /// Register the current font choice and rebuild egui's font atlas so the change shows
    /// immediately (theme stays as-is).
    fn apply_font_selection(&self, ctx: &egui::Context) {
        crate::theme::set_active_fonts(crate::theme::FontSelection {
            ui: self.conv.settings.ui_font.clone(),
            mono: self.conv.settings.mono_font.clone(),
        });
        crate::theme::setup_style(ctx);
    }

    pub(super) fn render_settings_appearance_panel(&mut self, ui: &mut Ui) {
        settings_section_title(ui, "General", Some("How oxi looks and behaves."));

        settings_section(ui, "Appearance", None, |ui| {
            let themes = crate::theme::available_themes();
            let current = self.conv.settings.theme_id.clone();
            let selected_theme = themes
                .iter()
                .find(|theme| theme.id == current)
                .map(|theme| theme.name.as_str())
                .unwrap_or("Default");
            let picked = setting_select(
                ui,
                "appearance_theme",
                "Theme",
                Some("Your own .json themes in the config folder's themes/ are listed too."),
                selected_theme,
                || {
                    themes
                        .iter()
                        .map(|theme| SelectOption::new(theme.name.clone(), theme.id == current))
                        .collect()
                },
            );
            if let Some(theme_id) = picked
                .and_then(|i| themes.get(i))
                .map(|theme| theme.id.clone())
                .filter(|id| id != &current)
            {
                // Antigravity and Zed pair with IBM Plex Sans (real semibold) + Lilex when
                // fonts are untouched; leaving both restores the default pair.
                let settings = &mut self.conv.settings;
                let fonts = (settings.ui_font.as_str(), settings.mono_font.as_str());
                let next_uses_plex = PLEX_THEME_IDS.contains(&theme_id.as_str());
                let cur_uses_plex = PLEX_THEME_IDS.contains(&current.as_str());
                if next_uses_plex && fonts == ("default", "default") {
                    settings.ui_font = PLEX_UI_FONT.to_string();
                    settings.mono_font = PLEX_MONO_FONT.to_string();
                } else if cur_uses_plex
                    && !next_uses_plex
                    && fonts == (PLEX_UI_FONT, PLEX_MONO_FONT)
                {
                    settings.ui_font = "default".to_string();
                    settings.mono_font = "default".to_string();
                }
                crate::theme::set_active_fonts(crate::theme::FontSelection {
                    ui: settings.ui_font.clone(),
                    mono: settings.mono_font.clone(),
                });
                settings.theme_id = theme_id.clone();
                crate::theme::apply_theme(ui.ctx(), &theme_id);
            }

            for (mono, label, help) in [
                (
                    false,
                    "Interface font",
                    Some("Inter and IBM Plex Sans are included."),
                ),
                (
                    true,
                    "Code font",
                    Some("JetBrains Mono and Lilex are included."),
                ),
            ] {
                let options = if mono {
                    crate::theme::mono_font_options()
                } else {
                    crate::theme::ui_font_options()
                };
                let current = if mono {
                    self.conv.settings.mono_font.clone()
                } else {
                    self.conv.settings.ui_font.clone()
                };
                let current_name = options
                    .iter()
                    .find(|opt| opt.id == current)
                    .map(|opt| opt.name.as_str())
                    .unwrap_or("Default");
                let picked = setting_select(ui, ("font", mono), label, help, current_name, || {
                    options
                        .iter()
                        .map(|opt| SelectOption::new(opt.name.clone(), opt.id == current))
                        .collect()
                });
                if let Some(id) = picked
                    .and_then(|i| options.get(i))
                    .map(|opt| opt.id.clone())
                    .filter(|id| id != &current)
                {
                    if mono {
                        self.conv.settings.mono_font = id;
                    } else {
                        self.conv.settings.ui_font = id;
                    }
                    self.apply_font_selection(ui.ctx());
                }
            }

            let mod_key = if cfg!(target_os = "macos") {
                "⌘"
            } else {
                "Ctrl+"
            };
            let zoom_help = format!(
                "Scales the whole window. {mod_key}= and {mod_key}- adjust it; {mod_key}0 resets."
            );
            let zoom = self.conv.settings.effective_zoom_factor();
            setting_row(ui, "Text size", Some(&zoom_help), |ui| {
                const BTN_W: f32 = 28.0;
                const VAL_W: f32 = 54.0;
                const PAD: f32 = 2.0;
                const H: f32 = CONTROL_HEIGHT;
                let total_w = BTN_W * 2.0 + VAL_W + PAD * 2.0;
                let (track_rect, _) =
                    ui.allocate_exact_size(egui::vec2(total_w, H), egui::Sense::hover());
                ui.painter().rect(
                    track_rect,
                    egui::CornerRadius::same(RADIUS_BUTTON),
                    c_bg_main(),
                    egui::Stroke::new(1.0, crate::ui::chrome::card_divider_color()),
                    egui::StrokeKind::Inside,
                );
                let inner_h = H - PAD * 2.0;
                let inner_radius = egui::CornerRadius::same(RADIUS_BUTTON.saturating_sub(2));
                let minus_rect = egui::Rect::from_min_size(
                    egui::pos2(track_rect.left() + PAD, track_rect.top() + PAD),
                    egui::vec2(BTN_W, inner_h),
                );
                let val_rect = egui::Rect::from_min_size(
                    egui::pos2(minus_rect.right(), track_rect.top() + PAD),
                    egui::vec2(VAL_W, inner_h),
                );
                let plus_rect = egui::Rect::from_min_size(
                    egui::pos2(val_rect.right(), track_rect.top() + PAD),
                    egui::vec2(BTN_W, inner_h),
                );

                let can_minus = zoom > crate::settings::UI_ZOOM_MIN + 0.001;
                let can_plus = zoom < crate::settings::UI_ZOOM_MAX - 0.001;
                let can_reset = (zoom - 1.0).abs() > 0.001;

                let base_id = ui.id().with("appearance_zoom_stepper");
                let minus_resp = ui.interact(
                    minus_rect,
                    base_id.with("minus"),
                    if can_minus {
                        egui::Sense::click()
                    } else {
                        egui::Sense::hover()
                    },
                );
                minus_resp.widget_info(|| {
                    egui::WidgetInfo::labeled(
                        egui::WidgetType::Button,
                        can_minus,
                        "Decrease text size",
                    )
                });
                if can_minus && (minus_resp.hovered() || minus_resp.has_focus()) {
                    ui.painter()
                        .rect_filled(minus_rect, inner_radius, c_row_hover());
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                ui.painter().text(
                    minus_rect.center(),
                    egui::Align2::CENTER_CENTER,
                    "−",
                    egui::FontId::new(FS_SMALL, strong_font()),
                    if can_minus {
                        c_text_strong()
                    } else {
                        c_text_faint()
                    },
                );
                crate::ui::chrome::keyboard_focus_ring(ui, &minus_resp, inner_radius);

                let val_resp = ui.interact(
                    val_rect,
                    base_id.with("value"),
                    if can_reset {
                        egui::Sense::click()
                    } else {
                        egui::Sense::hover()
                    },
                );
                let pct = format!("{}%", (zoom * 100.0).round() as u32);
                val_resp.widget_info(|| {
                    egui::WidgetInfo::labeled(
                        egui::WidgetType::Button,
                        can_reset,
                        format!("Reset text size ({pct})"),
                    )
                });
                if can_reset && (val_resp.hovered() || val_resp.has_focus()) {
                    ui.painter()
                        .rect_filled(val_rect, inner_radius, c_row_hover());
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                ui.painter().text(
                    val_rect.center(),
                    egui::Align2::CENTER_CENTER,
                    &pct,
                    egui::FontId::new(FS_TINY, strong_font()),
                    c_text_strong(),
                );
                crate::ui::chrome::keyboard_focus_ring(ui, &val_resp, inner_radius);

                let plus_resp = ui.interact(
                    plus_rect,
                    base_id.with("plus"),
                    if can_plus {
                        egui::Sense::click()
                    } else {
                        egui::Sense::hover()
                    },
                );
                plus_resp.widget_info(|| {
                    egui::WidgetInfo::labeled(
                        egui::WidgetType::Button,
                        can_plus,
                        "Increase text size",
                    )
                });
                if can_plus && (plus_resp.hovered() || plus_resp.has_focus()) {
                    ui.painter()
                        .rect_filled(plus_rect, inner_radius, c_row_hover());
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                ui.painter().text(
                    plus_rect.center(),
                    egui::Align2::CENTER_CENTER,
                    "+",
                    egui::FontId::new(FS_SMALL, strong_font()),
                    if can_plus {
                        c_text_strong()
                    } else {
                        c_text_faint()
                    },
                );
                crate::ui::chrome::keyboard_focus_ring(ui, &plus_resp, inner_radius);

                if can_reset {
                    val_resp.clone().on_hover_text("Click to reset to 100%");
                }

                if can_minus && minus_resp.clicked() {
                    let next = self
                        .conv
                        .settings
                        .step_zoom_factor(-crate::settings::UI_ZOOM_STEP);
                    ui.ctx().set_zoom_factor(next);
                } else if can_plus && plus_resp.clicked() {
                    let next = self
                        .conv
                        .settings
                        .step_zoom_factor(crate::settings::UI_ZOOM_STEP);
                    ui.ctx().set_zoom_factor(next);
                } else if can_reset && val_resp.clicked() {
                    let next = self.conv.settings.reset_zoom_factor();
                    ui.ctx().set_zoom_factor(next);
                }
            });
        });

        settings_section(ui, "Chat", None, |ui| {
            let current_detail = self.conv.settings.tool_detail;
            let detail_labels: Vec<&str> = crate::settings::ToolDetail::ALL
                .iter()
                .map(|d| d.label())
                .collect();
            let detail_idx = crate::settings::ToolDetail::ALL
                .iter()
                .position(|d| *d == current_detail)
                .unwrap_or(0);
            if let Some(i) = setting_segmented(
                ui,
                "appearance_tool_detail",
                "Tool calls",
                Some(current_detail.description()),
                &detail_labels,
                detail_idx,
            ) && let Some(detail) = crate::settings::ToolDetail::ALL.get(i)
            {
                self.conv.settings.tool_detail = *detail;
            }

            setting_row(
                ui,
                "Chat width",
                Some("Widest the message column gets on a wide window."),
                |ui| {
                    ui.spacing_mut().slider_width = 150.0;
                    ui.add(
                        egui::Slider::new(
                            &mut self.conv.settings.chat_column_max_width,
                            CHAT_COLUMN_WIDTH_MIN..=CHAT_COLUMN_WIDTH_MAX,
                        )
                        .suffix(" px"),
                    )
                },
            );
            setting_switch(
                ui,
                &mut self.conv.settings.sidebar_focus_active_project,
                "Collapse other projects when switching",
                Some(
                    "Opening a chat in another project folds the one you left in the sidebar. \
                     Its running and waiting chats stay listed at the top.",
                ),
            );
        });

        settings_section(ui, "While agents work", None, |ui| {
            setting_switch(
                ui,
                &mut self.conv.settings.notify_in_background,
                "Notify me in the background",
                Some(
                    "A desktop notification when a reply finishes or an agent waits for approval \
                     while oxi isn't the focused window.",
                ),
            );
            setting_switch(
                ui,
                &mut self.conv.settings.keep_awake_while_working,
                "Keep the computer awake while an agent works",
                Some("Holds off idle sleep until the turn ends. Closing the lid still sleeps."),
            );
            setting_switch(
                ui,
                &mut self.conv.settings.steer_follow_ups,
                "Send follow-ups into the running response",
                Some(
                    "A message you send while the agent answers reaches it at its next step, \
                     without stopping it (agents that support it). Off: it waits for the response \
                     to finish. Cmd/Ctrl+Enter does the other.",
                ),
            );
        });
    }
}
