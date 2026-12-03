mod app;
mod browser;
mod design;
mod html;
mod pages;

use gpui_kit::{component::TitleBar, *};
use std::{path::PathBuf, time::Duration};

struct Engine(Task<()>);
impl Global for Engine {}

fn main() {
    #[cfg(all(windows, target_feature = "crt-static"))]
    if let Some(code) = zebkit::win_startup() {
        std::process::exit(code);
    }
    if let Err(error) = run() {
        eprintln!("Wikit: {error}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let mut args = std::env::args();
    let mut engine_args = vec![args.next().unwrap_or_default()];
    let mut directory = None;
    let mut dictionary = None;
    let mut word = None;
    let mut smoke = None;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--version" => {
                println!("Wikit {}", env!("CARGO_PKG_VERSION"));
                return Ok(());
            }
            "--data-dir" => {
                directory = Some(PathBuf::from(args.next().ok_or("--data-dir needs a path")?))
            }
            "--dictionary" => {
                dictionary = Some(args.next().ok_or("--dictionary needs a path or URL")?)
            }
            "--word" => word = Some(args.next().ok_or("--word needs a word")?),
            "--smoke-test" => {
                smoke = Some(PathBuf::from(
                    args.next().ok_or("--smoke-test needs a PNG path")?,
                ))
            }
            _ if arg.starts_with("--") => engine_args.push(arg),
            _ => return Err(format!("Unknown argument: {arg}")),
        }
    }
    let directory = directory
        .or_else(data_directory)
        .ok_or("Cannot find the private app data directory")?;
    std::fs::create_dir_all(&directory).map_err(|e| e.to_string())?;
    if !pages::register() {
        return Err("Cannot register the dictionary resource scheme".into());
    }
    // Native Chromium children need the Win32 child-window composition path.
    #[cfg(target_os = "windows")]
    unsafe {
        std::env::set_var("GPUI_DISABLE_DIRECT_COMPOSITION", "true")
    };
    #[cfg(target_os = "linux")]
    let application = gpui_kit::platform::linux(WindowingModes::X11);
    #[cfg(not(target_os = "linux"))]
    let application = gpui_kit::application();
    application
        .with_assets(gpui_kit::assets::Assets)
        .run(move |cx| {
            gpui_kit::init(cx);
            design::apply(cx);
            app::bind_keys(cx);
            match browser::start(&directory.join("zebkit"), engine_args, cx) {
                Ok(task) => cx.set_global(Engine(task)),
                Err(error) => {
                    eprintln!("Cannot start zebkit: {error}");
                    std::process::exit(1);
                }
            }
            pages::serve();
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                    None,
                    size(px(1240.), px(820.)),
                    cx,
                ))),
                window_min_size: Some(size(px(720.), px(620.))),
                app_id: Some("com.zhqli.wikit".into()),
                ..TitleBar::window_options()
            };
            let mut root = None;
            gpui_kit::open_window(options, cx, |window, cx| {
                window.set_window_title("Wikit");
                window.on_window_should_close(cx, |_, cx| {
                    cx.quit();
                    // Let GPUI stop its Win32 loop before destroying the parent
                    // window of a live Chromium view.
                    !cfg!(target_os = "windows")
                });
                let view = cx.new(|cx| {
                    app::Wikit::new(directory, dictionary, word, smoke.clone(), window, cx)
                });
                root = Some(view.downgrade());
                view
            })
            .expect("open Wikit's window");
            #[cfg(target_os = "windows")]
            cx.on_app_quit(|cx| {
                drop(cx.remove_global::<Engine>().0);
                async {}
            })
            .detach();
            #[cfg(not(target_os = "windows"))]
            cx.on_app_quit(move |cx| {
                if let Some(root) = &root {
                    let _ = root.update(cx, |view, _| view.close());
                }
                drop(cx.remove_global::<Engine>().0);
                async {
                    zebkit::shutdown();
                }
            })
            .detach();
            if smoke.is_some() {
                cx.spawn(async move |cx| {
                    cx.background_executor()
                        .timer(Duration::from_secs(45))
                        .await;
                    eprintln!("Desktop smoke test timed out");
                    std::process::exit(1);
                })
                .detach();
            }
            cx.activate(true);
        });
    // On Win32, closing Chromium windows dispatches native messages. Let GPUI
    // finish its borrowed shutdown callback before those messages can re-enter it.
    #[cfg(target_os = "windows")]
    if !zebkit::shutdown() {
        return Err("Cannot shut down zebkit".into());
    }
    Ok(())
}

fn data_directory() -> Option<PathBuf> {
    // Preserve NSH's existing app identity and data locations when upgrading.
    #[cfg(target_os = "macos")]
    {
        Some(
            directories::BaseDirs::new()?
                .home_dir()
                .join("Library/Application Support/com.zhqli.wikit"),
        )
    }
    #[cfg(target_os = "windows")]
    {
        Some(
            directories::BaseDirs::new()?
                .data_dir()
                .join("com.zhqli.wikit"),
        )
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        Some(
            directories::BaseDirs::new()?
                .data_dir()
                .join("com.zhqli.wikit"),
        )
    }
}
