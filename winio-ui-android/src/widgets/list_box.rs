use std::sync::{Arc, Mutex};

use inherit_methods_macro::inherit_methods;
use jni::{
    Env,
    objects::JObject,
    refs::{Global, LoaderContext, Reference},
};
use jni_min_helper::{DynamicProxy, JBoolean, JInteger};
use winio_callback::SyncCallback;
use winio_handle::{AsContainer, impl_as_widget};
use winio_primitive::{Color, ListBoxItem, Measurement, Point, Size};

use crate::{
    BaseWidget, Error, Result, current_activity,
    java::{
        android::{
            database::DataSetObserver,
            graphics::{Typeface, typeface},
            text::TextUtilsTruncateAt,
            view::{View as AView, gravity},
            widget::{
                AdapterViewOnItemClickListener, FrameLayout, FrameLayoutLayoutParams, LinearLayout,
                LinearLayoutLayoutParams, ListAdapter, ListView as AListView,
                TextView as ATextView,
                abs_list_view::{CHOICE_MODE_MULTIPLE, CHOICE_MODE_SINGLE},
                linear_layout,
            },
        },
        lang::{JIntegerBox, JLongBox},
    },
    runtime::AndroidRuntime,
    vm_exec,
};

#[derive(Debug, Clone)]
enum RowEntry {
    Plain(String),
    Rich(ListBoxItem),
}

impl RowEntry {
    fn text(&self) -> &str {
        match self {
            Self::Plain(s) => s,
            Self::Rich(item) => &item.text,
        }
    }

    fn is_selectable(&self) -> bool {
        match self {
            Self::Plain(_) => true,
            Self::Rich(item) => item.is_selectable(),
        }
    }
}

#[derive(Debug, Default)]
struct ListBoxModel {
    items: Vec<RowEntry>,
    observers: Vec<Arc<Global<DataSetObserver<'static>>>>,
}

impl ListBoxModel {
    fn is_selectable(&self, idx: usize) -> bool {
        self.items.get(idx).is_some_and(RowEntry::is_selectable)
    }

    fn are_all_enabled(&self) -> bool {
        self.items.iter().all(RowEntry::is_selectable)
    }
}

#[inline]
fn color_to_argb(c: Color) -> i32 {
    (((c.a as u32) << 24) | ((c.r as u32) << 16) | ((c.g as u32) << 8) | (c.b as u32)) as i32
}

fn dp(density: f32, v: f64) -> i32 {
    (v as f32 * density).round() as i32
}

