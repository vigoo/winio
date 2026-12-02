use std::{
    cell::{Cell, RefCell},
    mem::ManuallyDrop,
    ops::Deref,
    rc::Rc,
};

use inherit_methods_macro::inherit_methods;
use send_wrapper::SendWrapper;
use windows::Win32::{
    Foundation::{D2DERR_RECREATE_TARGET, E_POINTER},
    Graphics::{
        Direct2D::{
            Common::{D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT},
            D2D1_BITMAP_OPTIONS_CANNOT_DRAW, D2D1_BITMAP_OPTIONS_TARGET, D2D1_BITMAP_PROPERTIES1,
            D2D1_DEVICE_CONTEXT_OPTIONS_NONE, ID2D1Bitmap1, ID2D1Device, ID2D1DeviceContext,
            ID2D1RenderTarget,
        },
        Direct3D::{
            D3D_DRIVER_TYPE_HARDWARE, D3D_FEATURE_LEVEL_9_1, D3D_FEATURE_LEVEL_9_2,
            D3D_FEATURE_LEVEL_9_3, D3D_FEATURE_LEVEL_10_0, D3D_FEATURE_LEVEL_10_1,
            D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_11_1,
        },
        Direct3D11::{
            D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION, D3D11CreateDevice, ID3D11Device,
            ID3D11DeviceContext,
        },
        DirectWrite::IDWriteFactory,
        Dxgi::{
            Common::{DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC},
            DXGI_ERROR_DEVICE_REMOVED, DXGI_ERROR_DEVICE_RESET, DXGI_MATRIX_3X2_F,
            DXGI_SCALING_STRETCH, DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
            DXGI_USAGE_RENDER_TARGET_OUTPUT, IDXGIDevice1, IDXGIFactory2, IDXGISurface,
            IDXGISwapChain1, IDXGISwapChain2,
        },
    },
};
use windows_core::{BOOL, Interface};
use windows_sys::Win32::UI::{
    Input::KeyboardAndMouse::GetDoubleClickTime,
    WindowsAndMessaging::{
        GetMessageTime, GetSystemMetrics, SM_CXDOUBLECLK, SM_CYDOUBLECLK, SPI_GETWHEELSCROLLLINES,
        SystemParametersInfoW, WHEEL_DELTA,
    },
};
use winio_callback::Callback;
use winio_handle::AsContainer;
use winio_primitive::{
    ColorTheme, CursorShape, KeyEvent, MouseButton, MouseEvent, MouseMoveEvent, MouseWheelEvent,
    Point, Size, Vector, WheelDeltaMode,
};
pub use winio_ui_windows_common::{
    Brush, DrawingContext, DrawingImage, DrawingPath, DrawingPathBuilder, Pen,
};
use winio_ui_windows_common::{ContextOwner, d2d1_factory, dwrite_factory};
use winui3::Microsoft::UI::{
    Input::{
        InputCursor, InputSystemCursor, InputSystemCursorShape, PointerDeviceType,
        PointerPointProperties, PointerUpdateKind,
    },
    Xaml::{Controls as MUXC, FocusState, Input as MUXI, Media::DxInterop::ISwapChainPanelNative},
};

use crate::{
    Error, GlobalRuntime, Result, Widget, color_theme, get_root_window,
    platform::keyboard::{Keyboard, modifiers_from_winrt},
    widgets::Convertible,
};

type CompositionScale = SendWrapper<Rc<Cell<(f32, f32)>>>;

fn wheel_scroll_lines() -> f64 {
    let mut lines: u32 = 3;
    unsafe {
        SystemParametersInfoW(
            SPI_GETWHEELSCROLLLINES,
            0,
            std::ptr::addr_of_mut!(lines).cast(),
            0,
        );
    }
    if lines == u32::MAX { 3.0 } else { lines as f64 }
}

#[derive(Debug, Default)]
struct ClickTracker {
    last_time: Cell<u32>,
    last_button: Cell<Option<MouseButton>>,
    last_pos: Cell<(f64, f64)>,
    count: Cell<u8>,
}

