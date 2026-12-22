//! The macOS half of the window preview: a view of our own, holding a Metal layer, placed
//! below the webview in the editor's window. The window itself stays opaque; only the page is
//! see-through, and only over this view.
//!
//! Views belong to the main thread, and the presenter draws on the playback engine's. So the
//! view notes its size, and whether it can be seen, as they change, and the presenter only
//! reads those notes: it never asks AppKit, nor waits for the main thread.
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{define_class, msg_send, sel, DefinedClass, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSAutoresizingMaskOptions, NSView, NSWindowDidChangeOcclusionStateNotification,
    NSWindowOcclusionState, NSWindowOrderingMode,
};
use objc2_core_graphics::{kCGColorSpaceSRGB, CGColorSpace};
use objc2_foundation::{NSNotification, NSNotificationCenter, NSPoint, NSRect, NSSize};
use objc2_quartz_core::{kCAGravityTopLeft, CAMetalLayer, CATransaction};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;

/// The layer the preview is drawn into, and what its view last noted.
pub struct WindowLayer {
    layer: Retained<CAMetalLayer>,
    /// Width in pixels in the high half, height in the low half.
    pixels: AtomicU64,
    /// Some of the window can be seen. macOS hands out no drawables to one that is minimised
    /// or covered.
    shown: AtomicBool,
}

// SAFETY: a CAMetalLayer may be drawn into from any thread. The main thread alone changes the
// layer's geometry; the drawing thread only takes drawables from it and configures them.
unsafe impl Send for WindowLayer {}
unsafe impl Sync for WindowLayer {}

impl WindowLayer {
    /// The layer, for wgpu to make a surface on. It lives as long as this does.
    pub fn as_ptr(&self) -> *mut std::ffi::c_void {
        Retained::as_ptr(&self.layer) as *mut std::ffi::c_void
    }

    /// What there is to draw into, in pixels; nothing while the window cannot be seen.
    pub fn drawable_size(&self) -> (u32, u32) {
        if !self.shown.load(Ordering::Acquire) {
            return (0, 0);
        }
        let pixels = self.pixels.load(Ordering::Acquire);
        ((pixels >> 32) as u32, pixels as u32)
    }

    /// wgpu tells the layer to wait for a drawable for ever, which would stop the playback
    /// engine if the window were covered at that moment. With this it gives up after a second.
    pub fn let_drawables_time_out(&self) {
        self.layer.setAllowsNextDrawableTimeout(true);
    }
}

define_class!(
    // SAFETY: NSView may be subclassed, and this does not implement Drop.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "AeroEditsPreviewUnderlay"]
    #[ivars = Arc<WindowLayer>]
    struct UnderlayView;

    impl UnderlayView {
        #[unsafe(method(setFrameSize:))]
        fn set_frame_size(&self, size: NSSize) {
            let _: () = unsafe { msg_send![super(self), setFrameSize: size] };
            self.measure();
        }

        /// The window was resized.
        #[unsafe(method(resizeWithOldSuperviewSize:))]
        fn superview_resized(&self, _old: NSSize) {
            self.cover_page();
        }

        /// AppKit lays a view out again when its safe area changes (the title bar going away
        /// in full screen).
        #[unsafe(method(layout))]
        fn laid_out(&self) {
            let _: () = unsafe { msg_send![super(self), layout] };
            self.cover_page();
        }

        /// Moved to a display with another scale.
        #[unsafe(method(viewDidChangeBackingProperties))]
        fn backing_changed(&self) {
            let _: () = unsafe { msg_send![super(self), viewDidChangeBackingProperties] };
            self.measure();
        }

        #[unsafe(method(viewDidMoveToWindow))]
        fn moved_to_window(&self) {
            let _: () = unsafe { msg_send![super(self), viewDidMoveToWindow] };
            let center = NSNotificationCenter::defaultCenter();
            let observer: &AnyObject = self;
            // SAFETY: the selector is the method below, which takes the notification.
            unsafe {
                center.removeObserver(observer);
                if let Some(window) = self.window() {
                    center.addObserver_selector_name_object(
                        observer,
                        sel!(occlusionChanged:),
                        Some(NSWindowDidChangeOcclusionStateNotification),
                        Some(&window),
                    );
                }
            }
            self.measure();
        }

        #[unsafe(method(occlusionChanged:))]
        fn occlusion_changed(&self, _notification: &NSNotification) {
            self.measure();
        }
    }
);

