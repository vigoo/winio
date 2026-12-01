/// Visual effect vibrancy material for macOS windows.
///
/// <https://developer.apple.com/documentation/appkit/nsvisualeffectview/material>
#[derive(Debug, PartialEq, Eq, Clone, Copy, Hash)]
#[non_exhaustive]
pub enum Vibrancy {
    /// Default appearance-based material (deprecated by Apple).
    #[deprecated(
        note = "A default material appropriate for the view's effectiveAppearance.  You should \
                instead choose an appropriate semantic material."
    )]
    AppearanceBased     = 0,
    /// Light material (deprecated by Apple).
    #[deprecated(note = "Use a semantic material instead.")]
    Light               = 1,
    /// Dark material (deprecated by Apple).
    #[deprecated(note = "Use a semantic material instead.")]
    Dark                = 2,
    /// Medium light material (deprecated by Apple).
    #[deprecated(note = "Use a semantic material instead.")]
    MediumLight         = 8,
    /// Ultra dark material (deprecated by Apple).
    #[deprecated(note = "Use a semantic material instead.")]
    UltraDark           = 9,

    /// macOS 10.10+
    Titlebar            = 3,
    /// macOS 10.10+
    Selection           = 4,

    /// macOS 10.11+
    Menu                = 5,
    /// macOS 10.11+
    Popover             = 6,
    /// macOS 10.11+
    Sidebar             = 7,

    /// macOS 10.14+
    HeaderView          = 10,
    /// macOS 10.14+
    Sheet               = 11,
    /// macOS 10.14+
    WindowBackground    = 12,
    /// macOS 10.14+
    HudWindow           = 13,
    /// macOS 10.14+
    FullScreenUI        = 15,
    /// macOS 10.14+
    Tooltip             = 17,
    /// macOS 10.14+
    ContentBackground   = 18,
    /// macOS 10.14+
    UnderWindowBackground = 21,
    /// macOS 10.14+
    UnderPageBackground = 22,
}
