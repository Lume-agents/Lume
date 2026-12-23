#[cfg(target_os = "linux")]
mod linux {
    mod carry;

    use std::{
        cell::{Cell, RefCell},
        collections::HashMap,
        ffi::CString,
        rc::Rc,
        sync::{Mutex, OnceLock},
        time::{Duration, Instant},
    };

    use gtk::{
        gdk::prelude::MonitorExt,
        glib::translate::ToGlibPtr,
        glib::ObjectExt,
        prelude::{GtkWindowExt, WidgetExt},
    };
    use libloading::Library;
    use tauri::{Emitter, WebviewWindow};
    use x11_dl::xlib;

    type GtkWindow = *mut gtk::ffi::GtkWindow;

    #[derive(Default)]
    struct LayerDragHost {
        hooks_installed: bool,
        button1_down: bool,
        last_press: Option<(f64, f64)>,
        latest_motion: Option<(f64, f64)>,
        active: Option<ActiveLayerDrag>,
        next_drag_id: u64,
    }

    struct ActiveLayerDrag {
        id: u64,
        window: WebviewWindow,
        controller: super::LayerDragController,
        monitor_id: Option<String>,
        commit_gen: u64,
        frame_handler: Option<(gtk::gdk::FrameClock, gtk::glib::SignalHandlerId)>,
    }

    impl ActiveLayerDrag {
        fn disconnect_frame_handler(&mut self) {
            if let Some((clock, handler_id)) = self.frame_handler.take() {
                clock.disconnect(handler_id);
            }
        }
    }

    thread_local! {
        static WORKFLOW_CONNECTORS: RefCell<HashMap<String, Vec<gtk::Window>>> = RefCell::new(HashMap::new());
        static LAYER_DRAG_HOSTS: RefCell<HashMap<String, LayerDragHost>> = RefCell::new(HashMap::new());
    }

    struct LayerApi {
        _library: Library,
        is_supported: unsafe extern "C" fn() -> i32,
        is_layer_window: unsafe extern "C" fn(GtkWindow) -> i32,
        init: unsafe extern "C" fn(GtkWindow),
        set_layer: unsafe extern "C" fn(GtkWindow, i32),
        set_anchor: unsafe extern "C" fn(GtkWindow, i32, i32),
        set_margin: unsafe extern "C" fn(GtkWindow, i32, i32),
        set_exclusive_zone: unsafe extern "C" fn(GtkWindow, i32),
        set_keyboard_mode: unsafe extern "C" fn(GtkWindow, i32),
        set_monitor: unsafe extern "C" fn(GtkWindow, *mut gtk::gdk::ffi::GdkMonitor),
        set_namespace: unsafe extern "C" fn(GtkWindow, *const std::ffi::c_char),
    }

    unsafe impl Send for LayerApi {}
    unsafe impl Sync for LayerApi {}

    struct X11Api {
        functions: xlib::Xlib,
        display: *mut xlib::Display,
    }

    unsafe impl Send for X11Api {}

    impl LayerApi {
        unsafe fn load() -> Option<Self> {
            let library = unsafe {
                Library::new("libgtk-layer-shell.so.0")
                    .or_else(|_| Library::new("libgtk-layer-shell.so"))
                    .ok()?
            };
            macro_rules! symbol {
                ($name:literal, $kind:ty) => {{
                    let symbol = unsafe { library.get::<$kind>($name).ok()? };
                    *symbol
                }};
            }
            Some(Self {
                is_supported: symbol!(b"gtk_layer_is_supported\0", unsafe extern "C" fn() -> i32),
                is_layer_window: symbol!(
                    b"gtk_layer_is_layer_window\0",
                    unsafe extern "C" fn(GtkWindow) -> i32
                ),
                init: symbol!(
                    b"gtk_layer_init_for_window\0",
                    unsafe extern "C" fn(GtkWindow)
                ),
                set_layer: symbol!(
                    b"gtk_layer_set_layer\0",
                    unsafe extern "C" fn(GtkWindow, i32)
                ),
                set_anchor: symbol!(
                    b"gtk_layer_set_anchor\0",
                    unsafe extern "C" fn(GtkWindow, i32, i32)
                ),
                set_margin: symbol!(
                    b"gtk_layer_set_margin\0",
                    unsafe extern "C" fn(GtkWindow, i32, i32)
                ),
                set_exclusive_zone: symbol!(
                    b"gtk_layer_set_exclusive_zone\0",
                    unsafe extern "C" fn(GtkWindow, i32)
                ),
                set_keyboard_mode: symbol!(
                    b"gtk_layer_set_keyboard_mode\0",
                    unsafe extern "C" fn(GtkWindow, i32)
                ),
                set_monitor: symbol!(
                    b"gtk_layer_set_monitor\0",
                    unsafe extern "C" fn(GtkWindow, *mut gtk::gdk::ffi::GdkMonitor)
                ),
                set_namespace: symbol!(
                    b"gtk_layer_set_namespace\0",
                    unsafe extern "C" fn(GtkWindow, *const std::ffi::c_char)
                ),
                _library: library,
            })
        }
    }

