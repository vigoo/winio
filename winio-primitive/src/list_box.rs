use crate::Color;

/// Structured descriptor for a custom-rendered row inside a native `ListBox`.
///
/// Rich items stay inside the platform's native list control (e.g.
/// `QListWidget` with a custom `QStyledItemDelegate`, GTK `GtkListBox` rows,
/// Win32 owner-draw `LISTBOX`, WinUI `ListBoxItem` templates, AppKit
/// `NSTableView`, UIKit `UITableView`, Android `ListView`), preserving native
/// scrolling, focus, keyboard navigation, accessibility text, and system
/// selection styling while allowing section headers, icons/badges, subtitles,
/// and usage meters.
#[derive(Clone, Debug, PartialEq)]
pub struct ListBoxItem {
    /// Primary display text (also returned by `ListBox::get(i)`).
    pub text: String,
    /// Optional muted secondary line rendered below `text`.
    pub subtitle: Option<String>,
    /// Optional leading glyph or short badge displayed to the left of `text`.
    pub badge: Option<String>,
    /// Optional foreground color for `badge`.
    pub badge_color: Option<Color>,
    /// Optional foreground color override for `text`.
    pub text_color: Option<Color>,
    /// Optional usage/progress bar `(fraction in 0.0..=1.0, fill_color)`.
    pub meter: Option<(f64, Color)>,
    /// Renders this row as a non-selectable section header with a subtle
    /// separator above it (when not the first row).
    pub is_section_header: bool,
    /// Whether the user can select this row. Automatically `false` for section
    /// headers.
    pub selectable: bool,
    /// Optional explicit logical row height. When `None`, the backend computes
    /// a comfortable height from the populated fields.
    pub height: Option<f64>,
}

impl ListBoxItem {
    /// Create a selectable rich list item with primary `text`.
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            subtitle: None,
            badge: None,
            badge_color: None,
            text_color: None,
            meter: None,
            is_section_header: false,
            selectable: true,
            height: None,
        }
    }

    /// Create a non-selectable uppercase section header row.
    pub fn section_header(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            subtitle: None,
            badge: None,
            badge_color: None,
            text_color: None,
            meter: None,
            is_section_header: true,
            selectable: false,
            height: None,
        }
    }

    /// Attach a muted subtitle line.
    pub fn with_subtitle(mut self, subtitle: impl Into<String>) -> Self {
        self.subtitle = Some(subtitle.into());
        self
    }

    /// Attach a leading glyph/badge with an optional foreground color.
    pub fn with_badge(mut self, badge: impl Into<String>, color: Option<Color>) -> Self {
        self.badge = Some(badge.into());
        self.badge_color = color;
        self
    }

    /// Override the primary text foreground color.
    pub fn with_text_color(mut self, color: Color) -> Self {
        self.text_color = Some(color);
        self
    }

    /// Attach a usage/progress meter bar `(fraction in 0.0..=1.0, fill_color)`.
    ///
    /// Non-finite fractions are normalized to `0.0`.
    pub fn with_meter(mut self, fraction: f64, color: Color) -> Self {
        let clamped = if fraction.is_finite() {
            fraction.clamp(0.0, 1.0)
        } else {
            0.0
        };
        self.meter = Some((clamped, color));
        self
    }

    /// Control whether the item is selectable.
    pub fn with_selectable(mut self, selectable: bool) -> Self {
        self.selectable = selectable;
        self
    }

    /// Override the logical row height.
    pub fn with_height(mut self, height: f64) -> Self {
        self.height = Some(height);
        self
    }

    /// Returns whether this row may be selected by the user or
    /// programmatically.
    ///
    /// Always returns `false` when [`Self::is_section_header`] is `true`.
    pub fn is_selectable(&self) -> bool {
        !self.is_section_header && self.selectable
    }

    /// Returns the sanitized meter `(fraction, color)` with `fraction` clamped
    /// to `0.0..=1.0` (non-finite values become `0.0`).
    pub fn clamped_meter(&self) -> Option<(f64, Color)> {
        self.meter.map(|(f, c)| {
            let frac = if f.is_finite() {
                f.clamp(0.0, 1.0)
            } else {
                0.0
            };
            (frac, c)
        })
    }

    /// Returns the sanitized explicit logical height, or `None` when unset or
    /// non-positive / non-finite.
    pub fn effective_height(&self) -> Option<f64> {
        self.height
            .filter(|h| h.is_finite() && *h > 0.0)
            .map(|h| h.clamp(1.0, 10_000.0))
    }

    /// Computes the logical height for this row at `index`, honoring
    /// [`Self::effective_height`] when set.
    pub fn default_row_height(&self, index: usize) -> f64 {
        if let Some(h) = self.effective_height() {
            return h;
        }
        if self.is_section_header {
            return if index == 0 { 24.0 } else { 32.0 };
        }
        let has_sub = self.subtitle.as_deref().is_some_and(|s| !s.is_empty());
        if has_sub || self.meter.is_some() {
            50.0
        } else {
            32.0
        }
    }
}
