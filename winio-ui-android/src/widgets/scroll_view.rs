use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use jni::{
    objects::JObject,
    refs::{Global, LoaderContext, Reference},
};
use jni_min_helper::DynamicProxy;
use winio_callback::SyncCallback;
use winio_handle::{AsContainer, AsWidget, BorrowedWidget};
use winio_primitive::{Measurement, Point, Rect, Size, compute_scroll_to_rect};

use crate::{
    BaseWidget, Result, current_activity,
    java::android::{
        view::{ViewGroup as AViewGroup, ViewOnScrollChangeListener},
        widget::{
            FrameLayout, HorizontalScrollView as AHorizontalScrollView, ScrollView as AScrollView,
        },
    },
    platform::dpi::{logical_point, physical_point},
    runtime::AndroidRuntime,
    vm_exec,
};

#[derive(Debug)]
pub struct ScrollView {
    vertical: BaseWidget<AScrollView<'static>>,
    horizontal: BaseWidget<AHorizontalScrollView<'static>>,
    inner_view: BaseWidget<FrameLayout<'static>>,
    enable_vertical: bool,
    enable_horizontal: bool,
    on_scroll: Arc<SyncCallback>,
    programmatic: Arc<AtomicBool>,
    #[allow(dead_code)]
    scroll_proxy: DynamicProxy,
}

impl ScrollView {
    pub fn new(parent: impl AsContainer) -> Result<Self> {
        vm_exec(|env| {
            let context = current_activity(env)?;
            let vertical = AScrollView::new(env, &context)?;
            let horizontal = AHorizontalScrollView::new(env, &context)?;
            let inner_view = FrameLayout::new(env, &context)?;
            let on_scroll = Arc::new(SyncCallback::new());
            let programmatic = Arc::new(AtomicBool::new(false));
            let scroll_proxy = DynamicProxy::build(
                env,
                &LoaderContext::None,
                [ViewOnScrollChangeListener::class_name()],
                {
                    let on_scroll = on_scroll.clone();
                    let programmatic = programmatic.clone();
                    move |_env, _method, _args| {
                        if !programmatic.load(Ordering::Relaxed) {
                            on_scroll.signal::<AndroidRuntime>(());
                        }
                        Ok(JObject::null())
                    }
                },
            )?;
            vertical
                .as_view()
                .set_on_scroll_change_listener(env, &scroll_proxy)?;
            horizontal
                .as_view()
                .set_on_scroll_change_listener(env, &scroll_proxy)?;
            vertical.as_view_group().add_view(env, &horizontal)?;
            horizontal.as_view_group().add_view(env, &inner_view)?;
            let vertical = BaseWidget::new_with_env(env, parent.as_container(), vertical)?;
            let horizontal = env.new_global_ref(horizontal)?.into();
            let inner_view = env.new_global_ref(inner_view)?.into();
            Ok(Self {
                vertical,
                horizontal,
                inner_view,
                enable_vertical: true,
                enable_horizontal: true,
                on_scroll,
                programmatic,
                scroll_proxy,
            })
        })
    }

    pub fn is_visible(&self) -> Result<bool> {
        self.inner_view.is_visible()
    }

    pub fn set_visible(&mut self, v: bool) -> Result<()> {
        self.inner_view.set_visible(v)
    }

    pub fn is_enabled(&self) -> Result<bool> {
        self.inner_view.is_enabled()
    }

    pub fn set_enabled(&mut self, v: bool) -> Result<()> {
        self.inner_view.set_enabled(v)
    }

    pub fn loc(&self) -> Result<Point> {
        if self.enable_vertical {
            self.vertical.loc()
        } else if self.enable_horizontal {
            self.horizontal.loc()
        } else {
            self.inner_view.loc()
        }
    }

    pub fn set_loc(&mut self, p: Point) -> Result<()> {
        if self.enable_vertical {
            self.vertical.set_loc(p)?;
            self.horizontal.set_loc(Point::zero())?;
            self.inner_view.set_loc(Point::zero())?;
        } else if self.enable_horizontal {
            self.horizontal.set_loc(p)?;
            self.inner_view.set_loc(Point::zero())?;
        } else {
            self.inner_view.set_loc(p)?;
        }
        Ok(())
    }

    pub fn size(&self) -> Result<Size> {
        if self.enable_vertical {
            self.vertical.size()
        } else if self.enable_horizontal {
            self.horizontal.size()
        } else {
            self.inner_view.size()
        }
    }

    pub fn set_size(&mut self, v: Size) -> Result<()> {
        if self.enable_vertical {
            self.vertical.set_size(v)?;
            self.horizontal.set_wrap_content()?;
            self.inner_view.set_wrap_content()?;
        } else if self.enable_horizontal {
            self.horizontal.set_size(v)?;
            self.inner_view.set_wrap_content()?;
        } else {
            self.inner_view.set_size(v)?;
        }
        Ok(())
    }