    fn api() -> Option<&'static LayerApi> {
        static API: OnceLock<Option<LayerApi>> = OnceLock::new();
        API.get_or_init(|| unsafe { LayerApi::load() }).as_ref()
    }

    fn x11_api() -> Option<&'static Mutex<X11Api>> {
        static API: OnceLock<Option<Mutex<X11Api>>> = OnceLock::new();
        API.get_or_init(|| {
            let functions = xlib::Xlib::open().ok()?;
            let display = unsafe { (functions.XOpenDisplay)(std::ptr::null()) };
            if display.is_null() {
                return None;
            }
            Some(Mutex::new(X11Api { functions, display }))
        })
        .as_ref()
    }

    /// Asks the window manager to give this window the keyboard. GTK's own `present()` is
    /// an application request, which GNOME may refuse while a native Wayland window (a
    /// terminal) holds the focus. This is the pager's `_NET_ACTIVE_WINDOW`, stamped with the
    /// current server time, the form `wmctrl -a` uses: a user's action.
    pub fn activate_xwayland_window(window: &WebviewWindow) -> bool {
        if std::env::var("LUME_LINUX_BACKEND").ok().as_deref() != Some("xwayland-fallback") {
            return false;
        }
        let Ok(gtk_window) = window.gtk_window() else {
            return false;
        };
        let Some(surface) = gtk_window.window() else {
            return false;
        };
        let surface_pointer: *mut gtk::gdk::ffi::GdkWindow = surface.to_glib_none().0;
        let (client, server_time) = unsafe {
            (
                gdkx11::ffi::gdk_x11_window_get_xid(surface_pointer.cast()),
                gdkx11::ffi::gdk_x11_get_server_time(surface_pointer.cast()),
            )
        };
        if client == 0 {
            return false;
        }
        gtk_window.present_with_time(server_time);
        let Some(api) = x11_api() else {
            return true;
        };
        let Ok(api) = api.lock() else {
            return true;
        };
        unsafe {
            let atom = (api.functions.XInternAtom)(
                api.display,
                c"_NET_ACTIVE_WINDOW".as_ptr(),
                xlib::False,
            );
            let root = (api.functions.XDefaultRootWindow)(api.display);
            let mut message = xlib::XClientMessageEvent {
                type_: xlib::ClientMessage,
                serial: 0,
                send_event: xlib::True,
                display: api.display,
                window: client as xlib::Window,
                message_type: atom,
                format: 32,
                data: xlib::ClientMessageData::new(),
            };
            // [source indication (2 = pager), timestamp, the currently active window]
            message.data.set_long(0, 2);
            message.data.set_long(1, server_time as std::ffi::c_long);
            message.data.set_long(2, 0);
            let mut event = xlib::XEvent {
                client_message: message,
            };
            (api.functions.XSendEvent)(
                api.display,
                root,
                xlib::False,
                xlib::SubstructureNotifyMask | xlib::SubstructureRedirectMask,
                &mut event,
            );
            (api.functions.XFlush)(api.display);
        }
        true
    }

    pub fn xwayland_drag_target(window: &WebviewWindow) -> Option<super::XwaylandDragTarget> {
        if std::env::var("LUME_LINUX_BACKEND").ok().as_deref() != Some("xwayland-fallback") {
            return None;
        }
        let gtk_window = window.gtk_window().ok()?;
        let surface = gtk_window.window()?;
        let surface_pointer: *mut gtk::gdk::ffi::GdkWindow = surface.to_glib_none().0;
        let client = unsafe { gdkx11::ffi::gdk_x11_window_get_xid(surface_pointer.cast()) };
        (client != 0).then_some(super::XwaylandDragTarget {
            client: client as u64,
        })
    }

    pub fn xwayland_pointer_snapshot_target(
        target: super::XwaylandDragTarget,
    ) -> Option<(bool, i32, i32, i32, i32)> {
        let api = x11_api()?;
        let api = api.lock().ok()?;
        unsafe {
            let client = target.client as xlib::Window;
            let mut root = 0;
            let mut parent = 0;
            let mut children = std::ptr::null_mut();
            let mut child_count = 0;
            if client == 0
                || (api.functions.XQueryTree)(
                    api.display,
                    client,
                    &mut root,
                    &mut parent,
                    &mut children,
                    &mut child_count,
                ) == 0
            {
                return None;
            }
            if !children.is_null() {
                (api.functions.XFree)(children.cast());
            }
            let frame = if parent != 0 && parent != root {
                parent
            } else {
                client
            };
            let mut root_return = 0;
            let mut child_return = 0;
            let mut root_x = 0;
            let mut root_y = 0;
            let mut window_x = 0;
            let mut window_y = 0;
            let mut mask = 0;
            if (api.functions.XQueryPointer)(
                api.display,
                root,
                &mut root_return,
                &mut child_return,
                &mut root_x,
                &mut root_y,
                &mut window_x,
                &mut window_y,
                &mut mask,
            ) == 0
            {
                return None;
            }
            let mut frame_x = 0;
            let mut frame_y = 0;
            let mut translated_child = 0;
            if (api.functions.XTranslateCoordinates)(
                api.display,
                frame,
                root,
                0,
                0,
                &mut frame_x,
                &mut frame_y,
                &mut translated_child,
            ) == 0
            {
                return None;
            }
            Some((
                mask & xlib::Button1Mask != 0,
                root_x,
                root_y,
                frame_x,
                frame_y,
            ))
        }
    }

    pub fn drag_snapshot_target(target: super::XwaylandDragTarget) -> Option<(bool, i32, i32)> {
        let (pressed, _, _, frame_x, frame_y) = xwayland_pointer_snapshot_target(target)?;
        Some((pressed, frame_x, frame_y))
    }

    pub fn drag_snapshot(window: &WebviewWindow) -> Option<(bool, i32, i32)> {
        drag_snapshot_target(xwayland_drag_target(window)?)
    }

    fn layer_monitors() -> &'static Mutex<HashMap<String, (String, f64)>> {
        static MONITORS: OnceLock<Mutex<HashMap<String, (String, f64)>>> = OnceLock::new();
        MONITORS.get_or_init(|| Mutex::new(HashMap::new()))
    }

    fn layer_positions() -> &'static Mutex<HashMap<String, (i32, i32)>> {
        static POSITIONS: OnceLock<Mutex<HashMap<String, (i32, i32)>>> = OnceLock::new();
        POSITIONS.get_or_init(|| Mutex::new(HashMap::new()))
    }

    fn remember_layer_position(window: &WebviewWindow, x: i32, y: i32) {
        if let Ok(mut positions) = layer_positions().lock() {
            positions.insert(window.label().to_string(), (x, y));
        }
    }

    pub fn layer_position(window: &WebviewWindow) -> Option<(i32, i32)> {
        layer_positions()
            .lock()
            .ok()
            .and_then(|positions| positions.get(window.label()).copied())
    }

    /// Where a layer window is on its monitor, in the units its pointer events use.
    fn logical_layer_position(label: &str) -> Option<(i32, i32)> {
        let (x, y) = layer_positions().lock().ok()?.get(label).copied()?;
        let scale = layer_monitors().lock().ok()?.get(label)?.1;
        let logical = |value: i32| (f64::from(value) / scale).round() as i32;
        Some((logical(x), logical(y)))
    }

    fn remember_layer_monitor(window: &WebviewWindow, monitor_id: Option<&str>, scale: f64) {
        if let Ok(mut monitors) = layer_monitors().lock() {
            monitors.insert(
                window.label().to_string(),
                (monitor_id.unwrap_or_default().to_string(), scale.max(1.0)),
            );
        }
    }

    fn cached_layer_scale(window: &WebviewWindow, monitor_id: Option<&str>) -> Option<f64> {
        let requested = monitor_id.unwrap_or_default();
        layer_monitors()
            .lock()
            .ok()
            .and_then(|monitors| monitors.get(window.label()).cloned())
            .filter(|(configured, _)| configured == requested)
            .map(|(_, scale)| scale)
    }

    pub fn is_layer_window_label(label: &str) -> bool {
        layer_monitors()
            .lock()
            .ok()
            .is_some_and(|monitors| monitors.contains_key(label))
    }

    fn resolve_layer_scale(window: &WebviewWindow, monitor_id: Option<&str>) -> f64 {
        if let Some(scale) = cached_layer_scale(window, monitor_id) {
            return scale;
        }
        if let Some(display) = gtk::gdk::Display::default() {
            let selected_index = monitor_index(window, monitor_id);
            let monitor = selected_index
                .and_then(|index| display.monitor(index as i32))
                .or_else(|| display.primary_monitor())
                .or_else(|| display.monitor(0));
            if let Some(monitor) = monitor {
                let scale = f64::from(monitor.scale_factor()).max(1.0);
                remember_layer_monitor(window, monitor_id, scale);
                return scale;
            }
        }
        window.scale_factor().unwrap_or(1.0).max(1.0)
    }

    fn apply_layer_margin_logical(
        window: &WebviewWindow,
        left: i32,
        top: i32,
        scale: f64,
        monitor_id: Option<&str>,
    ) -> bool {
        let Some(api) = api() else {
            return false;
        };
        let Ok(gtk_window) = window.gtk_window() else {
            return false;
        };
        unsafe {
            let application_pointer: *mut gtk::ffi::GtkApplicationWindow =
                gtk_window.to_glib_none().0;
            let pointer = application_pointer.cast::<gtk::ffi::GtkWindow>();
            if (api.is_layer_window)(pointer) == 0 {
                return false;
            }
            if cached_layer_scale(window, monitor_id).is_none() {
                if let Some(display) = gtk::gdk::Display::default() {
                    let selected_index = monitor_index(window, monitor_id);
                    let monitor = selected_index
                        .and_then(|index| display.monitor(index as i32))
                        .or_else(|| display.primary_monitor())
                        .or_else(|| display.monitor(0));
                    if let Some(monitor) = monitor {
                        (api.set_monitor)(pointer, monitor.to_glib_none().0);
                        remember_layer_monitor(
                            window,
                            monitor_id,
                            f64::from(monitor.scale_factor()).max(1.0),
                        );
                    }
                }
            }
            (api.set_margin)(pointer, 0, left.max(0));
            (api.set_margin)(pointer, 2, top);
        }
        let (phys_x, phys_y) = super::LayerDragController::physical_from_logical(left, top, scale);
        remember_layer_position(window, phys_x, phys_y);
        true
    }

    fn schedule_layer_drag_commit_ack(label: String, drag_id: u64, commit_gen: u64, window: &WebviewWindow) {
        let acked = Rc::new(Cell::new(false));
        let trigger_ack = {
            let label = label.clone();
            let acked = Rc::clone(&acked);
            move || {
                if acked.replace(true) {
                    return;
                }
                if let Some(display) = gtk::gdk::Display::default() {
                    // Roundtrip with the Wayland compositor so every pre-commit
                    // wl_pointer::motion event is queued in GDK before we unlock.
                    display.sync();
                }
                let label_idle = label.clone();
                // DEFAULT_IDLE runs strictly below GDK_PRIORITY_EVENTS, so GLib drains
                // every stale pre-commit motion event while `pending_target` is still set.
                gtk::glib::idle_add_local_once(move || {
                    LAYER_DRAG_HOSTS.with(|hosts| {
                        let mut hosts = hosts.borrow_mut();
                        let Some(host) = hosts.get_mut(&label_idle) else {
                            return;
                        };
                        let Some(active) = host.active.as_mut() else {
                            return;
                        };
                        if active.id == drag_id && active.commit_gen == commit_gen {
                            active.disconnect_frame_handler();
                            active.controller.acknowledge_commit();
                        }
                    });
                });
            }
        };

        if let Ok(gtk_window) = window.gtk_window() {
            if let Some(clock) = gtk_window.frame_clock() {
                let trigger_on_frame = trigger_ack.clone();
                let label_frame = label.clone();
                let handler_id = clock.connect_after_paint(move |_| {
                    LAYER_DRAG_HOSTS.with(|hosts| {
                        if let Some(active) = hosts
                            .borrow_mut()
                            .get_mut(&label_frame)
                            .and_then(|host| host.active.as_mut())
                        {
                            if active.id == drag_id && active.commit_gen == commit_gen {
                                active.disconnect_frame_handler();
                            }
                        }
                    });
                    trigger_on_frame();
                });
                LAYER_DRAG_HOSTS.with(|hosts| {
                    if let Some(active) = hosts
                        .borrow_mut()
                        .get_mut(&label)
                        .and_then(|host| host.active.as_mut())
                    {
                        if active.id == drag_id && active.commit_gen == commit_gen {
                            active.disconnect_frame_handler();
                            active.frame_handler = Some((clock.clone(), handler_id));
                        } else {
                            clock.disconnect(handler_id);
                        }
                    } else {
                        clock.disconnect(handler_id);
                    }
                });
                if let Some(surface) = gtk_window.window() {
                    surface.invalidate_rect(Some(&gtk::gdk::Rectangle::new(0, 0, 1, 1)), false);
                }
                clock.request_phase(gtk::gdk::FrameClockPhase::PAINT);
            }
        }

        // Safety fallback in case the compositor throttles frame callbacks.
        gtk::glib::timeout_add_local_once(Duration::from_millis(32), move || {
            trigger_ack();
        });
    }

    fn process_layer_drag_motion(label: &str, surf_x: f64, surf_y: f64) -> bool {
        let mut emit_move: Option<(WebviewWindow, i32, i32, bool)> = None;
        let mut schedule_ack: Option<(u64, u64, WebviewWindow)> = None;
        let mut stop_propagation = false;

        LAYER_DRAG_HOSTS.with(|hosts| {
            let mut hosts = hosts.borrow_mut();
            let Some(host) = hosts.get_mut(label) else {
                return;
            };
            host.latest_motion = Some((surf_x, surf_y));
            let Some(active) = host.active.as_mut() else {
                return;
            };
            let was_moved = active.controller.moved();
            match active.controller.on_motion(surf_x, surf_y) {
                super::LayerDragStep::Ignore => {
                    stop_propagation = was_moved;
                }
                super::LayerDragStep::Move {
                    left,
                    top,
                    started_now,
                } => {
                    stop_propagation = true;
                    let scale = active.controller.scale();
                    let (phys_x, phys_y) =
                        super::LayerDragController::physical_from_logical(left, top, scale);
                    if active.controller.has_pending_commit() {
                        apply_layer_margin_logical(
                            &active.window,
                            left,
                            top,
                            scale,
                            active.monitor_id.as_deref(),
                        );
                        active.commit_gen = active.commit_gen.wrapping_add(1);
                        schedule_ack = Some((active.id, active.commit_gen, active.window.clone()));
                    }
                    emit_move = Some((active.window.clone(), phys_x, phys_y, started_now));
                }
            }
        });

        if let Some((drag_id, commit_gen, window)) = schedule_ack {
            schedule_layer_drag_commit_ack(label.to_string(), drag_id, commit_gen, &window);
        }
        if let Some((window, x, y, _started_now)) = emit_move {
            let _ = window.emit(
                "lume://overlay-drag-move",
                super::LayerDragMovePayload { x, y },
            );
        }
        stop_propagation
    }

    fn end_layer_drag(label: &str, release_coords: Option<(f64, f64)>, cancelled: bool) -> bool {
        let mut finish_emit: Option<(WebviewWindow, super::LayerDragEndPayload)> = None;
        let mut was_moved = false;

        LAYER_DRAG_HOSTS.with(|hosts| {
            let mut hosts = hosts.borrow_mut();
            let Some(host) = hosts.get_mut(label) else {
                return;
            };
            let Some(mut active) = host.active.take() else {
                return;
            };
            active.disconnect_frame_handler();
            let (moved, x, y) = if cancelled {
                let (moved, ox, oy) = active.controller.cancel();
                if moved {
                    let scale = active.controller.scale();
                    let (ol, ot) = active.controller.origin_logical();
                    apply_layer_margin_logical(
                        &active.window,
                        ol,
                        ot,
                        scale,
                        active.monitor_id.as_deref(),
                    );
                }
                (moved, ox, oy)
            } else {
                let before = active.controller.committed_logical();
                let (moved, fx, fy) = active.controller.finish(release_coords);
                let after = active.controller.committed_logical();
                if moved && after != before {
                    apply_layer_margin_logical(
                        &active.window,
                        after.0,
                        after.1,
                        active.controller.scale(),
                        active.monitor_id.as_deref(),
                    );
                }
                (moved, fx, fy)
            };
            was_moved = moved;
            finish_emit = Some((
                active.window,
                super::LayerDragEndPayload {
                    x,
                    y,
                    moved,
                    cancelled,
                },
            ));
        });

        if let Some((window, payload)) = finish_emit {
            let _ = window.emit("lume://overlay-drag-end", payload);
        }
        was_moved
    }

    fn install_layer_drag_hooks(window: &WebviewWindow) {
        let label = window.label().to_string();
        let already_installed = LAYER_DRAG_HOSTS.with(|hosts| {
            hosts
                .borrow()
                .get(&label)
                .is_some_and(|host| host.hooks_installed)
        });
        if already_installed {
            return;
        }
        let label_for_install = label.clone();
        let installed = window
            .with_webview(move |webview| {
                let widget = webview.inner();
                let draw_label = label_for_install.clone();
                widget.connect_draw(move |_, context| {
                    if !carry::on_draw(&draw_label) {
                        return gtk::glib::Propagation::Proceed;
                    }
                    context.set_operator(gtk::cairo::Operator::Clear);
                    let _ = context.paint();
                    gtk::glib::Propagation::Stop
                });
                let enter_label = label_for_install.clone();
                widget.connect_enter_notify_event(move |_, _| {
                    carry::pointer_known(&enter_label);
                    gtk::glib::Propagation::Proceed
                });
                let press_label = label_for_install.clone();
                widget.connect_button_press_event(move |_, event| {
                    carry::correct_press(&press_label, event);
                    if event.button() == 1 {
                        let coords = event.position();
                        LAYER_DRAG_HOSTS.with(|hosts| {
                            let mut hosts = hosts.borrow_mut();
                            let host = hosts.entry(press_label.clone()).or_default();
                            host.button1_down = true;
                            host.last_press = Some(coords);
                            host.latest_motion = Some(coords);
                        });
                    }
                    gtk::glib::Propagation::Proceed
                });

                let motion_label = label_for_install.clone();
                widget.connect_motion_notify_event(move |_, event| {
                    let coords = event.position();
                    let button1_held = event
                        .state()
                        .contains(gtk::gdk::ModifierType::BUTTON1_MASK);
                    carry::pointer_known(&motion_label);
                    if !button1_held {
                        carry::release(&motion_label, None);
                    } else if carry::motion(&motion_label, coords) {
                        return gtk::glib::Propagation::Proceed;
                    }
                    let active_exists = LAYER_DRAG_HOSTS.with(|hosts| {
                        hosts
                            .borrow()
                            .get(&motion_label)
                            .is_some_and(|host| host.active.is_some())
                    });
                    if active_exists && !button1_held {
                        LAYER_DRAG_HOSTS.with(|hosts| {
                            if let Some(host) = hosts.borrow_mut().get_mut(&motion_label) {
                                host.button1_down = false;
                            }
                        });
                        end_layer_drag(&motion_label, Some(coords), false);
                        return gtk::glib::Propagation::Proceed;
                    }
                    if process_layer_drag_motion(&motion_label, coords.0, coords.1) {
                        gtk::glib::Propagation::Stop
                    } else {
                        gtk::glib::Propagation::Proceed
                    }
                });

                let release_label = label_for_install.clone();
                widget.connect_button_release_event(move |_, event| {
                    if event.button() == 1 {
                        let coords = event.position();
                        LAYER_DRAG_HOSTS.with(|hosts| {
                            if let Some(host) = hosts.borrow_mut().get_mut(&release_label) {
                                host.button1_down = false;
                            }
                        });
                        carry::release(&release_label, Some(coords));
                        carry::correct_release(&release_label, event);
                        if end_layer_drag(&release_label, Some(coords), false) {
                            return gtk::glib::Propagation::Stop;
                        }
                    }
                    gtk::glib::Propagation::Proceed
                });

                let broken_label = label_for_install.clone();
                widget.connect_grab_broken_event(move |_, _| {
                    LAYER_DRAG_HOSTS.with(|hosts| {
                        if let Some(host) = hosts.borrow_mut().get_mut(&broken_label) {
                            host.button1_down = false;
                        }
                    });
                    carry::release(&broken_label, None);
                    end_layer_drag(&broken_label, None, true);
                    gtk::glib::Propagation::Proceed
                });
            })
            .is_ok();

        if installed {
            LAYER_DRAG_HOSTS.with(|hosts| {
                hosts.borrow_mut().entry(label).or_default().hooks_installed = true;
            });
        }
    }

    /// Gets ready to carry `window`, and `others` with it, for as long as the button pressed in it is
    /// held. See `carry`.
    pub fn begin_carry(
        window: &WebviewWindow,
        others: &[WebviewWindow],
        config: super::LayerDragConfig,
        orb: bool,
    ) -> bool {
        let label = window.label().to_string();
        if !is_layer_window_label(&label) {
            return false;
        }
        let pressed = LAYER_DRAG_HOSTS.with(|hosts| {
            hosts
                .borrow()
                .get(&label)
                .filter(|host| host.button1_down)
                .and_then(|host| Some((host.last_press?, host.latest_motion?)))
        });
        let Some((press, latest)) = pressed else {
            return false;
        };
        if carry::arm(window, others, config, press, orb).is_none() {
            return false;
        }
        carry::motion(&label, latest);
        true
    }

    pub fn land_carry(label: &str) {
        carry::land_window(label);
    }

    pub fn begin_layer_drag(window: &WebviewWindow, config: super::LayerDragConfig) -> bool {
        let label = window.label().to_string();
        if !is_layer_window_label(&label) {
            return false;
        }
        install_layer_drag_hooks(window);
        let scale = resolve_layer_scale(window, config.monitor_id.as_deref());
        let (origin_x, origin_y) =
            layer_position(window).unwrap_or((config.origin_x, config.origin_y));

        let mut immediate_motion: Option<(f64, f64)> = None;
        let started = LAYER_DRAG_HOSTS.with(|hosts| {
            let mut hosts = hosts.borrow_mut();
            let host = hosts.entry(label.clone()).or_default();
            if !host.button1_down {
                return false;
            }
            if let Some(mut previous) = host.active.take() {
                previous.disconnect_frame_handler();
            }
            let (grab_x, grab_y) = host.last_press.unwrap_or((config.grab_x, config.grab_y));
            host.next_drag_id = host.next_drag_id.wrapping_add(1);
            let drag_id = host.next_drag_id;
            host.active = Some(ActiveLayerDrag {
                id: drag_id,
                window: window.clone(),
                controller: super::LayerDragController::new(
                    origin_x,
                    origin_y,
                    grab_x,
                    grab_y,
                    config.min_x,
                    config.max_x,
                    config.min_y,
                    config.max_y,
                    scale,
                ),
                monitor_id: config.monitor_id,
                commit_gen: 0,
                frame_handler: None,
            });
            immediate_motion = host.latest_motion;
            true
        });

        if started {
            if let Some((mx, my)) = immediate_motion {
                process_layer_drag_motion(&label, mx, my);
            }
        }
        started
    }

    thread_local! {
        static X11_DRAG_ID: Cell<u64> = const { Cell::new(0) };
    }

    /// Drags the Orb on X11 and XWayland. The window manager moves the window itself, so it stays
    /// under the cursor at any speed: positions measured against a window that is moving arrive
    /// late on XWayland and add up, which made the Orb outrun a fast mouse. Lume only watches where
    /// the window goes, so the page can follow along and snap it to an edge once the button is let go.
    pub fn begin_x11_drag(window: &WebviewWindow, config: super::LayerDragConfig) -> bool {
        if !uses_x11_window_coordinates() {
            return false;
        }
        let Ok(gtk_window) = window.gtk_window() else {
            return false;
        };
        let Some(display) = gtk::gdk::Display::default() else {
            return false;
        };
        let Some(pointer) = display
            .default_seat()
            .and_then(|seat| gtk::gdk::prelude::SeatExt::pointer(&seat))
        else {
            return false;
        };
        let Some(root) = display.default_screen().root_window() else {
            return false;
        };
        let (_, start_x, start_y, mask) = root.device_position(&pointer);
        let debug = std::env::var_os("LUME_ORB_DEBUG").is_some();
        if !mask.contains(gtk::gdk::ModifierType::BUTTON1_MASK) {
            if debug {
                eprintln!("Lume orb: arraste recusado, botão já solto");
            }
            return false;
        }
        gtk_window.begin_move_drag(1, start_x, start_y, 0);
        if debug {
            eprintln!(
                "Lume orb: arraste do gerenciador iniciado em ({start_x}, {start_y}), origem ({}, {})",
                config.origin_x, config.origin_y
            );
        }

        let drag_id = X11_DRAG_ID.with(|current| {
            current.set(current.get().wrapping_add(1));
            current.get()
        });
        let window = window.clone();
        let origin = (config.origin_x, config.origin_y);
        let mut position = origin;
        let started = Instant::now();
        let mut last_motion = started;
        let mut was_released = false;
        gtk::glib::timeout_add_local(Duration::from_millis(16), move || {
            if X11_DRAG_ID.with(Cell::get) != drag_id {
                return gtk::glib::ControlFlow::Break;
            }
            if let Some(next) = super::position(&window) {
                if next != position {
                    position = next;
                    last_motion = Instant::now();
                    let _ = window.emit(
                        "lume://overlay-drag-move",
                        super::LayerDragMovePayload { x: next.0, y: next.1 },
                    );
                }
            }
            let (_, _, _, mask) = root.device_position(&pointer);
            let released = !mask.contains(gtk::gdk::ModifierType::BUTTON1_MASK);
            if debug && released != was_released {
                eprintln!(
                    "Lume orb: botão {} em ({}, {}) após {:?}",
                    if released { "solto" } else { "pressionado" },
                    position.0,
                    position.1,
                    started.elapsed()
                );
            }
            was_released = released;
            // XWayland only learns the pointer state from events over its own windows, and during
            // the window manager's move it can report the button as up while it is still held,
            // more often with the small closed Orb that a quick move outruns. Ending the drag
            // then would let the snap animation move the window while the window manager is
            // still moving it, and the two fight. So the drag only ends once the button is up
            // and the window has also stopped moving.
            let ended = released
                && started.elapsed() > Duration::from_millis(60)
                && last_motion.elapsed() > Duration::from_millis(150);
            if ended || started.elapsed() > Duration::from_secs(120) {
                let moved = (position.0 - origin.0).abs() + (position.1 - origin.1).abs() >= 3;
                if debug {
                    eprintln!(
                        "Lume orb: arraste terminado em ({}, {}), moveu: {moved}, em {:?}",
                        position.0,
                        position.1,
                        started.elapsed()
                    );
                }
                let _ = window.emit(
                    "lume://overlay-drag-end",
                    super::LayerDragEndPayload {
                        x: position.0,
                        y: position.1,
                        moved,
                        cancelled: false,
                    },
                );
                return gtk::glib::ControlFlow::Break;
            }
            gtk::glib::ControlFlow::Continue
        });
        true
    }

    fn rounded_window_region(width: i32, height: i32, radius: i32) -> gtk::cairo::Region {
        let radius = radius.clamp(0, width.min(height) / 2);
        let radius_squared = f64::from(radius * radius);
        let rectangles = (0..height)
            .map(|y| {
                let edge_distance = if y < radius {
                    f64::from(radius - y) - 0.5
                } else if y >= height - radius {
                    f64::from(y - (height - radius)) + 0.5
                } else {
                    0.0
                };
                let inset = if edge_distance > 0.0 {
                    (f64::from(radius) - (radius_squared - edge_distance.powi(2)).sqrt()).ceil()
                        as i32
                } else {
                    0
                };
                gtk::cairo::RectangleInt::new(inset, y, (width - inset * 2).max(1), 1)
            })
            .collect::<Vec<_>>();
        gtk::cairo::Region::create_rectangles(&rectangles)
    }

    fn shape_xwayland_window(
        gtk_window: &gtk::ApplicationWindow,
        width: i32,
        height: i32,
        radius: i32,
    ) {
        if std::env::var("LUME_LINUX_BACKEND").ok().as_deref() != Some("xwayland-fallback") {
            return;
        }
        let Some(surface) = gtk_window.window() else {
            return;
        };
        let region = rounded_window_region(width, height, radius);
        surface.shape_combine_region(Some(&region), 0, 0);
        // Keep pointer input rectangular and let GTK track it across the
        // asynchronous X11 resizes. Reusing the animated visual shape here can
        // leave visible parts of the panel click-through on XWayland.
        gtk_window.input_shape_combine_region(None);
    }

    fn destroy_workflow_connectors(label: &str) {
        WORKFLOW_CONNECTORS.with(|registry| {
            if let Some(windows) = registry.borrow_mut().remove(label) {
                for window in windows {
                    window.close();
                }
            }
        });
    }

    fn draw_energy_connector(vertical: bool, direction: f64) -> gtk::Window {
        let window = gtk::Window::new(gtk::WindowType::Toplevel);
        window.set_app_paintable(true);
        window.set_accept_focus(false);
        window.set_focus_on_map(false);
        window.set_decorated(false);
        window.set_resizable(false);
        window.set_keep_above(true);
        window.set_skip_pager_hint(true);
        window.set_skip_taskbar_hint(true);
        window.set_type_hint(gtk::gdk::WindowTypeHint::Dock);
        if let Some(screen) = gtk::gdk::Screen::default() {
            if let Some(visual) = screen.rgba_visual() {
                window.set_visual(Some(&visual));
            }
        }
        window.connect_realize(|window| {
            let empty = gtk::cairo::Region::create();
            window.input_shape_combine_region(Some(&empty));
        });
        let started = Instant::now();
        window.connect_draw(move |widget, context| {
            let allocation = widget.allocation();
            let width = f64::from(allocation.width().max(1));
            let height = f64::from(allocation.height().max(1));
            context.set_operator(gtk::cairo::Operator::Source);
            context.set_source_rgba(0.0, 0.0, 0.0, 0.0);
            let _ = context.paint();
            context.set_operator(gtk::cairo::Operator::Over);
            let elapsed = started.elapsed().as_secs_f64();
            let phase = elapsed * 4.2 * direction;
            let trace = |context: &gtk::cairo::Context| {
                context.new_path();
                let length = if vertical { height } else { width };
                let mut position = 0.0;
                while position <= length {
                    let progress = position / length;
                    let taper = (std::f64::consts::PI * progress).sin();
                    let offset =
                        (progress * std::f64::consts::PI * 3.0 + phase).sin() * 3.2 * taper;
                    let (x, y) = if vertical {
                        (width / 2.0 + offset, position)
                    } else {
                        (position, height / 2.0 + offset)
                    };
                    if position == 0.0 {
                        context.move_to(x, y);
                    } else {
                        context.line_to(x, y);
                    }
                    position += 0.75;
                }
            };
            trace(context);
            context.set_source_rgba(0.26, 0.67, 0.45, 0.54);
            context.set_line_width(2.7);
            context.set_line_cap(gtk::cairo::LineCap::Round);
            let _ = context.stroke();
            trace(context);
            context.set_source_rgba(0.40, 0.81, 0.60, 1.0);
            context.set_line_width(3.0);
            context.set_dash(&[5.0, 8.0], -elapsed * 22.0 * direction);
            let _ = context.stroke();
            context.set_dash(&[], 0.0);
            gtk::glib::Propagation::Stop
        });
        let weak = window.downgrade();
        gtk::glib::timeout_add_local(Duration::from_millis(48), move || {
            let Some(window) = weak.upgrade() else {
                return gtk::glib::ControlFlow::Break;
            };
            window.queue_draw();
            gtk::glib::ControlFlow::Continue
        });
        window
    }

    fn configure_native_connector(
        reference: &WebviewWindow,
        window: &gtk::Window,
        monitor_id: Option<&str>,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        namespace: &str,
    ) -> bool {
        window.set_size_request(width.max(1), height.max(1));
        window.resize(width.max(1), height.max(1));
        let backend = std::env::var("LUME_LINUX_BACKEND").ok();
        if backend.as_deref() == Some("xwayland-fallback") {
            let monitors = reference.available_monitors().unwrap_or_default();
            let primary = reference.primary_monitor().ok().flatten();
            let Some(monitor) = super::select_monitor(&monitors, primary, monitor_id) else {
                return false;
            };
            window.move_(monitor.position().x + x, monitor.position().y + y);
            window.show_all();
            return true;
        }
        if std::env::var("XDG_SESSION_TYPE").ok().as_deref() != Some("wayland") {
            return false;
        }
        let Some(api) = api() else {
            return false;
        };
        unsafe {
            if (api.is_supported)() == 0 {
                return false;
            }
            let pointer: *mut gtk::ffi::GtkWindow = window.to_glib_none().0;
            if (api.is_layer_window)(pointer) == 0 {
                (api.init)(pointer);
            }
            let mut scale = 1.0;
            if let Some(display) = gtk::gdk::Display::default() {
                let selected_index = monitor_index(reference, monitor_id);
                let monitor = selected_index
                    .and_then(|index| display.monitor(index as i32))
                    .or_else(|| display.primary_monitor())
                    .or_else(|| display.monitor(0));
                if let Some(monitor) = monitor {
                    scale = f64::from(monitor.scale_factor()).max(1.0);
                    (api.set_monitor)(pointer, monitor.to_glib_none().0);
                }
            }
            (api.set_layer)(pointer, 3);
            (api.set_anchor)(pointer, 0, 1);
            (api.set_anchor)(pointer, 1, 0);
            (api.set_anchor)(pointer, 2, 1);
            (api.set_anchor)(pointer, 3, 0);
            (api.set_margin)(pointer, 0, (f64::from(x) / scale).round() as i32);
            (api.set_margin)(pointer, 2, (f64::from(y) / scale).round() as i32);
            (api.set_exclusive_zone)(pointer, -1);
            (api.set_keyboard_mode)(pointer, 0);
            if let Ok(namespace) = CString::new(namespace) {
                (api.set_namespace)(pointer, namespace.as_ptr());
            }
        }
        window.show_all();
        true
    }

    #[allow(clippy::too_many_arguments)]
    pub fn show_workflow_connectors(
        reference: &WebviewWindow,
        label: &str,
        monitor_id: Option<&str>,
        bridge_x: i32,
        bridge_y: i32,
        bridge_width: i32,
        bridge_height: i32,
        vertical: bool,
        margin: i32,
    ) -> bool {
        destroy_workflow_connectors(label);
        if margin <= 0 {
            return false;
        }
        let scale = reference.scale_factor().unwrap_or(1.0).max(1.0);
        let physical = |value: i32| (f64::from(value) * scale).round() as i32;
        let thickness = 18;
        let physical_thickness = physical(thickness);
        let physical_margin = physical(margin);
        let physical_width = physical(bridge_width);
        let physical_height = physical(bridge_height);
        let geometry = if vertical {
            [
                (
                    bridge_x + (physical_width - physical_thickness) / 2,
                    bridge_y - physical_margin,
                    thickness,
                    margin,
                ),
                (
                    bridge_x + (physical_width - physical_thickness) / 2,
                    bridge_y + physical_height,
                    thickness,
                    margin,
                ),
            ]
        } else {
            [
                (
                    bridge_x - physical_margin,
                    bridge_y + (physical_height - physical_thickness) / 2,
                    margin,
                    thickness,
                ),
                (
                    bridge_x + physical_width,
                    bridge_y + (physical_height - physical_thickness) / 2,
                    margin,
                    thickness,
                ),
            ]
        };
        let mut windows: Vec<gtk::Window> = Vec::with_capacity(2);
        for (index, (x, y, width, height)) in geometry.into_iter().enumerate() {
            let connector = draw_energy_connector(vertical, if index == 0 { 1.0 } else { -1.0 });
            if !configure_native_connector(
                reference,
                &connector,
                monitor_id,
                x,
                y,
                width,
                height,
                &format!("lume-{label}-connector-{index}"),
            ) {
                connector.close();
                for window in windows {
                    window.close();
                }
                return false;
            }
            windows.push(connector);
        }
        WORKFLOW_CONNECTORS.with(|registry| {
            for window in &windows {
                window.hide();
            }
            registry.borrow_mut().insert(label.to_string(), windows);
        });
        true
    }

    pub fn reveal_workflow_connectors(label: &str) {
        WORKFLOW_CONNECTORS.with(|registry| {
            if let Some(windows) = registry.borrow().get(label) {
                for window in windows {
                    window.show_all();
                }
            }
        });
    }

    pub fn hide_workflow_connectors(label: &str) {
        WORKFLOW_CONNECTORS.with(|registry| {
            if let Some(windows) = registry.borrow().get(label) {
                for window in windows {
                    window.hide();
                }
            }
        });
    }

    pub fn forget_window(label: &str) {
        destroy_workflow_connectors(label);
        carry::forget(label);
        LAYER_DRAG_HOSTS.with(|hosts| {
            if let Some(mut host) = hosts.borrow_mut().remove(label) {
                if let Some(mut active) = host.active.take() {
                    active.disconnect_frame_handler();
                }
            }
        });
        if let Ok(mut monitors) = layer_monitors().lock() {
            monitors.remove(label);
        }
        if let Ok(mut positions) = layer_positions().lock() {
            positions.remove(label);
        }
    }

    pub fn resize_surface(window: &WebviewWindow, width: i32, height: i32) -> bool {
        let width = width.max(1);
        let height = height.max(1);
        let allocation = gtk::Allocation::new(0, 0, width, height);
        let webview_resized = window
            .with_webview(move |webview| {
                let widget = webview.inner();
                widget.set_size_request(width, height);
                widget.size_allocate(&allocation);
                let mut parent = widget.parent();
                while let Some(container) = parent {
                    parent = container.parent();
                    // A permanent minimum on every ancestor prevents GTK from
                    // shrinking the panel again and clips the transparent Orb.
                    container.set_size_request(-1, -1);
                }
            })
            .is_ok();
        let Ok(gtk_window) = window.gtk_window() else {
            return false;
        };
        if std::env::var("LUME_LINUX_BACKEND").ok().as_deref() == Some("xwayland-fallback") {
            // An unresizable GTK window publishes its current dimensions as
            // fixed X11 size hints. Keep the undecorated fallback resizable so
            // the capsule can shrink and expand frame by frame.
            gtk_window.set_resizable(true);
        }
        gtk_window.resize(width, height);
        let radius = if window.label() == "main" && width <= 78 && height <= 44 {
            // The compact Orb owns its changing contour in CSS. A fixed native
            // pill mask would cut off the flat contact edge while it docks.
            0
        } else if window.label().starts_with("terminal-") {
            17
        } else if window.label().starts_with("workflow-bridge-") {
            15
        } else {
            let expansion = (f64::from(width - 78) / f64::from(392 - 78)).clamp(0.0, 1.0);
            (22.0 - expansion).round() as i32
        };
        if window.label() == "main"
            || window.label() == crate::tour_card::LABEL
            || window.label() == crate::release_notes_window::LABEL
        {
            // CSS owns the animated Orb/panel and floating card contours. A native
            // X11 shape from a previous allocation can cut the next frame or shadow.
            if let Some(surface) = gtk_window.window() {
                surface.shape_combine_region(None, 0, 0);
            }
        } else {
            shape_xwayland_window(&gtk_window, width, height, radius);
        }
        if window.label() == "main" {
            if width <= 78 && height <= 44 {
                let input_region = rounded_window_region(width, height, radius);
                gtk_window.input_shape_combine_region(Some(&input_region));
            } else {
                gtk_window.input_shape_combine_region(None);
            }
        }
        webview_resized
    }

    fn monitor_index(window: &WebviewWindow, monitor_id: Option<&str>) -> Option<usize> {
        let id = monitor_id?;
        let monitors = window.available_monitors().ok()?;
        if let Some((index, expected_name)) = id.split_once(':') {
            let index = index.parse::<usize>().ok()?;
            let monitor = monitors.get(index)?;
            let actual_name = monitor.name().map(String::as_str).unwrap_or("");
            if expected_name.is_empty() || expected_name == actual_name {
                return Some(index);
            }
        }
        monitors.iter().position(|monitor| {
            monitor
                .name()
                .as_ref()
                .is_some_and(|name| name.as_str() == id)
        })
    }

    pub fn monitor_work_area(
        window: &WebviewWindow,
        monitor_id: Option<&str>,
    ) -> Option<(i32, i32, u32, u32)> {
        let display = gtk::gdk::Display::default()?;
        let monitor = monitor_index(window, monitor_id)
            .and_then(|index| display.monitor(index as i32))
            .or_else(|| display.primary_monitor())
            .or_else(|| display.monitor(0))?;
        let geometry = monitor.geometry();
        let workarea = monitor.workarea();
        let scale = f64::from(monitor.scale_factor()).max(1.0);
        let physical = |value: i32| (f64::from(value) * scale).round() as i32;
        Some((
            physical(workarea.x() - geometry.x()),
            physical(workarea.y() - geometry.y()),
            physical(workarea.width()).max(1) as u32,
            physical(workarea.height()).max(1) as u32,
        ))
    }

    /// The window type the main Orb asks the window manager for in the XWayland fallback.
    /// `LUME_ORB_WINDOW_TYPE` (dock, utility or normal) lets it be compared on a real
    /// desktop: Mutter does not treat these the same way for focus and for placement.
    pub(super) fn orb_window_type(requested: Option<&str>) -> gtk::gdk::WindowTypeHint {
        match requested
            .map(|value| value.trim().to_ascii_lowercase())
            .as_deref()
        {
            Some("dock") => gtk::gdk::WindowTypeHint::Dock,
            Some("normal") => gtk::gdk::WindowTypeHint::Normal,
            _ => gtk::gdk::WindowTypeHint::Utility,
        }
    }

    fn configure_layer(
        window: &WebviewWindow,
        show_over_fullscreen: bool,
        monitor_id: Option<&str>,
        position_x: Option<i32>,
        position_y: Option<i32>,
        namespace: &str,
    ) -> bool {
        let backend = std::env::var("LUME_LINUX_BACKEND").ok();
        if backend.as_deref() == Some("xwayland-fallback") {
            if let Ok(gtk_window) = window.gtk_window() {
                let is_main_orb = namespace == "lume";
                let is_floating_card = window.label() == crate::tour_card::LABEL
                    || window.label() == crate::release_notes_window::LABEL;
                let hint = if is_main_orb {
                    orb_window_type(std::env::var("LUME_ORB_WINDOW_TYPE").ok().as_deref())
                } else if is_floating_card {
                    gtk::gdk::WindowTypeHint::Utility
                } else {
                    gtk::gdk::WindowTypeHint::Dock
                };
                if is_main_orb && std::env::var_os("LUME_ORB_DEBUG").is_some() {
                    eprintln!("Lume orb: tipo de janela {hint:?}");
                }
                gtk_window.set_type_hint(hint);
                gtk_window.set_decorated(false);
                gtk_window.set_keep_above(true);
                gtk_window.set_skip_taskbar_hint(true);
                if is_main_orb || is_floating_card {
                    gtk_window.set_accept_focus(true);
                    gtk_window.set_focus_on_map(true);
                }
            }
            return false;
        }
        if backend.as_deref() == Some("native-gnome") {
            return false;
        }
        if std::env::var("XDG_SESSION_TYPE").ok().as_deref() != Some("wayland") {
            return false;
        }
        let Some(api) = api() else {
            return false;
        };
        let Ok(gtk_window) = window.gtk_window() else {
            return false;
        };
        unsafe {
            if (api.is_supported)() == 0 {
                return false;
            }
            let application_pointer: *mut gtk::ffi::GtkApplicationWindow =
                gtk_window.to_glib_none().0;
            let pointer = application_pointer.cast::<gtk::ffi::GtkWindow>();
            if (api.is_layer_window)(pointer) == 0 {
                (api.init)(pointer);
            }
            let mut left_margin = 0;
            let mut top_margin = 12;
            let mut layer_scale = window.scale_factor().unwrap_or(1.0).max(1.0);
            if let Some(display) = gtk::gdk::Display::default() {
                let selected_index = monitor_index(window, monitor_id);
                let monitor = selected_index
                    .and_then(|index| display.monitor(index as i32))
                    .or_else(|| display.primary_monitor())
                    .or_else(|| display.monitor(0));
                if let Some(monitor) = monitor {
                    let geometry = monitor.geometry();
                    let workarea = monitor.workarea();
                    let scale = f64::from(monitor.scale_factor()).max(1.0);
                    layer_scale = scale;
                    let window_width = window
                        .outer_size()
                        .map(|size| (f64::from(size.width) / scale).round() as i32)
                        .unwrap_or(78);
                    left_margin = position_x
                        .map(|value| (f64::from(value) / scale).round() as i32)
                        .unwrap_or_else(|| ((geometry.width() - window_width) / 2).max(0));
                    top_margin = (workarea.y() - geometry.y() + 12).max(12);
                    if let Some(value) = position_y {
                        top_margin = (f64::from(value) / scale).round() as i32;
                    }
                    (api.set_monitor)(pointer, monitor.to_glib_none().0);
                }
            }
            let desktop = std::env::var("XDG_CURRENT_DESKTOP")
                .unwrap_or_default()
                .to_lowercase();
            if position_y.is_none() && (desktop.contains("gnome") || desktop.contains("cosmic")) {
                top_margin = top_margin.max(44);
            }
            // Top stays below fullscreen surfaces; Overlay is an explicit opt-in.
            (api.set_layer)(pointer, if show_over_fullscreen { 3 } else { 2 });
            (api.set_anchor)(pointer, 0, 1);
            (api.set_anchor)(pointer, 1, 0);
            (api.set_anchor)(pointer, 2, 1);
            (api.set_anchor)(pointer, 3, 0);
            (api.set_margin)(pointer, 0, left_margin.max(0));
            (api.set_margin)(pointer, 2, top_margin);
            (api.set_exclusive_zone)(pointer, -1);
            (api.set_keyboard_mode)(pointer, 2);
            if let Ok(namespace) = CString::new(namespace) {
                (api.set_namespace)(pointer, namespace.as_ptr());
            }
            remember_layer_monitor(window, monitor_id, layer_scale);
            remember_layer_position(
                window,
                position_x.unwrap_or_else(|| {
                    (f64::from(left_margin.max(0)) * layer_scale).round() as i32
                }),
                position_y.unwrap_or_else(|| (f64::from(top_margin) * layer_scale).round() as i32),
            );
        }
        true
    }

    pub fn set_terminal_docked_shape(
        window: &WebviewWindow,
        width: i32,
        height: i32,
        docked: bool,
    ) -> bool {
        if std::env::var("LUME_LINUX_BACKEND").ok().as_deref() != Some("xwayland-fallback") {
            return false;
        }
        let Ok(gtk_window) = window.gtk_window() else {
            return false;
        };
        shape_xwayland_window(
            &gtk_window,
            width.max(1),
            height.max(1),
            if docked { 0 } else { 17 },
        );
        true
    }

    pub fn configure(
        window: &WebviewWindow,
        show_over_fullscreen: bool,
        monitor_id: Option<&str>,
        position_x: Option<i32>,
        position_y: Option<i32>,
    ) -> bool {
        let configured = configure_layer(
            window,
            show_over_fullscreen,
            monitor_id,
            position_x,
            position_y,
            "lume",
        );
        if configured {
            install_layer_drag_hooks(window);
        }
        configured
    }

    pub fn configure_terminal(
        window: &WebviewWindow,
        show_over_fullscreen: bool,
        monitor_id: Option<&str>,
        position_x: i32,
        position_y: i32,
    ) -> bool {
        let configured = configure_layer(
            window,
            show_over_fullscreen,
            monitor_id,
            Some(position_x),
            Some(position_y),
            &format!("lume-{}", window.label()),
        );
        if configured {
            install_layer_drag_hooks(window);
        }
        configured
    }

    pub fn configure_workflow_editor(
        window: &WebviewWindow,
        monitor_id: Option<&str>,
        position_x: i32,
        position_y: i32,
    ) -> bool {
        configure_layer(
            window,
            true,
            monitor_id,
            Some(position_x),
            Some(position_y),
            &format!("lume-workflow-editor-{}", window.label()),
        )
    }

    pub fn set_file_dialog_active(
        window: &WebviewWindow,
        active: bool,
        show_over_fullscreen: bool,
    ) -> bool {
        let Ok(gtk_window) = window.gtk_window() else {
            return false;
        };
        gtk_window.set_keep_above(!active);
        let Some(api) = api() else {
            return false;
        };
        unsafe {
            let application_pointer: *mut gtk::ffi::GtkApplicationWindow =
                gtk_window.to_glib_none().0;
            let pointer = application_pointer.cast::<gtk::ffi::GtkWindow>();
            if (api.is_layer_window)(pointer) == 0 {
                return false;
            }
            (api.set_layer)(
                pointer,
                if active {
                    1
                } else if show_over_fullscreen {
                    3
                } else {
                    2
                },
            );
        }
        true
    }

    pub fn move_to(window: &WebviewWindow, x: i32, y: i32, monitor_id: Option<&str>) -> bool {
        if std::env::var("LUME_LINUX_BACKEND").ok().as_deref() == Some("xwayland-fallback") {
            let Ok(gtk_window) = window.gtk_window() else {
                return false;
            };
            let monitors = window.available_monitors().unwrap_or_default();
            let primary = window.primary_monitor().ok().flatten();
            let Some(monitor) = super::select_monitor(&monitors, primary, monitor_id) else {
                return false;
            };
            // GTK places windows in logical pixels; the monitor and the Orb use physical ones.
            let scale = f64::from(gtk_window.scale_factor().max(1));
            let target_x = (f64::from(monitor.position().x + x) / scale).round() as i32;
            let target_y = (f64::from(monitor.position().y + y) / scale).round() as i32;
            gtk_window.move_(target_x, target_y);
            return true;
        }
        if std::env::var("XDG_SESSION_TYPE").ok().as_deref() != Some("wayland") {
            return false;
        }
        let Some(api) = api() else {
            return false;
        };
        let Ok(gtk_window) = window.gtk_window() else {
            return false;
        };
        unsafe {
            let application_pointer: *mut gtk::ffi::GtkApplicationWindow =
                gtk_window.to_glib_none().0;
            let pointer = application_pointer.cast::<gtk::ffi::GtkWindow>();
            if (api.is_layer_window)(pointer) == 0 {
                return false;
            }
            if carry::holds(window.label(), (x, y)) {
                return true;
            }
            if let Some(scale) = cached_layer_scale(window, monitor_id) {
                (api.set_margin)(pointer, 0, (f64::from(x) / scale).round() as i32);
                (api.set_margin)(pointer, 2, (f64::from(y) / scale).round() as i32);
                remember_layer_position(window, x, y);
                return true;
            }
            if let Some(display) = gtk::gdk::Display::default() {
                let selected_index = monitor_index(window, monitor_id);
                let monitor = selected_index
                    .and_then(|index| display.monitor(index as i32))
                    .or_else(|| display.primary_monitor())
                    .or_else(|| display.monitor(0));
                if let Some(monitor) = monitor {
                    (api.set_monitor)(pointer, monitor.to_glib_none().0);
                    let scale = f64::from(monitor.scale_factor()).max(1.0);
                    remember_layer_monitor(window, monitor_id, scale);
                    (api.set_margin)(pointer, 0, (f64::from(x) / scale).round() as i32);
                    (api.set_margin)(pointer, 2, (f64::from(y) / scale).round() as i32);
                    remember_layer_position(window, x, y);
                    return true;
                }
            }
            let scale = window.scale_factor().unwrap_or(1.0).max(1.0);
            (api.set_margin)(pointer, 0, (f64::from(x) / scale).round() as i32);
            (api.set_margin)(pointer, 2, (f64::from(y) / scale).round() as i32);
            remember_layer_position(window, x, y);
        }
        true
    }
    pub fn x11_foreground_is_fullscreen() -> Option<bool> {
        let api = x11_api()?;
        let api = api.lock().ok()?;
        unsafe {
            let root = (api.functions.XDefaultRootWindow)(api.display);
            let active_atom = (api.functions.XInternAtom)(
                api.display,
                c"_NET_ACTIVE_WINDOW".as_ptr(),
                xlib::False,
            );
            let state_atom = (api.functions.XInternAtom)(
                api.display,
                c"_NET_WM_STATE".as_ptr(),
                xlib::False,
            );
            let fullscreen_atom = (api.functions.XInternAtom)(
                api.display,
                c"_NET_WM_STATE_FULLSCREEN".as_ptr(),
                xlib::False,
            );
            if active_atom == 0 || state_atom == 0 || fullscreen_atom == 0 {
                return None;
            }
            let mut actual_type = 0;
            let mut actual_format = 0;
            let mut item_count = 0;
            let mut bytes_after = 0;
            let mut prop = std::ptr::null_mut();
            let status = (api.functions.XGetWindowProperty)(
                api.display,
                root,
                active_atom,
                0,
                1,
                xlib::False,
                xlib::XA_WINDOW,
                &mut actual_type,
                &mut actual_format,
                &mut item_count,
                &mut bytes_after,
                &mut prop,
            );
            if status != xlib::Success as i32 || prop.is_null() {
                if !prop.is_null() {
                    (api.functions.XFree)(prop.cast());
                }
                return None;
            }
            let active_window = if actual_format == 32 && item_count >= 1 {
                *(prop as *const std::ffi::c_ulong)
            } else {
                0
            };
            (api.functions.XFree)(prop.cast());
            if active_window == 0 {
                return Some(false);
            }

            let mut state_type = 0;
            let mut state_format = 0;
            let mut state_count = 0;
            let mut state_after = 0;
            let mut state_prop = std::ptr::null_mut();
            let state_status = (api.functions.XGetWindowProperty)(
                api.display,
                active_window,
                state_atom,
                0,
                32,
                xlib::False,
                xlib::XA_ATOM,
                &mut state_type,
                &mut state_format,
                &mut state_count,
                &mut state_after,
                &mut state_prop,
            );
            if state_status != xlib::Success as i32 || state_prop.is_null() {
                if !state_prop.is_null() {
                    (api.functions.XFree)(state_prop.cast());
                }
                return Some(false);
            }
            let is_fullscreen = if state_format == 32 && state_count > 0 {
                let atoms = std::slice::from_raw_parts(
                    state_prop as *const std::ffi::c_ulong,
                    state_count as usize,
                );
                atoms.contains(&fullscreen_atom)
            } else {
                false
            };
            (api.functions.XFree)(state_prop.cast());
            Some(is_fullscreen)
        }
    }

    pub fn uses_x11_window_coordinates() -> bool {
        let session_is_x11 = std::env::var("XDG_SESSION_TYPE").ok().as_deref() == Some("x11");
        let lume_uses_xwayland =
            std::env::var("LUME_LINUX_BACKEND").ok().as_deref() == Some("xwayland-fallback");
        session_is_x11 || lume_uses_xwayland
    }
}

