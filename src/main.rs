// GUI subsystem: no console window when the exe is launched from Explorer
// or a shortcut. Asserted at build time by checking the PE Subsystem field.
#![windows_subsystem = "windows"]

mod detect;
mod launch;
mod model;
mod native_icon;
mod online_icon;
mod selfcheck;
mod store;
mod text_input;
mod ui;
mod window_ctrl;

use gpui::{
    App, AppContext, Application, Bounds, KeyBinding, TitlebarOptions, WindowBounds, WindowOptions,
    px, size,
};

fn main() {
    // Headless self-check mode, used by CI to assert the invariants that the
    // GUI itself cannot expose (no duplicate shortcuts, icon sources present).
    // It runs before GPUI takes over the process and never opens a window.
    //
    // Usage: MWToolBox.exe --self-check [report-path]
    if let Some(index) = std::env::args().position(|arg| arg == "--self-check") {
        let report_path = std::env::args().nth(index + 1);
        match selfcheck::run(report_path.as_deref()) {
            Ok(()) => std::process::exit(0),
            Err(message) => {
                eprintln!("{message}");
                std::process::exit(1);
            }
        }
    }

    Application::new().run(|cx: &mut App| {
        cx.bind_keys(text_input::key_bindings());
        cx.bind_keys([
            KeyBinding::new("enter", ui::Confirm, None),
            KeyBinding::new("escape", ui::Cancel, None),
        ]);

        let bounds = Bounds::centered(None, size(px(1120.), px(760.)), cx);
        let handle = cx
            .open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    titlebar: Some(TitlebarOptions {
                        title: None,
                        appears_transparent: true,
                        ..Default::default()
                    }),
                    window_min_size: Some(size(px(760.), px(520.))),
                    ..Default::default()
                },
                |_, cx| cx.new(ui::ToolboxView::new),
            )
            .expect("failed to open main window");

        let view = handle
            .update(cx, |_, _, cx| cx.entity())
            .expect("failed to obtain view handle");

        cx.on_action({
            let view = view.clone();
            move |_: &ui::Confirm, cx: &mut App| {
                view.update(cx, |this, cx| this.confirm(cx));
            }
        });
        cx.on_action({
            let view = view.clone();
            move |_: &ui::Cancel, cx: &mut App| {
                view.update(cx, |this, cx| this.cancel(cx));
            }
        });

        cx.activate(true);
    });
}
