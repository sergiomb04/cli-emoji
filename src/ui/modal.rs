use gpui::{Context, Entity, Focusable, MouseButton, SharedString, Window, div, prelude::*, px};

use crate::ui::app::EmojiApp;
use crate::ui::fonts::EmojiFontSupport;
use crate::ui::text_input::TextInput;
use crate::ui::theme;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ModalMode {
    Create,
    Edit,
}

pub struct EmojiModalState {
    pub open: bool,
    pub mode: ModalMode,
    pub original_emoji: Option<String>,
    pub keywords: Vec<String>,
    pub error: Option<String>,
    pub confirm_delete: bool,
    pub emoji_input: Entity<TextInput>,
    pub keywords_input: Entity<TextInput>,
}

impl EmojiModalState {
    pub fn new(emoji_input: Entity<TextInput>, keywords_input: Entity<TextInput>) -> Self {
        Self {
            open: false,
            mode: ModalMode::Create,
            original_emoji: None,
            keywords: Vec::new(),
            error: None,
            confirm_delete: false,
            emoji_input,
            keywords_input,
        }
    }

    pub fn add_keywords_from_str(&mut self, raw: &str) -> bool {
        let mut added = false;
        for part in raw.split(',') {
            let trimmed = part.trim().to_lowercase();
            if !trimmed.is_empty() && !self.keywords.contains(&trimmed) {
                self.keywords.push(trimmed);
                added = true;
            }
        }
        added
    }

    pub fn looks_like_emoji(s: &str) -> bool {
        s.chars().any(|ch| {
            let cp = ch as u32;
            (0x2600..=0x27BF).contains(&cp)
                || (0x1F000..=0x1FAFF).contains(&cp)
                || (0x2300..=0x23FF).contains(&cp)
        })
    }
}

