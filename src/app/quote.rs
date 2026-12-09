//! Attach a selected transcript passage and its annotation to the current draft.

use super::{OxiApp, state::SessionKey};
use crate::model::{QuoteSource, QuoteSpan, UserAttachment};
use eframe::egui::{self, OutputCommand, Pos2};
use std::{collections::HashMap, sync::Arc};

pub(super) struct QuoteDraft {
    session: SessionKey,
    source: Arc<QuoteSource>,
    editing: Option<String>,
    anchor: Pos2,
    note: Option<String>,
    focus_note: bool,
}

/// LabelSelectionState emits the joined text of all selected labels at pass end.
#[derive(Default)]
struct SelectionCapture {
    request: Option<(SessionKey, Pos2)>,
    unit: Option<(usize, usize)>,
    selected: Vec<QuoteSpan>,
    marks: HashMap<(usize, usize), Vec<(Arc<QuoteSource>, usize)>>,
    clicked: Option<Arc<QuoteSource>>,
    editing_mark: bool,
    ready: Option<QuoteDraft>,
    commands_before_labels: usize,
}

impl egui::Plugin for SelectionCapture {
    fn debug_name(&self) -> &'static str {
        "Transcript quote selection"
    }

    fn setup(&mut self, ctx: &egui::Context) {
        // End-pass callbacks run before the label selection plugin flushes its copy command.
        ctx.on_end_pass(
            "quote clipboard boundary",
            std::sync::Arc::new(|ui| {
                let ctx = ui.ctx();
                let count = ctx.output(|o| o.commands.len());
                ctx.with_plugin(|p: &mut SelectionCapture| p.commands_before_labels = count);
            }),
        );
    }

    fn on_end_pass(&mut self, ui: &mut egui::Ui) {
        let Some((session, anchor)) = self.request.take() else {
            return;
        };
        let passage = ui.ctx().output_mut(|out| {
            if matches!(
                out.commands.get(self.commands_before_labels),
                Some(OutputCommand::CopyText(_))
            ) && let OutputCommand::CopyText(text) =
                out.commands.remove(self.commands_before_labels)
            {
                return Some(text);
            }
            None
        });
        // egui retains a collapsed label cursor after a plain click. Only nonempty
        // selections need offscreen transcript labels to stay laid out.
        if passage.is_none() && self.selected.is_empty() {
            ui.ctx()
                .plugin::<egui::text_selection::LabelSelectionState>()
                .lock()
                .clear_selection();
        }
        if std::mem::take(&mut self.editing_mark) {
            return;
        }
        if let Some(passage) = passage.filter(|s| !s.trim().is_empty()) {
            self.ready = Some(QuoteDraft {
                session,
                source: Arc::new(QuoteSource {
                    passage,
                    spans: std::mem::take(&mut self.selected),
                }),
                editing: None,
                anchor,
                note: None,
                focus_note: false,
            });
            ui.ctx().request_repaint();
        }
    }
}

impl OxiApp {
    pub(super) fn begin_quote_capture(&self, ui: &egui::Ui) -> bool {
        let ctx = ui.ctx();
        let capture = ctx.plugin_or_default::<SelectionCapture>();
        let Some((layer, rect)) = self.conv.transcript.viewport else {
            return false;
        };
        let anchor = ctx.input(|i| {
            if !i.pointer.primary_released()
                || i.events
                    .iter()
                    .any(|e| matches!(e, egui::Event::Copy | egui::Event::Cut))
            {
                return None;
            }
            i.pointer.interact_pos()
        });
        let Some(anchor) =
            anchor.filter(|p| rect.contains(*p) && ctx.layer_id_at(*p) == Some(layer))
        else {
            return false;
        };
        if !ctx
            .plugin::<egui::text_selection::LabelSelectionState>()
            .lock()
            .has_selection()
            && !ctx.input(|i| {
                i.pointer
                    .button_double_clicked(egui::PointerButton::Primary)
            })
        {
            return false;
        }
        let mut capture = capture.lock();
        capture.editing_mark = false;
        capture.selected.clear();
        capture.request = Some((self.active_session_key(), anchor));
        ctx.input_mut(|i| i.events.push(egui::Event::Copy));
        true
    }

