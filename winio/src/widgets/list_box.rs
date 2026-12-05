use inherit_methods_macro::inherit_methods;
use winio_elm::{Component, ComponentSender, ObservableVecEvent};
use winio_handle::BorrowedContainer;
use winio_primitive::{
    Enable, Failable, Layoutable, ListBoxItem, Measurement, Point, Rect, Size, ToolTip, Visible,
};

use crate::{
    sys,
    sys::{Error, Result},
};

/// A list of selectable items, where the user can select one or more entries.
///
/// It is vertically scrollable.
#[derive(Debug)]
pub struct ListBox {
    widget: sys::ListBox,
}

impl Failable for ListBox {
    type Error = Error;
}

#[inherit_methods(from = "self.widget")]
impl ToolTip for ListBox {
    fn tooltip(&self) -> Result<String>;

    fn set_tooltip(&mut self, s: impl AsRef<str>) -> Result<()>;
}

#[inherit_methods(from = "self.widget")]
impl ListBox {
    /// Get if the list box allows multiple selection.
    pub fn is_multiple(&self) -> Result<bool>;

    /// Set if the list box allows multiple selection.
    pub fn set_multiple(&mut self, v: bool) -> Result<()>;

    /// Get the selected state by index.
    pub fn is_selected(&self, i: usize) -> Result<bool>;

    /// Set the selected state by index.
    pub fn set_selected(&mut self, i: usize, v: bool) -> Result<()>;

    /// The length of the list.
    pub fn len(&self) -> Result<usize>;

    /// If the list is empty.
    pub fn is_empty(&self) -> Result<bool>;

    /// Clear the list.
    pub fn clear(&mut self) -> Result<()>;

    /// Get the item by index.
    pub fn get(&self, i: usize) -> Result<String>;

    /// Set the item by index.
    pub fn set(&mut self, i: usize, s: impl AsRef<str>) -> Result<()>;

    /// Insert an item by index.
    pub fn insert(&mut self, i: usize, s: impl AsRef<str>) -> Result<()>;

    /// Remove the item by index.
    pub fn remove(&mut self, i: usize) -> Result<()>;

    /// Push an item to the end of the list.
    pub fn push(&mut self, s: impl AsRef<str>) -> Result<()> {
        let len = self.len()?;
        self.insert(len, s)
    }

    /// Insert a rich custom-rendered item at index `i`.
    ///
    /// [`ListBox::get`] continues to return [`ListBoxItem::text`], and items
    /// with `!item.is_selectable()` (including section headers) cannot be
    /// selected by the user or via [`ListBox::set_selected`].
    pub fn insert_rich(&mut self, i: usize, item: &ListBoxItem) -> Result<()>;

    /// Replace the item at index `i` with a rich custom-rendered item.
    ///
    /// If the replacement item is not selectable, any existing selection on row
    /// `i` is cleared.
    pub fn set_rich(&mut self, i: usize, item: &ListBoxItem) -> Result<()>;

    /// Append a rich custom-rendered item to the end of the list.
    pub fn push_rich(&mut self, item: &ListBoxItem) -> Result<()> {
        let len = self.len()?;
        self.insert_rich(len, item)
    }

    /// Clears all items, and appends the new rich items one by one.
    pub fn set_rich_items(&mut self, items: impl IntoIterator<Item = ListBoxItem>) -> Result<()> {
        self.clear()?;
        for it in items {
            self.push_rich(&it)?;
        }
        Ok(())
    }

    /// Clears all items, and appends the new items one by one.
    pub fn set_items<U: Into<String>>(&mut self, items: impl IntoIterator<Item = U>) -> Result<()> {
        self.clear()?;
        for it in items {
            self.push(it.into())?;
        }
        Ok(())
    }
}

#[inherit_methods(from = "self.widget")]
impl Visible for ListBox {
    fn is_visible(&self) -> Result<bool>;

    fn set_visible(&mut self, v: bool) -> Result<()>;
}

#[inherit_methods(from = "self.widget")]
impl Enable for ListBox {
    fn is_enabled(&self) -> Result<bool>;

    fn set_enabled(&mut self, v: bool) -> Result<()>;
}

#[inherit_methods(from = "self.widget")]
impl Layoutable for ListBox {
    fn loc(&self) -> Result<Point>;

    fn set_loc(&mut self, p: Point) -> Result<()>;

    fn size(&self) -> Result<Size>;

    fn set_size(&mut self, s: Size) -> Result<()>;