impl ClickTracker {
    fn next(&self, button: MouseButton, pos: Point) -> u8 {
        let now = unsafe { GetMessageTime() as u32 };
        let dbl_time = unsafe { GetDoubleClickTime() };
        let max_dx = unsafe { (GetSystemMetrics(SM_CXDOUBLECLK) / 2).max(2) as f64 };
        let max_dy = unsafe { (GetSystemMetrics(SM_CYDOUBLECLK) / 2).max(2) as f64 };
        let elapsed = now.wrapping_sub(self.last_time.get());
        let (lx, ly) = self.last_pos.get();
        let same_spot = self.last_button.get() == Some(button)
            && elapsed <= dbl_time
            && (pos.x - lx).abs() <= max_dx
            && (pos.y - ly).abs() <= max_dy;
        let count = if same_spot {
            self.count.get().saturating_add(1)
        } else {
            1
        };
        self.last_time.set(now);
        self.last_button.set(Some(button));
        self.last_pos.set((pos.x, pos.y));
        self.count.set(count);
        count
    }

    fn current(&self) -> u8 {
        self.count.get().max(1)
    }
}

#[derive(Debug)]
pub(crate) struct CanvasImpl {
    on_press: SendWrapper<Rc<Callback<MouseEvent>>>,
    on_release: SendWrapper<Rc<Callback<MouseEvent>>>,
    on_move: SendWrapper<Rc<Callback<MouseMoveEvent>>>,
    on_enter: SendWrapper<Rc<Callback<()>>>,
    on_leave: SendWrapper<Rc<Callback<()>>>,
    on_wheel: SendWrapper<Rc<Callback<MouseWheelEvent>>>,
    on_focus_in: SendWrapper<Rc<Callback<()>>>,
    on_focus_out: SendWrapper<Rc<Callback<()>>>,
    on_context_menu: SendWrapper<Rc<Callback<Point>>>,
    active_pointer: SendWrapper<Rc<RefCell<Option<MUXI::Pointer>>>>,
    keyboard: Keyboard,
    composition_scale: CompositionScale,
    handle: Widget,
    control: MUXC::UserControl,
    panel: MUXC::SwapChainPanel,
}

