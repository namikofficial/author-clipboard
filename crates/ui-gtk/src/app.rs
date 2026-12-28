//! Unified GTK4 UI state machine.
//!
//! `AppState`, `Action`, `Effect`, and a pure `reduce()` function.
//! GTK-free — no `gtk::init`, no `glib::Property`, no async, no I/O.

use std::fmt::{self, Display};
use std::str::FromStr;

use author_clipboard_shared::ipc::CopyMode;
use author_clipboard_shared::types::{ClipboardItem, Snippet};
use serde::{Deserialize, Serialize};

use crate::{ManagerConfig, PopupConfig};

/// Pages in the navigation sidebar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PageId {
    /// Runtime and privacy dashboard.
    Home,
    /// Clipboard history page.
    #[default]
    Clipboard,
    /// Named clipboard collections manager.
    Collections,
    /// Emoji picker page.
    Emoji,
    /// Symbol picker page.
    Symbols,
    /// Kaomoji page.
    Kaomoji,
    /// Text snippets page.
    Snippets,
    /// Settings page.
    Settings,
}

impl PageId {
    /// All known pages, in navigation order.
    pub const ALL: &'static [PageId] = &[
        PageId::Home,
        PageId::Clipboard,
        PageId::Collections,
        PageId::Emoji,
        PageId::Symbols,
        PageId::Kaomoji,
        PageId::Snippets,
        PageId::Settings,
    ];
}

impl Display for PageId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = match self {
            PageId::Home => "home",
            PageId::Clipboard => "clipboard",
            PageId::Collections => "collections",
            PageId::Emoji => "emoji",
            PageId::Symbols => "symbols",
            PageId::Kaomoji => "kaomoji",
            PageId::Snippets => "snippets",
            PageId::Settings => "settings",
        };
        write!(f, "{s}")
    }
}

impl FromStr for PageId {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "home" => Ok(PageId::Home),
            "clipboard" => Ok(PageId::Clipboard),
            "collections" => Ok(PageId::Collections),
            "emoji" => Ok(PageId::Emoji),
            "symbols" => Ok(PageId::Symbols),
            "kaomoji" => Ok(PageId::Kaomoji),
            "snippets" => Ok(PageId::Snippets),
            "settings" => Ok(PageId::Settings),
            other => Err(format!("unknown PageId: {other}")),
        }
    }
}

/// Whether the app is running as a popup or a full manager window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AppMode {
    /// Popup overlay (layer-shell).
    #[default]
    Popup,
    /// Full manager window (xdg-shell).
    Manager,
}

/// Where keyboard focus is currently directed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FocusTarget {
    /// The main item list has focus. Enter = copy. Esc = close.
    #[default]
    List,
    /// The search entry has focus. Esc clears or blurs, not closes.
    Search,
    /// A modal dialog (shortcuts overlay, error) has focus.
    Modal,
    /// A text input widget (e.g. editing a snippet name) has focus.
    /// Esc should proceed (let the widget handle it), not close.
    TextInput,
    /// No widget has focus (e.g. before the window is mapped).
    None,
}

/// The top-level application state.
///
/// Plain Rust struct — **no `glib::Properties`**. That comes in PR 4
/// when `GSettings` bindings are wired up.
#[derive(Debug, Clone)]
pub struct AppState {
    /// `Popup` or `Manager`.
    pub mode: AppMode,
    /// Which navigation page is active.
    pub active_page: PageId,
    /// Active filter chip (All / Text / Images / …).
    pub filter: crate::PickerFilter,
    /// Sort order for the list.
    pub sort: SortOrder,
    /// Live search query string.
    pub search_query: String,
    /// Authoritative database ID of the selected clipboard item.
    pub selected_id: Option<i64>,
    /// Current focus target.
    pub focus: FocusTarget,
    /// Popup-specific configuration (source, filter, action, …).
    pub config: PopupConfig,
    /// Manager-specific configuration.
    pub manager_config: ManagerConfig,
    /// Whether redacted content is currently shown (Ctrl+Shift+R).
    pub show_redacted: bool,
    /// Countdown in seconds for the sensitive reveal timer (0 = not active).
    pub reveal_countdown: u8,
    /// Whether the daemon is reachable (updated via `SetDaemonRunning`).
    pub daemon_running: bool,
    /// Whether incognito mode is active (sentinel file check in PR 4, not here).
    pub incognito: bool,
    /// In-memory clipboard item cache (filled by `ItemsLoaded`).
    pub items: Vec<ClipboardItem>,
    /// In-memory snippets cache (filled by `SnippetsLoaded`).
    pub snippets: Vec<Snippet>,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            mode: AppMode::Popup,
            active_page: PageId::default(),
            filter: crate::PickerFilter::All,
            sort: SortOrder::NewestFirst,
            search_query: String::new(),
            selected_id: None,
            focus: FocusTarget::default(),
            config: PopupConfig::default(),
            manager_config: ManagerConfig::default(),
            show_redacted: false,
            reveal_countdown: 0,
            daemon_running: true,
            incognito: false,
            items: Vec::new(),
            snippets: Vec::new(),
        }
    }
}

/// Sort order for the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortOrder {
    /// Most recent first. Default.
    NewestFirst,
    /// Oldest first.
    OldestFirst,
    /// Most frequently used first. (Not yet implemented.)
    MostUsed,
}

