use inherit_methods_macro::inherit_methods;
use winio_elm::{Component, ComponentSender, Prop, PropSource};
use winio_handle::BorrowedContainer;
use winio_primitive::{
    Enable, Failable, Layoutable, Measurement, Orient, Point, Rect, Size, Visible,
};

use crate::{
    sys,
    sys::{Error, Result},
};

/// Initialization options for [`Splitter`].
pub struct SplitterInit<'a> {
    /// The parent container that hosts the splitter.
    pub parent: BorrowedContainer<'a>,
    /// Arrangement of the two panes: [`Orient::Horizontal`] places them side by
    /// side (left / right) with a vertical divider, and [`Orient::Vertical`]
    /// stacks them (top / bottom) with a horizontal divider.
    pub orient: Orient,
}

impl<'a> SplitterInit<'a> {
    /// Create initialization options for a [`Splitter`] with the given
    /// orientation.
    pub fn new(parent: impl Into<BorrowedContainer<'a>>, orient: Orient) -> Self {
        Self {
            parent: parent.into(),
            orient,
        }
    }

    /// Create initialization options for a horizontal (left / right) splitter.
    pub fn horizontal(parent: impl Into<BorrowedContainer<'a>>) -> Self {
        Self::new(parent, Orient::Horizontal)
    }

    /// Create initialization options for a vertical (top / bottom) splitter.
    pub fn vertical(parent: impl Into<BorrowedContainer<'a>>) -> Self {
        Self::new(parent, Orient::Vertical)
    }
}

impl<'a, T: Into<BorrowedContainer<'a>>> From<(T, Orient)> for SplitterInit<'a> {
    fn from((parent, orient): (T, Orient)) -> Self {
        Self::new(parent, orient)
    }
}

/// A native container dividing its area into two resizable panes separated by a
/// draggable divider.
///
/// Child widgets are parented to [`Splitter::first`] or [`Splitter::second`]
/// and laid out using [`Splitter::first_size`] / [`Splitter::second_size`].
///
/// ## Platform specific
/// * Qt: Wraps a native `QSplitter` with two child `View` panes.
/// * GTK: Wraps a native `GtkPaned` with two clipped `GtkFixed` panes.
/// * Win32: Container `View` with two child `View` panes and a themed draggable
///   sash window (`IDC_SIZEWE` / `IDC_SIZENS`).
/// * WinUI: `Canvas` container with two child `View` panes and a pointer-drag
///   sash styled with the system divider brush.
/// * AppKit: Wraps a native `NSSplitView` (`Thin` divider style) with two child
///   `NSView` panes and a delegate enforcing pane minimums.
/// * UIKit / Android: Not supported; initialization returns
///   `Error::NotSupported`.
#[derive(Debug)]
pub struct Splitter {
    widget: sys::Splitter,
    split_pos_prop: PropSource<f64>,
}

impl Failable for Splitter {
    type Error = Error;
}

#[inherit_methods(from = "self.widget")]
impl Splitter {
    /// Borrow the first pane (left when [`Orient::Horizontal`], top when
    /// [`Orient::Vertical`]) as a parent container for child widgets.
    pub fn first(&self) -> BorrowedContainer<'_>;

    /// Borrow the second pane (right when [`Orient::Horizontal`], bottom when
    /// [`Orient::Vertical`]) as a parent container for child widgets.
    pub fn second(&self) -> BorrowedContainer<'_>;

    /// The pane orientation of this splitter.
    pub fn orient(&self) -> Result<Orient>;

    /// Current logical size of the first pane.
    pub fn first_size(&self) -> Result<Size>;

    /// Current logical size of the second pane.
    pub fn second_size(&self) -> Result<Size>;

    /// Current divider position in logical pixels (width of the first pane when
    /// [`Orient::Horizontal`], height of the first pane when
    /// [`Orient::Vertical`]).
    pub fn split_pos(&self) -> Result<f64>;

    /// Set the divider position in logical pixels, clamped to the current
    /// container bounds and pane minimums once laid out.
    pub fn set_split_pos(&mut self, pos: f64) -> Result<()> {
        let old = self.widget.split_pos()?;
        self.widget.set_split_pos(pos)?;
        let new = self.widget.split_pos()?;
        if (new - old).abs() > f64::EPSILON {
            self.split_pos_prop.notify(new);
        }
        Ok(())
    }

