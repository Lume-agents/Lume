//! Carries layer-shell windows along with the pointer.
//!
//! A Wayland client only learns where the pointer is relative to its own window. While a button is
//! held, COSMIC measures from where the window is now as long as the pointer is over it, and from
//! where it was the last time the pointer was over it otherwise. A window that moves itself cannot
//! tell which of the two it got: a small one dragged fast leaves the pointer, adds its own movement
//! again at each step, and flies away.
//!
//! So the windows stay where they are, unseen, and the pointer's positions keep one meaning. What
//! moves is their picture, painted on a layer over the whole monitor. They take its place at the end.

use std::{
    cell::{Cell, RefCell},
    time::Duration,
};

use gtk::{
    cairo,
    glib::translate::ToGlibPtr,
    prelude::{GtkWindowExt, WidgetExt},
};
use tauri::{Emitter, WebviewWindow};

use super::super::{
    LayerDragBounds, LayerDragConfig, LayerDragController, LayerDragEndPayload,
    LayerDragMovePayload,
};

/// Under this many pixels a press is a click.
const THRESHOLD: f64 = 3.0;
/// The picture stays this long over the windows that take its place, so none of them is seen missing.
const HANDOVER: Duration = Duration::from_millis(48);
/// A terminal decides where it lands after the release; one that never says so lands where it is.
const LANDING_TIMEOUT: Duration = Duration::from_millis(400);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Stage {
    /// Pressed, not yet moved.
    Armed,
    Carrying,
    /// Let go, waiting for the windows to be told where they land.
    Released,
    /// The windows are back, under their picture.
    Landed,
}

struct Piece {
    window: WebviewWindow,
    webview: gtk::Widget,
    at: (i32, i32),
    picture: Option<cairo::ImageSurface>,
}

struct Carry {
    id: u64,
    /// The pressed window comes first; the others keep their distance to it.
    pieces: Vec<Piece>,
    origin: (i32, i32),
    grab: (f64, f64),
    offset: (i32, i32),
    bounds: LayerDragBounds,
    scale: f64,
    monitor_id: Option<String>,
    layer: Option<gtk::Window>,
    /// The picture is on the screen, so the windows themselves are not painted.
    covered: bool,
    stage: Stage,
    /// The Orb's page follows the movement; it lands as soon as it is let go.
    orb: bool,
}

thread_local! {
    static CARRY: RefCell<Option<Carry>> = const { RefCell::new(None) };
    static TAKING_PICTURE: Cell<bool> = const { Cell::new(false) };
    static NEXT_ID: Cell<u64> = const { Cell::new(0) };
    /// Where on the monitor the pointer let a window go. Until the pointer moves, the events of that
    /// window still say where it was before the window moved.
    static LET_GO: RefCell<Option<(String, (f64, f64))>> = const { RefCell::new(None) };
}

/// Where the pressed window goes, as an offset from where it was: with the pointer, inside `bounds`.
pub(super) fn offset_for(
    origin: (i32, i32),
    grab: (f64, f64),
    pointer: (f64, f64),
    bounds: LayerDragBounds,
) -> (i32, i32) {
    let left = origin.0 + (pointer.0 - grab.0).round() as i32;
    let top = origin.1 + (pointer.1 - grab.1).round() as i32;
    (
        left.clamp(bounds.min_left, bounds.max_left.max(bounds.min_left)) - origin.0,
        top.clamp(bounds.min_top, bounds.max_top.max(bounds.min_top)) - origin.1,
    )
}

fn with<R>(id: u64, change: impl FnOnce(&mut Carry) -> R) -> Option<R> {
    CARRY.with(|carry| {
        carry
            .borrow_mut()
            .as_mut()
            .filter(|carry| carry.id == id)
            .map(change)
    })
}

fn webview_of(window: &WebviewWindow) -> Option<gtk::Widget> {
    let (sender, receiver) = std::sync::mpsc::sync_channel(1);
    window
        .with_webview(move |webview| {
            let widget: gtk::Widget = gtk::prelude::Cast::upcast(webview.inner());
            let pointer: *mut gtk::ffi::GtkWidget = widget.to_glib_none().0;
            let _ = sender.send(pointer as usize);
        })
        .ok()?;
    // On the main thread the closure has already run.
    let pointer = receiver.try_recv().ok()? as *mut gtk::ffi::GtkWidget;
    Some(unsafe { gtk::glib::translate::from_glib_none(pointer) })
}