    pub fn measure(&mut self) -> Result<Measurement> {
        Ok(Measurement::default())
    }

    fn detach(&mut self) -> Result<Option<Global<AViewGroup<'static>>>> {
        vm_exec(|env| {
            let root = if self.enable_vertical {
                self.vertical.as_view()
            } else if self.enable_horizontal {
                self.horizontal.as_view()
            } else {
                self.inner_view.as_view()
            };
            let parent = root.get_parent(env)?;
            if parent.is_null() {
                return Ok(None);
            }
            let parent = unsafe { AViewGroup::from_raw(env, parent.into_raw()) };
            let parent = env.new_global_ref(&parent)?;
            parent.remove_view(env, root)?;
            if self.enable_vertical {
                if self.enable_horizontal {
                    // V > H > I
                    self.vertical
                        .as_view_group()
                        .remove_view(env, self.horizontal.as_view())?;
                    self.horizontal
                        .as_view_group()
                        .remove_view(env, self.inner_view.as_view())?;
                } else {
                    // V > I
                    self.vertical
                        .as_view_group()
                        .remove_view(env, self.inner_view.as_view())?;
                }
            } else if self.enable_horizontal {
                // H > I
                self.horizontal
                    .as_view_group()
                    .remove_view(env, self.inner_view.as_view())?;
            }
            Ok(Some(parent))
        })
    }

    fn attach(&mut self, parent: &Global<AViewGroup<'static>>) -> Result<()> {
        vm_exec(|env| {
            if self.enable_vertical {
                parent.add_view(env, self.vertical.as_view())?;
                if self.enable_horizontal {
                    // V > H > I
                    self.vertical
                        .as_view_group()
                        .add_view(env, self.horizontal.as_view())?;
                    self.horizontal
                        .as_view_group()
                        .add_view(env, self.inner_view.as_view())?;
                } else {
                    // V > I
                    self.vertical
                        .as_view_group()
                        .add_view(env, self.inner_view.as_view())?;
                }
            } else if self.enable_horizontal {
                // H > I
                parent.add_view(env, self.horizontal.as_view())?;
                self.horizontal
                    .as_view_group()
                    .add_view(env, self.inner_view.as_view())?;
            } else {
                // I
                parent.add_view(env, self.inner_view.as_view())?;
            }
            Ok(())
        })
    }

    pub fn hscroll(&self) -> Result<bool> {
        Ok(self.enable_horizontal)
    }

    pub fn set_hscroll(&mut self, v: bool) -> Result<()> {
        if self.enable_horizontal != v {
            let parent = self.detach()?;
            self.enable_horizontal = v;
            if let Some(parent) = &parent {
                self.attach(parent)?;
            }
        }
        Ok(())
    }

    pub fn vscroll(&self) -> Result<bool> {
        Ok(self.enable_vertical)
    }

    pub fn set_vscroll(&mut self, v: bool) -> Result<()> {
        if self.enable_vertical != v {
            let parent = self.detach()?;
            self.enable_vertical = v;
            if let Some(parent) = &parent {
                self.attach(parent)?;
            }
        }
        Ok(())
    }

    pub fn scroll_pos(&self) -> Result<Point> {
        let (x, y) = vm_exec(|env| {
            let x = if self.enable_horizontal {
                self.horizontal.as_view().get_scroll_x(env)?
            } else {
                0
            };
            let y = if self.enable_vertical {
                self.vertical.as_view().get_scroll_y(env)?
            } else {
                0
            };
            Result::Ok((x as f32, y as f32))
        })?;
        logical_point(x, y)
    }

    pub fn set_scroll_pos(&mut self, pos: Point) -> Result<()> {
        let (x, y) = physical_point(Point::new(pos.x.max(0.0), pos.y.max(0.0)))?;
        self.programmatic.store(true, Ordering::Relaxed);
        let res = vm_exec(|env| {
            if self.enable_horizontal {
                self.horizontal.as_view().scroll_to(env, x as i32, 0)?;
            }
            if self.enable_vertical {
                self.vertical.as_view().scroll_to(env, 0, y as i32)?;
            }
            Ok(())
        });
        self.programmatic.store(false, Ordering::Relaxed);
        res
    }

    pub fn scroll_to_rect(&mut self, rect: Rect) -> Result<()> {
        let viewport = self.size()?;
        let next = compute_scroll_to_rect(self.scroll_pos()?, viewport, rect);
        self.set_scroll_pos(next)
    }

    pub async fn wait_scroll(&self) {
        self.on_scroll.wait().await;
    }

    pub async fn start(&self) -> ! {
        std::future::pending().await
    }
}

winio_handle::impl_as_container!(ScrollView, inner_view);

impl AsWidget for ScrollView {
    fn as_widget(&self) -> BorrowedWidget<'_> {
        if self.enable_vertical {
            self.vertical.as_widget()
        } else if self.enable_horizontal {
            self.horizontal.as_widget()
        } else {
            self.inner_view.as_widget()
        }
    }
}
