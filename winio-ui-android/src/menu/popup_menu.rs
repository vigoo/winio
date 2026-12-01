use std::sync::Arc;

use jni::{
    objects::JObject,
    refs::{Global, LoaderContext, Reference},
};
use jni_min_helper::DynamicProxy;
use winio_callback::SyncCallback;
use winio_handle::{AsMenuContainer, AsWidget, AsWindow, BorrowedMenuContainer};
use winio_primitive::Point;

use crate::{
    Result, current_activity,
    java::android::{
        view::Menu as JMenu,
        widget::{PopupMenu as APopupMenu, PopupMenuOnDismissListener},
    },
    runtime::AndroidRuntime,
    vm_exec,
};

const ANDROID_R_ID_CONTENT: i32 = 0x0102_0002;

#[derive(Debug)]
pub struct PopupMenu {
    popup: Global<APopupMenu<'static>>,
    menu: Global<JMenu<'static>>,
    on_dismiss: Arc<SyncCallback>,
    #[allow(dead_code)]
    dismiss_proxy: DynamicProxy,
}

impl PopupMenu {
    pub fn new() -> Result<Self> {
        vm_exec(|env| {
            let act = current_activity(env)?;
            let anchor = act.find_view_by_id(env, ANDROID_R_ID_CONTENT)?;
            let popup = APopupMenu::new(env, &act, &anchor)?;
            let on_dismiss = Arc::new(SyncCallback::new());
            let on_dismiss_cb = on_dismiss.clone();
            let dismiss_proxy = DynamicProxy::build(
                env,
                &LoaderContext::None,
                [PopupMenuOnDismissListener::class_name()],
                move |_env, _method, _args| {
                    on_dismiss_cb.signal::<AndroidRuntime>(());
                    Ok(JObject::null())
                },
            )?;
            popup.set_on_dismiss_listener(env, &dismiss_proxy)?;
            let menu = popup.get_menu(env)?;
            let menu = env.new_global_ref(&menu)?;
            let popup = env.new_global_ref(&popup)?;
            Ok(Self {
                popup,
                menu,
                on_dismiss,
                dismiss_proxy,
            })
        })
    }

    pub fn popup_on_window(&self, _window: impl AsWindow, _pos: Point) -> Result<()> {
        vm_exec(|env| {
            self.popup.show(env)?;
            Ok(())
        })
    }

    pub fn popup_on_widget(&self, _widget: impl AsWidget, _pos: Point) -> Result<()> {
        vm_exec(|env| {
            self.popup.show(env)?;
            Ok(())
        })
    }

    pub async fn wait_dismissed(&self) {
        self.on_dismiss.wait().await;
    }
}

impl Drop for PopupMenu {
    fn drop(&mut self) {
        let _ = vm_exec(|env| -> Result<()> {
            self.popup.dismiss(env)?;
            Ok(())
        });
    }
}

impl AsMenuContainer for PopupMenu {
    fn as_menu_container(&self) -> BorrowedMenuContainer<'_> {
        // SAFETY: the menu is a valid `android.view.Menu`.
        unsafe { BorrowedMenuContainer::android(&self.menu) }
    }
}