    pub(super) fn prepare_quote_marks(&self, ctx: &egui::Context) {
        let handle = ctx.plugin_or_default::<SelectionCapture>();
        let mut capture = handle.lock();
        capture.marks.clear();
        let sources = self
            .active_session()
            .messages
            .iter()
            .flat_map(|m| &m.attachments)
            .chain(&self.conv.composer.pending_texts)
            .filter_map(|a| match a {
                UserAttachment::Text { quote, .. } => quote.as_ref(),
                _ => None,
            });
        let editing_draft = self.conv.transcript.quote.as_ref().filter(|q| {
            q.session == self.active_session_key() && q.note.is_some() && q.editing.is_none()
        });
        for source in sources.chain(editing_draft.map(|q| &q.source)) {
            for (i, span) in source.spans.iter().enumerate() {
                capture
                    .marks
                    .entry((span.message, span.label))
                    .or_default()
                    .push((source.clone(), i));
            }
        }
    }

    pub(super) fn render_quote(&mut self, ctx: &egui::Context) {
        let key = self.active_session_key();
        let (ready, clicked) = ctx
            .plugin_or_default::<SelectionCapture>()
            .lock()
            .take_events(key);
        if let Some(source) = clicked {
            let current = self
                .conv
                .composer
                .pending_texts
                .iter()
                .rev()
                .chain(
                    self.active_session()
                        .messages
                        .iter()
                        .rev()
                        .flat_map(|m| m.attachments.iter().rev()),
                )
                .find_map(|a| match a {
                    UserAttachment::Text {
                        name,
                        text,
                        quote: Some(q),
                    } if q == &source => Some((name.clone(), text.clone())),
                    _ => None,
                });
            if let Some((name, text)) = current {
                let prefix = quoted_text(&source.passage);
                self.conv.transcript.quote = Some(QuoteDraft {
                    session: key,
                    source,
                    editing: Some(name),
                    anchor: ctx
                        .pointer_interact_pos()
                        .unwrap_or(ctx.content_rect().center()),
                    note: Some(
                        text.strip_prefix(&prefix)
                            .unwrap_or(&text)
                            .trim_start()
                            .into(),
                    ),
                    focus_note: true,
                });
                ctx.request_repaint();
            }
        } else if let Some(draft) = ready {
            self.conv.transcript.quote = Some(draft);
            ctx.request_repaint();
        }
    }

    pub(super) fn quote_gutter_width(&self, width: f32) -> f32 {
        if self
            .conv
            .transcript
            .quote
            .as_ref()
            .is_some_and(|q| q.session == self.active_session_key() && q.note.is_some())
        {
            (width * 0.38).min(264.0)
        } else {
            36.0
        }
    }

