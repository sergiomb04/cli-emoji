use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, Context, Entity, FocusHandle, Focusable, Font, FontFallbacks, FontFeatures,
    FontStyle, FontWeight, KeyBinding, ListAlignment, ListOffset, ListState, MouseButton,
    MouseDownEvent, SharedString, Subscription, Window, actions, div, list, prelude::*, px, svg,
};

use crate::core::data::{EmojiCatalog, EmojiCategory, SaveEmojiRequest, SkinTone};
use crate::core::recents::RecentsService;
use crate::core::search::SearchEngine;
use crate::platform::{AnchorRect, PlatformCommand};
#[cfg(target_os = "windows")]
use crate::platform::win32;
use crate::ui::fonts::{EmojiFontSupport, SYSTEM_EMOJI_FONT};
use crate::ui::modal::{EmojiModalState, ModalMode, render_emoji_modal};
use crate::ui::text_input::{TextInput, TextInputEvent};
use crate::ui::theme;

const GRID_COLS: usize = 9;
const VARIANT_POPOVER_COLS: usize = 6;

actions!(
    emoji_app,
    [
        MoveUp,
        MoveDown,
        MoveLeft,
        MoveRight,
        ConfirmSelect,
        EscapeAction,
        NextCategory,
        PrevCategory,
        ToggleVariantPopover,
        CycleSkinToneNext,
        CycleSkinTonePrev,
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
        KeyBinding::new("tab", NextCategory, Some("EmojiApp")),
        KeyBinding::new("shift-tab", PrevCategory, Some("EmojiApp")),
        KeyBinding::new("ctrl-space", ToggleVariantPopover, Some("EmojiApp")),
        KeyBinding::new("shift-enter", ToggleVariantPopover, Some("EmojiApp")),
        KeyBinding::new("alt-right", CycleSkinToneNext, Some("EmojiApp")),
        KeyBinding::new("alt-left", CycleSkinTonePrev, Some("EmojiApp")),
        KeyBinding::new("ctrl-n", OpenCreateModal, Some("EmojiApp")),
        KeyBinding::new("ctrl-z", UndoAction, Some("EmojiApp")),
        KeyBinding::new("escape", EscapeAction, Some("EmojiApp")),
        KeyBinding::new("escape", EscapeAction, Some("EmojiModal")),
    ]);
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum SidebarSection {
    Recents,
    Category(EmojiCategory),
}

impl SidebarSection {
    const ALL: [SidebarSection; 10] = [
        SidebarSection::Recents,
        SidebarSection::Category(EmojiCategory::SmileysAndEmotion),
        SidebarSection::Category(EmojiCategory::PeopleAndBody),
        SidebarSection::Category(EmojiCategory::AnimalsAndNature),
        SidebarSection::Category(EmojiCategory::FoodAndDrink),
        SidebarSection::Category(EmojiCategory::TravelAndPlaces),
        SidebarSection::Category(EmojiCategory::Activities),
        SidebarSection::Category(EmojiCategory::Objects),
        SidebarSection::Category(EmojiCategory::Symbols),
        SidebarSection::Category(EmojiCategory::Flags),
    ];

    const fn label_es(self) -> &'static str {
        match self {
            SidebarSection::Recents => "USADOS FRECUENTEMENTE",
            SidebarSection::Category(cat) => cat.label_es(),
        }
    }

    const fn icon_path(self) -> &'static str {
        match self {
            SidebarSection::Recents => "icons/recent.svg",
            SidebarSection::Category(cat) => cat.icon_path(),
        }
    }
}

#[derive(Clone, Debug)]
enum CellSource {
    Recent { recent_index: usize, emoji: String },
    Catalog { entry_index: usize },
}

#[derive(Clone, Debug)]
struct GridCell {
    list_row_index: usize,
    visual_emoji_row: usize,
    col_index: usize,
    section: SidebarSection,
    source: CellSource,
}

#[derive(Clone, Debug)]
enum GridRow {
    SectionHeader {
        section: SidebarSection,
        title: SharedString,
        is_recents: bool,
    },
    EmojiRow {
        section: SidebarSection,
        /// Indices into `EmojiApp::grid_cells` (1..=GRID_COLS).
        cell_indices: Vec<usize>,
    },
    EmptySearch {
        query: String,
    },
}

impl GridRow {
    fn section(&self) -> Option<SidebarSection> {
        match self {
            GridRow::SectionHeader { section, .. } | GridRow::EmojiRow { section, .. } => {
                Some(*section)
            }
            GridRow::EmptySearch { .. } => None,
        }
    }
}

#[derive(Clone, Debug)]
struct ContextMenuState {
    x: f32,
    y: f32,
    emoji: String,
    entry_index: Option<usize>,
    recent_index: Option<usize>,
}

#[derive(Clone, Debug)]
struct VariantPopoverState {
    entry_index: usize,
    options: Vec<String>,
    selected_option: usize,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum TopUtilButton {
    Add,
    Build,
    Reload,
    Close,
}

#[derive(Clone, Debug)]
struct ToastState {
    message: SharedString,
    can_undo: bool,
}

pub struct EmojiApp {
    focus_handle: FocusHandle,
    search_input: Entity<TextInput>,
    list_state: ListState,
    catalog: EmojiCatalog,
    search_engine: SearchEngine,
    recents: RecentsService,
    emoji_fonts: EmojiFontSupport,

    // Virtualized grid state
    grid_rows: Vec<GridRow>,
    grid_cells: Vec<GridCell>,
    /// Lookup from `visual_emoji_row` -> slice range `(start_cell_idx, end_cell_idx)` in `grid_cells`.
    visual_rows: Vec<(usize, usize)>,
    /// Lookup from `SidebarSection` -> `(header_list_row_idx, first_cell_idx)`.
    section_anchors: Vec<(SidebarSection, usize, usize)>,

    active_section: SidebarSection,
    selected_cell: usize,
    hovered_cell: Option<usize>,
    inspected_cell: usize,

    skin_picker_open: bool,
    variant_popover: Option<VariantPopoverState>,
    hovered_top_btn: Option<TopUtilButton>,

    is_visible: bool,
    is_sticky_mode: bool,
    hwnd: isize,
    last_foreground_hwnd: isize,
    last_anchor: Option<AnchorRect>,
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
            TextInput::new(cx, "Buscar emojis...", px(14.5), px(22.0), false, false)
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
                    this.delete_selected_recent_if_applicable(cx);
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
        let hwnd = {
            let h = win32::extract_hwnd(window).unwrap_or(0);
            win32::register_overlay_hwnd(h);
            h
        };
        #[cfg(not(target_os = "windows"))]
        let hwnd = 0;

        let list_state = ListState::new(0, ListAlignment::Top, px(240.0));
        let weak_self = cx.weak_entity();
        list_state.set_scroll_handler(move |event, _window, cx| {
            let first_visible = event.visible_range.start;
            let _ = weak_self.update(cx, |this, cx| {
                if let Some(sec) = this
                    .grid_rows
                    .get(first_visible)
                    .and_then(GridRow::section)
                {
                    if this.active_section != sec {
                        this.active_section = sec;
                        cx.notify();
                    }
                }
            });
        });

        let initial_section = if recents.recents().is_empty() {
            SidebarSection::Category(EmojiCategory::SmileysAndEmotion)
        } else {
            SidebarSection::Recents
        };

        let mut app = Self {
            focus_handle,
            search_input,
            list_state,
            catalog,
            search_engine: SearchEngine::new(),
            recents,
            emoji_fonts,
            grid_rows: Vec::new(),
            grid_cells: Vec::new(),
            visual_rows: Vec::new(),
            section_anchors: Vec::new(),
            active_section: initial_section,
            selected_cell: 0,
            hovered_cell: None,
            inspected_cell: 0,
            skin_picker_open: false,
            variant_popover: None,
            hovered_top_btn: None,
            is_visible: false,
            is_sticky_mode: false,
            hwnd,
            last_foreground_hwnd: 0,
            last_anchor: None,
            last_shown_at: None,
            clear_confirming: false,
            clear_confirm_gen: 0,
            context_menu: None,
            toast: None,
            toast_gen: 0,
            last_undo_recents: None,
            modal: EmojiModalState::new(modal_emoji_input, modal_keywords_input),
            _subscriptions: subscriptions,
        };