#[derive(Clone, Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LayerDragConfig {
    pub origin_x: i32,
    pub origin_y: i32,
    pub grab_x: f64,
    pub grab_y: f64,
    pub min_x: i32,
    pub max_x: i32,
    pub min_y: i32,
    pub max_y: i32,
    pub monitor_id: Option<String>,
    /// The closed Orb is carried; the open panel moves its own window.
    #[serde(default)]
    pub compact: bool,
}

#[derive(Clone, Copy, Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub struct LayerDragMovePayload {
    pub x: i32,
    pub y: i32,
}

#[derive(Clone, Copy, Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub struct LayerDragEndPayload {
    pub x: i32,
    pub y: i32,
    pub moved: bool,
    pub cancelled: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LayerDragBounds {
    pub min_left: i32,
    pub max_left: i32,
    pub min_top: i32,
    pub max_top: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayerDragStep {
    Ignore,
    Move {
        left: i32,
        top: i32,
        started_now: bool,
    },
}

/// Wayland `zwlr_layer_surface_v1` drag state machine.
///
/// On native Wayland (such as COSMIC), `wl_pointer::motion` only delivers
/// surface-local coordinates relative to the moving layer surface. Computing
/// `origin + (screenX - startX)` therefore teleports the surface back toward
/// its origin whenever the compositor moves the surface under the cursor.
/// Instead, this controller tracks the last compositor-committed logical margin
/// and gates each step behind a Wayland compositor sync barrier so every motion
/// event is resolved against the exact margin the compositor used to compute it.
#[derive(Clone, Debug)]
pub struct LayerDragController {
    grab_x: f64,
    grab_y: f64,
    origin_left: i32,
    origin_top: i32,
    committed_left: i32,
    committed_top: i32,
    pending_target: Option<(i32, i32)>,
    bounds: LayerDragBounds,
    scale: f64,
    moved: bool,
    threshold: f64,
}

impl LayerDragController {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        origin_x_phys: i32,
        origin_y_phys: i32,
        grab_x: f64,
        grab_y: f64,
        min_x_phys: i32,
        max_x_phys: i32,
        min_y_phys: i32,
        max_y_phys: i32,
        scale: f64,
    ) -> Self {
        let scale = scale.max(1.0);
        let to_logical = |value: i32| (f64::from(value) / scale).round() as i32;
        let min_left = to_logical(min_x_phys).max(0);
        let max_left = to_logical(max_x_phys).max(min_left);
        let min_top = to_logical(min_y_phys).max(0);
        let max_top = to_logical(max_y_phys).max(min_top);
        let origin_left = to_logical(origin_x_phys).clamp(min_left, max_left);
        let origin_top = to_logical(origin_y_phys).clamp(min_top, max_top);
        Self {
            grab_x,
            grab_y,
            origin_left,
            origin_top,
            committed_left: origin_left,
            committed_top: origin_top,
            pending_target: None,
            bounds: LayerDragBounds {
                min_left,
                max_left,
                min_top,
                max_top,
            },
            scale,
            moved: false,
            threshold: 3.0,
        }
    }

    pub fn physical_from_logical(left: i32, top: i32, scale: f64) -> (i32, i32) {
        let scale = scale.max(1.0);
        (
            (f64::from(left) * scale).round() as i32,
            (f64::from(top) * scale).round() as i32,
        )
    }

    pub fn moved(&self) -> bool {
        self.moved
    }

    pub fn scale(&self) -> f64 {
        self.scale
    }

    pub fn has_pending_commit(&self) -> bool {
        self.pending_target.is_some()
    }

    pub fn origin_logical(&self) -> (i32, i32) {
        (self.origin_left, self.origin_top)
    }

    pub fn committed_logical(&self) -> (i32, i32) {
        (self.committed_left, self.committed_top)
    }

    pub fn on_motion(&mut self, surf_x: f64, surf_y: f64) -> LayerDragStep {
        if self.pending_target.is_some() {
            return LayerDragStep::Ignore;
        }
        let dx = surf_x - self.grab_x;
        let dy = surf_y - self.grab_y;
        if !self.moved && dx.hypot(dy) < self.threshold {
            return LayerDragStep::Ignore;
        }
        let next_left = (self.committed_left + dx.round() as i32)
            .clamp(self.bounds.min_left, self.bounds.max_left);
        let next_top = (self.committed_top + dy.round() as i32)
            .clamp(self.bounds.min_top, self.bounds.max_top);
        let started_now = !self.moved;
        self.moved = true;
        if next_left == self.committed_left && next_top == self.committed_top {
            if started_now {
                return LayerDragStep::Move {
                    left: next_left,
                    top: next_top,
                    started_now: true,
                };
            }
            return LayerDragStep::Ignore;
        }
        self.pending_target = Some((next_left, next_top));
        LayerDragStep::Move {
            left: next_left,
            top: next_top,
            started_now,
        }
    }

    pub fn acknowledge_commit(&mut self) {
        if let Some((left, top)) = self.pending_target.take() {
            self.committed_left = left;
            self.committed_top = top;
        }
    }

    pub fn finish(&mut self, release_coords: Option<(f64, f64)>) -> (bool, i32, i32) {
        if let Some((left, top)) = self.pending_target.take() {
            self.committed_left = left;
            self.committed_top = top;
        } else if self.moved {
            if let Some((rx, ry)) = release_coords {
                let dx = (rx - self.grab_x).round() as i32;
                let dy = (ry - self.grab_y).round() as i32;
                self.committed_left = (self.committed_left + dx)
                    .clamp(self.bounds.min_left, self.bounds.max_left);
                self.committed_top = (self.committed_top + dy)
                    .clamp(self.bounds.min_top, self.bounds.max_top);
            }
        }
        let (x, y) =
            Self::physical_from_logical(self.committed_left, self.committed_top, self.scale);
        (self.moved, x, y)
    }

    pub fn cancel(&self) -> (bool, i32, i32) {
        let (x, y) = Self::physical_from_logical(self.origin_left, self.origin_top, self.scale);
        (self.moved, x, y)
    }
}

