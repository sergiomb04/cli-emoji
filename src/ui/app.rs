use std::collections::HashSet;
use std::time::{Duration, Instant};

use gpui::{
    App, Context, Entity, FocusHandle, Focusable, Font, FontFallbacks, FontFeatures, FontStyle,
    FontWeight, KeyBinding, MouseButton, MouseDownEvent, ScrollHandle, SharedString, Subscription,
    Window, actions, div, prelude::*, px,
};

use crate::core::data::{EmojiCatalog, SaveEmojiRequest};
use crate::core::recents::RecentsService;
use crate::core::search::SearchEngine;
use crate::platform::PlatformCommand;
#[cfg(target_os = "windows")]
use crate::platform::win32;
use crate::ui::fonts::{EmojiFontSupport, SYSTEM_EMOJI_FONT};
use crate::ui::modal::{EmojiModalState, ModalMode, render_emoji_modal};
use crate::ui::text_input::{TextInput, TextInputEvent};
use crate::ui::theme;

const RECENTS_COLS: usize = 6;

actions!(
    emoji_app,
    [
        MoveUp,
        MoveDown,
        MoveLeft,
        MoveRight,
        ConfirmSelect,
        EscapeAction,
        SwitchTab,
        SelectAllTab,
        SelectRecentsTab,
        OpenCreateModal,
        UndoAction,
        DeleteSelectedRecent,
    ]
);

pub fn register_app_keybindings(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("up", MoveUp, Some("EmojiApp")),
        KeyBinding::new("down", MoveDown, Some("EmojiApp")),
        KeyBinding::new("left", MoveLeft, Some("EmojiApp")),
        KeyBinding::new("right", MoveRight, Some("EmojiApp")),
        KeyBinding::new("enter", ConfirmSelect, Some("EmojiApp")),
        KeyBinding::new("delete", DeleteSelectedRecent, Some("EmojiApp")),
        KeyBinding::new("tab", SwitchTab, Some("EmojiApp")),
        KeyBinding::new("ctrl-1", SelectAllTab, Some("EmojiApp")),
        KeyBinding::new("ctrl-2", SelectRecentsTab, Some("EmojiApp")),
        KeyBinding::new("ctrl-n", OpenCreateModal, Some("EmojiApp")),
        KeyBinding::new("ctrl-z", UndoAction, Some("EmojiApp")),
        KeyBinding::new("escape", EscapeAction, Some("EmojiApp")),
        KeyBinding::new("escape", EscapeAction, Some("EmojiModal")),
    ]);
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ActiveTab {
    All,
    Recents,
}

#[derive(Clone, Debug)]
struct ContextMenuState {
    x: f32,
    y: f32,
    emoji: String,
    index: usize,
    from_recents: bool,
}

#[derive(Clone, Debug)]
struct ToastState {
    message: SharedString,
    can_undo: bool,
}

pub struct EmojiApp {
    focus_handle: FocusHandle,
    search_input: Entity<TextInput>,
    results_scroll: ScrollHandle,
    catalog: EmojiCatalog,
    search_engine: SearchEngine,
    recents: RecentsService,
    emoji_fonts: EmojiFontSupport,

    active_tab: ActiveTab,
    /// Indices into `catalog.entries()` when `active_tab == All`.
    search_results: Vec<usize>,
    selected_index: usize,
    open_variant_indices: HashSet<usize>,

    is_visible: bool,
    is_sticky_mode: bool,
    hwnd: isize,
    last_foreground_hwnd: isize,
    last_shown_at: Option<Instant>,

    clear_confirming: bool,
    clear_confirm_gen: u64,

    context_menu: Option<ContextMenuState>,
    toast: Option<ToastState>,
    toast_gen: u64,
    last_undo_recents: Option<Vec<String>>,

    modal: EmojiModalState,
    _subscriptions: Vec<Subscription>,
}

impl EmojiApp {
    pub fn new(
        catalog: EmojiCatalog,
        recents: RecentsService,
        emoji_fonts: EmojiFontSupport,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus_handle = cx.focus_handle();

        let search_input = cx.new(|cx| {
            TextInput::new(cx, "Buscar emojis...", px(20.0), px(28.0), false, false)
        });
        let modal_emoji_input =
            cx.new(|cx| TextInput::new(cx, "✨", px(18.0), px(24.0), true, false));
        let modal_keywords_input = cx.new(|cx| {
            TextInput::new(
                cx,
                "Ej: destellos, brillo, magia...",
                px(13.0),
                px(20.0),
                true,
                true,
            )
        });

        let mut subscriptions = Vec::new();

        // Search input events
        subscriptions.push(cx.subscribe_in(
            &search_input,
            window,
            |this, _, event: &TextInputEvent, _window, cx| match event {
                TextInputEvent::Changed(text) => {
                    this.on_search_changed(text, cx);
                }
                TextInputEvent::BackspaceOnEmpty => {
                    if this.active_tab == ActiveTab::Recents && !this.recents.recents().is_empty() {
                        this.remove_recent_at(this.selected_index, cx);
                    }
                }
                TextInputEvent::Submit | TextInputEvent::CommaTyped => {}
            },
        ));

        // Modal emoji input events
        subscriptions.push(cx.subscribe_in(
            &modal_emoji_input,
            window,
            |this, _, event: &TextInputEvent, window, cx| match event {
                TextInputEvent::Changed(_) => {
                    this.modal.error = None;
                    cx.notify();
                }
                TextInputEvent::Submit => {
                    window.focus(&this.modal.keywords_input.focus_handle(cx));
                    cx.notify();
                }
                _ => {}
            },
        ));

        // Modal keywords input events
        subscriptions.push(cx.subscribe_in(
            &modal_keywords_input,
            window,
            |this, _, event: &TextInputEvent, window, cx| match event {
                TextInputEvent::Changed(_) => {
                    this.modal.error = None;
                    cx.notify();
                }
                TextInputEvent::CommaTyped | TextInputEvent::Submit => {
                    this.commit_modal_keyword_input(window, cx);
                }
                TextInputEvent::BackspaceOnEmpty => {
                    if !this.modal.keywords.is_empty() {
                        this.modal.keywords.pop();
                        cx.notify();
                    }
                }
            },
        ));

        // Auto-hide overlay when window loses activation (clicking outside)
        subscriptions.push(cx.observe_window_activation(window, |this, window, cx| {
            if !this.is_visible || this.modal.open {
                return;
            }
            if !window.is_window_active() {
                let past_grace = this
                    .last_shown_at
                    .map(|t| t.elapsed() > Duration::from_millis(220))
                    .unwrap_or(true);
                if past_grace {
                    this.hide_overlay(cx);
                }
            }
        }));

        #[cfg(target_os = "windows")]
        let hwnd = win32::extract_hwnd(window).unwrap_or(0);
        #[cfg(not(target_os = "windows"))]
        let hwnd = 0;

        let mut search_engine = SearchEngine::new();
        let initial_results = search_engine.search("", catalog.entries());
        let initial_tab = if recents.recents().is_empty() {
            ActiveTab::All
        } else {
            ActiveTab::Recents
        };

        Self {
            focus_handle,
            search_input,
            results_scroll: ScrollHandle::new(),
            catalog,
            search_engine,
            recents,
            emoji_fonts,
            active_tab: initial_tab,
            search_results: initial_results,
            selected_index: 0,
            open_variant_indices: HashSet::new(),
            is_visible: false,
            is_sticky_mode: false,
            hwnd,
            last_foreground_hwnd: 0,
            last_shown_at: None,
            clear_confirming: false,
            clear_confirm_gen: 0,
            context_menu: None,
            toast: None,
            toast_gen: 0,
            last_undo_recents: None,
            modal: EmojiModalState::new(modal_emoji_input, modal_keywords_input),
            _subscriptions: subscriptions,
        }
    }