    pub(super) fn quote_popup(&mut self, ui: &mut egui::Ui, bounds: egui::Rect) {
        let key = self.active_session_key();
        let Some(quote) = &mut self.conv.transcript.quote else {
            return;
        };
        if quote.session != key || self.conv.transcript.message_menu.is_some() {
            self.conv.transcript.quote = None;
            return;
        }
        let mut attach = false;
        let mut close = false;
        let mut delete = false;
        if !bounds.is_positive() {
            return;
        }
        let position = egui::pos2(bounds.left(), quote.anchor.y);
        let expanded = quote.note.is_some();
        let area = egui::Area::new(egui::Id::new(("quote_note", expanded)))
            .order(egui::Order::Foreground)
            .pivot(egui::Align2::LEFT_CENTER)
            .fixed_pos(position)
            .default_width(bounds.width())
            .constrain_to(bounds)
            .show(ui.ctx(), |ui| {
                let Some(note) = &mut quote.note else {
                    let button = egui::Button::new(egui::RichText::new("❝").size(18.0))
                        .min_size(egui::vec2(28.0, 26.0))
                        .corner_radius(8);
                    if ui.add(button).on_hover_text("Quote selection").clicked() {
                        quote.note = Some(String::new());
                        quote.focus_note = true;
                    }
                    return;
                };
                egui::Frame::new()
                    .inner_margin(8)
                    .corner_radius(10)
                    .fill(crate::theme::c_bg_elevated())
                    .show(ui, |ui| {
                        ui.set_width((bounds.width() - 16.0).max(1.0));
                        let edit = egui::ScrollArea::vertical()
                            .max_height(150.0)
                            .show(ui, |ui| {
                                ui.add(
                                    egui::TextEdit::multiline(note)
                                        .hint_text("Add a comment")
                                        .return_key(egui::KeyboardShortcut::new(
                                            egui::Modifiers::SHIFT,
                                            egui::Key::Enter,
                                        ))
                                        .frame(egui::Frame::NONE)
                                        .desired_width(ui.available_width())
                                        .font(egui::FontId::proportional(crate::theme::FS_H2))
                                        .desired_rows(4),
                                )
                            })
                            .inner;
                        if std::mem::take(&mut quote.focus_note) {
                            edit.request_focus();
                        }
                        if edit.has_focus() {
                            attach = ui.input_mut(|i| {
                                if i.events.iter().any(|e| matches!(e, egui::Event::Ime(_))) {
                                    return false;
                                }
                                let mut submit = false;
                                i.events.retain(|e| {
                                    if let egui::Event::Key {
                                        key: egui::Key::Enter,
                                        pressed: true,
                                        repeat,
                                        modifiers,
                                        ..
                                    } = e
                                        && modifiers.is_none()
                                    {
                                        submit |= !repeat;
                                        return false;
                                    }
                                    true
                                });
                                submit
                            });
                        }
                        ui.horizontal_wrapped(|ui| {
                            attach |= ui
                                .button(if quote.editing.is_some() {
                                    "Save quote"
                                } else {
                                    "Add quote"
                                })
                                .clicked();
                            if quote.editing.is_some() {
                                delete = ui.button("Delete").clicked();
                            }
                            close = ui.small_button("×").on_hover_text("Close").clicked();
                        });
                    });
            });
        if !expanded
            && ui.input(|i| {
                i.pointer.any_pressed()
                    && i.pointer
                        .interact_pos()
                        .is_some_and(|p| !area.response.rect.contains(p))
            })
        {
            close = true;
        }
        if delete && let Some(name) = quote.editing.clone() {
            let source = quote.source.clone();
            self.conv.transcript.quote = None;
            self.delete_quote(key, &name, &source);
            ui.ctx()
                .plugin::<egui::text_selection::LabelSelectionState>()
                .lock()
                .clear_selection();
            return;
        }
        if attach {
            let mut text = quoted_text(&quote.source.passage);
            let note = quote.note.as_deref().unwrap_or_default().trim();
            if !note.is_empty() {
                text.push_str("\n\n");
                text.push_str(note);
            }
            let pending = &mut self.conv.composer.pending_texts;
            let existing = pending.iter_mut().find(|attachment| match attachment {
                UserAttachment::Text {
                    name,
                    quote: Some(source),
                    ..
                } => Some(name) == quote.editing.as_ref() && source == &quote.source,
                _ => false,
            });
            if let Some(UserAttachment::Text { text: body, .. }) = existing {
                *body = text;
            } else {
                let name = (1..)
                    .map(|i| format!("Quote {i}"))
                    .find(|candidate| {
                        !pending.iter().any(
                            |a| matches!(a, UserAttachment::Text { name, .. } if name == candidate),
                        )
                    })
                    .unwrap();
                pending.push(UserAttachment::Text {
                    name,
                    text,
                    quote: Some(quote.source.clone()),
                });
            }
            self.conv.composer.focus_next_frame = true;
            ui.ctx()
                .plugin::<egui::text_selection::LabelSelectionState>()
                .lock()
                .clear_selection();
        }
        if attach || close || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.conv.transcript.quote = None;
        }
    }
    fn delete_quote(&mut self, key: SessionKey, name: &str, source: &QuoteSource) {
        let matches = |a: &UserAttachment| {
            matches!(a, UserAttachment::Text {
            name: n, quote: Some(q), ..
        } if n == name && q.as_ref() == source)
        };
        let pending = &mut self.conv.composer.pending_texts;
        if let Some(index) = pending.iter().rposition(matches) {
            pending.remove(index);
            return;
        }
        if let Some(host) =
            crate::remote::host_of(&self.conv.workspaces[key.workspace_idx].root_path)
            && (self.chat_is_busy(key) || self.remote.connected(host).is_none())
        {
            self.run_state_mut(key).stream_error =
                Some("Deleting a saved quote requires an idle, connected remote chat.".into());
            return;
        }
        for message in self.session_mut_by_key(key).messages.iter_mut().rev() {
            if let Some(index) = message.attachments.iter().rposition(matches) {
                message.attachments.remove(index);
                if self.is_remote_key(key) {
                    self.remote_save_session(key);
                } else {
                    let root = self.conv.workspaces[key.workspace_idx].root_path.clone();
                    if let Err(error) = crate::session_store::save_session_messages(
                        &root,
                        self.session_mut_by_key(key),
                    ) {
                        self.run_state_mut(key).stream_error =
                            Some(format!("Save quote deletion: {error}"));
                    }
                }
                return;
            }
        }
    }
}