pub fn is_layer_window_label(label: &str) -> bool {
    #[cfg(target_os = "linux")]
    {
        linux::is_layer_window_label(label)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = label;
        false
    }
}

pub fn begin_layer_drag(window: &tauri::WebviewWindow, config: LayerDragConfig) -> bool {
    #[cfg(target_os = "linux")]
    {
        if linux::uses_x11_window_coordinates() {
            return linux::begin_x11_drag(window, config);
        }
        if config.compact {
            return linux::begin_carry(window, &[], config, true);
        }
        linux::begin_layer_drag(window, config)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (window, config);
        false
    }
}

/// Carries a terminal, and the ones joined to it, with the pointer. False where windows are not
/// placed by Lume's own layer, and the page moves them itself.
pub fn begin_terminal_carry(
    window: &tauri::WebviewWindow,
    others: &[tauri::WebviewWindow],
    config: LayerDragConfig,
) -> bool {
    #[cfg(target_os = "linux")]
    {
        linux::begin_carry(window, others, config, false)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (window, others, config);
        false
    }
}

/// The carried terminal was told where it lands.
pub fn land_terminal_carry(label: &str) {
    #[cfg(target_os = "linux")]
    linux::land_carry(label);
    #[cfg(not(target_os = "linux"))]
    let _ = label;
}