        app.rebuild_grid("", true);
        app
    }

    // ==========================================
    // Virtualized Grid Builder
    // ==========================================

    fn rebuild_grid(&mut self, query: &str, reset_scroll: bool) {
        self.grid_rows.clear();
        self.grid_cells.clear();
        self.visual_rows.clear();
        self.section_anchors.clear();

        let trimmed = query.trim();

        if trimmed.is_empty() {
            // 1. Frequently Used / Recents section (if non-empty)
            let recents_snapshot: Vec<String> = self.recents.recents().to_vec();
            if !recents_snapshot.is_empty() {
                let header_row_ix = self.grid_rows.len();
                let first_cell_ix = self.grid_cells.len();
                self.grid_rows.push(GridRow::SectionHeader {
                    section: SidebarSection::Recents,
                    title: SidebarSection::Recents.label_es().into(),
                    is_recents: true,
                });

                for chunk in recents_snapshot.chunks(GRID_COLS) {
                    let list_row_ix = self.grid_rows.len();
                    let visual_row_ix = self.visual_rows.len();
                    let row_start_cell = self.grid_cells.len();
                    let mut row_cells = Vec::with_capacity(chunk.len());

                    for (col, emoji) in chunk.iter().enumerate() {
                        let recent_idx =
                            (visual_row_ix * GRID_COLS) + col;
                        let cell_ix = self.grid_cells.len();
                        self.grid_cells.push(GridCell {
                            list_row_index: list_row_ix,
                            visual_emoji_row: visual_row_ix,
                            col_index: col,
                            section: SidebarSection::Recents,
                            source: CellSource::Recent {
                                recent_index: recent_idx,
                                emoji: emoji.clone(),
                            },
                        });
                        row_cells.push(cell_ix);
                    }

                    self.visual_rows
                        .push((row_start_cell, self.grid_cells.len()));
                    self.grid_rows.push(GridRow::EmojiRow {
                        section: SidebarSection::Recents,
                        cell_indices: row_cells,
                    });
                }

                self.section_anchors.push((
                    SidebarSection::Recents,
                    header_row_ix,
                    first_cell_ix,
                ));
            }

            // 2. All 9 Unicode Categories in continuous scrollable sections
            for cat in EmojiCategory::ALL {
                let cat_indices = self.catalog.indices_for_category(cat);
                if cat_indices.is_empty() {
                    continue;
                }
                let sec = SidebarSection::Category(cat);
                let header_row_ix = self.grid_rows.len();
                let first_cell_ix = self.grid_cells.len();

                self.grid_rows.push(GridRow::SectionHeader {
                    section: sec,
                    title: sec.label_es().into(),
                    is_recents: false,
                });

                for chunk in cat_indices.chunks(GRID_COLS) {
                    let list_row_ix = self.grid_rows.len();
                    let visual_row_ix = self.visual_rows.len();
                    let row_start_cell = self.grid_cells.len();
                    let mut row_cells = Vec::with_capacity(chunk.len());

                    for (col, &entry_index) in chunk.iter().enumerate() {
                        let cell_ix = self.grid_cells.len();
                        self.grid_cells.push(GridCell {
                            list_row_index: list_row_ix,
                            visual_emoji_row: visual_row_ix,
                            col_index: col,
                            section: sec,
                            source: CellSource::Catalog { entry_index },
                        });
                        row_cells.push(cell_ix);
                    }

                    self.visual_rows
                        .push((row_start_cell, self.grid_cells.len()));
                    self.grid_rows.push(GridRow::EmojiRow {
                        section: sec,
                        cell_indices: row_cells,
                    });
                }

                self.section_anchors
                    .push((sec, header_row_ix, first_cell_ix));
            }
        } else {
            // Search Mode: 9-column ranked grid of matching emojis
            let matches = self.search_engine.search(trimmed, self.catalog.entries());
            if matches.is_empty() {
                self.grid_rows.push(GridRow::EmptySearch {
                    query: trimmed.to_string(),
                });
            } else {
                let sec = SidebarSection::Category(EmojiCategory::SmileysAndEmotion);
                self.grid_rows.push(GridRow::SectionHeader {
                    section: sec,
                    title: format!("RESULTADOS DE BÚSQUEDA ({})", matches.len()).into(),
                    is_recents: false,
                });

                for chunk in matches.chunks(GRID_COLS) {
                    let list_row_ix = self.grid_rows.len();
                    let visual_row_ix = self.visual_rows.len();
                    let row_start_cell = self.grid_cells.len();
                    let mut row_cells = Vec::with_capacity(chunk.len());

                    for (col, &entry_index) in chunk.iter().enumerate() {
                        let cell_ix = self.grid_cells.len();
                        self.grid_cells.push(GridCell {
                            list_row_index: list_row_ix,
                            visual_emoji_row: visual_row_ix,
                            col_index: col,
                            section: sec,
                            source: CellSource::Catalog { entry_index },
                        });
                        row_cells.push(cell_ix);
                    }

                    self.visual_rows
                        .push((row_start_cell, self.grid_cells.len()));
                    self.grid_rows.push(GridRow::EmojiRow {
                        section: sec,
                        cell_indices: row_cells,
                    });
                }
            }
        }

        if reset_scroll {
            self.list_state.reset(self.grid_rows.len());
            self.selected_cell = 0;
            self.hovered_cell = None;
            self.inspected_cell = 0;
            if let Some(first_cell) = self.grid_cells.first() {
                self.active_section = first_cell.section;
            }
        } else {
            let prev_count = self.list_state.item_count();
            self.list_state.splice(0..prev_count, self.grid_rows.len());
            if self.grid_cells.is_empty() {
                self.selected_cell = 0;
                self.inspected_cell = 0;
            } else {
                self.selected_cell = self.selected_cell.min(self.grid_cells.len() - 1);
                self.inspected_cell = self.inspected_cell.min(self.grid_cells.len() - 1);
            }
            self.hovered_cell = None;
        }
    }

    fn resolved_emoji_for_cell(&self, cell: &GridCell) -> String {
        let tone = self.recents.skin_tone();
        match &cell.source {
            CellSource::Recent { emoji, .. } => emoji.clone(),
            CellSource::Catalog { entry_index } => self.catalog.entries()[*entry_index]
                .emoji_for_tone(tone)
                .to_string(),
        }
    }

    fn base_entry_index_for_cell(&self, cell: &GridCell) -> Option<usize> {
        match &cell.source {
            CellSource::Catalog { entry_index } => Some(*entry_index),
            CellSource::Recent { emoji, .. } => {
                self.catalog.base_entry_for(emoji).map(|e| e.id)
            }
        }
    }

    // ==========================================
    // Window / Lifecycle Commands
    // ==========================================

    pub fn handle_platform_command(
        &mut self,
        cmd: PlatformCommand,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match cmd {
            PlatformCommand::ToggleOverlay {
                sticky,
                prev_hwnd,
                anchor,
            } => {
                if self.is_visible && self.is_sticky_mode == sticky {
                    self.hide_overlay(cx);
                    return;
                }
                if !self.is_visible && prev_hwnd != 0 && prev_hwnd != self.hwnd {
                    self.last_foreground_hwnd = prev_hwnd;
                    self.last_anchor = anchor;
                }
                self.is_sticky_mode = sticky;
                self.show_overlay(window, cx);
            }
            PlatformCommand::ShowNormal { prev_hwnd, anchor } => {
                if !self.is_visible && prev_hwnd != 0 && prev_hwnd != self.hwnd {
                    self.last_foreground_hwnd = prev_hwnd;
                    self.last_anchor = anchor;
                }
                self.is_sticky_mode = false;
                self.show_overlay(window, cx);
            }
        }
    }

