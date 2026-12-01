use std::future::Future;

use cookie::Cookie;
use inherit_methods_macro::inherit_methods;
use winio_handle::AsContainer;
use winio_primitive::{Point, Size};

use crate::{
    Result, Widget,
    registry::{WebViewState, WidgetExtra, WidgetKind},
};

#[derive(Debug)]
pub struct WebView {
    handle: Widget,
}

#[inherit_methods(from = "self.handle")]
impl WebView {
    pub async fn new(parent: impl AsContainer) -> Result<Self> {
        let parent_id = parent.as_container().as_stub();
        let handle = Widget::new(
            WidgetKind::WebView,
            Some(parent_id),
            true,
            WidgetExtra::WebView(WebViewState::default()),
        );
        Ok(Self { handle })
    }

    pub fn is_visible(&self) -> Result<bool>;

    pub fn set_visible(&mut self, v: bool) -> Result<()>;

    pub fn is_enabled(&self) -> Result<bool>;

    pub fn set_enabled(&mut self, v: bool) -> Result<()>;

    pub fn loc(&self) -> Result<Point>;

    pub fn set_loc(&mut self, p: Point) -> Result<()>;

    pub fn size(&self) -> Result<Size>;

    pub fn set_size(&mut self, v: Size) -> Result<()>;

    pub fn source(&self) -> Result<String> {
        let rec = self.handle.record.borrow();
        let WidgetExtra::WebView(w) = &rec.extra else {
            unreachable!();
        };
        Ok(w.source.clone())
    }

    pub fn set_source(&mut self, s: impl AsRef<str>) -> Result<()> {
        let (navigating, navigated) = {
            let mut rec = self.handle.record.borrow_mut();
            let WidgetExtra::WebView(w) = &mut rec.extra else {
                unreachable!();
            };
            let url = s.as_ref().to_string();
            w.source = url.clone();
            if !w.history.is_empty() {
                w.history.truncate(w.history_index + 1);
            }
            w.history.push(url);
            w.history_index = w.history.len() - 1;
            (w.on_navigating.clone(), w.on_navigated.clone())
        };
        navigating.push(());
        navigated.push(());
        Ok(())
    }

    pub fn set_html(&mut self, s: impl AsRef<str>) -> Result<()> {
        let mut rec = self.handle.record.borrow_mut();
        let WidgetExtra::WebView(w) = &mut rec.extra else {
            unreachable!();
        };
        w.html = s.as_ref().to_string();
        Ok(())
    }

    pub fn user_agent(&self) -> Result<String> {
        let rec = self.handle.record.borrow();
        let WidgetExtra::WebView(w) = &rec.extra else {
            unreachable!();
        };
        Ok(w.user_agent.clone())
    }

    pub fn set_user_agent(&mut self, s: impl AsRef<str>) -> Result<()> {
        let mut rec = self.handle.record.borrow_mut();
        let WidgetExtra::WebView(w) = &mut rec.extra else {
            unreachable!();
        };
        w.user_agent = s.as_ref().to_string();
        Ok(())
    }

    pub fn can_go_forward(&self) -> Result<bool> {
        let rec = self.handle.record.borrow();
        let WidgetExtra::WebView(w) = &rec.extra else {
            unreachable!();
        };
        Ok(!w.history.is_empty() && w.history_index + 1 < w.history.len())
    }

    pub fn go_forward(&mut self) -> Result<()> {
        let mut rec = self.handle.record.borrow_mut();
        let WidgetExtra::WebView(w) = &mut rec.extra else {
            unreachable!();
        };
        if !w.history.is_empty() && w.history_index + 1 < w.history.len() {
            w.history_index += 1;
            w.source = w.history[w.history_index].clone();
        }
        Ok(())
    }

    pub fn can_go_back(&self) -> Result<bool> {
        let rec = self.handle.record.borrow();
        let WidgetExtra::WebView(w) = &rec.extra else {
            unreachable!();
        };
        Ok(w.history_index > 0)
    }

    pub fn go_back(&mut self) -> Result<()> {
        let mut rec = self.handle.record.borrow_mut();
        let WidgetExtra::WebView(w) = &mut rec.extra else {
            unreachable!();
        };
        if w.history_index > 0 {
            w.history_index -= 1;
            w.source = w.history[w.history_index].clone();
        }
        Ok(())
    }

    pub fn reload(&mut self) -> Result<()> {
        Ok(())
    }

    pub fn stop(&mut self) -> Result<()> {
        Ok(())
    }

    pub async fn wait_navigating(&self) {
        let sig = {
            let rec = self.handle.record.borrow();
            let WidgetExtra::WebView(w) = &rec.extra else {
                unreachable!();
            };
            w.on_navigating.clone()
        };
        sig.wait().await
    }

    pub async fn wait_navigated(&self) {
        let sig = {
            let rec = self.handle.record.borrow();
            let WidgetExtra::WebView(w) = &rec.extra else {
                unreachable!();
            };
            w.on_navigated.clone()
        };
        sig.wait().await
    }

    pub async fn cookies(&self) -> Result<Vec<Cookie<'static>>> {
        let rec = self.handle.record.borrow();
        let WidgetExtra::WebView(w) = &rec.extra else {
            unreachable!();
        };
        Ok(w.cookies.clone())
    }

    pub async fn set_cookie(&mut self, c: &Cookie<'_>) -> Result<()> {
        let mut rec = self.handle.record.borrow_mut();
        let WidgetExtra::WebView(w) = &mut rec.extra else {
            unreachable!();
        };
        w.cookies.retain(|existing| existing.name() != c.name());
        w.cookies.push(c.clone().into_owned());
        Ok(())
    }

    pub async fn delete_cookie(&mut self, c: &Cookie<'_>) -> Result<()> {
        let mut rec = self.handle.record.borrow_mut();
        let WidgetExtra::WebView(w) = &mut rec.extra else {
            unreachable!();
        };
        w.cookies.retain(|existing| existing.name() != c.name());
        Ok(())
    }

    pub fn run_javascript(
        &mut self,
        _js: impl AsRef<str>,
    ) -> Result<impl Future<Output = Result<String>> + 'static> {
        Ok(std::future::ready(Ok(String::new())))
    }
}

winio_handle::impl_as_widget!(WebView, handle);