#[derive(Clone, Copy, Debug)]
pub struct XwaylandDragTarget {
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    client: u64,
}

pub fn position(window: &tauri::WebviewWindow) -> Option<(i32, i32)> {
    #[cfg(target_os = "linux")]
    {
        if let Some(position) = linux::layer_position(window) {
            return Some(position);
        }
        if !linux::uses_x11_window_coordinates() {
            return None;
        }
    }
    let position = window.outer_position().ok()?;
    let origin = window
        .current_monitor()
        .ok()
        .flatten()
        .map(|monitor| *monitor.position())
        .unwrap_or_default();
    // Match move_to's monitor-relative coordinates on secondary displays.
    Some((position.x - origin.x, position.y - origin.y))
}

pub fn forget_window(label: &str) {
    #[cfg(target_os = "linux")]
    linux::forget_window(label);
    #[cfg(not(target_os = "linux"))]
    let _ = label;
}

pub fn xwayland_drag_target(window: &tauri::WebviewWindow) -> Option<XwaylandDragTarget> {
    #[cfg(target_os = "linux")]
    {
        linux::xwayland_drag_target(window)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = window;
        None
    }
}

pub fn xwayland_pointer_snapshot_target(
    target: XwaylandDragTarget,
) -> Option<(bool, i32, i32, i32, i32)> {
    #[cfg(target_os = "linux")]
    {
        linux::xwayland_pointer_snapshot_target(target)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = target;
        None
    }
}