    pub fn show_overlay(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.modal.open {
            self.modal.open = false;
            self.modal.error = None;
            self.modal.confirm_delete = false;
        }
        self.context_menu = None;
        self.skin_picker_open = false;
        self.variant_popover = None;
        self.clear_confirming = false;

        self.search_input.update(cx, |input, cx| input.clear(cx));
        self.rebuild_grid("", true);

        self.is_visible = true;
        self.last_shown_at = Some(Instant::now());

        #[cfg(target_os = "windows")]
        win32::show_overlay_at_anchor(
            self.hwnd,
            theme::WINDOW_WIDTH,
            theme::WINDOW_HEIGHT,
            self.last_anchor,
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
        self.skin_picker_open = false;
        self.variant_popover = None;
        self.clear_confirming = false;

        #[cfg(target_os = "windows")]
        win32::hide_overlay(self.hwnd);

        cx.notify();
    }

    fn on_search_changed(&mut self, query: &str, cx: &mut Context<Self>) {
        self.context_menu = None;
        self.skin_picker_open = false;
        self.variant_popover = None;
        self.clear_confirming = false;
        self.rebuild_grid(query, true);
        cx.notify();
    }

    fn jump_to_section(&mut self, section: SidebarSection, cx: &mut Context<Self>) {
        self.context_menu = None;
        self.skin_picker_open = false;
        self.variant_popover = None;
        self.clear_confirming = false;

        if section == SidebarSection::Recents && self.recents.recents().is_empty() {
            self.show_toast("Aún no tienes emojis usados recientemente", false, cx);
            return;
        }

        if !self.search_input.read(cx).text().is_empty() {
            self.search_input.update(cx, |input, cx| input.clear(cx));
            self.rebuild_grid("", true);
        }

        if let Some(&(_, header_row_ix, first_cell_ix)) = self
            .section_anchors
            .iter()
            .find(|(sec, _, _)| *sec == section)
        {
            self.active_section = section;
            self.selected_cell = first_cell_ix;
            self.hovered_cell = None;
            self.inspected_cell = first_cell_ix;
            self.list_state.scroll_to(ListOffset {
                item_ix: header_row_ix,
                offset_in_item: px(0.0),
            });
            cx.notify();
        }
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
        self.context_menu = None;
        self.skin_picker_open = false;
        self.variant_popover = None;

        let target_hwnd = self.last_foreground_hwnd;
        let sticky = self.is_sticky_mode;

        self.hide_overlay(cx);

        #[cfg(target_os = "windows")]
        win32::insert_emoji_in_background(target_hwnd, emoji);

        if sticky {
            let fallback_anchor = self.last_anchor;
            cx.spawn_in(window, async move |this, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(900))
                    .await;
                #[cfg(target_os = "windows")]
                let refreshed_anchor = cx
                    .background_executor()
                    .spawn(async move {
                        win32::query_caret_anchor(target_hwnd).or(fallback_anchor)
                    })
                    .await;
                #[cfg(not(target_os = "windows"))]
                let refreshed_anchor = fallback_anchor;

                let _ = this.update_in(cx, |app, window, cx| {
                    if app.is_sticky_mode {
                        app.last_anchor = refreshed_anchor;
                        app.show_overlay(window, cx);
                    }
                });
            })
            .detach();
        }
    }

    // ==========================================
    // Skin Tone & Variant Popover Operations
    // ==========================================

    fn set_global_skin_tone(&mut self, tone: SkinTone, cx: &mut Context<Self>) {
        self.recents.set_skin_tone(tone);
        self.skin_picker_open = false;
        cx.notify();
    }

    fn open_variant_popover_for_entry(&mut self, entry_index: usize, cx: &mut Context<Self>) {
        let Some(entry) = self.catalog.entries().get(entry_index) else {
            return;
        };
        if entry.variants.is_empty() {
            return;
        }

        let active_emoji = entry.emoji_for_tone(self.recents.skin_tone());
        let mut options = Vec::with_capacity(1 + entry.variants.len());
        options.push(entry.emoji.clone());
        for v in &entry.variants {
            options.push(v.emoji.clone());
        }
        let selected_option = options
            .iter()
            .position(|e| e == active_emoji)
            .unwrap_or(0);

        self.context_menu = None;
        self.skin_picker_open = false;
        self.variant_popover = Some(VariantPopoverState {
            entry_index,
            options,
            selected_option,
        });
        cx.notify();
    }

    // ==========================================
    // Recents Management
    // ==========================================

    fn delete_selected_recent_if_applicable(&mut self, cx: &mut Context<Self>) {
        if let Some(cell) = self.grid_cells.get(self.selected_cell) {
            if let CellSource::Recent { recent_index, .. } = cell.source {
                self.remove_recent_at(recent_index, cx);
            }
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
        let q = self.search_input.read(cx).text().to_string();
        self.rebuild_grid(&q, false);

        self.show_toast(format!("Emoji {} quitado de frecuentes", emoji), true, cx);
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
        let q = self.search_input.read(cx).text().to_string();
        self.rebuild_grid(&q, true);
        self.show_toast("Emojis frecuentes vaciados", true, cx);
    }

    fn undo_last_recents(&mut self, cx: &mut Context<Self>) {
        let Some(prev) = self.last_undo_recents.take() else {
            return;
        };
        self.recents.set_recents(prev);
        let q = self.search_input.read(cx).text().to_string();
        self.rebuild_grid(&q, true);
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
                self.rebuild_grid(&q, false);
                let msg = if compile_json {
                    format!("⚡ TXT compilado a JSON ({} emojis)", total)
                } else {
                    format!("↻ Catálogo recargado ({} emojis)", total)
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
        self.skin_picker_open = false;
        self.variant_popover = None;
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
        self.skin_picker_open = false;
        self.variant_popover = None;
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
                self.rebuild_grid(&q, false);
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
                self.rebuild_grid(&q, false);
                self.close_modal(window, cx);
                self.show_toast(
                    format!("🗑️ Emoji {} eliminado del catálogo", target),
                    false,
                    cx,
                );
            }
            Err(err) => {
                self.modal.error = Some(err);
                self.modal.confirm_delete = false;
                cx.notify();
            }
        }
    }

    // ==========================================
    // 2D Keyboard Navigation & Action Handlers
    // ==========================================

    fn reveal_selected_cell(&mut self, cx: &mut Context<Self>) {
        self.hovered_cell = None;
        self.inspected_cell = self.selected_cell;
        if let Some(cell) = self.grid_cells.get(self.selected_cell) {
            self.active_section = cell.section;
            let target_row = if cell.list_row_index > 0
                && matches!(
                    self.grid_rows.get(cell.list_row_index - 1),
                    Some(GridRow::SectionHeader { .. })
                ) {
                cell.list_row_index - 1
            } else {
                cell.list_row_index
            };
            self.list_state.scroll_to_reveal_item(target_row);
            if target_row != cell.list_row_index {
                self.list_state.scroll_to_reveal_item(cell.list_row_index);
            }
        }
        cx.notify();
    }

    fn on_move_up(&mut self, _: &MoveUp, _: &mut Window, cx: &mut Context<Self>) {
        self.context_menu = None;
        self.skin_picker_open = false;

        if let Some(pop) = &mut self.variant_popover {
            pop.selected_option = pop.selected_option.saturating_sub(VARIANT_POPOVER_COLS);
            cx.notify();
            return;
        }

        let Some(cur) = self.grid_cells.get(self.selected_cell) else {
            return;
        };
        if cur.visual_emoji_row == 0 {
            return;
        }
        let prev_vrow = cur.visual_emoji_row - 1;
        let (start, end) = self.visual_rows[prev_vrow];
        let row_len = end - start;
        self.selected_cell = start + cur.col_index.min(row_len.saturating_sub(1));
        self.reveal_selected_cell(cx);
    }

    fn on_move_down(&mut self, _: &MoveDown, _: &mut Window, cx: &mut Context<Self>) {
        self.context_menu = None;
        self.skin_picker_open = false;

        if let Some(pop) = &mut self.variant_popover {
            let max_ix = pop.options.len().saturating_sub(1);
            pop.selected_option = (pop.selected_option + VARIANT_POPOVER_COLS).min(max_ix);
            cx.notify();
            return;
        }

        let Some(cur) = self.grid_cells.get(self.selected_cell) else {
            return;
        };
        let next_vrow = cur.visual_emoji_row + 1;
        if next_vrow >= self.visual_rows.len() {
            return;
        }
        let (start, end) = self.visual_rows[next_vrow];
        let row_len = end - start;
        self.selected_cell = start + cur.col_index.min(row_len.saturating_sub(1));
        self.reveal_selected_cell(cx);
    }

    fn on_move_left(&mut self, _: &MoveLeft, _: &mut Window, cx: &mut Context<Self>) {
        self.context_menu = None;
        self.skin_picker_open = false;

        if let Some(pop) = &mut self.variant_popover {
            let len = pop.options.len();
            if len > 0 {
                pop.selected_option = (pop.selected_option + len - 1) % len;
                cx.notify();
            }
            return;
        }

        if self.selected_cell > 0 {
            self.selected_cell -= 1;
            self.reveal_selected_cell(cx);
        }
    }

    fn on_move_right(&mut self, _: &MoveRight, _: &mut Window, cx: &mut Context<Self>) {
        self.context_menu = None;
        self.skin_picker_open = false;

        if let Some(pop) = &mut self.variant_popover {
            let len = pop.options.len();
            if len > 0 {
                pop.selected_option = (pop.selected_option + 1) % len;
                cx.notify();
            }
            return;
        }

        if self.selected_cell + 1 < self.grid_cells.len() {
            self.selected_cell += 1;
            self.reveal_selected_cell(cx);
        }
    }

    fn on_confirm_select(
        &mut self,
        _: &ConfirmSelect,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(pop) = &self.variant_popover {
            if let Some(chosen) = pop.options.get(pop.selected_option).cloned() {
                self.select_and_insert_emoji(chosen, window, cx);
            }
            return;
        }

        if let Some(cell) = self.grid_cells.get(self.selected_cell) {
            let chosen = self.resolved_emoji_for_cell(cell);
            self.select_and_insert_emoji(chosen, window, cx);
        }
    }

    fn on_toggle_variant_popover(
        &mut self,
        _: &ToggleVariantPopover,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.variant_popover.is_some() {
            self.variant_popover = None;
            cx.notify();
            return;
        }
        let target_cell = self.hovered_cell.unwrap_or(self.selected_cell);
        if let Some(entry_ix) = self
            .grid_cells
            .get(target_cell)
            .and_then(|c| self.base_entry_index_for_cell(c))
        {
            self.open_variant_popover_for_entry(entry_ix, cx);
        }
    }

    fn on_cycle_skin_tone_next(
        &mut self,
        _: &CycleSkinToneNext,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let cur = self.recents.skin_tone();
        let idx = SkinTone::ALL
            .iter()
            .position(|&t| t == cur)
            .unwrap_or(0);
        let next = SkinTone::ALL[(idx + 1) % SkinTone::ALL.len()];
        self.set_global_skin_tone(next, cx);
        self.show_toast(format!("{} {}", next.preview_hand(), next.label_es()), false, cx);
    }

    fn on_cycle_skin_tone_prev(
        &mut self,
        _: &CycleSkinTonePrev,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let cur = self.recents.skin_tone();
        let idx = SkinTone::ALL
            .iter()
            .position(|&t| t == cur)
            .unwrap_or(0);
        let prev = SkinTone::ALL[(idx + SkinTone::ALL.len() - 1) % SkinTone::ALL.len()];
        self.set_global_skin_tone(prev, cx);
        self.show_toast(format!("{} {}", prev.preview_hand(), prev.label_es()), false, cx);
    }

    fn on_next_category(&mut self, _: &NextCategory, _: &mut Window, cx: &mut Context<Self>) {
        if self.section_anchors.is_empty() {
            return;
        }
        let cur_pos = self
            .section_anchors
            .iter()
            .position(|(sec, _, _)| *sec == self.active_section)
            .unwrap_or(0);
        let next_sec = self.section_anchors[(cur_pos + 1) % self.section_anchors.len()].0;
        self.jump_to_section(next_sec, cx);
    }

    fn on_prev_category(&mut self, _: &PrevCategory, _: &mut Window, cx: &mut Context<Self>) {
        if self.section_anchors.is_empty() {
            return;
        }
        let cur_pos = self
            .section_anchors
            .iter()
            .position(|(sec, _, _)| *sec == self.active_section)
            .unwrap_or(0);
        let len = self.section_anchors.len();
        let prev_sec = self.section_anchors[(cur_pos + len - 1) % len].0;
        self.jump_to_section(prev_sec, cx);
    }

    fn on_escape(&mut self, _: &EscapeAction, window: &mut Window, cx: &mut Context<Self>) {
        if self.modal.open {
            self.close_modal(window, cx);
            return;
        }
        if self.variant_popover.is_some() {
            self.variant_popover = None;
            cx.notify();
            return;
        }
        if self.skin_picker_open {
            self.skin_picker_open = false;
            cx.notify();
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
        self.delete_selected_recent_if_applicable(cx);
    }

    fn open_context_menu(
        &mut self,
        event: &MouseDownEvent,
        cell_index: usize,
        cx: &mut Context<Self>,
    ) {
        let Some(cell) = self.grid_cells.get(cell_index) else {
            return;
        };
        let emoji = self.resolved_emoji_for_cell(cell);
        let entry_index = self.base_entry_index_for_cell(cell);
        let recent_index = match cell.source {
            CellSource::Recent { recent_index, .. } => Some(recent_index),
            CellSource::Catalog { .. } => None,
        };
        let has_variants = entry_index
            .and_then(|ix| self.catalog.entries().get(ix))
            .is_some_and(|e| !e.variants.is_empty());

        let menu_w = 236.0;
        let mut menu_h = 84.0;
        if has_variants {
            menu_h += 48.0;
        }
        if recent_index.is_some() {
            menu_h += 76.0;
        }

        let clamped_x = f32::from(event.position.x)
            .min(theme::WINDOW_WIDTH - menu_w - 10.0)
            .max(10.0);
        let clamped_y = f32::from(event.position.y)
            .min(theme::WINDOW_HEIGHT - menu_h - 10.0)
            .max(10.0);

        self.skin_picker_open = false;
        self.variant_popover = None;
        self.inspected_cell = cell_index;
        self.context_menu = Some(ContextMenuState {
            x: clamped_x,
            y: clamped_y,
            emoji,
            entry_index,
            recent_index,
        });
        cx.notify();
    }

    // ==========================================
    // Render Helpers
    // ==========================================

    fn render_virtual_grid_row(
        &self,
        row_ix: usize,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(row) = self.grid_rows.get(row_ix) else {
            return div().into_any_element();
        };

        match row {
            GridRow::SectionHeader {
                title, is_recents, ..
            } => {
                let is_rec = *is_recents;
                let clear_confirming = self.clear_confirming;
                let title_text = title.clone();

                div()
                    .id(("sec-hdr", row_ix))
                    .w_full()
                    .px(px(12.0))
                    .pt(if row_ix == 0 { px(8.0) } else { px(14.0) })
                    .pb(px(6.0))
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(11.5))
                            .font_weight(FontWeight::BOLD)
                            .text_color(theme::TEXT_CATEGORY)
                            .child(title_text),
                    )
                    .when(is_rec, |s| {
                        s.child(
                            div()
                                .id("hdr-clear-recents")
                                .px(px(7.0))
                                .py(px(2.0))
                                .rounded(px(4.0))
                                .text_size(px(11.0))
                                .text_color(if clear_confirming {
                                    theme::DANGER_TEXT
                                } else {
                                    theme::TEXT_MUTED
                                })
                                .when(clear_confirming, |b| b.bg(theme::DANGER_SOFT_BG))
                                .cursor_pointer()
                                .hover(|h| {
                                    h.bg(theme::DANGER_SOFT_BG).text_color(theme::DANGER_TEXT)
                                })
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|app, _, _, cx| {
                                        cx.stop_propagation();
                                        app.toggle_clear_confirm(cx);
                                    }),
                                )
                                .child(if clear_confirming {
                                    "¿Vaciar?"
                                } else {
                                    "Limpiar"
                                }),
                        )
                    })
                    .into_any_element()
            }

            GridRow::EmojiRow { cell_indices, .. } => {
                let missing = GRID_COLS.saturating_sub(cell_indices.len());
                let indices = cell_indices.clone();

                div()
                    .id(("emoji-row", row_ix))
                    .w_full()
                    .px(px(10.0))
                    .py(px(1.5))
                    .flex()
                    .items_center()
                    .gap(px(3.0))
                    .children(indices.into_iter().map(|cell_ix| {
                        let cell = &self.grid_cells[cell_ix];
                        let emoji = self.resolved_emoji_for_cell(cell);
                        let emoji_font = self.emoji_fonts.font_family_for(&emoji);
                        let is_selected =
                            self.hovered_cell.is_none() && self.selected_cell == cell_ix;
                        let is_hovered = self.hovered_cell == Some(cell_ix);
                        let entry_ix_opt = self.base_entry_index_for_cell(cell);
                        let has_variants = entry_ix_opt
                            .and_then(|ix| self.catalog.entries().get(ix))
                            .is_some_and(|e| !e.variants.is_empty());
                        let emoji_for_click = emoji.clone();

                        div()
                            .id(("emoji-cell", cell_ix))
                            .relative()
                            .w(px(42.0))
                            .h(px(42.0))
                            .rounded(px(7.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .when(is_hovered || is_selected, |s| s.bg(theme::SELECTED_BG))
                            .when(is_selected, |s| {
                                s.border_1().border_color(theme::SELECTED_RING)
                            })
                            .hover(|h| h.bg(theme::GRID_ITEM_HOVER))
                            .on_hover(cx.listener(move |app, hovered: &bool, _, cx| {
                                if *hovered {
                                    app.hovered_cell = Some(cell_ix);
                                    app.inspected_cell = cell_ix;
                                } else if app.hovered_cell == Some(cell_ix) {
                                    app.hovered_cell = None;
                                }
                                cx.notify();
                            }))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |app, event: &MouseDownEvent, window, cx| {
                                    cx.stop_propagation();
                                    app.selected_cell = cell_ix;
                                    app.inspected_cell = cell_ix;
                                    if event.modifiers.shift {
                                        if let Some(e_ix) = entry_ix_opt {
                                            app.open_variant_popover_for_entry(e_ix, cx);
                                            return;
                                        }
                                    }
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
                                    app.open_context_menu(event, cell_ix, cx);
                                }),
                            )
                            .child(
                                div()
                                    .font_family(emoji_font)
                                    .text_size(px(27.0))
                                    .line_height(px(32.0))
                                    .child(emoji),
                            )
                            .when(has_variants && (is_hovered || is_selected), |s| {
                                s.child(
                                    div()
                                        .absolute()
                                        .bottom(px(3.0))
                                        .right(px(3.0))
                                        .w(px(5.0))
                                        .h(px(5.0))
                                        .rounded(px(3.0))
                                        .bg(theme::TEXT_MUTED),
                                )
                            })
                    }))
                    .children((0..missing).map(|_| div().w(px(42.0)).h(px(42.0))))
                    .into_any_element()
            }

            GridRow::EmptySearch { query } => {
                let q_display = query.clone();
                let q_btn = query.clone();
                div()
                    .id("empty-search-state")
                    .w_full()
                    .py(px(64.0))
                    .px(px(24.0))
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(px(12.0))
                    .child(
                        svg()
                            .path("icons/search.svg")
                            .w(px(32.0))
                            .h(px(32.0))
                            .text_color(theme::TEXT_MUTED),
                    )
                    .child(
                        div()
                            .text_size(px(13.0))
                            .text_color(theme::TEXT_MUTED)
                            .child(format!("No se encontraron emojis para \"{}\"", q_display)),
                    )
                    .child(
                        div()
                            .id("empty-create-btn")
                            .mt(px(4.0))
                            .bg(theme::SEARCH_BOX_BG)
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
                                    app.open_create_modal(q_btn.clone(), window, cx);
                                }),
                            )
                            .child(format!("+ Añadir \"{}\" al catálogo", q_display)),
                    )
                    .into_any_element()
            }
        }
    }

    fn render_category_sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let has_recents = !self.recents.recents().is_empty();
        let is_searching = !self.search_input.read(cx).text().trim().is_empty();

        div()
            .w(px(48.0))
            .h_full()
            .bg(theme::SIDEBAR_BG)
            .border_r_1()
            .border_color(theme::BORDER_FAINT)
            .py(px(8.0))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(4.0))
            .flex_shrink_0()
            .children(SidebarSection::ALL.into_iter().enumerate().map(|(ix, sec)| {
                let is_active = !is_searching && self.active_section == sec;
                let dimmed = sec == SidebarSection::Recents && !has_recents;

                div()
                    .id(("sidebar-cat", ix))
                    .w(px(34.0))
                    .h(px(34.0))
                    .rounded(px(8.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .when(is_active, |s| s.bg(theme::SIDEBAR_ACTIVE_BG))
                    .when(!is_active, |s| s.hover(|h| h.bg(theme::SIDEBAR_HOVER_BG)))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |app, _, _, cx| {
                            cx.stop_propagation();
                            app.jump_to_section(sec, cx);
                        }),
                    )
                    .child(
                        svg()
                            .path(sec.icon_path())
                            .w(px(19.0))
                            .h(px(19.0))
                            .text_color(if is_active {
                                theme::SIDEBAR_ICON_ACTIVE
                            } else if dimmed {
                                gpui::rgba(0x86889166)
                            } else {
                                theme::SIDEBAR_ICON_INACTIVE
                            }),
                    )
            }))
    }

    fn render_bottom_inspector_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let cell_opt = self
            .grid_cells
            .get(self.inspected_cell)
            .or_else(|| self.grid_cells.first());

        let Some(cell) = cell_opt else {
            return div()
                .w_full()
                .h(px(48.0))
                .px(px(14.0))
                .bg(theme::BOTTOM_BAR_BG)
                .border_t_1()
                .border_color(theme::BORDER_FAINT)
                .flex()
                .items_center()
                .justify_between()
                .flex_shrink_0()
                .child(
                    div()
                        .text_size(px(12.5))
                        .text_color(theme::TEXT_MUTED)
                        .child("Ctrl+N para añadir un nuevo emoji"),
                )
                .into_any_element();
        };

        let display_emoji = self.resolved_emoji_for_cell(cell);
        let display_font = self.emoji_fonts.font_family_for(&display_emoji);
        let entry_opt = self
            .base_entry_index_for_cell(cell)
            .and_then(|ix| self.catalog.entries().get(ix));

        let (shortcode, secondary_kws, primary_tones, extra_variants_count, entry_ix_opt) =
            if let Some(entry) = entry_opt {
                let sc: SharedString = entry.shortcode().into();
                let sec: SharedString = if entry.keywords.len() > 1 {
                    entry.keywords[1..entry.keywords.len().min(5)]
                        .join(", ")
                        .into()
                } else {
                    SharedString::default()
                };
                let tones = entry.primary_tone_options();
                let extra = (entry.variants.len() + 1).saturating_sub(tones.len());
                (sc, sec, tones, extra, Some(entry.id))
            } else {
                let kws = self.catalog.keywords_for(&display_emoji);
                let first = kws.first().cloned().unwrap_or_else(|| "emoji".into());
                let sc: SharedString = format!(":{}:", first.replace(' ', "_")).into();
                (sc, SharedString::default(), Vec::new(), 0, None)
            };

        div()
            .w_full()
            .h(px(48.0))
            .px(px(12.0))
            .bg(theme::BOTTOM_BAR_BG)
            .border_t_1()
            .border_color(theme::BORDER_FAINT)
            .flex()
            .items_center()
            .justify_between()
            .gap(px(10.0))
            .flex_shrink_0()
            // Left: Big Emoji + :keyword: + secondary synonyms
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .flex_1()
                    .overflow_hidden()
                    .child(
                        div()
                            .font_family(display_font)
                            .text_size(px(28.0))
                            .line_height(px(32.0))
                            .flex_shrink_0()
                            .child(display_emoji.clone()),
                    )
                    .child(
                        div()
                            .flex()
                            .items_baseline()
                            .gap(px(7.0))
                            .overflow_hidden()
                            .child(
                                div()
                                    .text_size(px(14.0))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(theme::TEXT_PRIMARY)
                                    .flex_shrink_0()
                                    .child(shortcode),
                            )
                            .when(!secondary_kws.is_empty() && primary_tones.is_empty(), |s| {
                                s.child(
                                    div()
                                        .text_size(px(11.5))
                                        .text_color(theme::TEXT_MUTED)
                                        .overflow_hidden()
                                        .whitespace_nowrap()
                                        .child(secondary_kws),
                                )
                            }),
                    ),
            )
            // Right: Per-emoji skin-tone variants strip (or Sticky indicator)
            .child(if !primary_tones.is_empty() {
                div()
                    .flex()
                    .items_center()
                    .gap(px(2.0))
                    .bg(theme::SIDEBAR_BG)
                    .border_1()
                    .border_color(theme::BORDER_FAINT)
                    .rounded(px(7.0))
                    .px(px(4.0))
                    .py(px(2.0))
                    .flex_shrink_0()
                    .children(primary_tones.into_iter().enumerate().map(
                        |(t_idx, (_tone, v_emoji))| {
                            let is_active_variant = v_emoji == display_emoji;
                            let v_font = self.emoji_fonts.font_family_for(&v_emoji);
                            let v_click = v_emoji.clone();

                            div()
                                .id(("btm-variant", t_idx))
                                .w(px(26.0))
                                .h(px(26.0))
                                .rounded(px(5.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .when(is_active_variant, |s| s.bg(theme::SIDEBAR_ACTIVE_BG))
                                .hover(|h| h.bg(theme::GRID_ITEM_HOVER))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |app, _, window, cx| {
                                        cx.stop_propagation();
                                        app.select_and_insert_emoji(v_click.clone(), window, cx);
                                    }),
                                )
                                .child(
                                    div()
                                        .font_family(v_font)
                                        .text_size(px(18.0))
                                        .line_height(px(22.0))
                                        .child(v_emoji),
                                )
                        },
                    ))
                    .when(extra_variants_count > 0, |s| {
                        let e_ix = entry_ix_opt.unwrap_or(0);
                        s.child(
                            div()
                                .id("btm-more-variants")
                                .px(px(5.0))
                                .h(px(26.0))
                                .rounded(px(5.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_size(px(10.5))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme::TEXT_SECONDARY)
                                .cursor_pointer()
                                .hover(|h| {
                                    h.bg(theme::GRID_ITEM_HOVER).text_color(theme::TEXT_PRIMARY)
                                })
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |app, _, _, cx| {
                                        cx.stop_propagation();
                                        app.open_variant_popover_for_entry(e_ix, cx);
                                    }),
                                )
                                .child(format!("+{}", extra_variants_count)),
                        )
                    })
                    .into_any_element()
            } else if self.is_sticky_mode {
                div()
                    .px(px(8.0))
                    .py(px(2.0))
                    .rounded(px(10.0))
                    .bg(theme::TAG_BG)
                    .border_1()
                    .border_color(theme::TAG_BORDER)
                    .text_size(px(11.0))
                    .text_color(theme::TAG_TEXT)
                    .flex_shrink_0()
                    .child("📌 Sticky")
                    .into_any_element()
            } else {
                div().into_any_element()
            })
            .into_any_element()
    }

    fn render_skin_tone_popover(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let active_tone = self.recents.skin_tone();

        div()
            .id("skin-tone-popover")
            .absolute()
            .top(px(50.0))
            .right(px(94.0))
            .bg(theme::POPOVER_BG)
            .border_1()
            .border_color(theme::BORDER_MEDIUM)
            .rounded(px(8.0))
            .p(px(5.0))
            .flex()
            .items_center()
            .gap(px(3.0))
            .on_mouse_down(MouseButton::Left, |_, _, cx| {
                cx.stop_propagation();
            })
            .children(SkinTone::ALL.into_iter().enumerate().map(|(ix, tone)| {
                let is_active = tone == active_tone;
                let hand = tone.preview_hand();
                let font = self.emoji_fonts.font_family_for(hand);

                div()
                    .id(("global-tone-opt", ix))
                    .w(px(32.0))
                    .h(px(32.0))
                    .rounded(px(6.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .when(is_active, |s| {
                        s.bg(theme::SIDEBAR_ACTIVE_BG)
                            .border_1()
                            .border_color(theme::SELECTED_RING)
                    })
                    .hover(|h| h.bg(theme::GRID_ITEM_HOVER))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |app, _, _, cx| {
                            cx.stop_propagation();
                            app.set_global_skin_tone(tone, cx);
                        }),
                    )
                    .child(div().font_family(font).text_size(px(20.0)).child(hand))
            }))
    }

    fn render_variant_popover(
        &self,
        pop: &VariantPopoverState,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let entry = &self.catalog.entries()[pop.entry_index];
        let title: SharedString = format!("Variantes de {}", entry.shortcode()).into();
        let rows: Vec<Vec<(usize, String)>> = pop
            .options
            .iter()
            .cloned()
            .enumerate()
            .collect::<Vec<_>>()
            .chunks(VARIANT_POPOVER_COLS)
            .map(|c| c.to_vec())
            .collect();

        div()
            .id("variant-popover-backdrop")
            .absolute()
            .inset_0()
            .bg(gpui::rgba(0x00000055))
            .flex()
            .items_center()
            .justify_center()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|app, _, _, cx| {
                    cx.stop_propagation();
                    app.variant_popover = None;
                    cx.notify();
                }),
            )
            .child(
                div()
                    .id("variant-popover-card")
                    .bg(theme::POPOVER_BG)
                    .border_1()
                    .border_color(theme::BORDER_MEDIUM)
                    .rounded(px(10.0))
                    .p(px(12.0))
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                        cx.stop_propagation();
                    })
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(16.0))
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(theme::TEXT_SECONDARY)
                                    .child(title),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(theme::TEXT_MUTED)
                                    .child("Enter insertar · Esc cerrar"),
                            ),
                    )
                    .children(rows.into_iter().enumerate().map(|(r_ix, row)| {
                        div()
                            .id(("vpop-row", r_ix))
                            .flex()
                            .items_center()
                            .gap(px(4.0))
                            .children(row.into_iter().map(|(opt_ix, v_emoji)| {
                                let is_sel = opt_ix == pop.selected_option;
                                let v_font = self.emoji_fonts.font_family_for(&v_emoji);
                                let v_click = v_emoji.clone();

                                div()
                                    .id(("vpop-opt", opt_ix))
                                    .w(px(38.0))
                                    .h(px(38.0))
                                    .rounded(px(7.0))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .when(is_sel, |s| {
                                        s.bg(theme::SELECTED_BG)
                                            .border_1()
                                            .border_color(theme::SELECTED_RING)
                                    })
                                    .hover(|h| h.bg(theme::GRID_ITEM_HOVER))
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
                                    .child(
                                        div()
                                            .font_family(v_font)
                                            .text_size(px(24.0))
                                            .child(v_emoji),
                                    )
                            }))
                    })),
            )
    }

    fn render_context_menu(
        &self,
        menu: &ContextMenuState,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let emoji_edit = menu.emoji.clone();
        let emoji_label = menu.emoji.clone();
        let recent_index = menu.recent_index;
        let entry_opt = menu.entry_index.and_then(|ix| self.catalog.entries().get(ix));
        let primary_tones = entry_opt
            .map(|e| e.primary_tone_options())
            .unwrap_or_default();
        let total_variants = entry_opt.map(|e| e.variants.len() + 1).unwrap_or(0);
        let entry_index_for_more = menu.entry_index.unwrap_or(0);

        div()
            .id("context-menu")
            .absolute()
            .left(px(menu.x))
            .top(px(menu.y))
            .min_w(px(230.0))
            .bg(theme::CTX_MENU_BG)
            .border_1()
            .border_color(theme::BORDER_MEDIUM)
            .rounded(px(8.0))
            .p(px(5.0))
            .flex()
            .flex_col()
            .on_mouse_down(MouseButton::Left, |_, _, cx| {
                cx.stop_propagation();
            })
            // Quick skin-tone row inside right-click menu when variants exist
            .when(!primary_tones.is_empty(), |this| {
                this.child(
                    div()
                        .px(px(6.0))
                        .py(px(4.0))
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(2.0))
                        .children(primary_tones.into_iter().enumerate().map(
                            |(ix, (_t, v_emoji))| {
                                let v_font = self.emoji_fonts.font_family_for(&v_emoji);
                                let v_click = v_emoji.clone();
                                div()
                                    .id(("ctx-tone", ix))
                                    .w(px(30.0))
                                    .h(px(30.0))
                                    .rounded(px(6.0))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .hover(|h| h.bg(theme::GRID_ITEM_HOVER))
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
                                    .child(
                                        div()
                                            .font_family(v_font)
                                            .text_size(px(20.0))
                                            .child(v_emoji),
                                    )
                            },
                        )),
                )
                .when(total_variants > 6, |s| {
                    s.child(
                        div()
                            .id("ctx-all-variants")
                            .px(px(10.0))
                            .py(px(6.0))
                            .rounded(px(6.0))
                            .text_size(px(12.0))
                            .text_color(theme::TEXT_SECONDARY)
                            .cursor_pointer()
                            .hover(|h| h.bg(theme::SELECTED_BG).text_color(theme::TEXT_PRIMARY))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |app, _, _, cx| {
                                    cx.stop_propagation();
                                    app.open_variant_popover_for_entry(entry_index_for_more, cx);
                                }),
                            )
                            .child(format!("Ver las {} combinaciones...", total_variants)),
                    )
                })
                .child(
                    div()
                        .h(px(1.0))
                        .mx(px(6.0))
                        .my(px(4.0))
                        .bg(theme::BORDER_FAINT),
                )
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
                    .text_size(px(12.5))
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
            .child(
                div()
                    .id("ctx-create-emoji")
                    .px(px(10.0))
                    .py(px(7.0))
                    .rounded(px(6.0))
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .text_size(px(12.5))
                    .text_color(theme::TEXT_SECONDARY)
                    .cursor_pointer()
                    .hover(|s| s.bg(theme::SELECTED_BG).text_color(theme::TEXT_PRIMARY))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|app, _, window, cx| {
                            cx.stop_propagation();
                            let q = app.search_input.read(cx).text().to_string();
                            app.open_create_modal(q, window, cx);
                        }),
                    )
                    .child("➕")
                    .child("Añadir nuevo emoji..."),
            )
            .when_some(recent_index, |this, rec_ix| {
                let emoji_rm = menu.emoji.clone();
                this.child(
                    div()
                        .h(px(1.0))
                        .mx(px(6.0))
                        .my(px(4.0))
                        .bg(theme::BORDER_FAINT),
                )
                .child(
                    div()
                        .id("ctx-remove-recent")
                        .px(px(10.0))
                        .py(px(7.0))
                        .rounded(px(6.0))
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .text_size(px(12.5))
                        .text_color(theme::TEXT_PRIMARY)
                        .cursor_pointer()
                        .hover(|s| s.bg(theme::SELECTED_BG))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |app, _, _, cx| {
                                cx.stop_propagation();
                                app.remove_recent_at(rec_ix, cx);
                            }),
                        )
                        .child("❌")
                        .child(format!("Quitar {} de frecuentes", emoji_rm)),
                )
                .child(
                    div()
                        .id("ctx-clear-recents")
                        .px(px(10.0))
                        .py(px(7.0))
                        .rounded(px(6.0))
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .text_size(px(12.5))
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
                        .child("Vaciar frecuentes"),
                )
            })
    }
}

