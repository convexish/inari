//! Inari: the native desktop table for Innovation with any supported
//! expansion combination, two humans at one machine or one against an AI.
#![forbid(unsafe_code)]
#![cfg_attr(windows, windows_subsystem = "windows")]
mod clipboard;
mod engine;
mod faces;
mod gfx;
mod session;
mod sprites;
mod strength;
mod table;
mod theme;
mod ui;

#[cfg(not(target_arch = "wasm32"))]
use eframe::egui;

/// The release tag the build was made from (set by the release workflow), or
/// "dev" for local builds.
pub const VERSION: &str = match option_env!("INARI_VERSION") {
    Some(version) => version,
    None => "dev",
};

#[cfg(not(target_arch = "wasm32"))]
fn main() {
    // Windows keeps setup, networks and saves beside the exe.
    if cfg!(windows)
        && let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        let _ = std::env::set_current_dir(dir);
    }
    let options = match session::Options::parse(std::env::args().skip(1)) {
        Ok(Some(options)) => options,
        Ok(None) => return,
        Err(error) => {
            eprintln!("{error}");
            std::process::exit(2);
        }
    };
    let icon = egui::IconData {
        rgba: mark(64),
        width: 64,
        height: 64,
    };
    let native = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Inari")
            // Wayland compositors match the window to its desktop entry by this.
            .with_app_id("inari")
            .with_inner_size([gfx::W, gfx::H])
            .with_min_inner_size([gfx::W / 4., gfx::H / 4.])
            .with_icon(icon),
        event_loop_builder: x11_under_wsl(),
        ..Default::default()
    };
    let result = eframe::run_native(
        "Inari",
        native,
        Box::new(|cc| Ok(Box::new(ui::App::new(cc, options)))),
    );
    if let Err(error) = result {
        eprintln!("Inari could not open its window: {error}");
        std::process::exit(1);
    }
}

#[cfg(target_arch = "wasm32")]
fn main() {
    use wasm_bindgen::JsCast;

    wasm_bindgen_futures::spawn_local(async {
        let Some(window) = web_sys::window() else {
            return;
        };
        install_pointer_type_listener(&window);
        let Some(document) = window.document() else {
            return;
        };
        let Some(canvas) = document
            .get_element_by_id("inari-canvas")
            .and_then(|el| el.dyn_into::<web_sys::HtmlCanvasElement>().ok())
        else {
            return;
        };
        let options = session::Options::web_default();
        let result = eframe::WebRunner::new()
            .start(
                canvas,
                eframe::WebOptions::default(),
                Box::new(|cc| Ok(Box::new(ui::App::new(cc, options)))),
            )
            .await;
        if let Some(loading) = document.get_element_by_id("inari-loading") {
            match result {
                Ok(()) => loading.remove(),
                Err(error) => {
                    loading
                        .set_text_content(Some(&format!("Inari could not start WebGL: {error:?}")));
                }
            }
        }
    });
}

/// Tracks whether the active pointer is touch or mouse in capture phase, before
/// eframe's canvas listeners run. On mobile browsers `pointerdown` fires before
/// `touchstart`, so without this the first touch would look like a mouse click.
#[cfg(target_arch = "wasm32")]
fn install_pointer_type_listener(window: &web_sys::Window) {
    use wasm_bindgen::{JsCast, closure::Closure};

    let options = web_sys::AddEventListenerOptions::new();
    options.set_capture(true);
    let callback = Closure::<dyn FnMut(web_sys::PointerEvent)>::new(
        |event: web_sys::PointerEvent| match event.pointer_type().as_str() {
            "touch" => gfx::set_touch_pointer(true),
            "mouse" => gfx::set_touch_pointer(false),
            _ => {}
        },
    );
    for name in ["pointerdown", "pointermove"] {
        let _ = window.add_event_listener_with_callback_and_add_event_listener_options(
            name,
            callback.as_ref().unchecked_ref(),
            &options,
        );
    }
    callback.forget();
}

/// WSLg's compositor (Weston 9) segfaults when a native Wayland window is
/// maximized from its Windows title bar, closing every window with it.
/// Under WSL the table goes through XWayland; real Linux desktops such as
/// Hyprland keep native Wayland.
#[cfg(target_os = "linux")]
fn x11_under_wsl() -> Option<eframe::EventLoopBuilderHook> {
    use winit::platform::x11::EventLoopBuilderExtX11;
    let x11 = clipboard::is_wsl() && std::env::var_os("DISPLAY").is_some();
    x11.then(|| -> eframe::EventLoopBuilderHook {
        Box::new(|builder| {
            builder.with_x11();
        })
    })
}
#[cfg(all(not(target_os = "linux"), not(target_arch = "wasm32")))]
fn x11_under_wsl() -> Option<eframe::EventLoopBuilderHook> {
    None
}

/// The Inari mark in Cloisonné as straight RGBA rows, for the window icon and
/// the Windows file icon (`assets/inari.ico`).
#[cfg(not(target_arch = "wasm32"))]
fn mark(px: usize) -> Vec<u8> {
    let middle = theme::Theme::Cloisonne.palette().enamel.age[1];
    sprites::brand(px, middle).bytes()
}

#[cfg(test)]
mod tests {
    fn png(px: usize) -> Vec<u8> {
        let path = std::env::temp_dir().join(format!("inari-mark-{}-{px}.png", std::process::id()));
        super::gfx::write_png(&path, px, px, &super::mark(px)).unwrap();
        let png = std::fs::read(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        png
    }

    /// After changing the mark, regenerate the Windows and web icons with
    /// `INARI_ICO=1 cargo test -p inari icon_file`.
    #[test]
    fn icon_file() {
        let sizes = [16, 24, 32, 48, 64, 256];
        let pngs: Vec<_> = sizes.into_iter().map(png).collect();
        let mut ico = vec![0, 0, 1, 0];
        ico.extend((sizes.len() as u16).to_le_bytes());
        let mut offset = 6 + 16 * sizes.len();
        for (px, png) in sizes.into_iter().zip(&pngs) {
            // A side of 0 means 256; one plane, 32 bits per pixel.
            let side = (px % 256) as u8;
            ico.extend([side, side, 0, 0, 1, 0, 32, 0]);
            ico.extend((png.len() as u32).to_le_bytes());
            ico.extend((offset as u32).to_le_bytes());
            offset += png.len();
        }
        ico.extend(pngs.concat());
        for (file, bytes) in [
            ("assets/inari.ico", ico),
            ("web/icon-192.png", png(192)),
            ("web/icon-512.png", png(512)),
        ] {
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(file);
            if std::env::var_os("INARI_ICO").is_some() {
                std::fs::write(&path, &bytes).unwrap();
            }
            let stale = std::fs::read(path).ok() != Some(bytes);
            assert!(!stale, "{file} is stale: rerun with INARI_ICO=1");
        }
    }
}