/// Gets ready to carry `window`, and `others` with it. `press` and `pointer` are positions in it.
pub(super) fn arm(
    window: &WebviewWindow,
    others: &[WebviewWindow],
    config: LayerDragConfig,
    press: (f64, f64),
    orb: bool,
) -> Option<u64> {
    drop_layer();
    let scale = super::resolve_layer_scale(window, config.monitor_id.as_deref());
    let logical = |value: i32| (f64::from(value) / scale).round() as i32;
    let mut pieces = Vec::with_capacity(others.len() + 1);
    for member in std::iter::once(window).chain(others) {
        let position = super::layer_position(member)?;
        pieces.push(Piece {
            window: member.clone(),
            webview: webview_of(member)?,
            at: (logical(position.0), logical(position.1)),
            picture: None,
        });
    }
    let id = NEXT_ID.with(|next| {
        next.set(next.get().wrapping_add(1));
        next.get()
    });
    CARRY.with(|carry| {
        *carry.borrow_mut() = Some(Carry {
            id,
            origin: pieces[0].at,
            pieces,
            grab: press,
            offset: (0, 0),
            bounds: LayerDragBounds {
                min_left: logical(config.min_x),
                max_left: logical(config.max_x),
                min_top: logical(config.min_y),
                max_top: logical(config.max_y),
            },
            scale,
            monitor_id: config.monitor_id,
            layer: None,
            covered: false,
            stage: Stage::Armed,
            orb,
        });
    });
    Some(id)
}

/// The id of the carry led by `label`, while its button is held.
fn held_by(label: &str) -> Option<u64> {
    CARRY.with(|carry| {
        carry
            .borrow()
            .as_ref()
            .filter(|carry| {
                matches!(carry.stage, Stage::Armed | Stage::Carrying)
                    && carry.pieces[0].window.label() == label
            })
            .map(|carry| carry.id)
    })
}

/// The pointer moved with the button held. True when a carry is following it.
pub(super) fn motion(label: &str, pointer: (f64, f64)) -> bool {
    let Some(id) = held_by(label) else {
        return false;
    };
    let starting = with(id, |carry| {
        carry.stage == Stage::Armed
            && (pointer.0 - carry.grab.0).hypot(pointer.1 - carry.grab.1) >= THRESHOLD
    }) == Some(true);
    if starting && !start(id) {
        drop_layer();
        return false;
    }
    let moved = with(id, |carry| {
        if carry.stage != Stage::Carrying {
            return None;
        }
        let offset = offset_for(carry.origin, carry.grab, pointer, carry.bounds);
        if offset != carry.offset || starting {
            carry.queue_picture();
            carry.offset = offset;
            carry.queue_picture();
        }
        carry.orb.then(|| {
            let (x, y) = carry.physical(carry.origin);
            (
                carry.pieces[0].window.clone(),
                LayerDragMovePayload { x, y },
            )
        })
    });
    if let Some(Some((window, payload))) = moved {
        let _ = window.emit("lume://overlay-drag-move", payload);
    }
    true
}

/// The button was let go, or the grab was lost.
pub(super) fn release(label: &str, pointer: Option<(f64, f64)>) {
    let Some(id) = held_by(label) else {
        return;
    };
    if let Some(pointer) = pointer {
        motion(label, pointer);
    }
    let ended = with(id, |carry| {
        let moved = carry.stage == Stage::Carrying;
        if let Some(pointer) = pointer.filter(|_| moved) {
            let at = (
                f64::from(carry.origin.0) + pointer.0,
                f64::from(carry.origin.1) + pointer.1,
            );
            LET_GO.with(|let_go| *let_go.borrow_mut() = Some((label.to_string(), at)));
        }
        carry.stage = Stage::Released;
        let (x, y) = carry.physical(carry.origin);
        (moved, carry.orb, carry.pieces[0].window.clone(), x, y)
    });
    let Some((moved, orb, window, x, y)) = ended else {
        return;
    };
    if !moved {
        drop_layer();
    } else if orb {
        land(id);
    } else {
        gtk::glib::timeout_add_local_once(LANDING_TIMEOUT, move || land(id));
    }
    if orb {
        let _ = window.emit(
            "lume://overlay-drag-end",
            LayerDragEndPayload {
                x,
                y,
                moved,
                cancelled: false,
            },
        );
    }
}