#[inherit_methods(from = "self.handle")]
impl CanvasImpl {
    pub fn new(parent: impl AsContainer) -> Result<Self> {
        let panel = MUXC::SwapChainPanel::new()?;
        let control = MUXC::UserControl::new()?;
        control.SetContent(&panel)?;
        let keyboard = Keyboard::new(&control.cast()?)?;

        let composition_scale = SendWrapper::new(Rc::new(Cell::new((
            panel.CompositionScaleX()?,
            panel.CompositionScaleY()?,
        ))));
        {
            let composition_scale = composition_scale.clone();
            panel
                .CompositionScaleChanged(move |sender, _| {
                    let panel = sender.ok()?;
                    let scale = (panel.CompositionScaleX()?, panel.CompositionScaleY()?);
                    if scale.0 > 0.0 && scale.1 > 0.0 {
                        composition_scale.set(scale);
                    }
                    Ok(())
                })?
                .forget();
        }

        let click_tracker = SendWrapper::new(Rc::new(ClickTracker::default()));
        let active_pointer: SendWrapper<Rc<RefCell<Option<MUXI::Pointer>>>> =
            SendWrapper::new(Rc::new(RefCell::new(None)));

        let on_press = SendWrapper::new(Rc::new(Callback::new()));
        {
            let on_press = on_press.clone();
            let click_tracker = click_tracker.clone();
            let active_pointer = active_pointer.clone();
            panel
                .PointerPressed(move |sender, args| {
                    let panel = sender.ok()?.cast::<MUXC::SwapChainPanel>()?;
                    let args = args.ok()?;
                    let pt = args.GetCurrentPoint(&panel)?;
                    let mouse = mouse_button(&panel, args, &pt.Properties()?)?;
                    let pos = Point::from_native(pt.Position()?);
                    let mods = modifiers_from_winrt(args.KeyModifiers()?);
                    let click_count = click_tracker.next(mouse, pos);
                    *active_pointer.borrow_mut() = args.Pointer().ok();
                    on_press.signal::<GlobalRuntime>(MouseEvent::new(
                        pos,
                        mouse,
                        mods,
                        click_count,
                    ));
                    Ok(())
                })?
                .forget();
        }
        let on_release = SendWrapper::new(Rc::new(Callback::new()));
        {
            let on_release = on_release.clone();
            let click_tracker = click_tracker.clone();
            let active_pointer = active_pointer.clone();
            panel
                .PointerReleased(move |sender, args| {
                    let panel = sender.ok()?.cast::<MUXC::SwapChainPanel>()?;
                    let args = args.ok()?;
                    let pt = args.GetCurrentPoint(&panel)?;
                    let mouse = mouse_button(&panel, args, &pt.Properties()?)?;
                    let pos = Point::from_native(pt.Position()?);
                    let mods = modifiers_from_winrt(args.KeyModifiers()?);
                    on_release.signal::<GlobalRuntime>(MouseEvent::new(
                        pos,
                        mouse,
                        mods,
                        click_tracker.current(),
                    ));
                    *active_pointer.borrow_mut() = None;
                    Ok(())
                })?
                .forget();
        }
        {
            let active_pointer = active_pointer.clone();
            panel
                .PointerCanceled(move |_, _| {
                    *active_pointer.borrow_mut() = None;
                    Ok(())
                })?
                .forget();
        }
        {
            let active_pointer = active_pointer.clone();
            panel
                .PointerCaptureLost(move |_, _| {
                    *active_pointer.borrow_mut() = None;
                    Ok(())
                })?
                .forget();
        }
        let on_move = SendWrapper::new(Rc::new(Callback::new()));
        {
            let on_move = on_move.clone();
            panel
                .PointerMoved(move |sender, args| {
                    let panel = sender.ok()?.cast::<MUXC::SwapChainPanel>()?;
                    let args = args.ok()?;
                    let point = args.GetCurrentPoint(&panel)?;
                    let pos = Point::from_native(point.Position()?);
                    let mods = modifiers_from_winrt(args.KeyModifiers()?);
                    on_move.signal::<GlobalRuntime>(MouseMoveEvent::new(pos, mods));
                    Ok(())
                })?
                .forget();
        }
        let on_enter = SendWrapper::new(Rc::new(Callback::new()));
        {
            let on_enter = on_enter.clone();
            panel
                .PointerEntered(move |_, _| {
                    on_enter.signal::<GlobalRuntime>(());
                    Ok(())
                })?
                .forget();
        }
        let on_leave = SendWrapper::new(Rc::new(Callback::new()));
        {
            let on_leave = on_leave.clone();
            panel
                .PointerExited(move |_, _| {
                    on_leave.signal::<GlobalRuntime>(());
                    Ok(())
                })?
                .forget();
        }
        let on_wheel = SendWrapper::new(Rc::new(Callback::new()));
        {
            let on_wheel = on_wheel.clone();
            panel
                .PointerWheelChanged(move |sender, args| {
                    let panel = sender.ok()?.cast::<MUXC::SwapChainPanel>()?;
                    let args = args.ok()?;
                    let point = args.GetCurrentPoint(&panel)?;
                    let pos = Point::from_native(point.Position()?);
                    let mods = modifiers_from_winrt(args.KeyModifiers()?);
                    let props = point.Properties()?;
                    let delta =
                        props.MouseWheelDelta()? as f64 / WHEEL_DELTA as f64 * wheel_scroll_lines();
                    let vec = if props.IsHorizontalMouseWheel()? {
                        Vector::new(delta, 0.0)
                    } else {
                        Vector::new(0.0, delta)
                    };
                    on_wheel.signal::<GlobalRuntime>(MouseWheelEvent::new(
                        vec,
                        WheelDeltaMode::Lines,
                        pos,
                        mods,
                    ));
                    Ok(())
                })?
                .forget();
        }
        let on_focus_in = SendWrapper::new(Rc::new(Callback::new()));
        {
            let on_focus_in = on_focus_in.clone();
            control
                .GotFocus(move |_, _| {
                    on_focus_in.signal::<GlobalRuntime>(());
                    Ok(())
                })?
                .forget();
        }
        let on_focus_out = SendWrapper::new(Rc::new(Callback::new()));
        {
            let on_focus_out = on_focus_out.clone();
            control
                .LostFocus(move |_, _| {
                    on_focus_out.signal::<GlobalRuntime>(());
                    Ok(())
                })?
                .forget();
        }
        let on_context_menu = SendWrapper::new(Rc::new(Callback::new()));
        {
            let on_context_menu = on_context_menu.clone();
            panel
                .ContextRequested(move |sender, args| {
                    let panel = sender.ok()?.cast::<MUXC::SwapChainPanel>()?;
                    let args = args.ok()?;
                    let mut pt = windows::Foundation::Point { X: 0.0, Y: 0.0 };
                    let pos = if args.TryGetPosition(&panel, &mut pt)? {
                        Point::from_native(pt)
                    } else {
                        Point::new(
                            panel.ActualWidth().unwrap_or(0.0) / 2.0,
                            panel.ActualHeight().unwrap_or(0.0) / 2.0,
                        )
                    };
                    args.SetHandled(true)?;
                    on_context_menu.signal::<GlobalRuntime>(pos);
                    Ok(())
                })?
                .forget();
        }

        let handle = Widget::new(parent, control.cast()?)?;

        Ok(Self {
            on_press,
            on_release,
            on_move,
            on_enter,
            on_leave,
            on_wheel,
            on_focus_in,
            on_focus_out,
            on_context_menu,
            active_pointer,
            keyboard,
            composition_scale,
            handle,
            control,
            panel,
        })
    }