/// Typed commands that may target the current selected clipboard item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectedItemCommand {
    /// Copy using the native representation.
    Copy,
    /// Copy and type into the previously focused window.
    QuickPaste,
    /// Copy the plain-text representation.
    CopyPlainText,
    /// Transform and copy the content.
    Transform,
    /// Toggle pinning.
    Pin,
    /// Toggle starring.
    Star,
    /// Delete the item.
    Delete,
    /// Reveal protected content.
    Reveal,
    /// Open the collection chooser.
    AddToCollection,
    /// Create a snippet from the item.
    CreateSnippet,
}

/// Whether a contextual command can be dispatched for the current selection.
pub fn selected_command_available(state: &AppState, command: SelectedItemCommand) -> bool {
    let Some(item) = state.selected_item() else {
        return false;
    };
    let protected = item.sensitive || item.encrypted;
    match command {
        SelectedItemCommand::Reveal => protected,
        SelectedItemCommand::CreateSnippet => !protected,
        SelectedItemCommand::Copy
        | SelectedItemCommand::QuickPaste
        | SelectedItemCommand::CopyPlainText
        | SelectedItemCommand::Transform
        | SelectedItemCommand::Pin
        | SelectedItemCommand::Star
        | SelectedItemCommand::Delete
        | SelectedItemCommand::AddToCollection => true,
    }
}

impl SortOrder {
    /// Short label for chip text.
    pub fn label(self) -> &'static str {
        match self {
            Self::NewestFirst => "Newest",
            Self::OldestFirst => "Oldest",
            Self::MostUsed => "Most used",
        }
    }
}

impl std::fmt::Display for SortOrder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NewestFirst => write!(f, "newest"),
            Self::OldestFirst => write!(f, "oldest"),
            Self::MostUsed => write!(f, "most-used"),
        }
    }
}

impl std::str::FromStr for SortOrder {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "newest" => Ok(Self::NewestFirst),
            "oldest" => Ok(Self::OldestFirst),
            "most-used" => Ok(Self::MostUsed),
            other => Err(format!("unknown SortOrder: {other}")),
        }
    }
}

/// All possible state-machine actions.
///
/// Variants added in PR 3B: pin/star/delete/reveal/window/settings/snippets/daemon.
#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    /// User typed in the search box.
    QueryChanged(String),
    /// User pressed Esc / clicked the clear button.
    QueryCleared,
    /// User selected a different filter chip.
    FilterChanged(crate::PickerFilter),
    /// User clicked a navigation page.
    PageChanged(PageId),
    /// Cycle through pages by `n` steps (+1 = forward, -1 = backward).
    CyclePage(i32),
    /// Move keyboard focus to a widget.
    Focus(FocusTarget),
    /// Select a row by its database id.
    ///
    /// The ID is validated against the current visible snapshot.
    Select(Option<i64>),
    /// Move selection by `d` rows (negative = up, positive = down).
    MoveBy(i32),
    /// Select the item currently at an absolute visible position.
    MoveTo(usize),
    /// Move by one "page" worth of rows.
    MovePage(i32),
    /// `GSettings` (or config file) has loaded new `PopupConfig`.
    ConfigLoaded(PopupConfig),
    /// `GSettings` has loaded new `ManagerConfig`.
    ManagerConfigLoaded(ManagerConfig),
    // ── PR 3B variants ──────────────────────────────────────────────
    // ── PR 4 keyboard variants ──────────────────────────────────
    /// Alternate activation (Ctrl+Enter) — quick-paste or copy
    /// depending on mode.
    AltActivate,
    /// Request a copy of the item at the given index in `items`.
    CopyRequested,
    /// Request a quick-paste of the item at the given index.
    QuickPasteRequested,
    /// Toggle the pinned flag on an item by its database id.
    TogglePin(i64),
    /// Toggle pinning for the authoritative selected ID.
    ToggleSelectedPin,
    /// Toggle the starred flag on an item by its database id.
    ToggleStar(i64),
    /// Toggle starring for the authoritative selected ID.
    ToggleSelectedStar,
    /// Toggle the pinned-only quick-access view.
    TogglePinnedFilter,
    /// Toggle the starred-only quick-access view.
    ToggleStarredFilter,
    /// Delete an item by its database id.
    Delete(i64),
    /// User activated the "reveal redacted" action.
    RevealRedacted,
    /// Hide the redacted content again.
    HideRedacted,
    /// Tick the reveal countdown by one second.
    RevealTick,
    /// Daemon reachability changed.
    SetDaemonRunning(bool),
    /// IPC returned a fresh item list (replace `state.items`).
    ItemsLoaded(Vec<ClipboardItem>),
    /// IPC returned a fresh snippets list (replace `state.snippets`).
    SnippetsLoaded(Vec<Snippet>),
    /// Show a toast message to the user.
    Toast(String),
    /// Quit the application.
    Quit,
    /// Toggle incognito mode.
    IncognitoToggled(bool),
    /// Window was resized (in pixels).
    WindowResized(i32, i32),
    /// User navigated to a page via Ctrl+Tab.
    WindowPageChanged(PageId),
    // ── PR 4/5 unified action variants ──────────────────────────────
    /// Delete the currently selected item (like `Delete` but from
    /// the `selected_id`, not an explicit ID).
    DeleteSelected,
    /// Request copy as plain text for the selected item.
    CopyPlainTextRequested,
    /// Request a content-aware transformation.
    TransformRequested,
    /// Open the collection chooser for the selected item.
    AddToCollectionRequested,
    /// Create a snippet from the selected item.
    CreateSnippetRequested,
    /// Quick-select the nth visible item (Ctrl+1..9).
    QuickPickItem(usize),
}

