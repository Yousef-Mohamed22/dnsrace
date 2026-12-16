//! The dnsrace interface.
//!
//! The shell is split into state, actions, a backend boundary, shared components, page
//! renderers and two shells. This module owns the application lifecycle and the production
//! entry point.

use eframe::egui;

use crate::config;
use crate::platform;

pub mod actions;
pub mod app;
pub mod backend;
pub mod components;
pub mod desktop;
pub mod icons;
pub mod mobile;
pub mod modals;
pub mod pages;
pub mod state;
pub mod theme;

#[cfg(test)]
mod tests;

pub use app::App;

const VERSION: &str = env!("CARGO_PKG_VERSION");
const APP_ID: &str = "io.github.yousef_mohamed22.dnsrace";

/// Starts the graphical application. The headless benchmark entry point is `cli::run`.
pub fn run() -> eframe::Result {
    #[cfg(target_os = "linux")]
    {
        integrate_appimage();
        // Prefer Wayland even when XWayland is also advertised. A stale Wayland environment or
        // a compositor that has gone away falls back to X11 before winit creates its one-shot
        // event loop, because winit cannot retry a backend in the same process.
        if wayland_available() {
            return eframe::run_native(
                "dnsrace",
                linux_options(LinuxBackend::Wayland),
                Box::new(create_app),
            );
        }
        if wayland_advertised() {
            eprintln!("dnsrace: Wayland display is unavailable; falling back to X11");
        }
        eframe::run_native(
            "dnsrace",
            linux_options(LinuxBackend::X11),
            Box::new(create_app),
        )
    }

    #[cfg(not(target_os = "linux"))]
    eframe::run_native("dnsrace", native_options(), Box::new(create_app))
}

/// Registers a running AppImage with the desktop so the compositor can find its icon and name.
/// The AppImage runtime does not install a desktop entry, and Wayland ignores client-side window
/// icons, so without this the taskbar falls back to the generic Wayland icon. The generated entry
/// is hidden from application menus with `NoDisplay=true`; it is only there for the compositor.
#[cfg(target_os = "linux")]
fn integrate_appimage() {
    let Some(appimage) = std::env::var_os("APPIMAGE").map(std::path::PathBuf::from) else {
        return;
    };
    let Some(data) = dirs::data_dir() else {
        return;
    };
    integrate_appimage_in(&appimage, &data);
}

#[cfg(target_os = "linux")]
fn integrate_appimage_in(appimage: &std::path::Path, data: &std::path::Path) {
    let icons = data.join("icons/hicolor/256x256/apps");
    if let Err(error) = std::fs::create_dir_all(&icons) {
        eprintln!("dnsrace: could not create icon directory: {error}");
    }
    let png = include_bytes!("../../packaging/icon-256.png");
    // The compositor uses the app ID, but System Monitor resolves a process icon from the
    // executable name, so keep an alias under the bare program name as well.
    for name in [APP_ID, "dnsrace"] {
        let icon = icons.join(format!("{name}.png"));
        if !icon.exists() {
            let _ = std::fs::write(icon, png);
        }
    }
    let desktop = data.join("applications").join(format!("{APP_ID}.desktop"));
    let exec = desktop_exec(appimage);
    let entry = desktop_entry(&exec);
    if desktop.exists() {
        let Ok(existing) = std::fs::read_to_string(&desktop) else {
            return;
        };
        // Upgrade entries written by earlier versions (which were visible in menus), but leave
        // an already hidden or custom desktop entry (and any keys the desktop added) alone.
        let already_hidden = existing.lines().any(|line| line.trim() == "NoDisplay=true");
        if !is_generated_desktop_entry(&existing) || already_hidden {
            return;
        }
    } else if let Some(parent) = desktop.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(desktop, entry);
}

#[cfg(target_os = "linux")]
fn desktop_entry(exec: &str) -> String {
    format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name=dnsrace\n\
         GenericName=DNS Benchmark\n\
         Comment=Find and apply the fastest DNS resolver for your connection\n\
         Exec={exec}\n\
         Icon={APP_ID}\n\
         Terminal=false\n\
         Categories=Network;\n\
         Keywords=DNS;resolver;latency;benchmark;privacy;security;\n\
         StartupNotify=true\n\
         StartupWMClass={APP_ID}\n\
         NoDisplay=true\n"
    )
}

#[cfg(target_os = "linux")]
fn is_generated_desktop_entry(text: &str) -> bool {
    let icon = format!("Icon={APP_ID}");
    let wmclass = format!("StartupWMClass={APP_ID}");
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    let has = |expected: &str| lines.contains(&expected);
    has("[Desktop Entry]")
        && has("Name=dnsrace")
        && has("GenericName=DNS Benchmark")
        && has("Comment=Find and apply the fastest DNS resolver for your connection")
        && has(&icon)
        && has(&wmclass)
        && lines.iter().any(|line| line.starts_with("Exec="))
        && !lines.iter().any(|line| line.starts_with("TryExec="))
}

/// Quotes one path for the desktop entry `Exec` key.
#[cfg(target_os = "linux")]
fn desktop_exec(path: &std::path::Path) -> String {
    let raw = path.to_string_lossy();
    let mut exec = String::with_capacity(raw.len() + 2);
    exec.push('"');
    for ch in raw.chars() {
        if matches!(ch, '\\' | '"' | '`' | '$') {
            exec.push('\\');
        }
        exec.push(ch);
    }
    exec.push('"');
    exec
}

