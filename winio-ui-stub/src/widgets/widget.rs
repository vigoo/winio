use std::{cell::RefCell, rc::Rc};

use winio_handle::{
    AsContainer, AsWidget, AsWindow, BorrowedContainer, BorrowedWidget, BorrowedWindow,
};
use winio_primitive::{Measurement, Point, Size};

use crate::{
    Result,
    registry::{self, WidgetExtra, WidgetKind, WidgetRecord},
};

#[derive(Debug)]
pub(crate) struct Widget {
    pub(crate) id: usize,
    pub(crate) record: Rc<RefCell<WidgetRecord>>,
}

impl Widget {
    pub fn new(kind: WidgetKind, parent: Option<usize>, visible: bool, extra: WidgetExtra) -> Self {
        let record =
            registry::with_registry_mut(|r| r.register_widget(kind, parent, visible, extra));
        let id = record.borrow().id;
        Self { id, record }
    }

    pub fn is_visible(&self) -> Result<bool> {
        Ok(self.record.borrow().visible)
    }

    pub fn set_visible(&mut self, v: bool) -> Result<()> {
        self.record.borrow_mut().visible = v;
        Ok(())
    }

    pub fn is_enabled(&self) -> Result<bool> {
        Ok(self.record.borrow().enabled)
    }

    pub fn set_enabled(&mut self, v: bool) -> Result<()> {
        self.record.borrow_mut().enabled = v;
        Ok(())
    }

    pub fn measure(&self) -> Result<Measurement> {
        let rec = self.record.borrow();
        let text_w = (rec.text.chars().count() as f64) * 8.0 + 16.0;
        let default_size = match rec.kind {
            WidgetKind::Button | WidgetKind::ToggleButton | WidgetKind::MenuButton => {
                Size::new(text_w.max(60.0), 28.0)
            }
            WidgetKind::CheckBox | WidgetKind::RadioButton => {
                Size::new(text_w.max(24.0) + 18.0, 22.0)
            }
            WidgetKind::Label | WidgetKind::LinkLabel => Size::new(text_w.max(20.0), 20.0),
            WidgetKind::Edit | WidgetKind::ComboBox | WidgetKind::UpDownEdit => {
                Size::new(120.0, 28.0)
            }
            WidgetKind::Slider | WidgetKind::Progress | WidgetKind::ScrollBar => {
                Size::new(120.0, 24.0)
            }
            WidgetKind::TextBox | WidgetKind::ListBox | WidgetKind::TreeView => {
                Size::new(160.0, 120.0)
            }
            WidgetKind::Canvas | WidgetKind::WgpuCanvas | WidgetKind::Picture => {
                if rec.size.width > 0.0 || rec.size.height > 0.0 {
                    rec.size
                } else {
                    Size::new(100.0, 100.0)
                }
            }
            _ => {
                if rec.size.width > 0.0 || rec.size.height > 0.0 {
                    rec.size
                } else {
                    Size::new(100.0, 32.0)
                }
            }
        };
        let min_size = match rec.kind {
            WidgetKind::Canvas
            | WidgetKind::WgpuCanvas
            | WidgetKind::Picture
            | WidgetKind::Splitter
            | WidgetKind::ScrollView
            | WidgetKind::TabView
            | WidgetKind::GroupBox
            | WidgetKind::TreeView
            | WidgetKind::ListBox
            | WidgetKind::TextBox => Size::zero(),
            _ => default_size,
        };
        Ok(Measurement::new(default_size, min_size))
    }

    pub fn loc(&self) -> Result<Point> {
        Ok(self.record.borrow().loc)
    }

    pub fn set_loc(&mut self, p: Point) -> Result<()> {
        self.record.borrow_mut().loc = p;
        Ok(())
    }

    pub fn size(&self) -> Result<Size> {
        Ok(self.record.borrow().size)
    }

    pub fn set_size(&mut self, v: Size) -> Result<()> {
        self.record.borrow_mut().size = v;
        Ok(())
    }

    pub fn text(&self) -> Result<String> {
        Ok(self.record.borrow().text.clone())
    }

    pub fn set_text(&mut self, s: impl AsRef<str>) -> Result<()> {
        self.record.borrow_mut().text = s.as_ref().to_string();
        Ok(())
    }

    pub fn tooltip(&self) -> Result<String> {
        Ok(self.record.borrow().tooltip.clone())
    }

    pub fn set_tooltip(&mut self, s: impl AsRef<str>) -> Result<()> {
        self.record.borrow_mut().tooltip = s.as_ref().to_string();
        Ok(())
    }
}

impl Drop for Widget {
    fn drop(&mut self) {
        let parent = self.record.try_borrow().ok().and_then(|r| r.parent);
        let weak = Rc::downgrade(&self.record);
        let id = self.id;
        registry::try_with_registry_mut(|r| r.unregister_widget(id, parent, &weak));
    }
}

impl AsWindow for Widget {
    fn as_window(&self) -> BorrowedWindow<'_> {
        BorrowedWindow::stub(self.id)
    }
}

impl AsContainer for Widget {
    fn as_container(&self) -> BorrowedContainer<'_> {
        BorrowedContainer::stub(self.id)
    }
}

impl AsWidget for Widget {
    fn as_widget(&self) -> BorrowedWidget<'_> {
        BorrowedWidget::stub(self.id)
    }
}