    /// Handles global hotkey / second-instance commands from the Win32 listener thread.
    pub fn handle_platform_command(
        &mut self,
        cmd: PlatformCommand,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match cmd {
            PlatformCommand::ToggleOverlay { sticky, prev_hwnd } => {
                if self.is_visible && self.is_sticky_mode == sticky {
                    self.hide_overlay(cx);
                    return;
                }
                if !self.is_visible && prev_hwnd != 0 && prev_hwnd != self.hwnd {
                    self.last_foreground_hwnd = prev_hwnd;
                }
                self.is_sticky_mode = sticky;
                self.show_overlay(window, cx);
            }
            PlatformCommand::ShowNormal { prev_hwnd } => {
                if !self.is_visible && prev_hwnd != 0 && prev_hwnd != self.hwnd {
                    self.last_foreground_hwnd = prev_hwnd;
                }
                self.is_sticky_mode = false;
                self.show_overlay(window, cx);
            }
        }
    }

    pub fn show_overlay(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Reset transient overlay UI state just like Electron's `window-shown`
        if self.modal.open {
            self.modal.open = false;
            self.modal.error = None;
            self.modal.confirm_delete = false;
        }
        self.context_menu = None;
        self.clear_confirming = false;
        self.open_variant_indices.clear();
        self.selected_index = 0;

        self.search_input.update(cx, |input, cx| input.clear(cx));

        if !self.recents.recents().is_empty() {
            self.active_tab = ActiveTab::Recents;
        } else {
            self.active_tab = ActiveTab::All;
            self.search_results = self.search_engine.search("", self.catalog.entries());
        }

        self.is_visible = true;
        self.last_shown_at = Some(Instant::now());

        #[cfg(target_os = "windows")]
        win32::show_overlay_centered_on_cursor(
            self.hwnd,
            theme::WINDOW_WIDTH,
            theme::WINDOW_HEIGHT,
        );

        window.activate_window();
        window.focus(&self.search_input.focus_handle(cx));
        cx.notify();
    }

    pub fn hide_overlay(&mut self, cx: &mut Context<Self>) {
        if !self.is_visible {
            return;
        }
        self.is_visible = false;
        self.context_menu = None;
        self.clear_confirming = false;

        #[cfg(target_os = "windows")]
        win32::hide_overlay(self.hwnd);

        cx.notify();
    }

    fn on_search_changed(&mut self, query: &str, cx: &mut Context<Self>) {
        let trimmed = query.trim();
        if !trimmed.is_empty() && self.active_tab != ActiveTab::All {
            self.active_tab = ActiveTab::All;
            self.clear_confirming = false;
        }
        self.search_results = self.search_engine.search(trimmed, self.catalog.entries());
        self.selected_index = 0;
        self.open_variant_indices.clear();
        self.context_menu = None;
        self.results_scroll.scroll_to_item(0);
        cx.notify();
    }

    fn switch_tab(&mut self, tab: ActiveTab, cx: &mut Context<Self>) {
        self.active_tab = tab;
        self.context_menu = None;
        self.clear_confirming = false;
        self.selected_index = 0;
        self.open_variant_indices.clear();

        if tab == ActiveTab::All {
            let q = self.search_input.read(cx).text().to_string();
            self.search_results = self.search_engine.search(&q, self.catalog.entries());
        }
        self.results_scroll.scroll_to_item(0);
        cx.notify();
    }