impl UnderlayView {
    /// Covers the part of the window the page is in. The webview reaches up under the title bar,
    /// and WebKit starts the page below it; the page gives its boxes from there.
    fn cover_page(&self) {
        // SAFETY: read on the main thread, and kept alive while used.
        let Some(parent) = (unsafe { self.superview() }) else {
            return;
        };
        let bounds = parent.bounds();
        let title_bar = parent.safeAreaInsets().top.clamp(0.0, bounds.size.height);
        let y = if parent.isFlipped() { title_bar } else { 0.0 };
        let page = NSRect::new(
            NSPoint::new(0.0, y),
            NSSize::new(bounds.size.width, bounds.size.height - title_bar),
        );
        if self.frame() != page {
            self.setFrame(page);
        }
    }

    /// Notes the view's size in pixels and whether its window can be seen.
    fn measure(&self) {
        let noted = self.ivars();
        let window = self.window();
        let scale = window.as_ref().map_or(1.0, |w| w.backingScaleFactor());
        let size = self.bounds().size;
        let px = |points: f64| (points * scale).round().clamp(0.0, 16_384.0) as u64;
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        noted.layer.setContentsScale(scale);
        CATransaction::commit();
        noted
            .pixels
            .store((px(size.width) << 32) | px(size.height), Ordering::Release);
        let shown =
            window.is_some_and(|w| w.occlusionState().contains(NSWindowOcclusionState::Visible));
        noted.shown.store(shown, Ordering::Release);
    }
}

/// The layer under `webview` (a `WKWebView`, or any view in a window): the one put there
/// before, or a new one. Main thread only.
///
/// # Safety
/// `webview` must point to a live `NSView`.
pub unsafe fn layer_under(webview: *mut std::ffi::c_void) -> Result<Arc<WindowLayer>, String> {
    let main = MainThreadMarker::new().ok_or("The preview is attached on the main thread")?;
    // SAFETY: the caller's promise.
    let webview = unsafe { webview.cast::<NSView>().as_ref() }.ok_or("There is no webview")?;
    // SAFETY: read on the main thread, and kept alive while used.
    let parent = unsafe { webview.superview() }.ok_or("The webview is not in a window")?;
    for view in parent.subviews() {
        if let Ok(view) = view.downcast::<UnderlayView>() {
            return Ok(view.ivars().clone());
        }
    }
    let layer = CAMetalLayer::new();
    // The frames hold sRGB values, as the page's colours do. Without this a wide display would
    // show them stronger than the page's.
    // SAFETY: a constant of CoreGraphics.
    let srgb = CGColorSpace::with_name(Some(unsafe { kCGColorSpaceSRGB }));
    layer.setColorspace(srgb.as_deref());
    // While the window is resized the last frame stays where it was instead of stretching.
    // SAFETY: a constant of QuartzCore.
    layer.setContentsGravity(unsafe { kCAGravityTopLeft });
    let noted = Arc::new(WindowLayer {
        layer: layer.clone(),
        pixels: AtomicU64::new(0),
        shown: AtomicBool::new(false),
    });
    let view = UnderlayView::alloc(main).set_ivars(noted.clone());
    // SAFETY: NSView's own initialiser.
    let view: Retained<UnderlayView> = unsafe { msg_send![super(view), init] };
    // Set before `wantsLayer`, the layer is ours and AppKit draws nothing into it.
    view.setLayer(Some(&layer));
    view.setWantsLayer(true);
    view.setAutoresizingMask(
        NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewHeightSizable,
    );
    parent.addSubview_positioned_relativeTo(&view, NSWindowOrderingMode::Below, Some(webview));
    view.cover_page();
    Ok(noted)
}