    /// Property binding for [`Splitter::split_pos`].
    pub fn split_pos_prop(&mut self) -> Result<Prop<'_, f64>> {
        Ok(self.split_pos_prop.as_prop(self.split_pos()?))
    }

    /// Minimum logical sizes `(min_first, min_second)` enforced along the
    /// splitter's primary axis.
    pub fn min_sizes(&self) -> Result<(f64, f64)>;

    /// Set the minimum logical sizes `(min_first, min_second)` enforced along
    /// the splitter's primary axis.
    pub fn set_min_sizes(&mut self, min_first: f64, min_second: f64) -> Result<()> {
        let old = self.widget.split_pos()?;
        self.widget.set_min_sizes(min_first, min_second)?;
        let new = self.widget.split_pos()?;
        if (new - old).abs() > f64::EPSILON {
            self.split_pos_prop.notify(new);
        }
        Ok(())
    }
}

#[inherit_methods(from = "self.widget")]
impl Visible for Splitter {
    fn is_visible(&self) -> Result<bool>;

    fn set_visible(&mut self, v: bool) -> Result<()>;
}

/// Controls whether the splitter divider can be interactively moved by the
/// user.
///
/// Disabling a [`Splitter`] locks the divider in place while keeping child
/// widgets inside [`Splitter::first`] and [`Splitter::second`] interactive.
#[inherit_methods(from = "self.widget")]
impl Enable for Splitter {
    fn is_enabled(&self) -> Result<bool>;

    fn set_enabled(&mut self, v: bool) -> Result<()>;
}

#[inherit_methods(from = "self.widget")]
impl Layoutable for Splitter {
    fn loc(&self) -> Result<Point>;

    fn set_loc(&mut self, p: Point) -> Result<()>;

    fn size(&self) -> Result<Size>;

    fn set_size(&mut self, s: Size) -> Result<()> {
        let old = self.widget.split_pos()?;
        self.widget.set_size(s)?;
        let new = self.widget.split_pos()?;
        if (new - old).abs() > f64::EPSILON {
            self.split_pos_prop.notify(new);
        }
        Ok(())
    }

    fn measure(&mut self) -> Result<Measurement>;
}

/// Events of [`Splitter`].
#[derive(Debug)]
#[non_exhaustive]
pub enum SplitterEvent {
    /// The divider was moved by the user to the given logical position.
    Moved(f64),
}

/// Messages of [`Splitter`].
#[derive(Debug)]
#[non_exhaustive]
pub enum SplitterMessage {
    /// The divider was moved by user input.
    #[doc(hidden)]
    ChangeSplitPos,
    /// Set the rect.
    SetRect(Rect),
    /// Set the visible state.
    SetVisible(bool),
    /// Set the enabled state.
    SetEnabled(bool),
    /// Set the divider position in logical pixels.
    SetSplitPos(f64),
    /// Set the minimum logical sizes `(min_first, min_second)` of both panes.
    SetMinSizes(f64, f64),
}

impl Component for Splitter {
    type Error = Error;
    type Event = SplitterEvent;
    type Init<'a> = SplitterInit<'a>;
    type Message = SplitterMessage;

    async fn init(init: Self::Init<'_>, _sender: &ComponentSender<Self>) -> Result<Self> {
        let widget = sys::Splitter::new(init.parent, init.orient)?;
        let split_pos_prop = PropSource::new();
        Ok(Self {
            widget,
            split_pos_prop,
        })
    }

    async fn start(&mut self, sender: &ComponentSender<Self>) -> ! {
        loop {
            self.widget.wait_moved().await;
            sender.post(SplitterMessage::ChangeSplitPos);
        }
    }

    async fn update(
        &mut self,
        message: Self::Message,
        sender: &ComponentSender<Self>,
    ) -> Result<bool> {
        match message {
            SplitterMessage::ChangeSplitPos => {
                let pos = self.widget.split_pos()?;
                self.split_pos_prop.notify(pos);
                sender.output(SplitterEvent::Moved(pos));
                Ok(false)
            }
            SplitterMessage::SetRect(rect) => {
                self.set_rect(rect)?;
                Ok(true)
            }
            SplitterMessage::SetVisible(visible) => {
                self.set_visible(visible)?;
                Ok(true)
            }
            SplitterMessage::SetEnabled(enabled) => {
                self.set_enabled(enabled)?;
                Ok(false)
            }
            SplitterMessage::SetSplitPos(pos) => {
                self.set_split_pos(pos)?;
                Ok(true)
            }
            SplitterMessage::SetMinSizes(min_first, min_second) => {
                self.set_min_sizes(min_first, min_second)?;
                Ok(true)
            }
        }
    }
}

winio_handle::impl_as_widget!(Splitter, widget);