impl Focusable for EmojiApp {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for EmojiApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let search_has_text = !self.search_input.read(cx).text().is_empty();
        let search_focused = self.search_input.focus_handle(cx).is_focused(window);
        let active_tone = self.recents.skin_tone();
        let tone_hand = active_tone.preview_hand();
        let tone_font = self.emoji_fonts.font_family_for(tone_hand);

        let entity = cx.entity();
        let virtual_list = list(self.list_state.clone(), move |row_ix, _window, cx| {
            entity.update(cx, |this, cx| this.render_virtual_grid_row(row_ix, cx))
        })
        .size_full();

        div()
            .id("container")
            .relative()
            .size_full()
            .font(Font {
                family: "Segoe UI".into(),
                features: FontFeatures::default(),
                fallbacks: Some(FontFallbacks::from_fonts(vec![
                    SYSTEM_EMOJI_FONT.to_string(),
                ])),
                weight: FontWeight::default(),
                style: FontStyle::default(),
            })
            .bg(theme::CONTAINER_BG)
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
            .on_action(cx.listener(Self::on_next_category))
            .on_action(cx.listener(Self::on_prev_category))
            .on_action(cx.listener(Self::on_toggle_variant_popover))
            .on_action(cx.listener(Self::on_cycle_skin_tone_next))
            .on_action(cx.listener(Self::on_cycle_skin_tone_prev))
            .on_action(cx.listener(Self::on_open_create_modal))
            .on_action(cx.listener(Self::on_undo))
            .on_action(cx.listener(Self::on_delete_recent))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    this.context_menu = None;
                    this.skin_picker_open = false;
                    this.clear_confirming = false;
                    if !this.modal.open {
                        window.focus(&this.search_input.focus_handle(cx));
                    }
                    cx.notify();
                }),
            )
            // Top Header: subtle pill handle + search box + global skin tone + discrete utility icons
            .child(
                div()
                    .w_full()
                    .bg(theme::HEADER_BG)
                    .border_b_1()
                    .border_color(theme::BORDER_FAINT)
                    .pt(px(6.0))
                    .pb(px(9.0))
                    .px(px(10.0))
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .flex_shrink_0()
                    // Subtle top handle pill matching reference screenshot
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .justify_center()
                            .child(
                                div()
                                    .w(px(34.0))
                                    .h(px(3.5))
                                    .rounded(px(2.0))
                                    .bg(theme::TOP_PILL_HANDLE),
                            ),
                    )
                    // Search row
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            // Inset Search Pill + Global Skin Tone Selector
                            .child(
                                div()
                                    .flex_1()
                                    .h(px(34.0))
                                    .px(px(10.0))
                                    .rounded(px(7.0))
                                    .bg(if search_focused {
                                        theme::SEARCH_BOX_FOCUS_BG
                                    } else {
                                        theme::SEARCH_BOX_BG
                                    })
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(
                                        svg()
                                            .path("icons/search.svg")
                                            .w(px(15.0))
                                            .h(px(15.0))
                                            .flex_shrink_0()
                                            .text_color(theme::PLACEHOLDER_TEXT),
                                    )
                                    .child(div().flex_1().child(self.search_input.clone()))
                                    .when(search_has_text, |s| {
                                        s.child(
                                            div()
                                                .id("clear-search-btn")
                                                .w(px(20.0))
                                                .h(px(20.0))
                                                .rounded(px(10.0))
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .cursor_pointer()
                                                .hover(|h| h.bg(theme::HOVER_SUBTLE))
                                                .on_mouse_down(
                                                    MouseButton::Left,
                                                    cx.listener(|app, _, window, cx| {
                                                        cx.stop_propagation();
                                                        app.search_input
                                                            .update(cx, |i, cx| i.clear(cx));
                                                        app.on_search_changed("", cx);
                                                        window.focus(
                                                            &app.search_input.focus_handle(cx),
                                                        );
                                                    }),
                                                )
                                                .child(
                                                    svg()
                                                        .path("icons/close.svg")
                                                        .w(px(12.0))
                                                        .h(px(12.0))
                                                        .text_color(theme::TEXT_MUTED),
                                                ),
                                        )
                                    })
                                    // Global Skin Tone Selector Button (Discord-style clap icon)
                                    .child(
                                        div()
                                            .id("skin-tone-btn")
                                            .w(px(26.0))
                                            .h(px(26.0))
                                            .rounded(px(5.0))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .cursor_pointer()
                                            .when(self.skin_picker_open, |s| {
                                                s.bg(theme::SIDEBAR_ACTIVE_BG)
                                            })
                                            .hover(|h| h.bg(theme::HOVER_SUBTLE))
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(|app, _, _, cx| {
                                                    cx.stop_propagation();
                                                    app.context_menu = None;
                                                    app.variant_popover = None;
                                                    app.skin_picker_open = !app.skin_picker_open;
                                                    cx.notify();
                                                }),
                                            )
                                            .child(
                                                div()
                                                    .font_family(tone_font)
                                                    .text_size(px(17.0))
                                                    .line_height(px(20.0))
                                                    .child(tone_hand),
                                            ),
                                    ),
                            )
                            // Discrete utility buttons (+, ⚡, ↻, ×)
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(3.0))
                                    .flex_shrink_0()
                                    .child(
                                        div()
                                            .id("add-btn")
                                            .w(px(26.0))
                                            .h(px(26.0))
                                            .rounded(px(6.0))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .cursor_pointer()
                                            .hover(|s| s.bg(theme::SIDEBAR_HOVER_BG))
                                            .on_hover(cx.listener(|app, hovered: &bool, _, cx| {
                                                app.hovered_top_btn = if *hovered {
                                                    Some(TopUtilButton::Add)
                                                } else if app.hovered_top_btn
                                                    == Some(TopUtilButton::Add)
                                                {
                                                    None
                                                } else {
                                                    app.hovered_top_btn
                                                };
                                                cx.notify();
                                            }))
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(|app, _, window, cx| {
                                                    cx.stop_propagation();
                                                    let q = app
                                                        .search_input
                                                        .read(cx)
                                                        .text()
                                                        .to_string();
                                                    app.open_create_modal(q, window, cx);
                                                }),
                                            )
                                            .child(
                                                svg()
                                                    .path("icons/plus.svg")
                                                    .w(px(15.0))
                                                    .h(px(15.0))
                                                    .text_color(
                                                        if self.hovered_top_btn
                                                            == Some(TopUtilButton::Add)
                                                        {
                                                            theme::SUCCESS
                                                        } else {
                                                            theme::TEXT_SECONDARY
                                                        },
                                                    ),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .id("build-btn")
                                            .w(px(26.0))
                                            .h(px(26.0))
                                            .rounded(px(6.0))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .cursor_pointer()
                                            .hover(|s| s.bg(theme::SIDEBAR_HOVER_BG))
                                            .on_hover(cx.listener(|app, hovered: &bool, _, cx| {
                                                app.hovered_top_btn = if *hovered {
                                                    Some(TopUtilButton::Build)
                                                } else if app.hovered_top_btn
                                                    == Some(TopUtilButton::Build)
                                                {
                                                    None
                                                } else {
                                                    app.hovered_top_btn
                                                };
                                                cx.notify();
                                            }))
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(|app, _, _, cx| {
                                                    cx.stop_propagation();
                                                    app.reload_catalog(true, cx);
                                                }),
                                            )
                                            .child(
                                                svg()
                                                    .path("icons/bolt.svg")
                                                    .w(px(14.0))
                                                    .h(px(14.0))
                                                    .text_color(
                                                        if self.hovered_top_btn
                                                            == Some(TopUtilButton::Build)
                                                        {
                                                            theme::WARN
                                                        } else {
                                                            theme::TEXT_SECONDARY
                                                        },
                                                    ),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .id("reload-btn")
                                            .w(px(26.0))
                                            .h(px(26.0))
                                            .rounded(px(6.0))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .cursor_pointer()
                                            .hover(|s| s.bg(theme::SIDEBAR_HOVER_BG))
                                            .on_hover(cx.listener(|app, hovered: &bool, _, cx| {
                                                app.hovered_top_btn = if *hovered {
                                                    Some(TopUtilButton::Reload)
                                                } else if app.hovered_top_btn
                                                    == Some(TopUtilButton::Reload)
                                                {
                                                    None
                                                } else {
                                                    app.hovered_top_btn
                                                };
                                                cx.notify();
                                            }))
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(|app, _, _, cx| {
                                                    cx.stop_propagation();
                                                    app.reload_catalog(false, cx);
                                                }),
                                            )
                                            .child(
                                                svg()
                                                    .path("icons/reload.svg")
                                                    .w(px(14.5))
                                                    .h(px(14.5))
                                                    .text_color(
                                                        if self.hovered_top_btn
                                                            == Some(TopUtilButton::Reload)
                                                        {
                                                            theme::ACCENT
                                                        } else {
                                                            theme::TEXT_SECONDARY
                                                        },
                                                    ),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .id("close-btn")
                                            .w(px(26.0))
                                            .h(px(26.0))
                                            .rounded(px(6.0))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .cursor_pointer()
                                            .hover(|s| s.bg(theme::DANGER_SOFT_BG))
                                            .on_hover(cx.listener(|app, hovered: &bool, _, cx| {
                                                app.hovered_top_btn = if *hovered {
                                                    Some(TopUtilButton::Close)
                                                } else if app.hovered_top_btn
                                                    == Some(TopUtilButton::Close)
                                                {
                                                    None
                                                } else {
                                                    app.hovered_top_btn
                                                };
                                                cx.notify();
                                            }))
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(|app, _, _, cx| {
                                                    cx.stop_propagation();
                                                    app.recents.save_sync();
                                                    cx.quit();
                                                }),
                                            )
                                            .child(
                                                svg()
                                                    .path("icons/close.svg")
                                                    .w(px(15.0))
                                                    .h(px(15.0))
                                                    .text_color(
                                                        if self.hovered_top_btn
                                                            == Some(TopUtilButton::Close)
                                                        {
                                                            theme::DANGER
                                                        } else {
                                                            theme::TEXT_SECONDARY
                                                        },
                                                    ),
                                            ),
                                    ),
                            ),
                    ),
            )
            // Middle Split: Left Category Sidebar + Virtualized 9-Column Emoji Grid
            .child(
                div()
                    .flex_1()
                    .min_h(px(0.0))
                    .w_full()
                    .flex()
                    .overflow_hidden()
                    .child(self.render_category_sidebar(cx))
                    .child(
                        div()
                            .id("emoji-grid-pane")
                            .flex_1()
                            .h_full()
                            .min_w(px(0.0))
                            .overflow_hidden()
                            .child(virtual_list),
                    ),
            )
            // Bottom Preview & Variants Bar
            .child(self.render_bottom_inspector_bar(cx))
            // Global Skin Tone Popover
            .when(self.skin_picker_open, |this| {
                this.child(self.render_skin_tone_popover(cx))
            })
            // Per-Emoji Full Variant Popover
            .when_some(self.variant_popover.clone(), |this, pop| {
                this.child(self.render_variant_popover(&pop, cx))
            })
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
                        .bottom(px(56.0))
                        .left(px(48.0))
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
                                            .font_weight(FontWeight::SEMIBOLD)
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
                this.child(render_emoji_modal(
                    &self.modal,
                    &self.emoji_fonts,
                    window,
                    cx,
                ))
            })
    }
}