/// The pointer said where it is, so nothing has to be corrected.
pub(super) fn pointer_known(label: &str) {
    LET_GO.with(|let_go| {
        let mut let_go = let_go.borrow_mut();
        if let_go.as_ref().is_some_and(|(window, _)| window == label) {
            *let_go = None;
        }
    });
}

/// How far the positions of a window let go at `pointer`, and now at `window`, are from the truth.
fn stale_by(pointer: (f64, f64), window: (f64, f64), told: (f64, f64)) -> (f64, f64) {
    (pointer.0 - window.0 - told.0, pointer.1 - window.1 - told.1)
}

/// A window pressed again right where it was let go would take the press somewhere else.
pub(super) fn correct_press(label: &str, event: &gtk::gdk::EventButton) {
    let Some(pointer) = LET_GO.with(|let_go| {
        let_go
            .borrow()
            .as_ref()
            .filter(|(window, _)| window == label)
            .map(|(_, pointer)| *pointer)
    }) else {
        return;
    };
    let Some((left, top)) = super::logical_layer_position(label) else {
        return;
    };
    let by = stale_by(pointer, (f64::from(left), f64::from(top)), event.position());
    shift_event(event, by, true);
}

/// The page that is let go looks under the pointer: that is where it was pressed, not where the
/// pointer would be if the window had stayed behind.
pub(super) fn correct_release(label: &str, event: &gtk::gdk::EventButton) {
    let by = CARRY.with(|carry| {
        carry
            .borrow()
            .as_ref()
            .filter(|carry| {
                !carry.orb
                    && carry.stage == Stage::Released
                    && carry.pieces[0].window.label() == label
            })
            .map(|carry| (-f64::from(carry.offset.0), -f64::from(carry.offset.1)))
    });
    if let Some(by) = by {
        shift_event(event, by, false);
    }
}

fn shift_event(event: &gtk::gdk::EventButton, by: (f64, f64), on_screen: bool) {
    let event: &gtk::gdk::Event = event;
    let pointer: *const gtk::gdk::ffi::GdkEvent = event.to_glib_none().0;
    // A button event, owned by GTK for as long as its handlers run.
    unsafe {
        let raw = pointer.cast_mut().cast::<gtk::gdk::ffi::GdkEventButton>();
        (*raw).x += by.0;
        (*raw).y += by.1;
        if on_screen {
            (*raw).x_root += by.0;
            (*raw).y_root += by.1;
        }
    }
}

/// Puts the windows of the carry that includes `label` where their picture is.
pub(super) fn land_window(label: &str) {
    let id = CARRY.with(|carry| {
        carry
            .borrow()
            .as_ref()
            .filter(|carry| carry.has(label))
            .map(|carry| carry.id)
    });
    if let Some(id) = id {
        land(id);
    }
}

fn land(id: u64) {
    let landed = with(id, |carry| {
        if carry.stage == Stage::Landed {
            return None;
        }
        let moved = carry.stage != Stage::Armed;
        carry.stage = Stage::Landed;
        carry.covered = false;
        let offset = std::mem::take(&mut carry.offset);
        for piece in &mut carry.pieces {
            piece.at = (piece.at.0 + offset.0, piece.at.1 + offset.1);
        }
        Some((
            moved,
            carry.scale,
            carry.monitor_id.clone(),
            carry
                .pieces
                .iter()
                .map(|piece| (piece.window.clone(), piece.webview.clone(), piece.at))
                .collect::<Vec<_>>(),
        ))
    });
    let Some(Some((moved, scale, monitor_id, windows))) = landed else {
        return;
    };
    if !moved {
        drop_layer();
        return;
    }
    for (window, webview, (left, top)) in windows {
        super::apply_layer_margin_logical(&window, left, top, scale, monitor_id.as_deref());
        webview.queue_draw();
    }
    gtk::glib::timeout_add_local_once(HANDOVER, move || {
        if with(id, |_| ()).is_some() {
            drop_layer();
        }
    });
}

/// Another part of Lume moves a window. While it is carried only the pointer moves it (true); as it
/// lands, its picture goes along.
pub(super) fn holds(label: &str, position: (i32, i32)) -> bool {
    CARRY.with(|carry| {
        let mut carry = carry.borrow_mut();
        let Some(carry) = carry.as_mut().filter(|carry| carry.has(label)) else {
            return false;
        };
        if carry.stage != Stage::Landed {
            return true;
        }
        let scale = carry.scale;
        carry.queue_picture();
        for piece in &mut carry.pieces {
            if piece.window.label() == label {
                piece.at = (
                    (f64::from(position.0) / scale).round() as i32,
                    (f64::from(position.1) / scale).round() as i32,
                );
            }
        }
        carry.queue_picture();
        false
    })
}