pub fn drag_snapshot(window: &tauri::WebviewWindow) -> Option<(bool, i32, i32)> {
    #[cfg(target_os = "linux")]
    {
        linux::drag_snapshot(window)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = window;
        None
    }
}

pub fn monitor_work_area(
    window: &tauri::WebviewWindow,
    monitor_id: Option<&str>,
) -> Option<(i32, i32, u32, u32)> {
    #[cfg(target_os = "linux")]
    {
        linux::monitor_work_area(window, monitor_id)
    }
    #[cfg(target_os = "macos")]
    {
        // Tauri converts NSScreen.visibleFrame to physical desktop coordinates,
        // accounting for the Dock, menu bar and display scale.
        let monitors = window.available_monitors().ok()?;
        let monitor = select_monitor(
            &monitors,
            window.primary_monitor().ok().flatten(),
            monitor_id,
        )?;
        let area = monitor.work_area();
        Some((
            area.position.x,
            area.position.y,
            area.size.width,
            area.size.height,
        ))
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        let _ = (window, monitor_id);
        None
    }
}

/// The Orb is sized in native pixels, but WebKitGTK lays the page out at `window / (Xft DPI / 96)`
/// (GNOME's text scaling), so the page ended up taller than the window and the panel was cut.
/// Zooming the page out by the same factor makes one CSS pixel one window pixel again.
pub fn neutralize_text_scaling(window: &tauri::WebviewWindow) {
    #[cfg(target_os = "linux")]
    {
        use gtk::prelude::GtkSettingsExt;
        let Some(settings) = gtk::Settings::default() else {
            return;
        };
        let dpi = settings.gtk_xft_dpi();
        if dpi <= 0 {
            return;
        }
        let factor = f64::from(dpi) / 1024.0 / 96.0;
        if (factor - 1.0).abs() > 0.01 {
            let _ = window.set_zoom(1.0 / factor);
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = window;
    }
}

/// Whether the window was asked to take keyboard focus the way a window manager accepts.
/// Only the XWayland fallback needs it; elsewhere the ordinary focus request is enough.
pub fn activate_window(window: &tauri::WebviewWindow) -> bool {
    #[cfg(target_os = "linux")]
    {
        linux::activate_xwayland_window(window)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = window;
        false
    }
}

pub fn resize_surface(
    window: &tauri::WebviewWindow,
    width: i32,
    height: i32,
) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    {
        linux::resize_surface(window, width, height)
            .then_some(())
            .ok_or_else(|| "A superfície do Lume não aceitou o redimensionamento".to_string())
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (window, width, height);
        Ok(())
    }
}

