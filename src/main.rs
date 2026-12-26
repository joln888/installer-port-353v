//! Reusable Gizlet OS Store Installer (`bin/gizlet-installer`).
//!
//! ```text
//! gizlet-installer             connects to GIZLET_HOST_SOCK
//! gizlet-installer --demo      desktop demo mode reading bundled rules/asset-rules.json
//! gizlet-installer --version
//! ```
//!
//! Environment variables:
//! - `INSTALLER_DEMO=1`            run with built-in demo host data
//! - `INSTALLER_CAPTURE=FILE.png`  render into a hidden window and export a PNG screenshot
//! - `INSTALLER_TAB=0|1|2|3`       initial filter tab in capture mode
//! - `INSTALLER_WINDOW=WxH`        explicit desktop window size in points
//! - `GIZLET_LANG=zh-CN|en`        initial UI language override
//! - `INSTALLER_ZOOM=1.35`         whole-UI zoom (default 1.35 on Gizlet OS handhelds
//!                                 such as the RG353V's 640×480 screen so fonts stay readable)
//! - `INSTALLER_FONT_SCALE=1.0`    extra text-size multiplier on top of zoom
//! - `INSTALLER_PAN_CONFIG=PATH`   Quark netdisk config file (default quark.json beside the binary)

mod app;
mod host;
mod input;
mod pan;
mod rules;
mod stat_compat;
mod text;
mod ui;

use raylib_sys::{self as ffi, ConfigFlags as F};
use rayui::paint::Painter;
use rayui::platform::fonts::Fonts;
use rayui::theme::Theme;
use std::ffi::CString;

pub const VERSION: &str = match option_env!("GIZLET_APP_VERSION") {
    Some(v) => v,
    None => env!("CARGO_PKG_VERSION"),
};
const KMS: bool = cfg!(feature = "gizlet-os");

fn env_size(name: &str) -> Option<(i32, i32)> {
    let v = std::env::var(name).ok()?;
    let (w, h) = v.split_once('x')?;
    Some((w.trim().parse().ok()?, h.trim().parse().ok()?))
}

fn env_flag(name: &str) -> bool {
    std::env::var(name).is_ok_and(|v| matches!(v.trim(), "1" | "true" | "TRUE" | "yes"))
}

fn env_f32(name: &str, lo: f32, hi: f32, fallback: f32) -> f32 {
    std::env::var(name).ok().and_then(|v| v.trim().parse::<f32>().ok()).filter(|f| *f >= lo && *f <= hi).unwrap_or(fallback)
}