/// A window is about to paint its page. True when it must stay unseen because its picture is shown.
pub(super) fn on_draw(label: &str) -> bool {
    if TAKING_PICTURE.with(Cell::get) {
        return false;
    }
    let found = CARRY.with(|carry| {
        let carry = carry.borrow();
        let carry = carry
            .as_ref()
            .filter(|carry| carry.layer.is_some() && carry.stage != Stage::Landed)?;
        let index = carry
            .pieces
            .iter()
            .position(|piece| piece.window.label() == label)?;
        Some((
            carry.id,
            index,
            carry.pieces[index].webview.clone(),
            carry.covered,
        ))
    });
    let Some((id, index, webview, covered)) = found else {
        return false;
    };
    // The page changed: its picture follows.
    let picture = take_picture(&webview);
    with(id, |carry| {
        if picture.is_some() {
            carry.pieces[index].picture = picture;
            carry.queue_picture();
        }
    });
    covered
}

pub(super) fn forget(label: &str) {
    let affected = CARRY.with(|carry| {
        carry
            .borrow()
            .as_ref()
            .is_some_and(|carry| carry.has(label))
    });
    if affected {
        drop_layer();
    }
}

fn take_picture(webview: &gtk::Widget) -> Option<cairo::ImageSurface> {
    let scale = webview.scale_factor().max(1);
    let (width, height) = (webview.allocated_width(), webview.allocated_height());
    let mut picture =
        cairo::ImageSurface::create(cairo::Format::ARgb32, width * scale, height * scale).ok()?;
    picture.set_device_scale(f64::from(scale), f64::from(scale));
    let context = cairo::Context::new(&picture).ok()?;
    TAKING_PICTURE.with(|taking| taking.set(true));
    webview.draw(&context);
    TAKING_PICTURE.with(|taking| taking.set(false));
    drop(context);
    picture.flush();
    let blank = picture.data().ok()?.iter().all(|byte| *byte == 0);
    (!blank).then_some(picture)
}

fn start(id: u64) -> bool {
    let Some(webviews) = with(id, |carry| {
        carry
            .pieces
            .iter()
            .map(|piece| piece.webview.clone())
            .collect::<Vec<_>>()
    }) else {
        return false;
    };
    let pictures = webviews.iter().map(take_picture).collect::<Vec<_>>();
    if pictures.iter().any(Option::is_none) {
        // Without a picture the windows stay in sight, and go to their place when they are let go.
        return with(id, |carry| carry.stage = Stage::Carrying).is_some();
    }
    let Some((window, monitor_id)) = with(id, |carry| {
        for (piece, picture) in carry.pieces.iter_mut().zip(pictures) {
            piece.picture = picture;
        }
        (carry.pieces[0].window.clone(), carry.monitor_id.clone())
    }) else {
        return false;
    };
    let Some(layer) = open_layer(id, &window, monitor_id.as_deref()) else {
        return false;
    };
    with(id, |carry| {
        carry.stage = Stage::Carrying;
        carry.layer = Some(layer.clone());
    });
    layer.show_all();
    true
}

