//! A pinch on the touchpad never zooms a Lume window. On Linux WebKitGTK zooms the page in the widget's own
//! event handler, so the pinch is stopped before it gets there and handed to the page instead, where only the
//! workflow canvas uses it (`src/lib/pinchZoom.ts`). WebView2 and WKWebView are handled in the page.

use tauri::plugin::{Builder, TauriPlugin};
use tauri::Runtime;

pub fn init<R: Runtime>() -> TauriPlugin<R> {
    Builder::new("pinch-zoom")
        .on_webview_ready(|webview| {
            #[cfg(target_os = "linux")]
            linux::hand_pinch_to_page(webview);
            #[cfg(not(target_os = "linux"))]
            let _ = webview;
        })
        .build()
}

/// The page event for a pinch; `scale` is relative to where the pinch began.
fn pinch_script(phase: &str, scale: f64) -> String {
    let scale = if scale.is_finite() && scale > 0.0 { scale } else { 1.0 };
    format!(
        "window.dispatchEvent(new CustomEvent(\"lume:touchpad-pinch\", {{ detail: {{ phase: \"{phase}\", scale: {scale} }} }}))"
    )
}

#[cfg(target_os = "linux")]
mod linux {
    use gtk::gdk;
    use gtk::glib::translate::ToGlibPtr;
    use gtk::glib::Propagation;
    use gtk::prelude::WidgetExt;
    use tauri::{Runtime, Webview};

    pub fn hand_pinch_to_page<R: Runtime>(webview: Webview<R>) {
        let page = webview.clone();
        let _ = webview.with_webview(move |platform| {
            // Connected before WebKit's class handler, which only runs when this one lets the event through.
            platform.inner().connect_event(move |_, event| {
                if event.event_type() != gdk::EventType::TouchpadPinch {
                    return Propagation::Proceed;
                }
                if let Some(pinch) = event.downcast_ref::<gdk::EventTouchpadPinch>() {
                    let raw: *const gdk::ffi::GdkEventTouchpadPinch = pinch.to_glib_none().0;
                    // SAFETY: `raw` points at the event GTK is delivering, alive for this call.
                    let phase = match unsafe { (*raw).phase } as gdk::ffi::GdkTouchpadGesturePhase {
                        gdk::ffi::GDK_TOUCHPAD_GESTURE_PHASE_BEGIN => "begin",
                        gdk::ffi::GDK_TOUCHPAD_GESTURE_PHASE_UPDATE => "update",
                        _ => "end",
                    };
                    let _ = page.eval(super::pinch_script(phase, pinch.scale()));
                }
                Propagation::Stop
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::pinch_script;

    #[test]
    fn the_page_gets_a_usable_scale_for_every_pinch() {
        assert_eq!(
            pinch_script("update", 1.5),
            r#"window.dispatchEvent(new CustomEvent("lume:touchpad-pinch", { detail: { phase: "update", scale: 1.5 } }))"#
        );
        assert!(pinch_script("begin", f64::NAN).contains("scale: 1 "));
        assert!(pinch_script("end", 0.0).contains("scale: 1 "));
    }
}