pub fn set_terminal_docked_shape(
    window: &tauri::WebviewWindow,
    width: i32,
    height: i32,
    docked: bool,
) {
    #[cfg(target_os = "linux")]
    {
        let _ = linux::set_terminal_docked_shape(window, width, height, docked);
    }
    #[cfg(not(target_os = "linux"))]
    let _ = (window, width, height, docked);
}

pub(crate) fn monitor_identifier(monitors: &[tauri::Monitor], monitor: &tauri::Monitor) -> String {
    let index = monitors
        .iter()
        .position(|candidate| {
            candidate.position() == monitor.position()
                && candidate.size() == monitor.size()
                && candidate.name() == monitor.name()
        })
        .unwrap_or(0);
    format!(
        "{index}:{}",
        monitor.name().map(String::as_str).unwrap_or_default()
    )
}

pub(crate) fn select_monitor(
    monitors: &[tauri::Monitor],
    primary: Option<tauri::Monitor>,
    monitor_id: Option<&str>,
) -> Option<tauri::Monitor> {
    if let Some(id) = monitor_id {
        if let Some((index, expected_name)) = id.split_once(':') {
            if let Ok(index) = index.parse::<usize>() {
                if let Some(monitor) = monitors.get(index) {
                    let actual_name = monitor.name().map(String::as_str).unwrap_or("");
                    if expected_name.is_empty() || expected_name == actual_name {
                        return Some(monitor.clone());
                    }
                }
            }
        }
        if let Some(monitor) = monitors
            .iter()
            .find(|monitor| monitor.name().is_some_and(|name| name == id))
        {
            return Some(monitor.clone());
        }
    }
    primary
        .or_else(|| {
            monitors
                .iter()
                .find(|monitor| monitor.position().x == 0)
                .cloned()
        })
        .or_else(|| monitors.first().cloned())
}

pub fn configure(
    window: &tauri::WebviewWindow,
    show_over_fullscreen: bool,
    monitor_id: Option<&str>,
    position_x: Option<i32>,
    position_y: Option<i32>,
) -> bool {
    #[cfg(target_os = "linux")]
    {
        linux::configure(
            window,
            show_over_fullscreen,
            monitor_id,
            position_x,
            position_y,
        )
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (
            window,
            show_over_fullscreen,
            monitor_id,
            position_x,
            position_y,
        );
        false
    }
}

pub fn configure_terminal(
    window: &tauri::WebviewWindow,
    show_over_fullscreen: bool,
    monitor_id: Option<&str>,
    position_x: i32,
    position_y: i32,
) -> bool {
    #[cfg(target_os = "linux")]
    {
        linux::configure_terminal(
            window,
            show_over_fullscreen,
            monitor_id,
            position_x,
            position_y,
        )
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (
            window,
            show_over_fullscreen,
            monitor_id,
            position_x,
            position_y,
        );
        false
    }
}

pub fn configure_workflow_editor(
    window: &tauri::WebviewWindow,
    monitor_id: Option<&str>,
    position_x: i32,
    position_y: i32,
) -> bool {
    #[cfg(target_os = "linux")]
    {
        linux::configure_workflow_editor(window, monitor_id, position_x, position_y)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (window, monitor_id, position_x, position_y);
        false
    }
}

#[allow(clippy::too_many_arguments)]
pub fn show_workflow_connectors(
    reference: &tauri::WebviewWindow,
    label: &str,
    monitor_id: Option<&str>,
    bridge_x: i32,
    bridge_y: i32,
    bridge_width: i32,
    bridge_height: i32,
    vertical: bool,
    margin: i32,
) -> bool {
    #[cfg(target_os = "linux")]
    {
        linux::show_workflow_connectors(
            reference,
            label,
            monitor_id,
            bridge_x,
            bridge_y,
            bridge_width,
            bridge_height,
            vertical,
            margin,
        )
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (
            reference,
            label,
            monitor_id,
            bridge_x,
            bridge_y,
            bridge_width,
            bridge_height,
            vertical,
            margin,
        );
        false
    }
}

pub fn reveal_workflow_connectors(label: &str) {
    #[cfg(target_os = "linux")]
    linux::reveal_workflow_connectors(label);
    #[cfg(not(target_os = "linux"))]
    let _ = label;
}

pub fn hide_workflow_connectors(label: &str) {
    #[cfg(target_os = "linux")]
    linux::hide_workflow_connectors(label);
    #[cfg(not(target_os = "linux"))]
    let _ = label;
}

static NATIVE_DIALOG_COUNT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

pub fn set_native_dialog_active(active: bool) -> bool {
    use std::sync::atomic::Ordering;
    if active {
        return NATIVE_DIALOG_COUNT.fetch_add(1, Ordering::AcqRel) == 0;
    }
    loop {
        let current = NATIVE_DIALOG_COUNT.load(Ordering::Acquire);
        if current == 0 {
            return false;
        }
        if NATIVE_DIALOG_COUNT
            .compare_exchange(current, current - 1, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
        {
            return current == 1;
        }
    }
}

fn native_dialog_active() -> bool {
    NATIVE_DIALOG_COUNT.load(std::sync::atomic::Ordering::Acquire) > 0
}

pub fn set_file_dialog_active(
    window: &tauri::WebviewWindow,
    active: bool,
    show_over_fullscreen: bool,
) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    if linux::set_file_dialog_active(window, active, show_over_fullscreen) {
        return Ok(());
    }
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    let topmost = !active && (show_over_fullscreen || !foreground_is_fullscreen().unwrap_or(false));
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let topmost = !active;
    if let Ok(mut map) = last_overlay_topmost().lock() {
        map.insert(window.label().to_string(), topmost);
    }
    window
        .set_always_on_top(topmost)
        .map_err(|error| error.to_string())
}

pub fn default_position(
    window: &tauri::WebviewWindow,
    monitor_id: Option<&str>,
) -> Result<(i32, i32), String> {
    let monitors = window
        .available_monitors()
        .map_err(|error| error.to_string())?;
    let primary = window
        .primary_monitor()
        .map_err(|error| error.to_string())?;
    let monitor = select_monitor(&monitors, primary, monitor_id)
        .ok_or_else(|| "Nenhum monitor disponível".to_string())?;
    let window_size = window.outer_size().map_err(|error| error.to_string())?;
    let scale = monitor.scale_factor().max(1.0);
    let x = (i64::from(monitor.size().width) - i64::from(window_size.width))
        .div_euclid(2)
        .max(0) as i32;
    let top_inset = if cfg!(target_os = "linux") { 44 } else { 12 };
    let y = (f64::from(top_inset) * scale).round() as i32;
    Ok((x, y))
}

pub fn move_to(
    window: &tauri::WebviewWindow,
    x: i32,
    y: i32,
    monitor_id: Option<&str>,
) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    if linux::move_to(window, x, y, monitor_id) {
        return Ok(());
    }

    let monitors = window
        .available_monitors()
        .map_err(|error| error.to_string())?;
    let primary = window
        .primary_monitor()
        .map_err(|error| error.to_string())?;
    let monitor = select_monitor(&monitors, primary, monitor_id);
    let Some(monitor) = monitor else {
        return Err("Nenhum monitor disponível".into());
    };
    window
        .set_position(tauri::PhysicalPosition::new(
            monitor.position().x + x,
            monitor.position().y + y,
        ))
        .map_err(|error| error.to_string())
}

pub fn start_fullscreen_guard(
    state: crate::state::AppState,
    app: tauri::AppHandle,
) -> Result<(), String> {
    std::thread::Builder::new()
        .name("lume-fullscreen-guard".into())
        .spawn(move || loop {
            #[cfg(target_os = "macos")]
            {
                // AppKit must be sampled on the UI thread. The system options
                // describe the active application, including other apps.
                let sample_state = state.clone();
                let sample_app = app.clone();
                let _ = app.run_on_main_thread(move || {
                    update_fullscreen_visibility(&sample_state, &sample_app);
                });
            }
            #[cfg(not(target_os = "macos"))]
            update_fullscreen_visibility(&state, &app);
            std::thread::sleep(std::time::Duration::from_millis(900));
        })
        .map_err(|error| error.to_string())?;
    Ok(())
}

static LAST_OVERLAY_TOPMOST: std::sync::OnceLock<
    std::sync::Mutex<std::collections::HashMap<String, bool>>,
> = std::sync::OnceLock::new();

fn last_overlay_topmost() -> &'static std::sync::Mutex<std::collections::HashMap<String, bool>> {
    LAST_OVERLAY_TOPMOST.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

fn update_fullscreen_visibility(state: &crate::state::AppState, app: &tauri::AppHandle) {
    let show_over_fullscreen = state
        .preferences()
        .map(|preferences| preferences.show_over_fullscreen)
        .unwrap_or(false);
    if let Some(fullscreen) = foreground_is_fullscreen() {
        let topmost = !native_dialog_active() && (show_over_fullscreen || !fullscreen);
        let windows = tauri::Manager::webview_windows(app);
        let mut cache = last_overlay_topmost().lock().ok();
        if let Some(map) = cache.as_mut() {
            map.retain(|label, _| windows.contains_key(label));
        }
        for (label, window) in windows {
            if is_overlay_window_label(&label) {
                let already_applied = cache
                    .as_ref()
                    .and_then(|map| map.get(&label).copied())
                    == Some(topmost);
                if already_applied {
                    continue;
                }
                if window.set_always_on_top(topmost).is_ok() {
                    if let Some(map) = cache.as_mut() {
                        map.insert(label, topmost);
                    }
                }
            }
        }
    }
}

/// The Orb, mini terminals and workflow connectors float with the user; the
/// Workspace window is an ordinary window.
pub fn is_overlay_window_label(label: &str) -> bool {
    label == "main" || label.starts_with("terminal-") || label.starts_with("workflow-bridge-")
}

