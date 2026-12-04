//! Renderer native Nusa untuk Windows, macOS, Linux, Android, dan iOS.
//!
//! Logika aplikasi (state, render, diff) berjalan sebagai kode Rust native.
//! Tampilan digambar oleh webview bawaan sistem operasi lewat [`wry`]:
//! WebView2 (Windows), WKWebView (macOS/iOS), WebKitGTK (Linux), dan
//! Android WebView. Rust hanya mengirim patch kecil; webview mengirim event.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use nusa_core::{take_intervals, wire, Config, Node, Runtime};
use tao::dpi::LogicalSize;
use tao::event::{Event as TaoEvent, StartCause, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tao::window::WindowBuilder;
use wry::WebViewBuilder;

pub use tao;
pub use wry;

enum UserEvent {
    /// Pesan event dari JavaScript.
    Ipc(String),
    /// Timer ke-n berbunyi.
    Tick(usize),
}

const BASE_CSS: &str = "html,body{margin:0;padding:0}";

fn page(config: &Config, initial: &str) -> String {
    format!(
        "<!DOCTYPE html><html><head><meta charset=\"utf-8\">\
<meta name=\"viewport\" content=\"width=device-width,initial-scale=1,viewport-fit=cover\">\
<style>{BASE_CSS}{css}</style></head><body><div id=\"app\"></div><script>{js}\n\
nusa.mount(document.getElementById('app'));\
nusa.send=function(m){{window.ipc.postMessage(m)}};\
nusa.apply({initial});</script></body></html>",
        css = config.css.replace("</", "<\\/"),
        js = wire::INTERPRETER_JS,
    )
}

/// Jalankan aplikasi di jendela native (desktop) atau layar penuh (mobile).
/// Fungsi ini tidak pernah kembali di desktop.
pub fn launch<R>(config: Config, setup: impl FnOnce() -> R)
where
    R: FnMut() -> Node + 'static,
{
    let render = setup();
    let timers = take_intervals();
    let runtime = Rc::new(RefCell::new(Runtime::new(render)));
    let initial = wire::patches_to_json(&runtime.borrow_mut().mount());

    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let window = WindowBuilder::new()
        .with_title(&config.title)
        .with_inner_size(LogicalSize::new(config.width, config.height))
        .build(&event_loop)
        .expect("gagal membuat jendela");

    let proxy = event_loop.create_proxy();
    let builder = WebViewBuilder::new()
        .with_html(page(&config, &initial))
        .with_devtools(cfg!(debug_assertions))
        .with_ipc_handler(move |req| {
            let _ = proxy.send_event(UserEvent::Ipc(req.into_body()));
        });

    #[cfg(any(
        target_os = "windows",
        target_os = "macos",
        target_os = "ios",
        target_os = "android"
    ))]
    let webview = builder.build(&window).expect("gagal membuat webview");
    #[cfg(not(any(
        target_os = "windows",
        target_os = "macos",
        target_os = "ios",
        target_os = "android"
    )))]
    let webview = {
        use tao::platform::unix::WindowExtUnix;
        use wry::WebViewBuilderExtUnix;
        builder
            .build_gtk(window.default_vbox().expect("tidak ada GTK vbox"))
            .expect("gagal membuat webview")
    };

    let mut callbacks = Vec::new();
    for (i, (ms, f)) in timers.into_iter().enumerate() {
        callbacks.push(f);
        let proxy = event_loop.create_proxy();
        std::thread::spawn(move || loop {
            std::thread::sleep(Duration::from_millis(ms as u64));
            if proxy.send_event(UserEvent::Tick(i)).is_err() {
                break;
            }
        });
    }

    let apply = move |patches: Vec<nusa_core::Patch>| {
        if !patches.is_empty() {
            let js = format!("nusa.apply({})", wire::patches_to_json(&patches));
            let _ = webview.evaluate_script(&js);
        }
    };

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        match event {
            TaoEvent::NewEvents(StartCause::Init) => {}
            TaoEvent::UserEvent(UserEvent::Ipc(msg)) => {
                if let Some((id, ev)) = wire::decode_event(&msg) {
                    let patches = runtime.borrow_mut().dispatch(id, ev);
                    apply(patches);
                }
            }
            TaoEvent::UserEvent(UserEvent::Tick(i)) => {
                callbacks[i]();
                let patches = runtime.borrow_mut().update_if_dirty();
                apply(patches);
            }
            TaoEvent::WindowEvent { event: WindowEvent::CloseRequested, .. } => {
                *control_flow = ControlFlow::Exit;
            }
            _ => {}
        }
    });
}