    pub fn is_visible(&self) -> Result<bool>;

    pub fn set_visible(&mut self, v: bool) -> Result<()>;

    pub fn is_enabled(&self) -> Result<bool>;

    pub fn set_enabled(&mut self, v: bool) -> Result<()>;

    pub fn loc(&self) -> Result<Point>;

    pub fn set_loc(&mut self, p: Point) -> Result<()>;

    pub fn size(&self) -> Result<Size>;

    pub fn set_size(&mut self, v: Size) -> Result<()>;

    pub fn tooltip(&self) -> Result<String>;

    pub fn set_tooltip(&mut self, s: impl AsRef<str>) -> Result<()>;

    pub fn set_cursor(&mut self, cursor: CursorShape) -> Result<()> {
        let shape = match cursor {
            CursorShape::Default => InputSystemCursorShape::Arrow,
            CursorShape::Pointer | CursorShape::OpenHand => InputSystemCursorShape::Hand,
            CursorShape::ClosedHand | CursorShape::Move => InputSystemCursorShape::SizeAll,
            CursorShape::Crosshair => InputSystemCursorShape::Cross,
            CursorShape::Text => InputSystemCursorShape::IBeam,
            CursorShape::ResizeWE => InputSystemCursorShape::SizeWestEast,
            CursorShape::ResizeNS => InputSystemCursorShape::SizeNorthSouth,
            CursorShape::ResizeNWSE => InputSystemCursorShape::SizeNorthwestSoutheast,
            CursorShape::ResizeNESW => InputSystemCursorShape::SizeNortheastSouthwest,
            CursorShape::NotAllowed => InputSystemCursorShape::UniversalNo,
            _ => InputSystemCursorShape::Arrow,
        };
        let input_cursor: InputCursor = InputSystemCursor::Create(shape)?.cast()?;
        self.panel.SetProtectedCursor(&input_cursor)?;
        Ok(())
    }

    pub fn set_mouse_capture(&mut self, capture: bool) -> Result<()> {
        if capture {
            let ptr = self.active_pointer.borrow().clone();
            if let Some(ptr) = ptr.as_ref() {
                let _ = self.panel.CapturePointer(ptr)?;
            }
        } else {
            self.panel.ReleasePointerCaptures()?;
        }
        Ok(())
    }

    pub fn focus(&mut self) -> Result<()> {
        self.control.Focus(FocusState::Programmatic)?;
        Ok(())
    }

    pub fn is_focused(&self) -> Result<bool> {
        Ok(self.control.FocusState()? != FocusState::Unfocused)
    }

    pub async fn wait_mouse_down(&self) -> MouseEvent {
        self.on_press.wait().await
    }

    pub async fn wait_mouse_up(&self) -> MouseEvent {
        self.on_release.wait().await
    }

    pub async fn wait_mouse_move(&self) -> MouseMoveEvent {
        self.on_move.wait().await
    }

    pub async fn wait_mouse_enter(&self) {
        self.on_enter.wait().await
    }

    pub async fn wait_mouse_leave(&self) {
        self.on_leave.wait().await
    }

