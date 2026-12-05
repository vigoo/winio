/// Visual presentation style for `Button` and `ToggleButton`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum ButtonStyle {
    /// Standard dialog / form push button (platform default).
    #[default]
    Standard      = 0,
    /// Compact flat toolbar / status-bar button (borderless at rest, native
    /// hover and checked highlight — e.g. Qt `CC_ToolButton` auto-raise,
    /// GTK4 `.flat`, macOS accessory-bar/recessed button).
    Tool          = 1,
    /// Compact subtle pill / chip button for secondary toolbar toggles
    /// (such as `Developed` / `Baseline` or selection chips).
    Compact       = 2,
    /// Left end of a connected segmented control.
    SegmentLeft   = 3,
    /// Middle segment of a connected segmented control.
    SegmentMiddle = 4,
    /// Right end of a connected segmented control.
    SegmentRight  = 5,
}
