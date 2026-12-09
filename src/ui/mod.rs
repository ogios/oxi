//! egui layout helpers split from the main app state machine.

pub mod chrome;
pub mod diff;
pub mod diff_view;
pub mod image_viewer;
pub mod messages;
pub mod model_picker;
pub mod preview_expand;
pub mod provider_icon;
pub mod select_menu;
pub mod window_chrome;

pub mod text_attachment;
pub mod text_selection;

/// Interpolates a control's hover colors independently of its logical state.
pub(crate) fn hover_progress(response: &egui::Response, highlighted: bool) -> f32 {
    response
        .ctx
        .animate_bool(response.id.with("hover_progress"), highlighted)
}

/// Fades incoming content when the view displayed in a persistent pane changes.
pub(crate) fn fade_view(ui: &mut egui::Ui, pane: &'static str, view: impl egui::AsId) {
    let key = ui.id().with(pane);
    let view = egui::Id::new(view);
    let now = ui.input(|input| input.time);
    let duration = f64::from(ui.style().animation_time);
    let start = ui.data_mut(|data| {
        let state = data.get_temp_mut_or_insert_with(key, || (view, f64::NEG_INFINITY));
        if state.0 != view {
            *state = (view, now);
        }
        state.1
    });
    if duration > 0.0 && now - start < duration {
        let t = ((now - start) / duration).clamp(0.0, 1.0) as f32;
        ui.multiply_opacity(0.35 + 0.65 * egui::emath::easing::quadratic_out(t));
        ui.ctx().request_repaint();
    }
}

#[cfg(test)]
mod motion_tests {
    use super::*;

    #[test]
    fn incoming_view_fades_over_multiple_frames_and_settles() {
        let ctx = egui::Context::default();
        crate::theme::setup_style(&ctx);
        let frame = |time, view| {
            let mut opacity = 0.0;
            let _ = ctx.run_ui(
                egui::RawInput {
                    time: Some(time),
                    ..Default::default()
                },
                |ui| {
                    fade_view(ui, "pane", view);
                    opacity = ui.opacity();
                },
            );
            opacity
        };
        assert_eq!(frame(0.0, "chat"), 1.0);
        let start = frame(1.0, "settings");
        let middle = frame(1.08, "settings");
        assert!(start > 0.0 && start < middle && middle < 1.0);
        assert_eq!(frame(1.2, "settings"), 1.0);
    }

    #[test]
    fn pointer_hover_and_tooltip_pass_through_intermediate_opacities() {
        let ctx = egui::Context::default();
        crate::theme::setup_style(&ctx);
        ctx.global_style_mut(|style| {
            style.interaction.tooltip_delay = 0.0;
            style.interaction.show_tooltips_only_when_still = false;
        });
        let mut center = egui::Pos2::ZERO;
        let mut hover = Vec::new();
        let mut tooltip = Vec::new();
        for i in 0..36 {
            let events = match i {
                2 => vec![egui::Event::PointerMoved(center)],
                20 => vec![egui::Event::PointerGone],
                _ => vec![],
            };
            let _ = ctx.run_ui(
                egui::RawInput {
                    time: Some(i as f64 / 60.0),
                    events,
                    ..Default::default()
                },
                |ui| {
                    let (rect, response) =
                        ui.allocate_exact_size(egui::vec2(80.0, 24.0), egui::Sense::click());
                    center = rect.center();
                    hover.push(hover_progress(&response, response.hovered()));
                    response.on_hover_ui(|ui| {
                        tooltip.push(ui.opacity());
                        ui.label("Tip");
                    });
                },
            );
        }
        assert!(hover.windows(2).any(|w| w[0] < w[1] && w[1] < 1.0));
        assert!(hover.windows(2).any(|w| w[0] > w[1] && w[1] > 0.0));
        assert_eq!(hover.last(), Some(&0.0));
        assert!(tooltip.iter().any(|t| *t > 0.0 && *t < 1.0));
        assert_eq!(tooltip.last(), Some(&1.0));
    }
}