    pub async fn wait_mouse_wheel(&self) -> MouseWheelEvent {
        self.on_wheel.wait().await
    }

    pub async fn wait_key_down(&self) -> KeyEvent {
        self.keyboard.wait_key_down().await
    }

    pub async fn wait_key_up(&self) -> KeyEvent {
        self.keyboard.wait_key_up().await
    }

    pub async fn wait_key_char(&self) -> char {
        self.keyboard.wait_key_char().await
    }

    pub async fn wait_focus_in(&self) {
        self.on_focus_in.wait().await
    }

    pub async fn wait_focus_out(&self) {
        self.on_focus_out.wait().await
    }

    pub async fn wait_context_menu(&self) -> Point {
        self.on_context_menu.wait().await
    }

    pub fn composition_scale(&self) -> (f32, f32) {
        self.composition_scale.get()
    }

    pub fn scale_factor(&self) -> Result<f64> {
        if let Ok(root) = self.panel.XamlRoot()
            && let Ok(scale) = root.RasterizationScale()
            && scale.is_finite()
            && scale > 0.0
        {
            return Ok(scale);
        }
        if let Ok(sx) = self.panel.CompositionScaleX()
            && sx.is_finite()
            && sx > 0.0
        {
            return Ok(sx as f64);
        }
        let (sx, _) = self.composition_scale();
        Ok(if sx.is_finite() && sx > 0.0 {
            sx as f64
        } else {
            1.0
        })
    }
}

impl Deref for CanvasImpl {
    type Target = MUXC::SwapChainPanel;

    fn deref(&self) -> &Self::Target {
        &self.panel
    }
}

winio_handle::impl_as_widget!(CanvasImpl, handle);

fn mouse_button(
    _panel: &MUXC::SwapChainPanel,
    args: &MUXI::PointerRoutedEventArgs,
    props: &PointerPointProperties,
) -> Result<MouseButton> {
    let pointer = args.Pointer()?;
    if pointer.PointerDeviceType() == Ok(PointerDeviceType::Mouse) {
        mouse_button_from_point(props)
    } else {
        Ok(MouseButton::Other)
    }
}

fn mouse_button_from_point(props: &PointerPointProperties) -> Result<MouseButton> {
    let res = match props.PointerUpdateKind()? {
        PointerUpdateKind::LeftButtonPressed | PointerUpdateKind::LeftButtonReleased => {
            MouseButton::Left
        }
        PointerUpdateKind::RightButtonPressed | PointerUpdateKind::RightButtonReleased => {
            MouseButton::Right
        }
        PointerUpdateKind::MiddleButtonPressed | PointerUpdateKind::MiddleButtonReleased => {
            MouseButton::Middle
        }
        _ if props.IsLeftButtonPressed()? => MouseButton::Left,
        _ if props.IsRightButtonPressed()? => MouseButton::Right,
        _ if props.IsMiddleButtonPressed()? => MouseButton::Middle,
        _ => MouseButton::Other,
    };
    Ok(res)
}

#[inline]
fn is_lost(e: &Error) -> bool {
    matches!(
        e.code(),
        D2DERR_RECREATE_TARGET | DXGI_ERROR_DEVICE_REMOVED | DXGI_ERROR_DEVICE_RESET
    )
}

#[derive(Debug)]
#[allow(dead_code)]
struct SwapChain {
    d3d11_device: ID3D11Device,
    d3d11_context: ID3D11DeviceContext,
    d2d1_device: ID2D1Device,
    d2d1_context: ID2D1DeviceContext,
    bitmap: Option<ID2D1Bitmap1>,
    swap_chain: IDXGISwapChain1,
}