fn build_row_view<'local>(
    env: &mut Env<'local>,
    entry: &RowEntry,
    index: usize,
) -> jni::errors::Result<JObject<'local>> {
    let act = current_activity(env).map_err(|_| jni::errors::Error::NullPtr("no activity"))?;
    let density = act
        .as_context()
        .get_resources(env)?
        .get_display_metrics(env)?
        .density(env)?;

    let root = LinearLayout::new(env, &act)?;
    root.set_orientation(env, linear_layout::VERTICAL)?;
    root.set_gravity(env, gravity::CENTER_VERTICAL)?;

    let end_str = env.new_string("END")?;
    let trunc_end = TextUtilsTruncateAt::value_of(env, &end_str)?;

    match entry {
        RowEntry::Plain(text) => {
            let pad_x = dp(density, 12.0);
            let pad_y = dp(density, 8.0);
            root.as_view()
                .set_padding(env, pad_x, pad_y, pad_x, pad_y)?;
            root.as_view().set_minimum_height(env, dp(density, 40.0))?;
            let tv = ATextView::new(env, &act)?;
            let jtext = env.new_string(text)?;
            tv.set_text(env, jtext)?;
            tv.set_single_line(env, true)?;
            tv.set_max_lines(env, 1)?;
            tv.set_ellipsize(env, &trunc_end)?;
            tv.set_text_size(env, 15.0)?;
            root.as_view_group().add_view(env, tv.as_view())?;
        }
        RowEntry::Rich(item) if item.is_section_header => {
            let pad_x = dp(density, 10.0);
            let pad_top = dp(density, if index == 0 { 4.0 } else { 6.0 });
            let pad_bot = dp(density, 4.0);
            root.as_view()
                .set_padding(env, pad_x, pad_top, pad_x, pad_bot)?;
            root.as_view()
                .set_minimum_height(env, dp(density, item.default_row_height(index)))?;

            if index > 0 {
                let sep = AView::new(env, &act)?;
                sep.set_background_color(env, color_to_argb(Color::new(128, 128, 128, 48)))?;
                let sep_lp = LinearLayoutLayoutParams::new(env, -1, dp(density, 1.0).max(1))?;
                sep_lp
                    .as_margin()
                    .set_bottom_margin(env, dp(density, 4.0))?;
                sep.set_layout_params(env, sep_lp.as_base())?;
                root.as_view_group().add_view(env, &sep)?;
            }

            let tv = ATextView::new(env, &act)?;
            let upper = env.new_string(item.text.to_uppercase())?;
            tv.set_text(env, upper)?;
            tv.set_single_line(env, true)?;
            tv.set_max_lines(env, 1)?;
            tv.set_ellipsize(env, &trunc_end)?;
            tv.set_text_size(env, 11.5)?;
            tv.set_typeface_style(env, &Typeface::null(), typeface::BOLD)?;
            tv.as_view().set_alpha(env, 0.6)?;
            root.as_view_group().add_view(env, tv.as_view())?;
        }
        RowEntry::Rich(item) => {
            let pad_x = dp(density, 10.0);
            let pad_y = dp(density, 6.0);
            root.as_view()
                .set_padding(env, pad_x, pad_y, pad_x, pad_y)?;
            root.as_view()
                .set_minimum_height(env, dp(density, item.default_row_height(index)))?;

            let top = LinearLayout::new(env, &act)?;
            top.set_orientation(env, linear_layout::HORIZONTAL)?;
            top.set_gravity(env, gravity::CENTER_VERTICAL)?;

            if let Some(badge) = item.badge.as_deref().filter(|b| !b.is_empty()) {
                let btv = ATextView::new(env, &act)?;
                let jbadge = env.new_string(badge)?;
                btv.set_text(env, jbadge)?;
                btv.set_single_line(env, true)?;
                btv.set_gravity(env, gravity::CENTER_HORIZONTAL | gravity::CENTER_VERTICAL)?;
                btv.as_view().set_minimum_width(env, dp(density, 20.0))?;
                if let Some(c) = item.badge_color {
                    btv.set_text_color(env, color_to_argb(c))?;
                }
                let blp = LinearLayoutLayoutParams::new(env, -2, -2)?;
                blp.as_margin().set_right_margin(env, dp(density, 6.0))?;
                btv.as_view().set_layout_params(env, blp.as_base())?;
                top.as_view_group().add_view(env, btv.as_view())?;
            }

            let title_tv = ATextView::new(env, &act)?;
            let jtitle = env.new_string(&item.text)?;
            title_tv.set_text(env, jtitle)?;
            title_tv.set_single_line(env, true)?;
            title_tv.set_max_lines(env, 1)?;
            title_tv.set_ellipsize(env, &trunc_end)?;
            title_tv.set_text_size(env, 14.5)?;
            title_tv.set_typeface_style(env, &Typeface::null(), typeface::BOLD)?;
            if let Some(c) = item.text_color {
                title_tv.set_text_color(env, color_to_argb(c))?;
            }
            let tlp = LinearLayoutLayoutParams::with_weight(env, 0, -2, 1.0)?;
            title_tv.as_view().set_layout_params(env, tlp.as_base())?;
            top.as_view_group().add_view(env, title_tv.as_view())?;
            root.as_view_group().add_view(env, top.as_view())?;

            let subtitle = item.subtitle.as_deref().filter(|s| !s.is_empty());
            let meter = item.clamped_meter();
            if subtitle.is_some() || meter.is_some() {
                let bottom = LinearLayout::new(env, &act)?;
                bottom.set_orientation(env, linear_layout::HORIZONTAL)?;
                bottom.set_gravity(env, gravity::CENTER_VERTICAL)?;
                let blp = LinearLayoutLayoutParams::new(env, -1, -2)?;
                blp.as_margin().set_top_margin(env, dp(density, 4.0))?;
                bottom.as_view().set_layout_params(env, blp.as_base())?;

                if let Some((frac, mcolor)) = meter {
                    let bar_w = dp(density, 48.0).max(1);
                    let bar_h = dp(density, 4.0).max(2);
                    let track = FrameLayout::new(env, &act)?;
                    track
                        .as_view()
                        .set_background_color(env, color_to_argb(Color::new(128, 128, 128, 64)))?;
                    let tr_lp = LinearLayoutLayoutParams::new(env, bar_w, bar_h)?;
                    tr_lp.as_margin().set_right_margin(env, dp(density, 8.0))?;
                    track.as_view().set_layout_params(env, tr_lp.as_base())?;

                    let fw = if frac > 0.0 {
                        ((bar_w as f64 * frac).round() as i32)
                            .max(dp(density, 3.0))
                            .min(bar_w)
                    } else {
                        0
                    };
                    if fw > 0 {
                        let fill = AView::new(env, &act)?;
                        fill.set_background_color(env, color_to_argb(mcolor))?;
                        let flp = FrameLayoutLayoutParams::new(env, fw, bar_h)?;
                        fill.set_layout_params(env, flp.as_base())?;
                        track.as_view_group().add_view(env, &fill)?;
                    }
                    bottom.as_view_group().add_view(env, track.as_view())?;
                }

                if let Some(sub) = subtitle {
                    let stv = ATextView::new(env, &act)?;
                    let jsub = env.new_string(sub)?;
                    stv.set_text(env, jsub)?;
                    stv.set_single_line(env, true)?;
                    stv.set_max_lines(env, 1)?;
                    stv.set_ellipsize(env, &trunc_end)?;
                    stv.set_text_size(env, 12.0)?;
                    stv.as_view().set_alpha(env, 0.65)?;
                    let slp = LinearLayoutLayoutParams::with_weight(env, 0, -2, 1.0)?;
                    stv.as_view().set_layout_params(env, slp.as_base())?;
                    bottom.as_view_group().add_view(env, stv.as_view())?;
                }

                root.as_view_group().add_view(env, bottom.as_view())?;
            }
        }
    }

    Ok(root.into())
}