fn main() {
    let mut force_demo = env_flag("INSTALLER_DEMO");
    for arg in std::env::args().skip(1) {
        match arg.as_str() {
            "--version" | "-V" => {
                println!("gizlet-installer {VERSION}");
                return;
            }
            "--help" | "-h" => {
                println!("usage: gizlet-installer [--demo] [--version]");
                return;
            }
            "--demo" => {
                force_demo = true;
            }
            other => {
                eprintln!("gizlet-installer: unknown argument {other}");
                std::process::exit(2);
            }
        }
    }

    let (catalog, rules_error) = match rules::Catalog::load_default() {
        Ok(c) => (c, None),
        Err(e) => (rules::Catalog::empty_fallback(), Some(e)),
    };

    let capture = std::env::var("INSTALLER_CAPTURE").ok().filter(|s| !s.is_empty());
    let asked = env_size("INSTALLER_WINDOW");
    let startup = host::HostWorker::start(force_demo, capture.is_some(), &catalog);
    let pan_worker = pan::PanWorker::start(force_demo);
    let swap_ab = startup.hello.swap_ab;
    let dynamic_seed = catalog.seed_text();
    let window_title = CString::new(catalog.title.as_str())
        .unwrap_or_else(|_| CString::new("Gizlet Installer").expect("static ASCII"));
    // Font readability: on handhelds (640×480) zoom the whole UI up; both knobs
    // are user-tunable. Zoom scales every logical unit (rayui-native), the extra
    // font scale only enlarges text.
    let zoom = env_f32("INSTALLER_ZOOM", 0.5, 3.0, if KMS { 1.35 } else { 1.0 });
    let font_scale = env_f32("INSTALLER_FONT_SCALE", 0.8, 2.5, 1.0);

    let mut batch = unsafe {
        ffi::SetTraceLogLevel(if KMS { ffi::TraceLogLevel::LOG_INFO } else { ffi::TraceLogLevel::LOG_ERROR } as i32);
        let mut flags = F::FLAG_VSYNC_HINT as u32;
        if !KMS {
            flags |= F::FLAG_WINDOW_RESIZABLE as u32 | F::FLAG_WINDOW_HIGHDPI as u32;
            if capture.is_some() {
                flags |= F::FLAG_WINDOW_HIDDEN as u32;
                #[cfg(target_os = "macos")]
                {
                    unsafe extern "C" {
                        fn glfwInitHint(hint: i32, value: i32);
                    }
                    // GLFW_COCOA_MENUBAR off: no Dock icon, never frontmost.
                    glfwInitHint(0x0005_1002, 0);
                }
            }
        }
        ffi::SetConfigFlags(flags);
        let (w, h) = if KMS {
            (0, 0)
        } else if let Some(sz) = asked {
            sz
        } else if capture.is_some() {
            (1024, 768)
        } else {
            (960, 720)
        };
        ffi::InitWindow(w, h, window_title.as_ptr());
        if !ffi::IsWindowReady() {
            eprintln!("gizlet-installer: could not open the display");
            std::process::exit(1);
        }
        // When capturing without an explicit INSTALLER_WINDOW on a HiDPI/Retina display,
        // adjust logical points so the exported PNG framebuffer is exactly 1024x768.
        if !KMS && capture.is_some() && asked.is_none() {
            let dpi = ffi::GetWindowScaleDPI();
            if dpi.x > 1.01 || dpi.y > 1.01 {
                let adj_w = (1024.0 / dpi.x.max(1.0)).round() as i32;
                let adj_h = (768.0 / dpi.y.max(1.0)).round() as i32;
                ffi::SetWindowSize(adj_w.max(320), adj_h.max(240));
            }
        }
        if KMS {
            ffi::SetTraceLogLevel(ffi::TraceLogLevel::LOG_ERROR as i32);
        }
        let mut batch = Box::new(ffi::rlLoadRenderBatch(24, 4096));
        ffi::rlSetRenderBatchActive(batch.as_mut());
        ffi::SetExitKey(0);
        ffi::SetTargetFPS(60);
        if !KMS {
            ffi::SetWindowMinSize(640, 480);
        }
        batch
    };

    let now = unsafe { ffi::GetTime() };
    let mut app = app::App::new(catalog, rules_error, startup, now, pan_worker, font_scale);
    if capture.is_some() {
        let tab = std::env::var("INSTALLER_TAB").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
        app.set_tab(tab);
        app.tab_since = -10.0;
        app.hide_demo_badge = true;
        // INSTALLER_SCREEN=pan|pan_qr|pan_search|pan_kb preloads a pan
        // view for the capture shot (worker replies are not drained in
        // capture mode, so state is injected directly).
        match std::env::var("INSTALLER_SCREEN").unwrap_or_default().as_str() {
            "pan" | "pan_qr" | "pan_search" | "pan_kb" => {
                app.screen = app::Screen::Pan;
                match std::env::var("INSTALLER_SCREEN").unwrap_or_default().as_str() {
                    "pan_qr" => {
                        app.pan_login_state = "scanned".into();
                        app.pan_qr = Some("https://su.quark.cn/4_eMHBJ?token=demo".into());
                    }
                    _ => {
                        app.pan_logged_in = true;
                        app.pan_cfg_root = "tf2".into();
                        app.pan_cfg_dir = "pan-downloads".into();
                        app.pan_path = vec![crate::pan::PathSeg { fid: "root".into(), name: "tf2".into() }];
                        app.pan_items = vec![
                            crate::pan::PanEntry { fid: "d1".into(), name: "恶魔城-月下夜想曲".into(), is_dir: true, size: 0, updated: 0 },
                            crate::pan::PanEntry { fid: "d2".into(), name: "寂静岭全集".into(), is_dir: true, size: 0, updated: 0 },
                            crate::pan::PanEntry { fid: "f1".into(), name: "雷神之锤3-竞技场.pack".into(), is_dir: false, size: 734_003_200, updated: 0 },
                            crate::pan::PanEntry { fid: "f2".into(), name: "恶魔城月下.pck".into(), is_dir: false, size: 412_876_800, updated: 0 },
                        ];
                        if std::env::var("INSTALLER_SCREEN").unwrap_or_default() == "pan_search" {
                            app.pan_in_search = true;
                        }
                        if std::env::var("INSTALLER_SCREEN").unwrap_or_default() == "pan_kb" {
                            app.pan_in_search = true;
                            app.pan_kb = Some((0, 0));
                        }
                    }
                }
            }
            _ => {}
        }
    }

    let theme = if app.light_theme { Theme::light() } else { Theme::dark() };
    let mut painter = Painter::new(Fonts::new([text::SEED, dynamic_seed.as_str()]), theme);
    painter.zoom = zoom;
    painter.resize();
    let mut controls = input::Controls::new(swap_ab);
    let mut last = now;
    let mut frames = 0u32;
    let mut mouse_prev = false;

    loop {
        let now = unsafe { ffi::GetTime() };
        let dt = ((now - last) as f32).clamp(0.0, 0.1);
        last = now;
        frames += 1;

        controls.poll(dt, now);
        if capture.is_none() {
            // Touchscreen / mouse taps: only on the press edge (desktop reports
            // touch point 0 even while the mouse is merely hovering).
            let down = unsafe { ffi::IsMouseButtonDown(ffi::MouseButton::MOUSE_BUTTON_LEFT as i32) };
            let pressed = down && !mouse_prev;
            mouse_prev = down;
            if pressed {
                let mut taps = Vec::new();
                unsafe {
                    let n = ffi::GetTouchPointCount().clamp(0, 4);
                    for i in 0..n {
                        let tp = ffi::GetTouchPosition(i);
                        if tp.x > 0.0 || tp.y > 0.0 {
                            let dpi = painter.dpi.max(0.01);
                            let (lx, ly) = painter.to_logical(tp.x / dpi, tp.y / dpi);
                            taps.push((lx, ly));
                        }
                    }
                }
                app.queue_touch(taps);
            }
            app.update(&controls, now, dt);
        } else {
            app.now = now;
        }

        painter.resize();
        painter.begin_frame();
        let shoot = capture.is_some() && frames >= 6;
        unsafe {
            ffi::BeginDrawing();
            ffi::ClearBackground(ui::clear_color(app.light_theme));
            ui::draw(&mut app, &mut painter, &controls);
            ffi::rlDrawRenderBatchActive();
            if let (true, Some(path)) = (shoot, &capture) {
                let image = ffi::LoadImageFromScreen();
                if image.format == ffi::PixelFormat::PIXELFORMAT_UNCOMPRESSED_R8G8B8A8 as i32 && !image.data.is_null() {
                    let len = (image.width * image.height * 4) as usize;
                    let px = std::slice::from_raw_parts_mut(image.data as *mut u8, len);
                    px.iter_mut().skip(3).step_by(4).for_each(|a| *a = 255);
                }
                if let Ok(c) = CString::new(path.as_str()) {
                    ffi::ExportImage(image, c.as_ptr());
                }
                ffi::UnloadImage(image);
            }
            ffi::EndDrawing();
        }
        if shoot || app.quit || unsafe { ffi::WindowShouldClose() } {
            break;
        }
    }

    drop(painter);
    drop(controls);
    unsafe {
        ffi::rlSetRenderBatchActive(std::ptr::null_mut());
        ffi::rlUnloadRenderBatch(*batch.as_mut());
        ffi::CloseWindow();
    }
}