impl SwapChain {
    pub fn new() -> Result<Self> {
        unsafe {
            let mut device = None;
            let mut context = None;
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                None,
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                Some(&[
                    D3D_FEATURE_LEVEL_11_1,
                    D3D_FEATURE_LEVEL_11_0,
                    D3D_FEATURE_LEVEL_10_1,
                    D3D_FEATURE_LEVEL_10_0,
                    D3D_FEATURE_LEVEL_9_3,
                    D3D_FEATURE_LEVEL_9_2,
                    D3D_FEATURE_LEVEL_9_1,
                ]),
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )?;
            let d3d11_device = device.ok_or(Error::from_hresult(E_POINTER))?;
            let dxdi_device = d3d11_device.cast::<IDXGIDevice1>()?;
            let d3d11_context = context.ok_or(Error::from_hresult(E_POINTER))?;
            let d2d1_device: ID2D1Device = d2d1_factory()?.CreateDevice(&dxdi_device)?.into();
            let d2d1_context = d2d1_device.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            let desc = DXGI_SWAP_CHAIN_DESC1 {
                Width: 100,
                Height: 100,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                Stereo: BOOL(0),
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 2,
                Scaling: DXGI_SCALING_STRETCH,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
                Flags: 0,
            };
            let adapter = dxdi_device.GetAdapter()?;
            let factory = adapter.GetParent::<IDXGIFactory2>()?;
            let swap_chain = factory.CreateSwapChainForComposition(&dxdi_device, &desc, None)?;
            dxdi_device.SetMaximumFrameLatency(1)?;
            Ok(Self {
                d3d11_device,
                d3d11_context,
                d2d1_device,
                d2d1_context,
                bitmap: None,
                swap_chain,
            })
        }
    }

    pub fn set_to_panel(&self, panel: &MUXC::SwapChainPanel) -> Result<()> {
        let native = panel.cast::<ISwapChainPanelNative>()?;
        unsafe {
            native.SetSwapChain(&self.swap_chain)?;
        }
        Ok(())
    }

    pub fn begin_draw(
        &mut self,
        panel: &MUXC::SwapChainPanel,
        size: Size,
        scalex: f32,
        scaley: f32,
    ) -> Result<()> {
        const DPI: f32 = 96.0;

        let context = &self.d2d1_context;
        unsafe {
            context.SetTarget(None);
            self.bitmap = None;
            self.d3d11_context.OMSetRenderTargets(None, None);
            self.d3d11_context.Flush();
            self.swap_chain.ResizeBuffers(
                2,
                (size.width as f32 * scalex).max(1.0) as _,
                (size.height as f32 * scaley).max(1.0) as _,
                DXGI_FORMAT_B8G8R8A8_UNORM,
                0,
            )?;
            let matrix = DXGI_MATRIX_3X2_F {
                _11: 1.0 / scalex,
                _22: 1.0 / scaley,
                ..Default::default()
            };
            self.swap_chain
                .cast::<IDXGISwapChain2>()?
                .SetMatrixTransform(&matrix)?;
            let buffer: IDXGISurface = self.swap_chain.GetBuffer(0)?;
            let props = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: DPI * scalex,
                dpiY: DPI * scaley,
                bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
                colorContext: ManuallyDrop::new(None),
            };
            let bitmap = context.CreateBitmapFromDxgiSurface(&buffer, Some(&props))?;
            context.SetTarget(&bitmap);
            context.SetDpi(DPI * scalex, DPI * scaley);
            self.bitmap = Some(bitmap);
            let has_backdrop = get_root_window(&panel.cast()?)
                .map(|w| w.SystemBackdrop().is_ok())
                .unwrap_or_default();
            let clear_color = if has_backdrop {
                None
            } else if matches!(color_theme()?, ColorTheme::Dark) {
                Some(D2D1_COLOR_F {
                    r: 0.0,
                    g: 0.0,
                    b: 0.0,
                    a: 1.0,
                })
            } else {
                Some(D2D1_COLOR_F {
                    r: 1.0,
                    g: 1.0,
                    b: 1.0,
                    a: 1.0,
                })
            };
            context.BeginDraw();
            context.Clear(clear_color.as_ref().map(|c| c as *const _));
        }
        Ok(())
    }

    pub fn end_draw(&mut self) -> Result<()> {
        unsafe {
            self.d2d1_context.EndDraw(None, None).ok()?;
            self.swap_chain.Present(1, 0).ok()?;
        }
        Ok(())
    }
}

#[derive(Debug)]
pub struct Canvas {
    handle: CanvasImpl,
    dwrite: IDWriteFactory,
    swap_chain: SwapChain,
}

#[inherit_methods(from = "self.handle")]
impl Canvas {
    pub fn new(parent: impl AsContainer) -> Result<Self> {
        let handle = CanvasImpl::new(parent)?;
        let dwrite = dwrite_factory()?.clone();
        let swap_chain = SwapChain::new()?;
        swap_chain.set_to_panel(&handle)?;

        Ok(Self {
            handle,
            dwrite,
            swap_chain,
        })
    }