    fn measure(&mut self) -> Result<Measurement>;
}

/// Events of [`ListBox`].
#[derive(Debug)]
#[non_exhaustive]
pub enum ListBoxEvent {
    /// The selection has changed.
    Select,
}

/// Messages of [`ListBox`].
#[derive(Debug)]
#[non_exhaustive]
pub enum ListBoxMessage {
    /// An element inserted.
    Insert {
        /// The insert position.
        at: usize,
        /// The value.
        value: String,
    },
    /// An element removed.
    Remove {
        /// The remove position
        at: usize,
    },
    /// An element of specific position is replaced.
    Replace {
        /// The replace position.
        at: usize,
        /// The new value.
        value: String,
    },
    /// A rich element inserted.
    InsertRich {
        /// The insert position.
        at: usize,
        /// The rich item descriptor.
        value: ListBoxItem,
    },
    /// A rich element replacing an existing row.
    ReplaceRich {
        /// The replace position.
        at: usize,
        /// The new rich item descriptor.
        value: ListBoxItem,
    },
    /// The vector has been cleared.
    Clear,
    /// Set the rect.
    SetRect(Rect),
    /// Set the enabled state.
    SetEnabled(bool),
    /// Set the visible state.
    SetVisible(bool),
    /// Set the tooltip.
    SetTooltip(String),
    /// Set the multiple selection state.
    SetMultiple(bool),
}

impl ListBoxMessage {
    /// Retrive [`ListBoxMessage`] from [`ObservableVecEvent`] by custom
    /// function.
    pub fn from_observable_vec_event_by<T>(
        e: ObservableVecEvent<T>,
        mut f: impl FnMut(T) -> String,
    ) -> Self {
        match e {
            ObservableVecEvent::Insert { at, value } => Self::Insert {
                at,
                value: f(value),
            },
            ObservableVecEvent::Remove { at, .. } => Self::Remove { at },
            ObservableVecEvent::Replace { at, new, .. } => Self::Replace { at, value: f(new) },
            ObservableVecEvent::Clear => Self::Clear,
        }
    }

    /// Retrive [`ListBoxMessage`] from [`ObservableVecEvent`].
    pub fn from_observable_vec_event<T: ToString>(e: ObservableVecEvent<T>) -> Self {
        Self::from_observable_vec_event_by(e, |v| v.to_string())
    }
}

impl Component for ListBox {
    type Error = Error;
    type Event = ListBoxEvent;
    type Init<'a> = BorrowedContainer<'a>;
    type Message = ListBoxMessage;

    async fn init(init: Self::Init<'_>, _sender: &ComponentSender<Self>) -> Result<Self> {
        let widget = sys::ListBox::new(init)?;
        Ok(Self { widget })
    }

    async fn start(&mut self, sender: &ComponentSender<Self>) -> ! {
        loop {
            self.widget.wait_select().await;
            sender.output(ListBoxEvent::Select);
        }
    }

    async fn update(
        &mut self,
        message: Self::Message,
        _sender: &ComponentSender<Self>,
    ) -> Result<bool> {
        match message {
            ListBoxMessage::Insert { at, value } => {
                self.insert(at, value)?;
                Ok(true)
            }
            ListBoxMessage::Remove { at } => {
                self.remove(at)?;
                Ok(true)
            }
            ListBoxMessage::Replace { at, value } => {
                self.set(at, value)?;
                Ok(true)
            }
            ListBoxMessage::InsertRich { at, value } => {
                self.insert_rich(at, &value)?;
                Ok(true)
            }
            ListBoxMessage::ReplaceRich { at, value } => {
                self.set_rich(at, &value)?;
                Ok(true)
            }
            ListBoxMessage::Clear => {
                self.clear()?;
                Ok(true)
            }
            ListBoxMessage::SetRect(rect) => {
                self.set_rect(rect)?;
                Ok(true)
            }
            ListBoxMessage::SetEnabled(enabled) => {
                self.set_enabled(enabled)?;
                Ok(false)
            }
            ListBoxMessage::SetVisible(visible) => {
                self.set_visible(visible)?;
                Ok(true)
            }
            ListBoxMessage::SetTooltip(tooltip) => {
                self.set_tooltip(tooltip)?;
                Ok(false)
            }
            ListBoxMessage::SetMultiple(multiple) => {
                self.set_multiple(multiple)?;
                Ok(true)
            }
        }
    }
}

winio_handle::impl_as_widget!(ListBox, widget);