/// Side-effects emitted by [`reduce`].
#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(missing_docs)]
pub enum Effect {
    /// Re-fetch items from the database with current filter + query.
    RefreshItems,
    /// Persist changed settings to `GSettings`.
    PersistGSettings,
    // ── PR 3B variants ──────────────────────────────────────────────
    /// Copy an item to the clipboard.
    CopyItem {
        id: i64,
        mode: CopyMode,
        mime: Option<String>,
    },
    /// Quick-paste an item.
    QuickPasteItem { id: i64, mime: Option<String> },
    /// Pin an item.
    PinItem(i64),
    /// Unpin an item.
    UnpinItem(i64),
    /// Star an item.
    StarItem(i64),
    /// Unstar an item.
    UnstarItem(i64),
    /// Delete an item.
    DeleteItem(i64),
    /// Clear all unpinned items.
    ClearUnpinned,
    /// Refresh the snippets list from DB.
    RefreshSnippets,
    /// Show a toast overlay message.
    AddToast(String),
    /// Persist current config to `GSettings`.
    PersistConfig,
    /// Quit the application.
    Quit,
    /// Hide redacted content.
    HideRedacted,
    // ── PR 4/5 unified effect variants ──────────────────────────────
    /// Copy the selected item as plain text.
    CopyPlainText(i64),
    /// Transform and copy the selected item.
    TransformContent(i64),
    /// Open the collection chooser dialog.
    ShowCollectionChooser(i64),
    /// Create a snippet from the selected item.
    CreateSnippet(i64),
}

impl AppState {
    /// Select an item by database ID. Unknown IDs clear selection.
    pub fn select_by_id(&mut self, id: Option<i64>) {
        self.selected_id = id.filter(|wanted| self.items.iter().any(|item| item.id == *wanted));
    }

    /// Return the selected item from the current authoritative snapshot.
    pub fn selected_item(&self) -> Option<&ClipboardItem> {
        let id = self.selected_id?;
        self.items.iter().find(|item| item.id == id)
    }

    /// Move selection by a signed row delta, clamped to the snapshot.
    pub fn move_selection(&mut self, delta: i32) {
        if self.items.is_empty() {
            self.select_by_id(None);
            return;
        }
        let current = self
            .selected_id
            .and_then(|id| self.items.iter().position(|item| item.id == id))
            .unwrap_or(0);
        let last = self.items.len() - 1;
        let next = if delta.is_negative() {
            current.saturating_sub(delta.unsigned_abs() as usize)
        } else {
            current
                .saturating_add(usize::try_from(delta).unwrap_or(usize::MAX))
                .min(last)
        };
        self.select_by_id(Some(self.items[next].id));
    }

    fn replace_items_preserving_selection(&mut self, items: Vec<ClipboardItem>) {
        let selected = self.selected_id;
        self.items = items;
        self.selected_id = match (selected, self.items.first()) {
            (Some(id), _) if self.items.iter().any(|item| item.id == id) => Some(id),
            (Some(_), _) | (None, None) => None,
            (None, Some(item)) => Some(item.id),
        };
    }
}