    fn select_and_insert_emoji(
        &mut self,
        emoji: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if emoji.is_empty() {
            return;
        }

        self.recents.add_recent(&emoji);
        self.search_input.update(cx, |input, cx| input.clear(cx));
        self.open_variant_indices.clear();
        self.context_menu = None;

        let target_hwnd = self.last_foreground_hwnd;
        let sticky = self.is_sticky_mode;

        self.hide_overlay(cx);

        #[cfg(target_os = "windows")]
        win32::insert_emoji_in_background(target_hwnd, emoji);

        if sticky {
            cx.spawn_in(window, async move |this, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(900))
                    .await;
                let _ = this.update_in(cx, |app, window, cx| {
                    if app.is_sticky_mode {
                        app.show_overlay(window, cx);
                    }
                });
            })
            .detach();
        }
    }

    fn remove_recent_at(&mut self, index: usize, cx: &mut Context<Self>) {
        let current = self.recents.recents().to_vec();
        if index >= current.len() {
            return;
        }
        self.context_menu = None;
        let emoji = current[index].clone();
        self.last_undo_recents = Some(current);

        self.recents.remove_recent(&emoji);
        let new_len = self.recents.recents().len();
        if new_len == 0 {
            self.selected_index = 0;
        } else if self.selected_index >= new_len {
            self.selected_index = new_len - 1;
        }

        self.show_toast(format!("Emoji {} quitado de recientes", emoji), true, cx);
    }

    fn clear_all_recents(&mut self, cx: &mut Context<Self>) {
        let current = self.recents.recents().to_vec();
        if current.is_empty() {
            return;
        }
        self.context_menu = None;
        self.clear_confirming = false;
        self.last_undo_recents = Some(current);

        self.recents.clear();
        self.selected_index = 0;
        self.show_toast("Todos los recientes eliminados", true, cx);
    }

    fn undo_last_recents(&mut self, cx: &mut Context<Self>) {
        let Some(prev) = self.last_undo_recents.take() else {
            return;
        };
        self.recents.set_recents(prev);
        self.selected_index = 0;
        self.show_toast("Historial restaurado", false, cx);
    }

    fn toggle_clear_confirm(&mut self, cx: &mut Context<Self>) {
        if self.clear_confirming {
            self.clear_all_recents(cx);
            return;
        }
        self.clear_confirming = true;
        self.clear_confirm_gen = self.clear_confirm_gen.wrapping_add(1);
        let generation = self.clear_confirm_gen;

        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_secs(3))
                .await;
            let _ = this.update(cx, |app, cx| {
                if app.clear_confirm_gen == generation {
                    app.clear_confirming = false;
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    fn show_toast(
        &mut self,
        message: impl Into<SharedString>,
        can_undo: bool,
        cx: &mut Context<Self>,
    ) {
        self.toast = Some(ToastState {
            message: message.into(),
            can_undo,
        });
        self.toast_gen = self.toast_gen.wrapping_add(1);
        let generation = self.toast_gen;

        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(3500))
                .await;
            let _ = this.update(cx, |app, cx| {
                if app.toast_gen == generation {
                    app.toast = None;
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    fn reload_catalog(&mut self, compile_json: bool, cx: &mut Context<Self>) {
        self.search_engine.clear_cache();
        let res = if compile_json {
            self.catalog.build_and_reload()
        } else {
            self.catalog.reload_from_txt()
        };

        match res {
            Ok(total) => {
                let q = self.search_input.read(cx).text().to_string();
                self.search_results = self.search_engine.search(&q, self.catalog.entries());
                let msg = if compile_json {
                    format!("⚡ TXT compilado a JSON ({} emojis)", total)
                } else {
                    format!("↻ Emojis recargados ({})", total)
                };
                self.show_toast(msg, false, cx);
            }
            Err(err) => {
                self.show_toast(format!("❌ {}", err), false, cx);
            }
        }
    }

    // ==========================================
    // Modal operations
    // ==========================================

    pub fn open_create_modal(
        &mut self,
        initial_query: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.context_menu = None;
        self.modal.open = true;
        self.modal.mode = ModalMode::Create;
        self.modal.original_emoji = None;
        self.modal.error = None;
        self.modal.confirm_delete = false;
        self.modal.keywords.clear();

        let trimmed = initial_query.trim().to_string();
        let (emoji_val, kw_val) = if EmojiModalState::looks_like_emoji(&trimmed) {
            (trimmed, String::new())
        } else {
            (String::new(), trimmed)
        };

        self.modal
            .emoji_input
            .update(cx, |input, cx| input.set_text(emoji_val.clone(), cx));
        self.modal
            .keywords_input
            .update(cx, |input, cx| input.clear(cx));

        if !kw_val.is_empty() {
            self.modal.add_keywords_from_str(&kw_val);
        }

        if emoji_val.is_empty() {
            window.focus(&self.modal.emoji_input.focus_handle(cx));
        } else {
            window.focus(&self.modal.keywords_input.focus_handle(cx));
        }
        cx.notify();
    }

    pub fn open_edit_modal(
        &mut self,
        emoji_char: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.context_menu = None;
        self.modal.open = true;
        self.modal.mode = ModalMode::Edit;
        self.modal.original_emoji = Some(emoji_char.clone());
        self.modal.error = None;
        self.modal.confirm_delete = false;
        self.modal.keywords.clear();

        self.modal
            .emoji_input
            .update(cx, |input, cx| input.set_text(emoji_char.clone(), cx));
        self.modal
            .keywords_input
            .update(cx, |input, cx| input.clear(cx));

        if let Some(details) = self.catalog.get_emoji_details(&emoji_char) {
            for kw in details.keywords {
                let lower = kw.trim().to_lowercase();
                if !lower.is_empty() && !self.modal.keywords.contains(&lower) {
                    self.modal.keywords.push(lower);
                }
            }
        }

        window.focus(&self.modal.keywords_input.focus_handle(cx));
        cx.notify();
    }

    pub fn close_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.modal.open = false;
        self.modal.original_emoji = None;
        self.modal.keywords.clear();
        self.modal.error = None;
        self.modal.confirm_delete = false;
        window.focus(&self.search_input.focus_handle(cx));
        cx.notify();
    }

    pub fn remove_modal_keyword(&mut self, idx: usize, cx: &mut Context<Self>) {
        if idx < self.modal.keywords.len() {
            self.modal.keywords.remove(idx);
            cx.notify();
        }
    }

    pub fn commit_modal_keyword_input(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let raw = self.modal.keywords_input.read(cx).text().to_string();
        if self.modal.add_keywords_from_str(&raw) {
            self.modal
                .keywords_input
                .update(cx, |input, cx| input.clear(cx));
            self.modal.error = None;
        }
        window.focus(&self.modal.keywords_input.focus_handle(cx));
        cx.notify();
    }

    pub fn save_modal_emoji(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Flush any uncommitted text in the keyword input
        let pending_kw = self.modal.keywords_input.read(cx).text().to_string();
        if !pending_kw.trim().is_empty() {
            self.modal.add_keywords_from_str(&pending_kw);
            self.modal
                .keywords_input
                .update(cx, |input, cx| input.clear(cx));
        }

        let emoji = self.modal.emoji_input.read(cx).text().trim().to_string();
        if emoji.is_empty() {
            self.modal.error = Some("Por favor, escribe o pega un emoji.".into());
            window.focus(&self.modal.emoji_input.focus_handle(cx));
            cx.notify();
            return;
        }
        if self.modal.keywords.is_empty() {
            self.modal.error =
                Some("Añade al menos una palabra clave para poder buscar este emoji.".into());
            window.focus(&self.modal.keywords_input.focus_handle(cx));
            cx.notify();
            return;
        }

        let req = SaveEmojiRequest {
            emoji: emoji.clone(),
            keywords: self.modal.keywords.clone(),
            original_emoji: self.modal.original_emoji.clone(),
            overwrite: true,
        };

        match self.catalog.save_emoji(req) {
            Ok(outcome) => {
                self.search_engine.clear_cache();
                let q = self.search_input.read(cx).text().to_string();
                self.search_results = self.search_engine.search(&q, self.catalog.entries());
                self.close_modal(window, cx);
                let msg = if outcome.is_new {
                    format!("✨ Emoji {} guardado con éxito", outcome.emoji)
                } else {
                    format!("✏️ Emoji {} actualizado con éxito", outcome.emoji)
                };
                self.show_toast(msg, false, cx);
            }
            Err(err) => {
                self.modal.error = Some(err);
                cx.notify();
            }
        }
    }

    pub fn delete_modal_emoji(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.modal.confirm_delete {
            self.modal.confirm_delete = true;
            cx.notify();
            return;
        }

        let Some(target) = self.modal.original_emoji.clone() else {
            return;
        };

        match self.catalog.delete_emoji(&target) {
            Ok(_) => {
                self.search_engine.clear_cache();
                let q = self.search_input.read(cx).text().to_string();
                self.search_results = self.search_engine.search(&q, self.catalog.entries());
                self.close_modal(window, cx);
                self.show_toast(format!("🗑️ Emoji {} eliminado del catálogo", target), false, cx);
            }
            Err(err) => {
                self.modal.error = Some(err);
                self.modal.confirm_delete = false;
                cx.notify();
            }
        }
    }

    // ==========================================
    // Keyboard Action Handlers
    // ==========================================

    fn on_move_up(&mut self, _: &MoveUp, _: &mut Window, cx: &mut Context<Self>) {
        self.context_menu = None;
        match self.active_tab {
            ActiveTab::All => {
                let len = self.search_results.len();
                if len > 0 {
                    self.selected_index = (self.selected_index + len - 1) % len;
                    self.results_scroll.scroll_to_item(self.selected_index);
                    cx.notify();
                }
            }
            ActiveTab::Recents => {
                let len = self.recents.recents().len();
                if len > 0 {
                    self.selected_index = self.selected_index.saturating_sub(RECENTS_COLS);
                    self.results_scroll
                        .scroll_to_item(self.selected_index / RECENTS_COLS);
                    cx.notify();
                }
            }
        }
    }

    fn on_move_down(&mut self, _: &MoveDown, _: &mut Window, cx: &mut Context<Self>) {
        self.context_menu = None;
        match self.active_tab {
            ActiveTab::All => {
                let len = self.search_results.len();
                if len > 0 {
                    self.selected_index = (self.selected_index + 1) % len;
                    self.results_scroll.scroll_to_item(self.selected_index);
                    cx.notify();
                }
            }
            ActiveTab::Recents => {
                let len = self.recents.recents().len();
                if len > 0 {
                    self.selected_index = (self.selected_index + RECENTS_COLS).min(len - 1);
                    self.results_scroll
                        .scroll_to_item(self.selected_index / RECENTS_COLS);
                    cx.notify();
                }
            }
        }
    }

    fn on_move_left(&mut self, _: &MoveLeft, _: &mut Window, cx: &mut Context<Self>) {
        self.context_menu = None;
        match self.active_tab {
            ActiveTab::All => {
                if self.open_variant_indices.remove(&self.selected_index) {
                    cx.notify();
                }
            }
            ActiveTab::Recents => {
                let len = self.recents.recents().len();
                if len > 0 {
                    self.selected_index = (self.selected_index + len - 1) % len;
                    self.results_scroll
                        .scroll_to_item(self.selected_index / RECENTS_COLS);
                    cx.notify();
                }
            }
        }
    }

    fn on_move_right(&mut self, _: &MoveRight, _: &mut Window, cx: &mut Context<Self>) {
        self.context_menu = None;
        match self.active_tab {
            ActiveTab::All => {
                if let Some(&entry_idx) = self.search_results.get(self.selected_index) {
                    if !self.catalog.entries()[entry_idx].variants.is_empty() {
                        self.open_variant_indices.insert(self.selected_index);
                        cx.notify();
                    }
                }
            }
            ActiveTab::Recents => {
                let len = self.recents.recents().len();
                if len > 0 {
                    self.selected_index = (self.selected_index + 1) % len;
                    self.results_scroll
                        .scroll_to_item(self.selected_index / RECENTS_COLS);
                    cx.notify();
                }
            }
        }
    }

    fn on_confirm_select(&mut self, _: &ConfirmSelect, window: &mut Window, cx: &mut Context<Self>) {
        let chosen = match self.active_tab {
            ActiveTab::All => self
                .search_results
                .get(self.selected_index)
                .map(|&idx| self.catalog.entries()[idx].emoji.clone()),
            ActiveTab::Recents => self.recents.recents().get(self.selected_index).cloned(),
        };
        if let Some(emoji) = chosen {
            self.select_and_insert_emoji(emoji, window, cx);
        }
    }

    fn on_escape(&mut self, _: &EscapeAction, window: &mut Window, cx: &mut Context<Self>) {
        if self.modal.open {
            self.close_modal(window, cx);
            return;
        }
        if self.context_menu.is_some() {
            self.context_menu = None;
            cx.notify();
            return;
        }
        if self.clear_confirming {
            self.clear_confirming = false;
            cx.notify();
            return;
        }
        self.hide_overlay(cx);
    }

    fn on_switch_tab(&mut self, _: &SwitchTab, _: &mut Window, cx: &mut Context<Self>) {
        let next = match self.active_tab {
            ActiveTab::All => ActiveTab::Recents,
            ActiveTab::Recents => ActiveTab::All,
        };
        self.switch_tab(next, cx);
    }

    fn on_select_all_tab(&mut self, _: &SelectAllTab, _: &mut Window, cx: &mut Context<Self>) {
        self.switch_tab(ActiveTab::All, cx);
    }

    fn on_select_recents_tab(
        &mut self,
        _: &SelectRecentsTab,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.switch_tab(ActiveTab::Recents, cx);
    }

    fn on_open_create_modal(
        &mut self,
        _: &OpenCreateModal,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let q = self.search_input.read(cx).text().to_string();
        self.open_create_modal(q, window, cx);
    }

    fn on_undo(&mut self, _: &UndoAction, _: &mut Window, cx: &mut Context<Self>) {
        self.undo_last_recents(cx);
    }

    fn on_delete_recent(
        &mut self,
        _: &DeleteSelectedRecent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.active_tab == ActiveTab::Recents && !self.recents.recents().is_empty() {
            self.remove_recent_at(self.selected_index, cx);
        }
    }

    fn open_context_menu(
        &mut self,
        event: &MouseDownEvent,
        emoji: String,
        index: usize,
        from_recents: bool,
        cx: &mut Context<Self>,
    ) {
        let menu_w = 220.0;
        let menu_h = if from_recents { 126.0 } else { 44.0 };
        let clamped_x = f32::from(event.position.x)
            .min(theme::WINDOW_WIDTH - menu_w - 10.0)
            .max(10.0);
        let clamped_y = f32::from(event.position.y)
            .min(theme::WINDOW_HEIGHT - menu_h - 10.0)
            .max(10.0);

        self.context_menu = Some(ContextMenuState {
            x: clamped_x,
            y: clamped_y,
            emoji,
            index,
            from_recents,
        });
        cx.notify();
    }

    // ==========================================
    // Render helpers
    // ==========================================

    fn render_list_view(&self, cx: &mut Context<Self>) -> impl IntoElement {
        if self.search_results.is_empty() {
            let query = self.search_input.read(cx).text().trim().to_string();
            let query_for_btn = query.clone();
            return div()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .py(px(48.0))
                .px(px(20.0))
                .gap(px(10.0))
                .child(div().text_size(px(34.0)).child("🔍"))
                .child(
                    div()
                        .text_size(px(13.0))
                        .text_color(theme::TEXT_MUTED)
                        .child(if query.is_empty() {
                            "Escribe algo en el buscador para encontrar emojis.".to_string()
                        } else {
                            format!("No se encontraron emojis para \"{}\"", query)
                        }),
                )
                .when(!query.is_empty(), |this| {
                    this.child(
                        div()
                            .id("empty-create-btn")
                            .mt(px(4.0))
                            .bg(theme::HOVER_SUBTLE)
                            .border_1()
                            .border_color(theme::BORDER_MEDIUM)
                            .rounded(px(6.0))
                            .px(px(14.0))
                            .py(px(7.0))
                            .text_size(px(12.5))
                            .text_color(theme::TEXT_SECONDARY)
                            .cursor_pointer()
                            .hover(|s| s.bg(theme::HOVER_BG).text_color(theme::TEXT_PRIMARY))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |app, _, window, cx| {
                                    cx.stop_propagation();
                                    app.open_create_modal(query_for_btn.clone(), window, cx);
                                }),
                            )
                            .child(format!("➕ Añadir \"{}\" al catálogo", query)),
                    )
                })
                .into_any_element();
        }

        let entries = self.catalog.entries();
        div()
            .flex()
            .flex_col()
            .w_full()
            .py(px(4.0))
            .children(self.search_results.iter().enumerate().map(|(row_idx, &entry_idx)| {
                let entry = &entries[entry_idx];
                let is_selected = row_idx == self.selected_index;
                let has_variants = !entry.variants.is_empty();
                let is_open = self.open_variant_indices.contains(&row_idx);

                let emoji_str = entry.emoji.clone();
                let emoji_font = self.emoji_fonts.font_family_for(&emoji_str);
                let emoji_for_click = emoji_str.clone();
                let emoji_for_edit = emoji_str.clone();
                let emoji_for_ctx = emoji_str.clone();
                let primary_kw: SharedString = entry
                    .keywords
                    .first()
                    .cloned()
                    .unwrap_or_default()
                    .into();
                let secondary_kws: SharedString = if entry.keywords.len() > 1 {
                    entry.keywords[1..entry.keywords.len().min(4)]
                        .join(", ")
                        .into()
                } else {
                    SharedString::default()
                };

                let variants_snapshot = if has_variants && is_open {
                    entry.variants.clone()
                } else {
                    Vec::new()
                };

                div()
                    .id(("result-row", row_idx))
                    .flex()
                    .flex_col()
                    .w_full()
                    .child(
                        div()
                            .id(("result-main", row_idx))
                            .w_full()
                            .px(px(18.0))
                            .py(px(9.0))
                            .flex()
                            .items_center()
                            .cursor_pointer()
                            .when(is_selected, |s| {
                                s.bg(theme::SELECTED_BG)
                                    .border_l_4()
                                    .border_color(theme::ACCENT)
                                    .pl(px(14.0))
                            })
                            .when(!is_selected, |s| s.hover(|h| h.bg(theme::HOVER_BG)))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |app, _, window, cx| {
                                    cx.stop_propagation();
                                    app.select_and_insert_emoji(
                                        emoji_for_click.clone(),
                                        window,
                                        cx,
                                    );
                                }),
                            )
                            .on_mouse_down(
                                MouseButton::Right,
                                cx.listener(move |app, event, _, cx| {
                                    cx.stop_propagation();
                                    app.open_context_menu(
                                        event,
                                        emoji_for_ctx.clone(),
                                        row_idx,
                                        false,
                                        cx,
                                    );
                                }),
                            )
                            .child(
                                div()
                                    .font_family(emoji_font)
                                    .text_size(px(24.0))
                                    .mr(px(14.0))
                                    .child(emoji_str),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_baseline()
                                    .gap(px(8.0))
                                    .overflow_hidden()
                                    .flex_1()
                                    .child(
                                        div()
                                            .text_size(px(14.0))
                                            .text_color(if is_selected {
                                                theme::TEXT_PRIMARY
                                            } else {
                                                theme::TEXT_SECONDARY
                                            })
                                            .child(primary_kw),
                                    )
                                    .when(!secondary_kws.is_empty(), |s| {
                                        s.child(
                                            div()
                                                .text_size(px(11.5))
                                                .text_color(theme::TEXT_MUTED)
                                                .child(secondary_kws),
                                        )
                                    }),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.0))
                                    .child(
                                        div()
                                            .id(("edit-row-btn", row_idx))
                                            .px(px(6.0))
                                            .py(px(3.0))
                                            .rounded(px(4.0))
                                            .text_size(px(13.0))
                                            .text_color(if is_selected {
                                                theme::TEXT_SECONDARY
                                            } else {
                                                theme::TEXT_ICON
                                            })
                                            .cursor_pointer()
                                            .hover(|s| {
                                                s.bg(theme::HOVER_BG)
                                                    .text_color(theme::TEXT_PRIMARY)
                                            })
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(move |app, _, window, cx| {
                                                    cx.stop_propagation();
                                                    app.open_edit_modal(
                                                        emoji_for_edit.clone(),
                                                        window,
                                                        cx,
                                                    );
                                                }),
                                            )
                                            .child("✏️"),
                                    )
                                    .when(has_variants, |s| {
                                        s.child(
                                            div()
                                                .id(("toggle-variants", row_idx))
                                                .px(px(5.0))
                                                .py(px(3.0))
                                                .rounded(px(4.0))
                                                .text_size(px(11.0))
                                                .text_color(theme::TEXT_MUTED)
                                                .cursor_pointer()
                                                .hover(|h| {
                                                    h.bg(theme::HOVER_BG)
                                                        .text_color(theme::TEXT_PRIMARY)
                                                })
                                                .on_mouse_down(
                                                    MouseButton::Left,
                                                    cx.listener(move |app, _, _, cx| {
                                                        cx.stop_propagation();
                                                        if !app.open_variant_indices.remove(&row_idx)
                                                        {
                                                            app.open_variant_indices.insert(row_idx);
                                                        }
                                                        cx.notify();
                                                    }),
                                                )
                                                .child(if is_open { "▲" } else { "▼" }),
                                        )
                                    }),
                            ),
                    )
                    .when(!variants_snapshot.is_empty(), |this| {
                        this.child(
                            div()
                                .flex()
                                .flex_wrap()
                                .gap(px(8.0))
                                .bg(theme::PANEL_DARK)
                                .pl(px(42.0))
                                .pr(px(18.0))
                                .py(px(7.0))
                                .children(variants_snapshot.into_iter().enumerate().map(
                                    |(v_idx, variant)| {
                                        let v_font = self.emoji_fonts.font_family_for(&variant.emoji);
                                        let v_click = variant.emoji.clone();
                                        let v_ctx = variant.emoji.clone();
                                        div()
                                            .id(("variant", row_idx * 100 + v_idx))
                                            .font_family(v_font)
                                            .text_size(px(21.0))
                                            .px(px(6.0))
                                            .py(px(3.0))
                                            .rounded(px(6.0))
                                            .cursor_pointer()
                                            .hover(|s| s.bg(theme::GRID_ITEM_HOVER))
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(move |app, _, window, cx| {
                                                    cx.stop_propagation();
                                                    app.select_and_insert_emoji(
                                                        v_click.clone(),
                                                        window,
                                                        cx,
                                                    );
                                                }),
                                            )
                                            .on_mouse_down(
                                                MouseButton::Right,
                                                cx.listener(move |app, event, _, cx| {
                                                    cx.stop_propagation();
                                                    app.open_context_menu(
                                                        event,
                                                        v_ctx.clone(),
                                                        row_idx,
                                                        false,
                                                        cx,
                                                    );
                                                }),
                                            )
                                            .child(variant.emoji)
                                    },
                                )),
                        )
                    })
            }))
            .into_any_element()
    }

    fn render_recents_grid(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let recents = self.recents.recents();
        if recents.is_empty() {
            return div()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .py(px(52.0))
                .px(px(20.0))
                .gap(px(10.0))
                .child(div().text_size(px(36.0)).child("🕒"))
                .child(
                    div()
                        .text_size(px(13.0))
                        .text_color(theme::TEXT_MUTED)
                        .child("Aún no tienes emojis recientes."),
                )
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(theme::TEXT_MUTED)
                        .child("¡Selecciona emojis del catálogo para verlos aquí!"),
                )
                .into_any_element();
        }

        let rows: Vec<Vec<(usize, String)>> = recents
            .iter()
            .enumerate()
            .map(|(i, e)| (i, e.clone()))
            .collect::<Vec<_>>()
            .chunks(RECENTS_COLS)
            .map(|chunk| chunk.to_vec())
            .collect();

        div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .px(px(16.0))
            .py(px(14.0))
            .w_full()
            .children(rows.into_iter().enumerate().map(|(r_idx, row)| {
                let missing = RECENTS_COLS.saturating_sub(row.len());
                div()
                    .id(("recents-row", r_idx))
                    .flex()
                    .flex_shrink_0()
                    .gap(px(8.0))
                    .w_full()
                    .children(row.into_iter().map(|(idx, emoji)| {
                        let is_selected = idx == self.selected_index;
                        let emoji_font = self.emoji_fonts.font_family_for(&emoji);
                        let emoji_click = emoji.clone();
                        let emoji_ctx = emoji.clone();

                        div()
                            .id(("recent-tile", idx))
                            .relative()
                            .flex_1()
                            .h(px(52.0))
                            .rounded(px(8.0))
                            .bg(if is_selected {
                                theme::SELECTED_BG
                            } else {
                                theme::GRID_ITEM_BG
                            })
                            .border_1()
                            .border_color(if is_selected {
                                theme::ACCENT
                            } else {
                                theme::BORDER_FAINT
                            })
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .when(!is_selected, |s| s.hover(|h| h.bg(theme::GRID_ITEM_HOVER)))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |app, _, window, cx| {
                                    cx.stop_propagation();
                                    app.select_and_insert_emoji(emoji_click.clone(), window, cx);
                                }),
                            )
                            .on_mouse_down(
                                MouseButton::Right,
                                cx.listener(move |app, event, _, cx| {
                                    cx.stop_propagation();
                                    app.open_context_menu(
                                        event,
                                        emoji_ctx.clone(),
                                        idx,
                                        true,
                                        cx,
                                    );
                                }),
                            )
                            .child(div().font_family(emoji_font).text_size(px(26.0)).child(emoji))
                            .child(
                                div()
                                    .id(("recent-del-btn", idx))
                                    .absolute()
                                    .top(px(2.0))
                                    .right(px(2.0))
                                    .w(px(16.0))
                                    .h(px(16.0))
                                    .rounded(px(8.0))
                                    .bg(if is_selected {
                                        theme::GRID_DELETE_HOVER_BG
                                    } else {
                                        theme::GRID_DELETE_BG
                                    })
                                    .border_1()
                                    .border_color(theme::BORDER_MEDIUM)
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_size(px(11.0))
                                    .text_color(theme::TEXT_SECONDARY)
                                    .cursor_pointer()
                                    .hover(|s| {
                                        s.bg(theme::DANGER)
                                            .border_color(theme::DANGER)
                                            .text_color(theme::TEXT_PRIMARY)
                                    })
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |app, _, _, cx| {
                                            cx.stop_propagation();
                                            app.remove_recent_at(idx, cx);
                                        }),
                                    )
                                    .child("×"),
                            )
                    }))
                    .children((0..missing).map(|_| div().flex_1().h(px(52.0))))
            }))
            .into_any_element()
    }

    fn render_context_menu(
        &self,
        menu: &ContextMenuState,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let emoji_edit = menu.emoji.clone();
        let emoji_label = menu.emoji.clone();
        let target_index = menu.index;
        let from_recents = menu.from_recents;

        div()
            .id("context-menu")
            .absolute()
            .left(px(menu.x))
            .top(px(menu.y))
            .min_w(px(210.0))
            .bg(theme::CTX_MENU_BG)
            .border_1()
            .border_color(theme::BORDER_MEDIUM)
            .rounded(px(8.0))
            .p(px(4.0))
            .flex()
            .flex_col()
            .on_mouse_down(MouseButton::Left, |_, _, cx| {
                cx.stop_propagation();
            })
            .child(
                div()
                    .id("ctx-edit-emoji")
                    .px(px(10.0))
                    .py(px(7.0))
                    .rounded(px(6.0))
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .text_size(px(13.0))
                    .text_color(theme::TEXT_PRIMARY)
                    .cursor_pointer()
                    .hover(|s| s.bg(theme::SELECTED_BG))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |app, _, window, cx| {
                            cx.stop_propagation();
                            app.open_edit_modal(emoji_edit.clone(), window, cx);
                        }),
                    )
                    .child("✏️")
                    .child(format!("Editar {} y keywords", emoji_label)),
            )
            .when(from_recents, |this| {
                let emoji_rm = menu.emoji.clone();
                this.child(
                    div()
                        .id("ctx-remove-recent")
                        .px(px(10.0))
                        .py(px(7.0))
                        .rounded(px(6.0))
                        .flex()
                        .items_center()
                        .justify_between()
                        .text_size(px(13.0))
                        .text_color(theme::TEXT_PRIMARY)
                        .cursor_pointer()
                        .hover(|s| s.bg(theme::SELECTED_BG))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |app, _, _, cx| {
                                cx.stop_propagation();
                                app.remove_recent_at(target_index, cx);
                            }),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child("❌")
                                .child(format!("Quitar {}", emoji_rm)),
                        )
                        .child(
                            div()
                                .bg(theme::KEY_BADGE_BG)
                                .rounded(px(3.0))
                                .px(px(5.0))
                                .py(px(1.0))
                                .text_size(px(10.5))
                                .text_color(theme::TEXT_MUTED)
                                .child("Supr"),
                        ),
                )
                .child(div().h(px(1.0)).mx(px(6.0)).my(px(4.0)).bg(theme::BORDER_FAINT))
                .child(
                    div()
                        .id("ctx-clear-recents")
                        .px(px(10.0))
                        .py(px(7.0))
                        .rounded(px(6.0))
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .text_size(px(13.0))
                        .text_color(theme::DANGER_TEXT)
                        .cursor_pointer()
                        .hover(|s| s.bg(theme::DANGER_SOFT_HOVER))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|app, _, _, cx| {
                                cx.stop_propagation();
                                app.clear_all_recents(cx);
                            }),
                        )
                        .child("🗑️")
                        .child("Vaciar todos los recientes"),
                )
            })
    }

    fn footer_hint(key: &'static str, label: &'static str) -> impl IntoElement {
        div()
            .flex()
            .items_center()
            .gap(px(5.0))
            .child(
                div()
                    .bg(theme::KEY_BADGE_BG)
                    .border_1()
                    .border_color(theme::BORDER_SUBTLE)
                    .rounded(px(4.0))
                    .px(px(5.0))
                    .py(px(1.0))
                    .text_size(px(10.5))
                    .text_color(theme::KEY_BADGE_TEXT)
                    .child(key),
            )
            .child(div().text_size(px(11.0)).text_color(theme::TEXT_MUTED).child(label))
    }
}