/// A clear layer over the whole monitor that no pointer or keyboard reaches.
fn open_layer(id: u64, window: &WebviewWindow, monitor_id: Option<&str>) -> Option<gtk::Window> {
    let api = super::api()?;
    let layer = gtk::Window::new(gtk::WindowType::Toplevel);
    layer.set_app_paintable(true);
    layer.set_decorated(false);
    layer.set_accept_focus(false);
    if let Some(visual) = gtk::gdk::Screen::default().and_then(|screen| screen.rgba_visual()) {
        layer.set_visual(Some(&visual));
    }
    layer.connect_realize(|layer| {
        layer.input_shape_combine_region(Some(&cairo::Region::create()));
    });
    let pointer: *mut gtk::ffi::GtkWindow = layer.to_glib_none().0;
    unsafe {
        (api.init)(pointer);
        let display = gtk::gdk::Display::default()?;
        let monitor = super::monitor_index(window, monitor_id)
            .and_then(|index| display.monitor(index as i32))
            .or_else(|| display.primary_monitor())
            .or_else(|| display.monitor(0))?;
        (api.set_monitor)(pointer, monitor.to_glib_none().0);
        (api.set_layer)(pointer, 3);
        for edge in 0..4 {
            (api.set_anchor)(pointer, edge, 1);
        }
        (api.set_exclusive_zone)(pointer, -1);
        (api.set_keyboard_mode)(pointer, 0);
        (api.set_namespace)(pointer, c"lume-carry".as_ptr());
    }
    layer.connect_draw(move |_, context| {
        context.set_operator(cairo::Operator::Source);
        context.set_source_rgba(0.0, 0.0, 0.0, 0.0);
        let _ = context.paint();
        context.set_operator(cairo::Operator::Over);
        let first = with(id, |carry| {
            for piece in &carry.pieces {
                if let Some(picture) = &piece.picture {
                    let (left, top) = carry.place_of(piece);
                    let _ = context.set_source_surface(picture, f64::from(left), f64::from(top));
                    let _ = context.paint();
                }
            }
            carry.stage == Stage::Carrying && !carry.covered
        });
        if first == Some(true) {
            gtk::glib::idle_add_local_once(move || cover(id));
        }
        gtk::glib::Propagation::Stop
    });
    Some(layer)
}

/// Stops painting the windows whose picture is now on the screen.
fn cover(id: u64) {
    let webviews = with(id, |carry| {
        if carry.stage == Stage::Landed || carry.covered {
            return Vec::new();
        }
        carry.covered = true;
        carry
            .pieces
            .iter()
            .map(|piece| piece.webview.clone())
            .collect()
    });
    for webview in webviews.unwrap_or_default() {
        webview.queue_draw();
    }
}

fn drop_layer() {
    let carry = CARRY.with(|carry| carry.borrow_mut().take());
    if let Some(carry) = carry {
        if let Some(layer) = &carry.layer {
            layer.close();
        }
        if carry.covered {
            for piece in &carry.pieces {
                piece.webview.queue_draw();
            }
        }
    }
}

impl Carry {
    fn has(&self, label: &str) -> bool {
        self.pieces
            .iter()
            .any(|piece| piece.window.label() == label)
    }

    fn place_of(&self, piece: &Piece) -> (i32, i32) {
        (piece.at.0 + self.offset.0, piece.at.1 + self.offset.1)
    }

    fn physical(&self, origin: (i32, i32)) -> (i32, i32) {
        LayerDragController::physical_from_logical(
            origin.0 + self.offset.0,
            origin.1 + self.offset.1,
            self.scale,
        )
    }

    fn queue_picture(&self) {
        let Some(layer) = &self.layer else {
            return;
        };
        for piece in &self.pieces {
            let (left, top) = self.place_of(piece);
            layer.queue_draw_area(
                left - 1,
                top - 1,
                piece.webview.allocated_width() + 2,
                piece.webview.allocated_height() + 2,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOUNDS: LayerDragBounds = LayerDragBounds {
        min_left: 12,
        max_left: 900,
        min_top: 12,
        max_top: 500,
    };

    #[test]
    fn the_window_keeps_the_pointer_where_it_was_pressed() {
        assert_eq!(
            offset_for((600, 60), (25.0, 20.0), (-175.0, 220.0), BOUNDS),
            (-200, 200)
        );
        assert_eq!(
            offset_for((600, 60), (25.0, 20.0), (25.0, 20.0), BOUNDS),
            (0, 0)
        );
    }

    #[test]
    fn the_window_stays_inside_the_monitor() {
        assert_eq!(
            offset_for((600, 60), (25.0, 20.0), (-5000.0, 5000.0), BOUNDS),
            (12 - 600, 500 - 60)
        );
        let too_small = LayerDragBounds {
            max_left: 0,
            ..BOUNDS
        };
        assert_eq!(
            offset_for((600, 60), (0.0, 0.0), (5000.0, 0.0), too_small).0,
            12 - 600
        );
    }

    #[test]
    fn a_press_right_after_the_release_is_taken_to_the_pointer() {
        // Pressed at 25,20 of a window at 600,60 and let go 200 px away: the window is now at 400,260.
        assert_eq!(
            stale_by((425.0, 280.0), (400.0, 260.0), (-175.0, 220.0)),
            (200.0, -200.0)
        );
    }
}