    pub fn is_visible(&self) -> Result<bool>;

    pub fn set_visible(&mut self, v: bool) -> Result<()>;

    pub fn is_enabled(&self) -> Result<bool>;

    pub fn set_enabled(&mut self, v: bool) -> Result<()>;

    pub fn loc(&self) -> Result<Point>;

    pub fn set_loc(&mut self, p: Point) -> Result<()>;

    pub fn size(&self) -> Result<Size>;

    pub fn set_size(&mut self, v: Size) -> Result<()>;

    pub fn tooltip(&self) -> Result<String>;

    pub fn set_tooltip(&mut self, s: impl AsRef<str>) -> Result<()>;

    pub fn scale_factor(&self) -> Result<f64>;

    pub fn set_cursor(&mut self, cursor: CursorShape) -> Result<()>;

    pub fn set_mouse_capture(&mut self, capture: bool) -> Result<()>;

    pub fn focus(&mut self) -> Result<()>;

    pub fn is_focused(&self) -> Result<bool>;

    pub fn context(&mut self) -> Result<DrawingContext<'_>> {
        let size = self.size()?;
        let (scalex, scaley) = self.handle.composition_scale();
        for attempt in 0..2 {
            match self
                .swap_chain
                .begin_draw(&self.handle, size, scalex, scaley)
            {
                Ok(()) => break,
                Err(e) if attempt == 0 && is_lost(&e) => self.handle_lost()?,
                Err(e) => return Err(e),
            }
        }
        Ok(DrawingContext::new(
            d2d1_factory()?.clone().into(),
            self.dwrite.clone(),
            self.swap_chain.d2d1_context.clone().into(),
            Some(self),
        ))
    }

    fn handle_lost(&mut self) -> Result<()> {
        self.swap_chain = SwapChain::new()?;
        self.swap_chain.set_to_panel(&self.handle)?;
        Ok(())
    }

    pub async fn wait_mouse_down(&self) -> MouseEvent {
        self.handle.wait_mouse_down().await
    }

    pub async fn wait_mouse_up(&self) -> MouseEvent {
        self.handle.wait_mouse_up().await
    }

    pub async fn wait_mouse_move(&self) -> MouseMoveEvent {
        self.handle.wait_mouse_move().await
    }

    pub async fn wait_mouse_enter(&self) {
        self.handle.wait_mouse_enter().await
    }

    pub async fn wait_mouse_leave(&self) {
        self.handle.wait_mouse_leave().await
    }

    pub async fn wait_mouse_wheel(&self) -> MouseWheelEvent {
        self.handle.wait_mouse_wheel().await
    }

    pub async fn wait_key_down(&self) -> KeyEvent {
        self.handle.wait_key_down().await
    }

    pub async fn wait_key_up(&self) -> KeyEvent {
        self.handle.wait_key_up().await
    }

    pub async fn wait_key_char(&self) -> char {
        self.handle.wait_key_char().await
    }

    pub async fn wait_focus_in(&self) {
        self.handle.wait_focus_in().await
    }

    pub async fn wait_focus_out(&self) {
        self.handle.wait_focus_out().await
    }

    pub async fn wait_context_menu(&self) -> Point {
        self.handle.wait_context_menu().await
    }

    #[cfg(feature = "accessibility")]
    pub fn enable_accessibility(&mut self, _initial_tree: accesskit::TreeUpdate) -> Result<()> {
        Ok(())
    }

    #[cfg(feature = "accessibility")]
    pub fn update_accessibility(&mut self, _update: accesskit::TreeUpdate) -> Result<()> {
        Ok(())
    }

    #[cfg(feature = "accessibility")]
    pub async fn wait_accessibility_action(&self) -> accesskit::ActionRequest {
        std::future::pending().await
    }
}

winio_handle::impl_as_widget!(Canvas, handle);

impl ContextOwner for Canvas {
    fn end_draw(&mut self, _target: &ID2D1RenderTarget) -> Result<()> {
        match self.swap_chain.end_draw() {
            Ok(()) => Ok(()),
            Err(e) if is_lost(&e) => self.handle_lost(),
            Err(e) => Err(e),
        }
    }
}