impl Focusable for EmojiApp {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for EmojiApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let is_recents = self.active_tab == ActiveTab::Recents;
        let has_recents = !self.recents.recents().is_empty();
        let clear_confirming = self.clear_confirming;
        let is_sticky = self.is_sticky_mode;

        div()
            .id("container")
            .relative()
            .size_full()
            .font(Font {
                family: "Segoe UI".into(),
                features: FontFeatures::default(),
                fallbacks: Some(FontFallbacks::from_fonts(vec![SYSTEM_EMOJI_FONT.to_string()])),
                weight: FontWeight::default(),
                style: FontStyle::default(),
            })
            .bg(theme::CONTAINER_BG)
            .border_1()
            .border_color(theme::BORDER_SUBTLE)
            .flex()
            .flex_col()
            .overflow_hidden()
            .key_context(if self.modal.open {
                "EmojiModal"
            } else {
                "EmojiApp"
            })
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::on_move_up))
            .on_action(cx.listener(Self::on_move_down))
            .on_action(cx.listener(Self::on_move_left))
            .on_action(cx.listener(Self::on_move_right))
            .on_action(cx.listener(Self::on_confirm_select))
            .on_action(cx.listener(Self::on_escape))
            .on_action(cx.listener(Self::on_switch_tab))
            .on_action(cx.listener(Self::on_select_all_tab))
            .on_action(cx.listener(Self::on_select_recents_tab))
            .on_action(cx.listener(Self::on_open_create_modal))
            .on_action(cx.listener(Self::on_undo))
            .on_action(cx.listener(Self::on_delete_recent))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    this.context_menu = None;
                    this.clear_confirming = false;
                    if !this.modal.open {
                        window.focus(&this.search_input.focus_handle(cx));
                    }
                    cx.notify();
                }),
            )
                    // Top Search Bar + Action Buttons
                    .child(
                        div()
                            .w_full()
                            .px(px(15.0))
                            .py(px(12.0))
                            .border_b_1()
                            .border_color(theme::BORDER_SUBTLE)
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .flex_shrink_0()
                            .child(div().flex_1().child(self.search_input.clone()))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .flex_shrink_0()
                                    // + Add Emoji
                                    .child(
                                        div()
                                            .id("add-btn")
                                            .px(px(4.0))
                                            .text_size(px(21.0))
                                            .text_color(theme::TEXT_ICON)
                                            .cursor_pointer()
                                            .hover(|s| s.text_color(theme::SUCCESS))
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(|app, _, window, cx| {
                                                    cx.stop_propagation();
                                                    let q =
                                                        app.search_input.read(cx).text().to_string();
                                                    app.open_create_modal(q, window, cx);
                                                }),
                                            )
                                            .child("+"),
                                    )
                                    // ⚡ Compile TXT -> JSON & Reload
                                    .child(
                                        div()
                                            .id("build-btn")
                                            .px(px(4.0))
                                            .text_size(px(15.0))
                                            .text_color(theme::TEXT_ICON)
                                            .cursor_pointer()
                                            .hover(|s| s.text_color(theme::WARN))
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(|app, _, _, cx| {
                                                    cx.stop_propagation();
                                                    app.reload_catalog(true, cx);
                                                }),
                                            )
                                            .child("⚡"),
                                    )
                                    // ↻ Reload TXT
                                    .child(
                                        div()
                                            .id("reload-btn")
                                            .px(px(4.0))
                                            .text_size(px(17.0))
                                            .text_color(theme::TEXT_ICON)
                                            .cursor_pointer()
                                            .hover(|s| s.text_color(theme::ACCENT))
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(|app, _, _, cx| {
                                                    cx.stop_propagation();
                                                    app.reload_catalog(false, cx);
                                                }),
                                            )
                                            .child("↻"),
                                    )
                                    // × Quit App
                                    .child(
                                        div()
                                            .id("close-btn")
                                            .px(px(4.0))
                                            .text_size(px(22.0))
                                            .text_color(theme::TEXT_ICON)
                                            .cursor_pointer()
                                            .hover(|s| s.text_color(theme::DANGER))
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(|app, _, _, cx| {
                                                    cx.stop_propagation();
                                                    app.recents.save_sync();
                                                    cx.quit();
                                                }),
                                            )
                                            .child("×"),
                                    ),
                            ),
                    )
                    // Navigation Tabs Bar
                    .child(
                        div()
                            .w_full()
                            .px(px(16.0))
                            .py(px(8.0))
                            .bg(theme::PANEL_DARK)
                            .border_b_1()
                            .border_color(theme::BORDER_FAINT)
                            .flex()
                            .items_center()
                            .justify_between()
                            .flex_shrink_0()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(
                                        div()
                                            .id("tab-all")
                                            .px(px(12.0))
                                            .py(px(5.0))
                                            .rounded(px(6.0))
                                            .border_1()
                                            .border_color(if !is_recents {
                                                theme::TAB_ACTIVE_BORDER
                                            } else {
                                                gpui::rgba(0x00000000)
                                            })
                                            .bg(if !is_recents {
                                                theme::TAB_ACTIVE_BG
                                            } else {
                                                gpui::rgba(0x00000000)
                                            })
                                            .text_size(px(13.0))
                                            .text_color(if !is_recents {
                                                theme::TEXT_PRIMARY
                                            } else {
                                                theme::TEXT_SECONDARY
                                            })
                                            .cursor_pointer()
                                            .hover(|s| {
                                                s.bg(theme::HOVER_SUBTLE)
                                                    .text_color(theme::TEXT_PRIMARY)
                                            })
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(|app, _, _, cx| {
                                                    cx.stop_propagation();
                                                    app.switch_tab(ActiveTab::All, cx);
                                                }),
                                            )
                                            .child("🔍 Todos"),
                                    )
                                    .child(
                                        div()
                                            .id("tab-recents")
                                            .px(px(12.0))
                                            .py(px(5.0))
                                            .rounded(px(6.0))
                                            .border_1()
                                            .border_color(if is_recents {
                                                theme::TAB_ACTIVE_BORDER
                                            } else {
                                                gpui::rgba(0x00000000)
                                            })
                                            .bg(if is_recents {
                                                theme::TAB_ACTIVE_BG
                                            } else {
                                                gpui::rgba(0x00000000)
                                            })
                                            .text_size(px(13.0))
                                            .text_color(if is_recents {
                                                theme::TEXT_PRIMARY
                                            } else {
                                                theme::TEXT_SECONDARY
                                            })
                                            .cursor_pointer()
                                            .hover(|s| {
                                                s.bg(theme::HOVER_SUBTLE)
                                                    .text_color(theme::TEXT_PRIMARY)
                                            })
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(|app, _, _, cx| {
                                                    cx.stop_propagation();
                                                    app.switch_tab(ActiveTab::Recents, cx);
                                                }),
                                            )
                                            .child("🕒 Recientes"),
                                    )
                                    .when(is_sticky, |s| {
                                        s.child(
                                            div()
                                                .px(px(8.0))
                                                .py(px(2.0))
                                                .rounded(px(10.0))
                                                .bg(theme::TAG_BG)
                                                .border_1()
                                                .border_color(theme::TAG_BORDER)
                                                .text_size(px(11.0))
                                                .text_color(theme::TAG_TEXT)
                                                .child("📌 Sticky"),
                                        )
                                    }),
                            )
                            .when(is_recents && has_recents, |this| {
                                this.child(
                                    div()
                                        .id("clear-recents-btn")
                                        .px(px(10.0))
                                        .py(px(4.0))
                                        .rounded(px(6.0))
                                        .bg(if clear_confirming {
                                            theme::DANGER
                                        } else {
                                            theme::DANGER_SOFT_BG
                                        })
                                        .border_1()
                                        .border_color(if clear_confirming {
                                            theme::DANGER
                                        } else {
                                            theme::DANGER_BORDER
                                        })
                                        .text_size(px(12.0))
                                        .text_color(if clear_confirming {
                                            theme::TEXT_PRIMARY
                                        } else {
                                            theme::DANGER_TEXT
                                        })
                                        .cursor_pointer()
                                        .hover(|s| {
                                            s.bg(theme::DANGER_SOFT_HOVER)
                                                .text_color(theme::TEXT_PRIMARY)
                                        })
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(|app, _, _, cx| {
                                                cx.stop_propagation();
                                                app.toggle_clear_confirm(cx);
                                            }),
                                        )
                                        .child(if clear_confirming {
                                            "🗑️ ¿Vaciar todo?"
                                        } else {
                                            "🗑️ Vaciar"
                                        }),
                                )
                            }),
                    )
                    // Scrollable Results Area
                    .child(
                        div()
                            .id("results-scroll")
                            .flex_1()
                            .min_h(px(0.0))
                            .w_full()
                            .overflow_y_scroll()
                            .track_scroll(&self.results_scroll)
                            .child(if is_recents {
                                self.render_recents_grid(cx).into_any_element()
                            } else {
                                self.render_list_view(cx).into_any_element()
                            }),
                    )
                    // Footer Keyboard Hints
                    .child(
                        div()
                            .w_full()
                            .px(px(14.0))
                            .py(px(9.0))
                            .bg(theme::PANEL_DARK)
                            .border_t_1()
                            .border_color(theme::BORDER_FAINT)
                            .flex()
                            .items_center()
                            .justify_center()
                            .gap(px(14.0))
                            .flex_shrink_0()
                            .when(is_recents, |s| {
                                s.child(Self::footer_hint("Supr", "Quitar"))
                                    .child(Self::footer_hint("Clic der.", "Opciones"))
                            })
                            .child(Self::footer_hint("Ctrl+N", "Nuevo"))
                            .child(Self::footer_hint("Tab", "Pestañas"))
                            .child(Self::footer_hint("Esc", "Ocultar")),
                    )
                    // Context Menu Overlay
                    .when_some(self.context_menu.clone(), |this, menu| {
                        this.child(self.render_context_menu(&menu, cx))
                    })
                    // Toast Notification
                    .when_some(self.toast.clone(), |this, toast| {
                        this.child(
                            div()
                                .id("toast-pill")
                                .absolute()
                                .bottom(px(42.0))
                                .left(px(0.0))
                                .right(px(0.0))
                                .flex()
                                .justify_center()
                                .child(
                                    div()
                                        .bg(theme::TOAST_BG)
                                        .border_1()
                                        .border_color(theme::BORDER_MEDIUM)
                                        .rounded(px(20.0))
                                        .px(px(14.0))
                                        .py(px(6.0))
                                        .flex()
                                        .items_center()
                                        .gap(px(10.0))
                                        .text_size(px(12.0))
                                        .text_color(theme::TEXT_PRIMARY)
                                        .child(toast.message)
                                        .when(toast.can_undo, |s| {
                                            s.child(
                                                div()
                                                    .id("toast-undo-btn")
                                                    .bg(theme::TAB_ACTIVE_BG)
                                                    .border_1()
                                                    .border_color(theme::ACCENT)
                                                    .rounded(px(10.0))
                                                    .px(px(8.0))
                                                    .py(px(2.0))
                                                    .text_size(px(11.0))
                                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                                    .text_color(theme::TEXT_PRIMARY)
                                                    .cursor_pointer()
                                                    .hover(|h| h.bg(theme::ACCENT))
                                                    .on_mouse_down(
                                                        MouseButton::Left,
                                                        cx.listener(|app, _, _, cx| {
                                                            cx.stop_propagation();
                                                            app.undo_last_recents(cx);
                                                        }),
                                                    )
                                                    .child("Deshacer"),
                                            )
                                        }),
                                ),
                        )
                    })
                    // Create / Edit Modal
                    .when(self.modal.open, |this| {
                        this.child(render_emoji_modal(&self.modal, &self.emoji_fonts, window, cx))
                    })
    }
}
