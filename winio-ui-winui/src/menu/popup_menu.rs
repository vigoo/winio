use std::rc::Rc;

use send_wrapper::SendWrapper;
use windows_core::{EventRevoker, Interface};
use winio_callback::Callback;
use winio_handle::{AsMenuContainer, AsWidget, AsWindow, BorrowedMenuContainer};
use winio_pollable::GlobalRuntime;
use winio_primitive::Point;
use winui3::Microsoft::UI::Xaml::{Controls as MUXC, UIElement};

use crate::Result;

pub struct PopupMenu {
    flyout: MUXC::MenuFlyout,
    on_dismiss: SendWrapper<Rc<Callback<()>>>,
    _closed_token: Option<EventRevoker>,
}

impl std::fmt::Debug for PopupMenu {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PopupMenu")
            .field("flyout", &self.flyout)
            .finish_non_exhaustive()
    }
}

impl PopupMenu {
    pub fn new() -> Result<Self> {
        let flyout = MUXC::MenuFlyout::new()?;
        let on_dismiss = SendWrapper::new(Rc::new(Callback::new()));
        let closed_token = {
            let on_dismiss = on_dismiss.clone();
            flyout.Closed(move |_, _| {
                on_dismiss.signal::<GlobalRuntime>(());
                Ok(())
            })?
        };
        Ok(Self {
            flyout,
            on_dismiss,
            _closed_token: Some(closed_token),
        })
    }

    pub fn popup_on_window(&self, window: impl AsWindow, pos: Point) -> Result<()> {
        let content = window.as_window().as_winui().Content()?;
        // Anchor to row 2 (the client `Canvas`) of the window's root `Grid` so
        // `pos` is in client coordinates below any `MenuBar` / `ToolBar`.
        let mut target: UIElement = content.clone();
        if let Ok(grid) = content.cast::<MUXC::Grid>()
            && let Ok(children) = grid.Children()
        {
            let count = children.Size().unwrap_or(0);
            for i in 0..count {
                if let Ok(child) = children.GetAt(i)
                    && let Ok(fe) = child.cast::<winui3::Microsoft::UI::Xaml::FrameworkElement>()
                    && MUXC::Grid::GetRow(&fe).ok() == Some(2)
                {
                    target = child;
                    break;
                }
            }
        }
        let pt = windows::Foundation::Point {
            X: pos.x as f32,
            Y: pos.y as f32,
        };
        self.flyout.ShowAt2(&target, pt)?;
        Ok(())
    }

    pub fn popup_on_widget(&self, widget: impl AsWidget, pos: Point) -> Result<()> {
        let widget = widget.as_widget();
        let el = widget.as_winui();
        let pt = windows::Foundation::Point {
            X: pos.x as f32,
            Y: pos.y as f32,
        };
        self.flyout.ShowAt2(el, pt)?;
        Ok(())
    }

    pub async fn wait_dismissed(&self) {
        self.on_dismiss.wait().await
    }
}

impl Drop for PopupMenu {
    fn drop(&mut self) {
        self._closed_token.take();
        let _ = self.flyout.Hide();
    }
}

impl AsMenuContainer for PopupMenu {
    fn as_menu_container(&self) -> BorrowedMenuContainer<'_> {
        BorrowedMenuContainer::winui_menu_flyout(&self.flyout)
    }
}