fn quoted_text(passage: &str) -> String {
    passage
        .lines()
        .map(|line| format!("> {line}"))
        .collect::<Vec<_>>()
        .join("\n")
}

impl SelectionCapture {
    fn take_events(&mut self, key: SessionKey) -> (Option<QuoteDraft>, Option<Arc<QuoteSource>>) {
        let ready = if self.ready.as_ref().is_some_and(|q| q.session == key) {
            self.ready.take()
        } else {
            None
        };
        (ready, self.clicked.take())
    }
}

pub(crate) fn quote_unit(ctx: &egui::Context, message: Option<usize>) {
    ctx.with_plugin(|p: &mut SelectionCapture| p.unit = message.map(|m| (m, 0)));
}

pub(crate) fn mark_label(
    ui: &egui::Ui,
    response: &egui::Response,
    galley: &egui::Galley,
    pos: Pos2,
    selection: &[egui::Rect],
    shapes: &mut Vec<egui::Shape>,
) {
    let Some(handle) = ui.ctx().plugin_opt::<SelectionCapture>() else {
        return;
    };
    let mut capture = handle.lock();
    let Some((message, label)) = capture.unit else {
        return;
    };
    capture.unit = Some((message, label + 1));
    if capture.request.is_some()
        && let (Some(first), Some(last)) = (selection.first(), selection.last())
    {
        let start = galley.cursor_from_pos(first.left_center() - pos).index.0;
        let end = galley.cursor_from_pos(last.right_center() - pos).index.0;
        if start < end {
            capture.selected.push(QuoteSpan {
                message,
                label,
                chars: start..end,
                excerpt: galley
                    .job
                    .text
                    .chars()
                    .skip(start)
                    .take(end - start)
                    .collect(),
            });
        }
    }
    let Some(marks) = capture.marks.get(&(message, label)) else {
        return;
    };
    let mut clicked = None;
    for (source, index) in marks {
        let span = &source.spans[*index];
        if !galley
            .job
            .text
            .chars()
            .skip(span.chars.start)
            .take(span.chars.len())
            .eq(span.excerpt.chars())
        {
            continue;
        }
        let range = egui::text::CCursorRange::two(
            egui::text::CCursor::new(span.chars.start),
            egui::text::CCursor::new(span.chars.end),
        );
        let accent = crate::theme::c_accent();
        for rect in crate::ui::text_selection::galley_selection_rects(galley, pos, range) {
            shapes.push(egui::Shape::rect_filled(
                rect,
                2.0,
                accent.gamma_multiply(0.20),
            ));
            shapes.push(egui::Shape::line_segment(
                [rect.left_bottom(), rect.right_bottom()],
                egui::Stroke::new(1.0, accent),
            ));
            if response.contains_pointer()
                && ui.input(|i| i.pointer.interact_pos().is_some_and(|p| rect.contains(p)))
            {
                ui.set_cursor_icon(egui::CursorIcon::PointingHand);
                if response.clicked() {
                    clicked = Some(source.clone());
                }
            }
        }
    }
    if clicked.is_some() {
        capture.editing_mark = true;
        capture.clicked = clicked;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::kittest::Queryable as _;

    #[test]
    fn selection_button_opens_editor_and_attaches_quote() {
        crate::secrets::use_mock_store();
        let mut app = OxiApp::new();
        app.conv.transcript.quote = Some(QuoteDraft {
            session: app.active_session_key(),
            source: Arc::new(QuoteSource {
                passage: "Selected passage".into(),
                spans: Vec::new(),
            }),
            editing: None,
            anchor: egui::pos2(80.0, 100.0),
            note: None,
            focus_note: false,
        });
        let mut harness = egui_kittest::Harness::builder()
            .with_size(egui::vec2(640.0, 360.0))
            .build_ui_state(
                |ui, app: &mut OxiApp| {
                    let mut gutter = ui.max_rect();
                    gutter.set_left(gutter.right() - app.quote_gutter_width(gutter.width()));
                    app.quote_popup(ui, gutter);
                },
                app,
            );
        harness.run_steps(3);
        assert!(harness.query_by_label("Add quote").is_none());
        let button = harness.get_by_label("❝");
        assert!(button.rect().left() >= 590.0);
        button.click();
        harness.run_steps(3);
        harness.key_press_modifiers(egui::Modifiers::SHIFT, egui::Key::Enter);
        harness.run_steps(2);
        assert_eq!(
            harness
                .state()
                .conv
                .transcript
                .quote
                .as_ref()
                .unwrap()
                .note
                .as_deref(),
            Some("\n")
        );
        harness.key_press(egui::Key::Enter);
        harness.run_steps(3);
        assert!(harness.state().conv.transcript.quote.is_none());
        assert!(matches!(harness.state().conv.composer.pending_texts.last(),
            Some(UserAttachment::Text {text, ..}) if text == "> Selected passage"));
        let app = harness.state_mut();
        let UserAttachment::Text {
            quote: Some(source),
            ..
        } = &app.conv.composer.pending_texts[0]
        else {
            unreachable!()
        };
        let ctx = egui::Context::default();
        ctx.plugin_or_default::<SelectionCapture>().lock().clicked = Some(source.clone());
        app.render_quote(&ctx);
        harness.run_steps(3);
        harness.get_by_label("Delete").click();
        harness.run_steps(3);
        assert!(harness.state().conv.composer.pending_texts.is_empty());
        assert!(harness.state().conv.transcript.quote.is_none());
    }
    #[test]
    fn deleting_saved_quote_preserves_the_message_on_disk() {
        crate::secrets::use_mock_store();
        let mut app = OxiApp::new();
        let file = std::env::temp_dir().join(format!("oxi-quote-{}.jsonl", rand::random::<u64>()));
        let source = Arc::new(QuoteSource {
            passage: "quoted words".into(),
            spans: vec![],
        });
        let attachment = UserAttachment::Text {
            name: "Quote 1".into(),
            text: "> quoted words".into(),
            quote: Some(source.clone()),
        };
        let session = app.active_session_mut();
        session.session_file = Some(file.to_str().unwrap().into());
        session.messages = vec![crate::model::ChatMessage::user(
            "Keep the message",
            &[attachment],
        )];
        app.delete_quote(app.active_session_key(), "Quote 1", &source);
        let saved = std::fs::read_to_string(&file).unwrap();
        assert!(saved.contains("Keep the message"));
        assert!(!saved.contains("quoted words"));
        std::fs::remove_file(file).unwrap();
    }
}