pub fn render_emoji_modal(
    modal: &EmojiModalState,
    emoji_fonts: &EmojiFontSupport,
    window: &Window,
    cx: &mut Context<EmojiApp>,
) -> impl IntoElement {
    let preview_text: SharedString = {
        let raw = modal.emoji_input.read(cx).text().trim().to_string();
        if raw.is_empty() {
            "✨".into()
        } else {
            raw.into()
        }
    };
    let preview_font = emoji_fonts.font_family_for(preview_text.as_ref());

    let title: SharedString = match modal.mode {
        ModalMode::Create => "✨ Añadir nuevo emoji".into(),
        ModalMode::Edit => format!(
            "✏️ Editar emoji: {}",
            modal.original_emoji.as_deref().unwrap_or("")
        )
        .into(),
    };

    let emoji_focused = modal.emoji_input.focus_handle(cx).is_focused(window);
    let kw_focused = modal.keywords_input.focus_handle(cx).is_focused(window);
    let is_edit = modal.mode == ModalMode::Edit;
    let confirm_delete = modal.confirm_delete;

    div()
        .id("modal-overlay")
        .absolute()
        .inset_0()
        .bg(theme::MODAL_BACKDROP)
        .flex()
        .items_center()
        .justify_center()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, window, cx| {
                this.close_modal(window, cx);
            }),
        )
        .child(
            div()
                .id("emoji-modal-card")
                .w(px(470.0))
                .bg(theme::MODAL_BG)
                .border_1()
                .border_color(theme::BORDER_MEDIUM)
                .rounded(px(12.0))
                .p(px(20.0))
                .flex()
                .flex_col()
                .gap(px(14.0))
                .on_mouse_down(MouseButton::Left, |_, _, cx| {
                    cx.stop_propagation();
                })
                // Header
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .pb(px(10.0))
                        .border_b_1()
                        .border_color(theme::BORDER_FAINT)
                        .child(
                            div()
                                .text_size(px(15.0))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(theme::TEXT_PRIMARY)
                                .child(title),
                        )
                        .child(
                            div()
                                .id("modal-close-btn")
                                .text_size(px(20.0))
                                .text_color(theme::TEXT_MUTED)
                                .cursor_pointer()
                                .hover(|s| s.text_color(theme::TEXT_PRIMARY))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, window, cx| {
                                        cx.stop_propagation();
                                        this.close_modal(window, cx);
                                    }),
                                )
                                .child("×"),
                        ),
                )
                // Emoji input + live preview
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(6.0))
                        .child(
                            div()
                                .text_size(px(12.0))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(theme::TEXT_SECONDARY)
                                .child("Emoji / Símbolo"),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(12.0))
                                .child(
                                    div()
                                        .flex_1()
                                        .bg(if emoji_focused {
                                            theme::INPUT_FOCUS_BG
                                        } else {
                                            theme::INPUT_BG
                                        })
                                        .border_1()
                                        .border_color(if emoji_focused {
                                            theme::ACCENT
                                        } else {
                                            theme::BORDER_MEDIUM
                                        })
                                        .rounded(px(8.0))
                                        .px(px(12.0))
                                        .py(px(8.0))
                                        .child(modal.emoji_input.clone()),
                                )
                                .child(
                                    div()
                                        .w(px(44.0))
                                        .h(px(44.0))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .font_family(preview_font)
                                        .text_size(px(26.0))
                                        .bg(theme::GRID_ITEM_BG)
                                        .border_1()
                                        .border_color(theme::BORDER_SUBTLE)
                                        .rounded(px(8.0))
                                        .child(preview_text),
                                ),
                        )
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(theme::TEXT_MUTED)
                                .child("Introduce o pega el emoji (puedes usar Win + .)"),
                        ),
                )
                // Keywords tags + input
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(6.0))
                        .child(
                            div()
                                .text_size(px(12.0))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(theme::TEXT_SECONDARY)
                                .child("Palabras clave asociadas"),
                        )
                        .when(!modal.keywords.is_empty(), |this| {
                            this.child(
                                div()
                                    .id("modal-keywords-tags")
                                    .flex()
                                    .flex_wrap()
                                    .gap(px(6.0))
                                    .max_h(px(76.0))
                                    .overflow_y_scroll()
                                    .py(px(2.0))
                                    .children(modal.keywords.iter().enumerate().map(|(idx, kw)| {
                                        let kw_label: SharedString = kw.clone().into();
                                        div()
                                            .id(("kw-tag", idx))
                                            .bg(theme::TAG_BG)
                                            .border_1()
                                            .border_color(theme::TAG_BORDER)
                                            .rounded(px(12.0))
                                            .px(px(8.0))
                                            .py(px(2.0))
                                            .flex()
                                            .items_center()
                                            .gap(px(5.0))
                                            .text_size(px(12.0))
                                            .text_color(theme::TAG_TEXT)
                                            .child(kw_label)
                                            .child(
                                                div()
                                                    .id(("kw-tag-remove", idx))
                                                    .text_size(px(14.0))
                                                    .text_color(theme::TEXT_SECONDARY)
                                                    .cursor_pointer()
                                                    .hover(|s| s.text_color(theme::DANGER_TEXT))
                                                    .on_mouse_down(
                                                        MouseButton::Left,
                                                        cx.listener(move |app, _, _, cx| {
                                                            cx.stop_propagation();
                                                            app.remove_modal_keyword(idx, cx);
                                                        }),
                                                    )
                                                    .child("×"),
                                            )
                                    })),
                            )
                        })
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(
                                    div()
                                        .flex_1()
                                        .bg(if kw_focused {
                                            theme::INPUT_FOCUS_BG
                                        } else {
                                            theme::INPUT_BG
                                        })
                                        .border_1()
                                        .border_color(if kw_focused {
                                            theme::ACCENT
                                        } else {
                                            theme::BORDER_MEDIUM
                                        })
                                        .rounded(px(8.0))
                                        .px(px(12.0))
                                        .py(px(7.0))
                                        .child(modal.keywords_input.clone()),
                                )
                                .child(
                                    div()
                                        .id("modal-add-kw-btn")
                                        .bg(theme::HOVER_SUBTLE)
                                        .border_1()
                                        .border_color(theme::BORDER_MEDIUM)
                                        .rounded(px(6.0))
                                        .px(px(12.0))
                                        .py(px(7.0))
                                        .text_size(px(12.0))
                                        .text_color(theme::TEXT_SECONDARY)
                                        .cursor_pointer()
                                        .hover(|s| {
                                            s.bg(theme::HOVER_BG).text_color(theme::TEXT_PRIMARY)
                                        })
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(|app, _, window, cx| {
                                                cx.stop_propagation();
                                                app.commit_modal_keyword_input(window, cx);
                                            }),
                                        )
                                        .child("Añadir"),
                                ),
                        )
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(theme::TEXT_MUTED)
                                .child("Separa con comas (,) o Enter. Backspace borra la última etiqueta."),
                        ),
                )
                // Validation error
                .when_some(modal.error.clone(), |this, err| {
                    this.child(
                        div()
                            .bg(theme::DANGER_SOFT_BG)
                            .border_1()
                            .border_color(theme::DANGER_BORDER)
                            .rounded(px(6.0))
                            .px(px(12.0))
                            .py(px(8.0))
                            .text_size(px(12.0))
                            .text_color(theme::DANGER_TEXT)
                            .child(err),
                    )
                })
                // Footer actions
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .pt(px(12.0))
                        .border_t_1()
                        .border_color(theme::BORDER_FAINT)
                        .child(if is_edit {
                            div()
                                .id("modal-delete-btn")
                                .bg(if confirm_delete {
                                    theme::DANGER
                                } else {
                                    theme::DANGER_SOFT_BG
                                })
                                .border_1()
                                .border_color(if confirm_delete {
                                    theme::DANGER
                                } else {
                                    theme::DANGER_BORDER
                                })
                                .rounded(px(6.0))
                                .px(px(12.0))
                                .py(px(7.0))
                                .text_size(px(13.0))
                                .text_color(if confirm_delete {
                                    theme::TEXT_PRIMARY
                                } else {
                                    theme::DANGER_TEXT
                                })
                                .cursor_pointer()
                                .hover(|s| s.bg(theme::DANGER).text_color(theme::TEXT_PRIMARY))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|app, _, window, cx| {
                                        cx.stop_propagation();
                                        app.delete_modal_emoji(window, cx);
                                    }),
                                )
                                .child(if confirm_delete {
                                    "¿Confirmar eliminar?"
                                } else {
                                    "🗑️ Eliminar"
                                })
                                .into_any_element()
                        } else {
                            div().into_any_element()
                        })
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(
                                    div()
                                        .id("modal-cancel-btn")
                                        .bg(theme::HOVER_SUBTLE)
                                        .border_1()
                                        .border_color(theme::BORDER_MEDIUM)
                                        .rounded(px(6.0))
                                        .px(px(14.0))
                                        .py(px(7.0))
                                        .text_size(px(13.0))
                                        .text_color(theme::TEXT_SECONDARY)
                                        .cursor_pointer()
                                        .hover(|s| {
                                            s.bg(theme::HOVER_BG).text_color(theme::TEXT_PRIMARY)
                                        })
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(|app, _, window, cx| {
                                                cx.stop_propagation();
                                                app.close_modal(window, cx);
                                            }),
                                        )
                                        .child("Cancelar"),
                                )
                                .child(
                                    div()
                                        .id("modal-save-btn")
                                        .bg(theme::ACCENT)
                                        .rounded(px(6.0))
                                        .px(px(16.0))
                                        .py(px(7.0))
                                        .text_size(px(13.0))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(theme::TEXT_PRIMARY)
                                        .cursor_pointer()
                                        .hover(|s| s.bg(theme::ACCENT_HOVER))
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(|app, _, window, cx| {
                                                cx.stop_propagation();
                                                app.save_modal_emoji(window, cx);
                                            }),
                                        )
                                        .child("Guardar"),
                                ),
                        ),
                ),
        )
}