#[derive(Debug)]
pub struct ListBox {
    inner: BaseWidget<AListView<'static>>,
    model: Arc<Mutex<ListBoxModel>>,
    #[allow(dead_code)]
    adapter_proxy: DynamicProxy,
    on_select: Arc<SyncCallback>,
    #[allow(dead_code)]
    select_proxy: DynamicProxy,
}

#[inherit_methods(from = "self.inner")]
impl ListBox {
    pub fn new(parent: impl AsContainer) -> Result<Self> {
        vm_exec(|env| {
            let act = current_activity(env)?;
            let widget = AListView::new(env, &act)?;
            let model = Arc::new(Mutex::new(ListBoxModel::default()));
            let on_select = Arc::new(SyncCallback::new());

            let select_proxy = DynamicProxy::build(
                env,
                &LoaderContext::None,
                [AdapterViewOnItemClickListener::class_name()],
                {
                    let on_select = on_select.clone();
                    let model = model.clone();
                    move |env, _method, args| {
                        let pos_obj = args.get_element(env, 2)?;
                        let pos =
                            unsafe { JInteger::from_raw(env, pos_obj.into_raw()) }.value(env)?;
                        if pos >= 0 && model.lock().unwrap().is_selectable(pos as usize) {
                            on_select.signal::<AndroidRuntime>(());
                        }
                        Ok(JObject::null())
                    }
                },
            )?;
            widget.set_on_item_click_listener(env, &select_proxy)?;

            let adapter_proxy =
                DynamicProxy::build(env, &LoaderContext::None, [ListAdapter::class_name()], {
                    let model = model.clone();
                    move |env, method, args| {
                        let name = method.get_name(env)?.try_to_string(env)?;
                        match name.as_str() {
                            "getCount" => {
                                let len = model.lock().unwrap().items.len() as i32;
                                Ok(JIntegerBox::value_of(env, len)?.into())
                            }
                            "getItem" => {
                                let pos_obj = args.get_element(env, 0)?;
                                let pos = unsafe { JInteger::from_raw(env, pos_obj.into_raw()) }
                                    .value(env)?;
                                let text = usize::try_from(pos)
                                    .ok()
                                    .and_then(|idx| {
                                        model
                                            .lock()
                                            .unwrap()
                                            .items
                                            .get(idx)
                                            .map(|e| e.text().to_string())
                                    })
                                    .unwrap_or_default();
                                Ok(env.new_string(text)?.into())
                            }
                            "getItemId" => {
                                let pos_obj = args.get_element(env, 0)?;
                                let pos = unsafe { JInteger::from_raw(env, pos_obj.into_raw()) }
                                    .value(env)?;
                                Ok(JLongBox::value_of(env, i64::from(pos))?.into())
                            }
                            "hasStableIds" => Ok(JBoolean::new(env, false)?.into()),
                            "isEmpty" => {
                                let empty = model.lock().unwrap().items.is_empty();
                                Ok(JBoolean::new(env, empty)?.into())
                            }
                            "getItemViewType" => Ok(JIntegerBox::value_of(env, 0)?.into()),
                            "getViewTypeCount" => Ok(JIntegerBox::value_of(env, 1)?.into()),
                            "areAllItemsEnabled" => {
                                let all = model.lock().unwrap().are_all_enabled();
                                Ok(JBoolean::new(env, all)?.into())
                            }
                            "isEnabled" => {
                                let pos_obj = args.get_element(env, 0)?;
                                let pos = unsafe { JInteger::from_raw(env, pos_obj.into_raw()) }
                                    .value(env)?;
                                let enabled =
                                    pos >= 0 && model.lock().unwrap().is_selectable(pos as usize);
                                Ok(JBoolean::new(env, enabled)?.into())
                            }
                            "registerDataSetObserver" => {
                                let obs_obj = args.get_element(env, 0)?;
                                if !obs_obj.is_null() {
                                    let obs = unsafe {
                                        DataSetObserver::from_raw(env, obs_obj.into_raw())
                                    };
                                    let global = Arc::new(env.new_global_ref(obs)?);
                                    model.lock().unwrap().observers.push(global);
                                }
                                Ok(JObject::null())
                            }
                            "unregisterDataSetObserver" => {
                                let obs_obj = args.get_element(env, 0)?;
                                if !obs_obj.is_null() {
                                    let mut guard = model.lock().unwrap();
                                    let mut keep = Vec::with_capacity(guard.observers.len());
                                    for obs in guard.observers.drain(..) {
                                        if !env.is_same_object(&**obs, &obs_obj)? {
                                            keep.push(obs);
                                        }
                                    }
                                    guard.observers = keep;
                                }
                                Ok(JObject::null())
                            }
                            "getView" => {
                                let pos_obj = args.get_element(env, 0)?;
                                let pos = unsafe { JInteger::from_raw(env, pos_obj.into_raw()) }
                                    .value(env)?;
                                let idx = usize::try_from(pos).unwrap_or(0);
                                let entry = model
                                    .lock()
                                    .unwrap()
                                    .items
                                    .get(idx)
                                    .cloned()
                                    .unwrap_or_else(|| RowEntry::Plain(String::new()));
                                build_row_view(env, &entry, idx)
                            }
                            _ => Ok(JObject::null()),
                        }
                    }
                })?;

            let inner = BaseWidget::new_with_env(env, parent.as_container(), widget)?;
            inner.set_choice_mode(env, CHOICE_MODE_SINGLE)?;
            inner.set_adapter(env, &adapter_proxy)?;
            Ok(Self {
                inner,
                model,
                adapter_proxy,
                on_select,
                select_proxy,
            })
        })
    }