fn native_options() -> eframe::NativeOptions {
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("dnsrace")
        .with_app_id(APP_ID)
        .with_inner_size([1240.0, 800.0])
        .with_min_inner_size([1000.0, 620.0]);
    if let Ok(icon) =
        eframe::icon_data::from_png_bytes(include_bytes!("../../packaging/icon-256.png"))
    {
        viewport = viewport.with_icon(icon);
    }
    eframe::NativeOptions {
        viewport,
        centered: true,
        ..Default::default()
    }
}

fn create_app(
    cc: &eframe::CreationContext<'_>,
) -> Result<Box<dyn eframe::App>, Box<dyn std::error::Error + Send + Sync>> {
    let settings = config::load_settings();
    let history = config::load_history();
    let applied = config::load_applied();
    let capabilities = platform::Capabilities::current();

    // The first frame must already use the saved language, palette and bundled fonts.
    crate::i18n::set_language(settings.language);
    theme::install(&cc.egui_ctx, settings.theme);

    let backend = backend::RealBackend::new(cc.egui_ctx.clone(), settings.clone());
    let state = state::AppState::new(settings, history, applied, Vec::new(), capabilities);
    let cx = state::ViewContext {
        capabilities,
        layout: if capabilities.platform == platform::Platform::Android {
            state::LayoutMode::Mobile
        } else {
            state::LayoutMode::Desktop
        },
        version: VERSION,
        safe_area: crate::android::SafeArea::ZERO,
    };
    let mut app = app::App::new(state, cx, Box::new(backend));
    app.start_initial_tasks();
    app.start_update_check_if_enabled();
    Ok(Box::new(app))
}

#[cfg(target_os = "linux")]
#[derive(Clone, Copy)]
enum LinuxBackend {
    Wayland,
    X11,
}

/// True when the session advertises a Wayland display.
#[cfg(target_os = "linux")]
fn wayland_advertised() -> bool {
    ["WAYLAND_DISPLAY", "WAYLAND_SOCKET"]
        .iter()
        .any(|name| std::env::var_os(name).is_some_and(|value| !value.is_empty()))
}

/// Check that the advertised Wayland compositor is actually reachable. A stale environment
/// would otherwise make winit pick Wayland and fail before it can try X11.
#[cfg(target_os = "linux")]
fn wayland_available() -> bool {
    use std::os::unix::net::UnixStream;
    use std::path::PathBuf;

    if std::env::var_os("WAYLAND_SOCKET").is_some_and(|value| !value.is_empty()) {
        return true;
    }
    let Some(display) = std::env::var_os("WAYLAND_DISPLAY").filter(|value| !value.is_empty())
    else {
        return false;
    };
    let display = PathBuf::from(display);
    let socket = if display.is_absolute() {
        display
    } else {
        let Some(runtime) = std::env::var_os("XDG_RUNTIME_DIR").filter(|value| !value.is_empty())
        else {
            return false;
        };
        PathBuf::from(runtime).join(display)
    };
    UnixStream::connect(socket).is_ok()
}

/// Force the requested Linux backend. Forcing prevents winit from picking XWayland just because
/// `DISPLAY` is also set.
#[cfg(target_os = "linux")]
fn linux_options(backend: LinuxBackend) -> eframe::NativeOptions {
    let mut options = native_options();
    options.event_loop_builder = Some(Box::new(move |builder| match backend {
        LinuxBackend::Wayland => {
            use winit::platform::wayland::EventLoopBuilderExtWayland as _;
            builder.with_wayland();
        }
        LinuxBackend::X11 => {
            use winit::platform::x11::EventLoopBuilderExtX11 as _;
            builder.with_x11();
        }
    }));
    options
}

/// Starts the Android application. The JNI host is installed before the first frame so system
/// detection, clipboard, sharing and settings intents all use the real activity.
#[cfg(target_os = "android")]
pub fn run_android(
    app: winit::platform::android::activity::AndroidApp,
    host: Box<dyn crate::android::AndroidHost>,
) -> eframe::Result {
    let capabilities = platform::android_capabilities(host.as_ref());
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("dnsrace")
            .with_app_id(APP_ID),
        android_app: Some(app),
        ..Default::default()
    };

    eframe::run_native(
        "dnsrace",
        options,
        Box::new(move |cc| {
            let settings = config::load_settings();
            let history = config::load_history();
            let applied = config::load_applied();

            // The first frame must already use the saved language, palette and bundled fonts.
            crate::i18n::set_language(settings.language);
            theme::install(&cc.egui_ctx, settings.theme);

            let mut backend = backend::RealBackend::new(cc.egui_ctx.clone(), settings.clone());
            backend.set_android(host);
            let state = state::AppState::new(settings, history, applied, Vec::new(), capabilities);
            let cx = state::ViewContext {
                capabilities,
                layout: state::LayoutMode::Mobile,
                version: VERSION,
                safe_area: crate::android::SafeArea::ZERO,
            };
            let mut app = app::App::new(state, cx, Box::new(backend));
            app.start_initial_tasks();
            app.start_update_check_if_enabled();
            Ok(Box::new(app))
        }),
    )
}