/// Pure state reducer. Deterministic — no I/O, no async, no `GLib`.
///
/// # Panics
///
/// Does not panic. `MoveBy` / `MovePage` on an empty selection is a no-op.
#[allow(clippy::too_many_lines)]
pub fn reduce(state: &mut AppState, action: Action) -> Vec<Effect> {
    match action {
        Action::QueryChanged(s) => {
            if s.is_empty() {
                state.search_query = String::new();
                state.select_by_id(None);
                vec![Effect::RefreshItems]
            } else {
                state.search_query = s;
                vec![Effect::RefreshItems]
            }
        }

        Action::QueryCleared => {
            state.search_query = String::new();
            state.select_by_id(None);
            vec![Effect::RefreshItems]
        }

        Action::FilterChanged(f) => {
            state.filter = f;
            state.select_by_id(None);
            vec![Effect::RefreshItems, Effect::PersistGSettings]
        }

        Action::PageChanged(p) => {
            state.active_page = p;
            state.select_by_id(None);
            vec![Effect::PersistGSettings]
        }

        Action::CyclePage(n) => {
            let len = PageId::ALL.len();
            if len == 0 {
                return vec![];
            }
            let current = PageId::ALL
                .iter()
                .position(|&p| p == state.active_page)
                .unwrap_or(0);
            // Signed modulo: ((n % len) + current + len) % len, using i32 throughout.
            let len_i32 = i32::try_from(len).unwrap_or(i32::MAX);
            let new_idx = ((n.rem_euclid(len_i32) as usize) + current) % len;
            state.active_page = PageId::ALL[new_idx];
            vec![Effect::PersistGSettings]
        }

        Action::Focus(t) => {
            state.focus = t;
            vec![]
        }

        Action::Select(Some(id)) => {
            state.select_by_id(Some(id));
            vec![]
        }

        Action::Select(None) => {
            state.select_by_id(None);
            vec![]
        }

        Action::MoveBy(d) => {
            state.move_selection(d);
            vec![]
        }

        Action::MoveTo(i) => {
            state.select_by_id(state.items.get(i).map(|item| item.id));
            vec![]
        }

        Action::MovePage(d) => {
            // One page = 10 rows.
            const PAGE_SIZE: i32 = 10;
            state.move_selection(d.saturating_mul(PAGE_SIZE));
            vec![]
        }

        Action::ConfigLoaded(c) => {
            state.config = c;
            vec![]
        }

        Action::ManagerConfigLoaded(c) => {
            state.manager_config = c;
            vec![]
        }

        // ── PR 3B arms ──────────────────────────────────────────────
        Action::AltActivate => {
            // Alternate activation: quick-paste if mode is copy, copy if mode is quick-paste.
            let Some(item) = state.selected_item() else {
                return vec![];
            };
            let id = item.id;
            let mime = if item.mime_type == "text/plain" {
                None
            } else {
                Some(item.mime_type.clone())
            };
            let mode = match state.config.action {
                crate::PickerAction::Copy => CopyMode::QuickPaste,
                crate::PickerAction::QuickPaste => CopyMode::Copy,
            };
            vec![Effect::CopyItem { id, mode, mime }]
        }

        Action::CopyRequested => {
            let Some(item) = state.selected_item() else {
                return vec![];
            };
            let id = item.id;
            let mime = if item.mime_type == "text/plain" {
                None
            } else {
                Some(item.mime_type.clone())
            };
            vec![Effect::CopyItem {
                id,
                mode: CopyMode::Copy,
                mime,
            }]
        }

        Action::QuickPasteRequested => {
            let Some(item) = state.selected_item() else {
                return vec![];
            };
            let id = item.id;
            let mime = if item.mime_type == "text/plain" {
                None
            } else {
                Some(item.mime_type.clone())
            };
            vec![Effect::QuickPasteItem { id, mime }]
        }

        Action::TogglePin(id) => {
            let item = state.items.iter_mut().find(|item| item.id == id);
            match item {
                Some(item) => {
                    item.pinned = !item.pinned;
                    if item.pinned {
                        vec![Effect::PinItem(id)]
                    } else {
                        vec![Effect::UnpinItem(id)]
                    }
                }
                None => vec![],
            }
        }

        Action::ToggleSelectedPin => state
            .selected_id
            .map_or_else(Vec::new, |id| reduce(state, Action::TogglePin(id))),

        Action::ToggleStar(id) => {
            let item = state.items.iter_mut().find(|item| item.id == id);
            match item {
                Some(item) => {
                    item.starred = !item.starred;
                    if item.starred {
                        vec![Effect::StarItem(id)]
                    } else {
                        vec![Effect::UnstarItem(id)]
                    }
                }
                None => vec![],
            }
        }

        Action::ToggleSelectedStar => state
            .selected_id
            .map_or_else(Vec::new, |id| reduce(state, Action::ToggleStar(id))),

        Action::TogglePinnedFilter => {
            state.filter = if state.filter == crate::PickerFilter::Pinned {
                crate::PickerFilter::All
            } else {
                crate::PickerFilter::Pinned
            };
            state.select_by_id(None);
            vec![Effect::RefreshItems, Effect::PersistGSettings]
        }

        Action::ToggleStarredFilter => {
            state.filter = if state.filter == crate::PickerFilter::Starred {
                crate::PickerFilter::All
            } else {
                crate::PickerFilter::Starred
            };
            state.select_by_id(None);
            vec![Effect::RefreshItems, Effect::PersistGSettings]
        }

        Action::Delete(id) => {
            let pos = state.items.iter().position(|item| item.id == id);
            match pos {
                Some(idx) => {
                    state.items.remove(idx);
                    let next = state
                        .items
                        .get(idx)
                        .or_else(|| idx.checked_sub(1).and_then(|i| state.items.get(i)))
                        .map(|item| item.id);
                    state.select_by_id(next);
                    vec![Effect::DeleteItem(id)]
                }
                None => vec![],
            }
        }

        Action::RevealRedacted => {
            state.show_redacted = true;
            state.reveal_countdown = 5;
            vec![Effect::PersistConfig]
        }

        Action::HideRedacted => {
            state.show_redacted = false;
            state.reveal_countdown = 0;
            vec![]
        }

        Action::RevealTick => {
            let was_active = state.reveal_countdown > 0;
            if state.reveal_countdown > 0 {
                state.reveal_countdown -= 1;
            }
            if was_active && state.reveal_countdown == 0 {
                state.show_redacted = false;
                return vec![Effect::HideRedacted];
            }
            vec![]
        }

        Action::SetDaemonRunning(b) => {
            state.daemon_running = b;
            vec![]
        }

        Action::ItemsLoaded(items) => {
            state.replace_items_preserving_selection(items);
            vec![]
        }

        Action::SnippetsLoaded(snippets) => {
            state.snippets = snippets;
            vec![Effect::RefreshSnippets]
        }

        Action::Toast(msg) => {
            vec![Effect::AddToast(msg)]
        }

        Action::Quit => {
            vec![Effect::Quit]
        }

        Action::IncognitoToggled(b) => {
            state.incognito = b;
            vec![]
        }

        Action::WindowResized(_w, _h) => {
            // Debouncing belongs in the runtime — reducer just records dimensions.
            vec![]
        }

        Action::WindowPageChanged(p) => {
            state.active_page = p;
            vec![]
        }

        // ── PR 4/5 unified action arms ──────────────────────────────
        Action::DeleteSelected => state
            .selected_id
            .map_or_else(Vec::new, |id| reduce(state, Action::Delete(id))),

        Action::CopyPlainTextRequested => {
            let Some(item) = state.selected_item() else {
                return vec![];
            };
            let id = item.id;
            vec![Effect::CopyPlainText(id)]
        }

        Action::TransformRequested => {
            let Some(item) = state.selected_item() else {
                return vec![];
            };
            let id = item.id;
            vec![Effect::TransformContent(id)]
        }

        Action::AddToCollectionRequested => {
            let Some(item) = state.selected_item() else {
                return vec![];
            };
            let id = item.id;
            vec![Effect::ShowCollectionChooser(id)]
        }

        Action::CreateSnippetRequested => {
            let Some(item) = state.selected_item() else {
                return vec![];
            };
            let id = item.id;
            vec![Effect::CreateSnippet(id)]
        }

        Action::QuickPickItem(n) => {
            let idx = n;
            state.select_by_id(state.items.get(idx).map(|item| item.id));
            vec![]
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fresh_state() -> AppState {
        AppState::default()
    }

    // ── QueryChanged ────────────────────────────────────────────────

    #[test]
    fn query_changed_updates_search_query_and_emits_refresh() {
        let mut state = fresh_state();
        let effects = reduce(&mut state, Action::QueryChanged("git".into()));
        assert_eq!(state.search_query, "git");
        assert_eq!(effects, vec![Effect::RefreshItems]);
    }

    #[test]
    fn query_changed_empty_clears_selection() {
        let mut state = fresh_state();
        state.selected_id = Some(5);
        reduce(&mut state, Action::QueryChanged(String::new()));
        assert_eq!(state.selected_id, None);
    }

    #[test]
    fn query_changed_empty_is_equivalent_to_query_cleared() {
        let mut s1 = fresh_state();
        let mut s2 = fresh_state();
        s1.selected_id = Some(3);
        s2.selected_id = Some(3);

        reduce(&mut s1, Action::QueryChanged(String::new()));
        reduce(&mut s2, Action::QueryCleared);

        // Both should clear search_query and selected_id.
        assert_eq!(s1.search_query, s2.search_query);
        assert_eq!(s1.selected_id, s2.selected_id);
    }

    // ── FilterChanged ───────────────────────────────────────────────

    #[test]
    fn filter_changed_persists_to_gsettings() {
        let mut state = fresh_state();
        let effects = reduce(
            &mut state,
            Action::FilterChanged(crate::PickerFilter::Pinned),
        );
        assert_eq!(state.filter, crate::PickerFilter::Pinned);
        assert!(effects.contains(&Effect::PersistGSettings));
        assert!(effects.contains(&Effect::RefreshItems));
    }

    #[test]
    fn filter_changed_clears_selection() {
        let mut state = fresh_state();
        state.selected_id = Some(7);
        reduce(&mut state, Action::FilterChanged(crate::PickerFilter::All));
        assert_eq!(state.selected_id, None);
    }

    // ── PageChanged ─────────────────────────────────────────────────

    #[test]
    fn page_changed_updates_active_page() {
        let mut state = fresh_state();
        let effects = reduce(&mut state, Action::PageChanged(PageId::Emoji));
        assert_eq!(state.active_page, PageId::Emoji);
        assert!(effects.contains(&Effect::PersistGSettings));
    }

    // ── CyclePage ───────────────────────────────────────────────────

    #[test]
    fn cycle_page_forward_wraps() {
        let mut state = fresh_state();
        state.active_page = PageId::Settings;
        let effects = reduce(&mut state, Action::CyclePage(1));
        assert_eq!(state.active_page, PageId::Home);
        assert!(effects.contains(&Effect::PersistGSettings));
    }

    #[test]
    fn cycle_page_backward_wraps() {
        let mut state = fresh_state();
        state.active_page = PageId::Clipboard;
        let effects = reduce(&mut state, Action::CyclePage(-1));
        assert_eq!(state.active_page, PageId::Home);
        assert!(effects.contains(&Effect::PersistGSettings));
    }

    #[test]
    fn cycle_page_zero_is_noop() {
        let mut state = fresh_state();
        state.active_page = PageId::Kaomoji;
        let effects = reduce(&mut state, Action::CyclePage(0));
        // Page doesn't change, but the action is still acknowledged with PersistGSettings.
        assert_eq!(state.active_page, PageId::Kaomoji);
        assert!(effects.contains(&Effect::PersistGSettings));
    }

    // ── Focus ───────────────────────────────────────────────────────

    #[test]
    fn focus_changes_focus_target() {
        let mut state = fresh_state();
        let effects = reduce(&mut state, Action::Focus(FocusTarget::Search));
        assert_eq!(state.focus, FocusTarget::Search);
        assert!(effects.is_empty());
    }

    // ── Select ──────────────────────────────────────────────────────

    #[test]
    fn select_known_id_sets_id_and_derived_index() {
        let mut state = fresh_state();
        state.items = vec![make_item(7), make_item(8)];
        let effects = reduce(&mut state, Action::Select(Some(7)));
        assert_eq!(state.selected_id, Some(7));
        assert_eq!(state.selected_item().map(|item| item.id), Some(7));
        assert!(effects.is_empty());
    }

    #[test]
    fn select_unknown_id_never_targets_first_row() {
        let mut state = fresh_state();
        state.items = vec![make_item(7)];
        reduce(&mut state, Action::Select(Some(999)));
        assert_eq!(state.selected_id, None);
        assert_eq!(state.selected_id, None);
    }

    #[test]
    fn select_none_clears_index() {
        let mut state = fresh_state();
        state.selected_id = Some(7);
        let effects = reduce(&mut state, Action::Select(None));
        assert_eq!(state.selected_id, None);
        assert!(effects.is_empty());
    }

    // ── MoveBy ──────────────────────────────────────────────────────

    #[test]
    fn move_by_on_empty_selection_is_noop() {
        let mut state = fresh_state();
        state.selected_id = None;
        let effects = reduce(&mut state, Action::MoveBy(3));
        assert_eq!(state.selected_id, None);
        assert!(effects.is_empty());
    }

    #[test]
    fn move_to_sets_index() {
        let mut state = fresh_state();
        state.items = (0..6).map(make_item).collect();
        let effects = reduce(&mut state, Action::MoveTo(5));
        assert_eq!(state.selected_id, Some(5));
        assert_eq!(state.selected_id, Some(5));
        assert!(effects.is_empty());
    }

    // ── ConfigLoaded ────────────────────────────────────────────────

    #[test]
    fn config_loaded_replaces_state_config() {
        let mut state = fresh_state();
        let new_config = PopupConfig {
            layer_shell: true,
            source: crate::PickerSource::Snippets,
            filter: crate::PickerFilter::Text,
            query: Some("hello".into()),
            action: crate::PickerAction::QuickPaste,
            count: 100,
            include_sensitive: true,
        };
        reduce(&mut state, Action::ConfigLoaded(new_config.clone()));
        assert_eq!(state.config, new_config);
    }

    // ── CopyRequested / QuickPasteRequested ──────────────────────────

    fn make_item(id: i64) -> ClipboardItem {
        ClipboardItem {
            id,
            content_hash: 0,
            content: "test".into(),
            mime_type: "text/plain".into(),
            content_type: author_clipboard_shared::types::ContentType::Text,
            timestamp: chrono::Utc::now(),
            pinned: false,
            starred: false,
            source_app: None,
            sensitive: false,
            plain_text: None,
            encrypted: false,
            encryption_version: None,
            redacted_preview: None,
        }
    }

    #[test]
    fn copy_requested_emits_copy_item_effect() {
        let mut state = fresh_state();
        state.items = vec![make_item(42), make_item(99)];
        state.select_by_id(Some(42));
        let effects = reduce(&mut state, Action::CopyRequested);
        assert_eq!(effects.len(), 1);
        assert_eq!(
            effects[0],
            Effect::CopyItem {
                id: 42,
                mode: CopyMode::Copy,
                mime: None
            }
        );
    }

    #[test]
    fn quick_paste_requested_emits_quick_paste_item_effect() {
        let mut state = fresh_state();
        state.items = vec![make_item(7)];
        state.select_by_id(Some(7));
        let effects = reduce(&mut state, Action::QuickPasteRequested);
        assert_eq!(effects.len(), 1);
        assert_eq!(effects[0], Effect::QuickPasteItem { id: 7, mime: None });
    }

    #[test]
    fn copy_requested_with_no_items_is_noop() {
        let mut state = fresh_state();
        state.selected_id = Some(1);
        let effects = reduce(&mut state, Action::CopyRequested);
        assert!(effects.is_empty());
    }

    #[test]
    fn alt_activate_emits_quick_paste_in_copy_mode() {
        let mut state = fresh_state();
        state.items = vec![make_item(7)];
        state.select_by_id(Some(7));
        state.config.action = crate::PickerAction::Copy;
        let effects = reduce(&mut state, Action::AltActivate);
        assert_eq!(
            effects[0],
            Effect::CopyItem {
                id: 7,
                mode: CopyMode::QuickPaste,
                mime: None,
            }
        );
    }

    #[test]
    fn alt_activate_emits_copy_in_quick_paste_mode() {
        let mut state = fresh_state();
        state.items = vec![make_item(7)];
        state.select_by_id(Some(7));
        state.config.action = crate::PickerAction::QuickPaste;
        let effects = reduce(&mut state, Action::AltActivate);
        assert_eq!(
            effects[0],
            Effect::CopyItem {
                id: 7,
                mode: CopyMode::Copy,
                mime: None,
            }
        );
    }

    #[test]
    fn alt_activate_with_no_selection_is_noop() {
        let mut state = fresh_state();
        let effects = reduce(&mut state, Action::AltActivate);
        assert!(effects.is_empty());
    }

    // ── TogglePin / ToggleStar ───────────────────────────────────────

    #[test]
    fn toggle_pin_pinned_item_emits_unpin_item() {
        let mut state = fresh_state();
        let mut item = make_item(5);
        item.pinned = true;
        state.items = vec![item];
        let effects = reduce(&mut state, Action::TogglePin(5));
        assert_eq!(effects, vec![Effect::UnpinItem(5)]);
        assert!(!state.items[0].pinned);
    }

    #[test]
    fn toggle_pin_unpinned_item_emits_pin_item() {
        let mut state = fresh_state();
        state.items = vec![make_item(5)];
        let effects = reduce(&mut state, Action::TogglePin(5));
        assert_eq!(effects, vec![Effect::PinItem(5)]);
        assert!(state.items[0].pinned);
    }

    #[test]
    fn selected_shortcuts_use_authoritative_id_and_filters_toggle_off() {
        let mut state = fresh_state();
        state.items = vec![make_item(5), make_item(9)];
        state.select_by_id(Some(9));
        assert_eq!(
            reduce(&mut state, Action::ToggleSelectedPin),
            vec![Effect::PinItem(9)]
        );
        assert_eq!(
            reduce(&mut state, Action::ToggleSelectedStar),
            vec![Effect::StarItem(9)]
        );
        reduce(&mut state, Action::TogglePinnedFilter);
        assert_eq!(state.filter, crate::PickerFilter::Pinned);
        reduce(&mut state, Action::TogglePinnedFilter);
        assert_eq!(state.filter, crate::PickerFilter::All);
        reduce(&mut state, Action::ToggleStarredFilter);
        assert_eq!(state.filter, crate::PickerFilter::Starred);
        reduce(&mut state, Action::ToggleStarredFilter);
        assert_eq!(state.filter, crate::PickerFilter::All);
    }

    #[test]
    fn toggle_star_starred_item_emits_unstar_item() {
        let mut state = fresh_state();
        let mut item = make_item(3);
        item.starred = true;
        state.items = vec![item];
        let effects = reduce(&mut state, Action::ToggleStar(3));
        assert_eq!(effects, vec![Effect::UnstarItem(3)]);
        assert!(!state.items[0].starred);
    }

    #[test]
    fn toggle_pin_with_unknown_id_is_noop() {
        let mut state = fresh_state();
        state.items = vec![make_item(1), make_item(2)];
        let effects = reduce(&mut state, Action::TogglePin(999));
        assert!(effects.is_empty());
    }

    // ── Delete ───────────────────────────────────────────────────────

    #[test]
    fn delete_item_removes_from_items_and_emits_delete_item() {
        let mut state = fresh_state();
        state.items = vec![make_item(1), make_item(2), make_item(3)];
        state.selected_id = Some(2);
        let effects = reduce(&mut state, Action::Delete(2));
        assert_eq!(effects, vec![Effect::DeleteItem(2)]);
        assert_eq!(state.items.len(), 2);
        assert_eq!(state.items[0].id, 1);
        assert_eq!(state.items[1].id, 3);
    }

    #[test]
    fn delete_item_with_unknown_id_is_noop() {
        let mut state = fresh_state();
        state.items = vec![make_item(1), make_item(2)];
        let effects = reduce(&mut state, Action::Delete(999));
        assert!(effects.is_empty());
        assert_eq!(state.items.len(), 2);
    }

    // ── RevealRedacted / HideRedacted / RevealTick ───────────────────

    #[test]
    fn reveal_redacted_sets_show_redacted_and_countdown() {
        let mut state = fresh_state();
        assert!(!state.show_redacted);
        assert_eq!(state.reveal_countdown, 0);
        let effects = reduce(&mut state, Action::RevealRedacted);
        assert!(state.show_redacted);
        assert_eq!(state.reveal_countdown, 5);
        assert!(effects.contains(&Effect::PersistConfig));
    }

    #[test]
    fn hide_redacted_resets_show_redacted_and_countdown() {
        let mut state = fresh_state();
        state.show_redacted = true;
        state.reveal_countdown = 3;
        let effects = reduce(&mut state, Action::HideRedacted);
        assert!(!state.show_redacted);
        assert_eq!(state.reveal_countdown, 0);
        assert!(effects.is_empty());
    }

    #[test]
    fn reveal_tick_decrements_countdown() {
        let mut state = fresh_state();
        state.show_redacted = true;
        state.reveal_countdown = 3;
        let effects = reduce(&mut state, Action::RevealTick);
        assert_eq!(state.reveal_countdown, 2);
        assert!(state.show_redacted);
        assert!(effects.is_empty());
    }

    #[test]
    fn reveal_tick_emits_hide_redacted_at_zero() {
        let mut state = fresh_state();
        state.show_redacted = true;
        state.reveal_countdown = 1;
        let effects = reduce(&mut state, Action::RevealTick);
        assert_eq!(state.reveal_countdown, 0);
        assert!(!state.show_redacted);
        assert!(effects.contains(&Effect::HideRedacted));
    }

    #[test]
    fn reveal_tick_at_zero_does_not_underflow() {
        let mut state = fresh_state();
        state.show_redacted = false;
        state.reveal_countdown = 0;
        let effects = reduce(&mut state, Action::RevealTick);
        assert_eq!(state.reveal_countdown, 0);
        assert!(!state.show_redacted);
        assert!(effects.is_empty());
    }

    #[test]
    fn reveal_tick_leaves_show_redacted_true_until_zero() {
        let mut state = fresh_state();
        state.show_redacted = true;
        state.reveal_countdown = 1;
        reduce(&mut state, Action::RevealTick);
        assert!(!state.show_redacted); // countdown hit 0 → set false
        assert_eq!(state.reveal_countdown, 0);
    }

    // ── SetDaemonRunning / IncognitoToggled ──────────────────────────

    #[test]
    fn set_daemon_running_updates_state() {
        let mut state = fresh_state();
        assert!(state.daemon_running); // default
        reduce(&mut state, Action::SetDaemonRunning(false));
        assert!(!state.daemon_running);
        reduce(&mut state, Action::SetDaemonRunning(true));
        assert!(state.daemon_running);
    }

    #[test]
    fn incognito_toggled_flips_state() {
        let mut state = fresh_state();
        assert!(!state.incognito);
        reduce(&mut state, Action::IncognitoToggled(true));
        assert!(state.incognito);
        reduce(&mut state, Action::IncognitoToggled(false));
        assert!(!state.incognito);
    }

    // ── ItemsLoaded / SnippetsLoaded ─────────────────────────────────

    #[test]
    fn items_loaded_replaces_state_items() {
        let mut state = fresh_state();
        state.items = vec![make_item(1)];
        let new_items = vec![make_item(10), make_item(20)];
        reduce(&mut state, Action::ItemsLoaded(new_items.clone()));
        assert_eq!(state.items.len(), new_items.len());
        assert_eq!(state.items[0].id, 10);
        assert_eq!(state.items[1].id, 20);
    }

    #[test]
    fn snippets_loaded_replaces_state_snippets_and_emits_refresh_snippets() {
        let mut state = fresh_state();
        let snippet = Snippet {
            id: 1,
            name: "test".into(),
            content: "hello".into(),
            updated_at: chrono::Utc::now(),
        };
        let effects = reduce(&mut state, Action::SnippetsLoaded(vec![snippet.clone()]));
        assert_eq!(state.snippets.len(), 1);
        assert_eq!(state.snippets[0].id, 1);
        assert!(effects.contains(&Effect::RefreshSnippets));
    }

    #[test]
    fn items_loaded_with_empty_vec_clears_items() {
        let mut state = fresh_state();
        state.items = vec![make_item(1), make_item(2)];
        reduce(&mut state, Action::ItemsLoaded(vec![]));
        assert!(state.items.is_empty());
    }

    // ── Toast / Quit ─────────────────────────────────────────────────

    #[test]
    fn toast_action_emits_add_toast_effect() {
        let mut state = fresh_state();
        let effects = reduce(&mut state, Action::Toast("Hello world".into()));
        assert_eq!(effects, vec![Effect::AddToast("Hello world".into())]);
    }

    #[test]
    fn quit_action_emits_quit_effect() {
        let mut state = fresh_state();
        let effects = reduce(&mut state, Action::Quit);
        assert_eq!(effects, vec![Effect::Quit]);
    }

    // ── WindowResized / WindowPageChanged ────────────────────────────

    #[test]
    fn window_resized_does_not_emit_any_effect() {
        let mut state = fresh_state();
        let effects = reduce(&mut state, Action::WindowResized(800, 600));
        assert!(effects.is_empty());
        // State fields w/h are not stored, so just verify no effect.
        let effects2 = reduce(&mut state, Action::WindowResized(1920, 1080));
        assert!(effects2.is_empty());
    }

    #[test]
    fn window_page_changed_updates_active_page() {
        let mut state = fresh_state();
        reduce(&mut state, Action::WindowPageChanged(PageId::Snippets));
        assert_eq!(state.active_page, PageId::Snippets);
        reduce(&mut state, Action::WindowPageChanged(PageId::Settings));
        assert_eq!(state.active_page, PageId::Settings);
    }

    // ── ShowRedacted / Incognito / Daemon defaults ───────────────────

    #[test]
    fn default_state_show_redacted_is_false() {
        let state = fresh_state();
        assert!(!state.show_redacted);
    }

    #[test]
    fn default_state_daemon_running_is_true() {
        let state = fresh_state();
        assert!(state.daemon_running);
    }

    // ── MoveBy after ItemsLoaded ─────────────────────────────────────

    #[test]
    fn move_by_works_when_items_are_loaded() {
        let mut state = fresh_state();
        state.items = vec![make_item(1), make_item(2), make_item(3)];
        state.selected_id = Some(2);
        let effects = reduce(&mut state, Action::MoveBy(1));
        assert_eq!(state.selected_id, Some(3));
        assert!(effects.is_empty());
    }

    #[test]
    fn refresh_preserves_selected_id_across_reordering() {
        let mut state = fresh_state();
        state.items = vec![make_item(1), make_item(2)];
        state.selected_id = Some(2);
        reduce(
            &mut state,
            Action::ItemsLoaded(vec![make_item(2), make_item(1)]),
        );
        assert_eq!(state.selected_id, Some(2));
        assert_eq!(state.selected_item().map(|item| item.id), Some(2));
    }

    #[test]
    fn refresh_clears_selected_id_when_filtered_out() {
        let mut state = fresh_state();
        state.items = vec![make_item(1), make_item(2)];
        state.selected_id = Some(2);
        reduce(&mut state, Action::ItemsLoaded(vec![make_item(1)]));
        assert_eq!(state.selected_id, None);
    }

    #[test]
    fn initial_refresh_selects_first_visible_item() {
        let mut state = fresh_state();
        reduce(
            &mut state,
            Action::ItemsLoaded(vec![make_item(9), make_item(10)]),
        );
        assert_eq!(state.selected_id, Some(9));
    }

    #[test]
    fn deleting_last_selected_item_selects_previous() {
        let mut state = fresh_state();
        state.items = vec![make_item(1), make_item(2)];
        state.selected_id = Some(2);
        reduce(&mut state, Action::Delete(2));
        assert_eq!(state.selected_id, Some(1));
    }

    #[test]
    fn selected_command_availability_is_id_authoritative() {
        let mut state = fresh_state();
        assert!(!selected_command_available(
            &state,
            SelectedItemCommand::Copy
        ));
        let mut protected = make_item(4);
        protected.sensitive = true;
        state.items = vec![protected];
        state.selected_id = Some(4);
        assert!(selected_command_available(
            &state,
            SelectedItemCommand::Reveal
        ));
        assert!(!selected_command_available(
            &state,
            SelectedItemCommand::CreateSnippet
        ));
        assert!(selected_command_available(&state, SelectedItemCommand::Pin));
    }
}