    pub fn is_visible(&self) -> Result<bool>;

    pub fn set_visible(&mut self, v: bool) -> Result<()>;

    pub fn is_enabled(&self) -> Result<bool>;

    pub fn set_enabled(&mut self, v: bool) -> Result<()>;

    pub fn measure(&self) -> Result<Measurement>;

    pub fn loc(&self) -> Result<Point>;

    pub fn set_loc(&mut self, p: Point) -> Result<()>;

    pub fn size(&self) -> Result<Size>;

    pub fn set_size(&mut self, v: Size) -> Result<()>;

    pub fn tooltip(&self) -> Result<String>;

    pub fn set_tooltip(&mut self, s: impl AsRef<str>) -> Result<()>;

    pub fn is_multiple(&self) -> Result<bool> {
        vm_exec(|env| {
            let mode = self.inner.get_choice_mode(env)?;
            Ok(mode == CHOICE_MODE_MULTIPLE)
        })
    }

    pub fn set_multiple(&mut self, v: bool) -> Result<()> {
        vm_exec(|env| {
            let mode = if v {
                CHOICE_MODE_MULTIPLE
            } else {
                CHOICE_MODE_SINGLE
            };
            self.inner.set_choice_mode(env, mode)?;
            Ok(())
        })
    }

    fn invalidate(&self, env: &mut Env) -> Result<()> {
        let observers = self.model.lock().unwrap().observers.clone();
        for obs in observers {
            obs.on_changed(env)?;
        }
        Ok(())
    }