/// Lets an overlay window follow the user across Spaces. Native fullscreen apps
/// get a Space of their own, so the overlay only enters it as a full screen
/// auxiliary window when `show_over_fullscreen` is on. No-op off macOS.
pub fn apply_spaces_behavior(window: &tauri::WebviewWindow, show_over_fullscreen: bool) {
    #[cfg(target_os = "macos")]
    {
        let target = window.clone();
        let _ = window.run_on_main_thread(move || {
            use objc2_app_kit::NSWindow;
            let Ok(pointer) = target.ns_window() else {
                return;
            };
            // SAFETY: Tauri hands out the live NSWindow of this webview window,
            // and AppKit is only touched here on the main thread.
            let Some(ns_window) = (unsafe { pointer.cast::<NSWindow>().as_ref() }) else {
                return;
            };
            let behavior =
                spaces_collection_behavior(ns_window.collectionBehavior(), show_over_fullscreen);
            ns_window.setCollectionBehavior(behavior);
        });
    }
    #[cfg(not(target_os = "macos"))]
    let _ = (window, show_over_fullscreen);
}

/// Applies the Spaces behavior to every overlay window currently open.
pub fn apply_spaces_behavior_to_all(app: &tauri::AppHandle, show_over_fullscreen: bool) {
    for (label, window) in tauri::Manager::webview_windows(app) {
        if is_overlay_window_label(&label) {
            apply_spaces_behavior(&window, show_over_fullscreen);
        }
    }
}

#[cfg(target_os = "macos")]
fn spaces_collection_behavior(
    current: objc2_app_kit::NSWindowCollectionBehavior,
    show_over_fullscreen: bool,
) -> objc2_app_kit::NSWindowCollectionBehavior {
    use objc2_app_kit::NSWindowCollectionBehavior as Behavior;
    // AppKit raises if CanJoinAllSpaces is combined with MoveToActiveSpace, or
    // if a window carries more than one full screen role.
    let mut behavior = (current - Behavior::MoveToActiveSpace) | Behavior::CanJoinAllSpaces;
    if show_over_fullscreen {
        behavior -= Behavior::FullScreenPrimary | Behavior::FullScreenNone;
        behavior |= Behavior::FullScreenAuxiliary;
    } else {
        behavior -= Behavior::FullScreenAuxiliary;
    }
    behavior
}

/// Native fullscreen sets `FullScreen`; presentations, games and players that
/// cover the screen in place hide the Dock or menu bar, or lock app switching.
/// Auto-hiding alone is not fullscreen.
#[cfg(target_os = "macos")]
fn presentation_is_fullscreen(options: objc2_app_kit::NSApplicationPresentationOptions) -> bool {
    use objc2_app_kit::NSApplicationPresentationOptions as Options;
    options.intersects(
        Options::FullScreen
            | Options::HideDock
            | Options::HideMenuBar
            | Options::DisableProcessSwitching,
    )
}

#[cfg(target_os = "macos")]
static MACOS_FULLSCREEN_STATE: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

#[cfg(target_os = "macos")]
fn foreground_is_fullscreen() -> Option<bool> {
    use objc2::MainThreadMarker;
    use objc2_app_kit::NSApplication;
    use std::sync::atomic::Ordering;

    if let Some(main_thread) = MainThreadMarker::new() {
        let application = NSApplication::sharedApplication(main_thread);
        let fullscreen = presentation_is_fullscreen(application.currentSystemPresentationOptions());
        MACOS_FULLSCREEN_STATE.store(if fullscreen { 2 } else { 1 }, Ordering::Release);
        return Some(fullscreen);
    }
    // File-dialog commands may run outside the UI thread; reuse the last
    // sample rather than calling AppKit there.
    match MACOS_FULLSCREEN_STATE.load(Ordering::Acquire) {
        1 => Some(false),
        2 => Some(true),
        _ => None,
    }
}

#[cfg(target_os = "windows")]
fn foreground_is_fullscreen() -> Option<bool> {
    use windows_sys::Win32::{
        Foundation::RECT,
        Graphics::Gdi::{
            GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
        },
        UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowRect},
    };
    unsafe {
        let window = GetForegroundWindow();
        if window.is_null() {
            return None;
        }
        let mut window_rect = RECT::default();
        if GetWindowRect(window, &mut window_rect) == 0 {
            return None;
        }
        let monitor = MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            rcMonitor: RECT::default(),
            rcWork: RECT::default(),
            dwFlags: 0,
        };
        if GetMonitorInfoW(monitor, &mut info) == 0 {
            return None;
        }
        Some(
            window_rect.left <= info.rcMonitor.left
                && window_rect.top <= info.rcMonitor.top
                && window_rect.right >= info.rcMonitor.right
                && window_rect.bottom >= info.rcMonitor.bottom,
        )
    }
}

#[cfg(target_os = "linux")]
fn foreground_is_fullscreen() -> Option<bool> {
    if !linux::uses_x11_window_coordinates() || std::env::var_os("DISPLAY").is_none() {
        return None;
    }
    linux::x11_foreground_is_fullscreen()
}

#[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
fn foreground_is_fullscreen() -> Option<bool> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overlay_labels_cover_orb_terminals_and_bridges_only() {
        assert!(is_overlay_window_label("main"));
        assert!(is_overlay_window_label("terminal-abc"));
        assert!(is_overlay_window_label("workflow-bridge-abc-right"));
        assert!(!is_overlay_window_label("workspace"));
        assert!(!is_overlay_window_label("workspace-abc"));
        assert!(!is_overlay_window_label("mainframe"));
    }

    #[test]
    fn layer_drag_tracks_cursor_right_and_left_without_teleporting() {
        // Simulate a 1920x1080 Wayland output with the 78x44 Orb starting at (900, 44).
        // The user grabs the Orb at surface-local (40, 22), i.e. global cursor (940, 66).
        let mut controller = LayerDragController::new(900, 44, 40.0, 22.0, 0, 1842, 0, 1036, 1.0);
        let mut compositor_x = 900;
        let mut compositor_y = 44;

        // Drag smoothly rightward to global cursor x = 1340 (+400px right), then back left to 540.
        for global_x in [960, 1040, 1180, 1340, 1200, 900, 540] {
            let surf_x = f64::from(global_x - compositor_x);
            let surf_y = f64::from(66 - compositor_y);
            match controller.on_motion(surf_x, surf_y) {
                LayerDragStep::Move { left, top, .. } => {
                    assert_eq!(
                        left,
                        global_x - 40,
                        "Orb must track the cursor 1:1 without teleporting back toward origin"
                    );
                    assert_eq!(top, 44);
                    // Simulate stale pre-commit motion events arriving before compositor ack.
                    assert_eq!(
                        controller.on_motion(surf_x + 5.0, surf_y),
                        LayerDragStep::Ignore,
                        "stale events before compositor commit must not double-count delta"
                    );
                    compositor_x = left;
                    compositor_y = top;
                    controller.acknowledge_commit();
                }
                LayerDragStep::Ignore => panic!("expected move for global_x={global_x}"),
            }
        }

        let (moved, final_x, final_y) = controller.finish(Some((40.0, 22.0)));
        assert!(moved);
        assert_eq!((final_x, final_y), (500, 44));
    }

    #[test]
    fn layer_drag_preserves_clicks_below_threshold_and_supports_hidpi_and_cancel() {
        let mut click = LayerDragController::new(1800, 88, 39.0, 22.0, 0, 3684, 0, 2072, 2.0);
        assert_eq!(click.on_motion(40.5, 22.5), LayerDragStep::Ignore);
        assert_eq!(click.finish(Some((40.5, 22.5))), (false, 1800, 88));

        // HiDPI scale=2: origin physical (1800, 88) -> logical (900, 44).
        let mut hidpi = LayerDragController::new(1800, 88, 40.0, 22.0, 0, 3684, 0, 2072, 2.0);
        assert_eq!(
            hidpi.on_motion(90.0, 72.0),
            LayerDragStep::Move {
                left: 950,
                top: 94,
                started_now: true,
            }
        );
        hidpi.acknowledge_commit();
        // Cancel restores exact physical origin.
        assert_eq!(hidpi.cancel(), (true, 1800, 88));

        // Clamping against the left edge must not get stuck with pending commit.
        let mut clamped = LayerDragController::new(0, 44, 40.0, 22.0, 0, 1842, 0, 1036, 1.0);
        assert_eq!(
            clamped.on_motion(-10.0, 22.0),
            LayerDragStep::Move {
                left: 0,
                top: 44,
                started_now: true,
            }
        );
        assert!(!clamped.has_pending_commit());
        assert_eq!(clamped.on_motion(-20.0, 22.0), LayerDragStep::Ignore);
        // Pulling right away from the clamped edge moves immediately without needing an ack.
        assert_eq!(
            clamped.on_motion(80.0, 22.0),
            LayerDragStep::Move {
                left: 40,
                top: 44,
                started_now: false,
            }
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn the_orb_window_type_can_be_chosen_to_compare_desktops() {
        use gtk::gdk::WindowTypeHint;
        assert_eq!(
            super::linux::orb_window_type(None),
            WindowTypeHint::Utility,
            "the default"
        );
        assert_eq!(
            super::linux::orb_window_type(Some("dock")),
            WindowTypeHint::Dock
        );
        assert_eq!(
            super::linux::orb_window_type(Some(" Normal ")),
            WindowTypeHint::Normal
        );
        assert_eq!(
            super::linux::orb_window_type(Some("utility")),
            WindowTypeHint::Utility
        );
        assert_eq!(
            super::linux::orb_window_type(Some("nonsense")),
            WindowTypeHint::Utility,
            "unknown falls back"
        );
    }

    #[cfg(target_os = "macos")]
    mod macos {
        use super::super::*;
        use objc2_app_kit::{
            NSApplicationPresentationOptions as Options, NSWindowCollectionBehavior as Behavior,
        };

        #[test]
        fn overlay_joins_all_spaces_without_fullscreen_auxiliary_by_default() {
            let behavior = spaces_collection_behavior(Behavior::Default, false);
            assert!(behavior.contains(Behavior::CanJoinAllSpaces));
            assert!(!behavior.contains(Behavior::FullScreenAuxiliary));
        }

        #[test]
        fn overlay_becomes_fullscreen_auxiliary_when_shown_over_fullscreen() {
            let behavior = spaces_collection_behavior(Behavior::FullScreenPrimary, true);
            assert!(behavior.contains(Behavior::CanJoinAllSpaces | Behavior::FullScreenAuxiliary));
            // AppKit rejects more than one full screen role on the same window.
            assert!(!behavior.intersects(Behavior::FullScreenPrimary | Behavior::FullScreenNone));
        }

        #[test]
        fn turning_show_over_fullscreen_off_drops_fullscreen_auxiliary() {
            let current = Behavior::CanJoinAllSpaces | Behavior::FullScreenAuxiliary;
            let behavior = spaces_collection_behavior(current, false);
            assert_eq!(behavior, Behavior::CanJoinAllSpaces);
        }

        #[test]
        fn joining_all_spaces_clears_move_to_active_space_and_keeps_unrelated_flags() {
            let current = Behavior::MoveToActiveSpace | Behavior::IgnoresCycle;
            let behavior = spaces_collection_behavior(current, false);
            // AppKit raises when CanJoinAllSpaces and MoveToActiveSpace are combined.
            assert!(!behavior.contains(Behavior::MoveToActiveSpace));
            assert!(behavior.contains(Behavior::IgnoresCycle | Behavior::CanJoinAllSpaces));
        }

        #[test]
        fn native_and_in_place_fullscreen_both_count_as_fullscreen() {
            for options in [
                Options::FullScreen | Options::AutoHideMenuBar | Options::AutoHideDock,
                Options::HideDock | Options::HideMenuBar,
                Options::HideDock,
                Options::HideMenuBar,
                Options::DisableProcessSwitching,
            ] {
                assert!(presentation_is_fullscreen(options), "{options:?}");
            }
        }

        #[test]
        fn ordinary_and_auto_hide_presentations_are_not_fullscreen() {
            for options in [
                Options::Default,
                Options::AutoHideDock,
                Options::AutoHideMenuBar | Options::AutoHideDock,
            ] {
                assert!(!presentation_is_fullscreen(options), "{options:?}");
            }
        }
    }
}