    fn selection(&self, env: &mut Env) -> Result<Vec<usize>> {
        let sel = self.inner.get_checked_item_positions(env)?;
        let mut result = Vec::new();
        for i in 0..sel.size(env)? {
            if sel.value_at(env, i)? {
                result.push(sel.key_at(env, i)? as usize);
            }
        }
        Ok(result)
    }

    pub fn is_selected(&self, i: usize) -> Result<bool> {
        vm_exec(|env| {
            let sel = self.selection(env)?;
            Ok(sel.contains(&i))
        })
    }

    pub fn set_selected(&mut self, i: usize, v: bool) -> Result<()> {
        {
            let guard = self.model.lock().unwrap();
            if i >= guard.items.len() {
                return Err(Error::Io(std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    format!("index {i} out of bounds"),
                )));
            }
            if v && !guard.is_selectable(i) {
                return Ok(());
            }
        }
        vm_exec(|env| {
            self.inner.set_item_checked(env, i as _, v)?;
            Ok(())
        })
    }

    pub fn len(&self) -> Result<usize> {
        Ok(self.model.lock().unwrap().items.len())
    }

    pub fn is_empty(&self) -> Result<bool> {
        Ok(self.len()? == 0)
    }

    pub fn clear(&mut self) -> Result<()> {
        self.model.lock().unwrap().items.clear();
        vm_exec(|env| self.invalidate(env))
    }

    pub fn get(&self, i: usize) -> Result<String> {
        self.model
            .lock()
            .unwrap()
            .items
            .get(i)
            .map(|e| e.text().to_string())
            .ok_or_else(|| {
                Error::Io(std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    format!("index {i} out of bounds"),
                ))
            })
    }

    pub fn set(&mut self, i: usize, s: impl AsRef<str>) -> Result<()> {
        {
            let mut guard = self.model.lock().unwrap();
            let Some(slot) = guard.items.get_mut(i) else {
                return Err(Error::Io(std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    format!("index {i} out of bounds"),
                )));
            };
            *slot = RowEntry::Plain(s.as_ref().to_string());
        }
        vm_exec(|env| self.invalidate(env))
    }

    pub fn insert(&mut self, i: usize, s: impl AsRef<str>) -> Result<()> {
        {
            let mut guard = self.model.lock().unwrap();
            let idx = i.min(guard.items.len());
            guard
                .items
                .insert(idx, RowEntry::Plain(s.as_ref().to_string()));
        }
        vm_exec(|env| self.invalidate(env))
    }

    pub fn insert_rich(&mut self, i: usize, item: &ListBoxItem) -> Result<()> {
        {
            let mut guard = self.model.lock().unwrap();
            let idx = i.min(guard.items.len());
            guard.items.insert(idx, RowEntry::Rich(item.clone()));
        }
        vm_exec(|env| self.invalidate(env))
    }

    pub fn set_rich(&mut self, i: usize, item: &ListBoxItem) -> Result<()> {
        {
            let mut guard = self.model.lock().unwrap();
            let Some(slot) = guard.items.get_mut(i) else {
                return Err(Error::Io(std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    format!("index {i} out of bounds"),
                )));
            };
            *slot = RowEntry::Rich(item.clone());
        }
        vm_exec(|env| {
            if !item.is_selectable() {
                self.inner.set_item_checked(env, i as _, false)?;
            }
            self.invalidate(env)
        })
    }

    pub fn remove(&mut self, i: usize) -> Result<()> {
        {
            let mut guard = self.model.lock().unwrap();
            if i >= guard.items.len() {
                return Err(Error::Io(std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    format!("index {i} out of bounds"),
                )));
            }
            guard.items.remove(i);
        }
        vm_exec(|env| self.invalidate(env))
    }

    pub async fn wait_select(&self) {
        self.on_select.wait().await;
    }
}

impl_as_widget!(ListBox, inner);
