#![windows_subsystem = "windows"]

mod icons;
mod server;
mod thumbnail;
mod ui;

use std::sync::Arc;

use futures::{
    StreamExt,
    channel::mpsc::{self, UnboundedSender},
};
use gpui::{
    App, AppContext, Bounds, Entity, QuitMode, TaskExt, TitlebarOptions, WindowBounds,
    WindowOptions, px, size,
};
use gpui_platform::application;
use tray_icon::{
    Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
    menu::{Menu, MenuEvent, MenuItem},
};

use server::Outcome;
use ui::Clipferry;

pub enum Signal {
    OpenWindow,
    Quit,
    Server(Outcome),
}

fn main() {
    application().with_assets(icons::Icons).with_quit_mode(QuitMode::Explicit).run(|cx: &mut App| {
        let (signals, mut incoming) = mpsc::unbounded();
        let tray = build_tray(signals.clone());
        let receiver = server::start(signals).map_err(|error| error.to_string());
        let view = cx.new(|cx| Clipferry::new(receiver, cx));
        show_window(view.clone(), cx);

        let closed_view = view.clone();
        cx.on_window_closed(move |cx, _| {
            closed_view.update(cx, |view, cx| view.release_thumbnails(cx));
        })
        .detach();

        cx.spawn(async move |cx| {
            let _tray = tray;
            while let Some(signal) = incoming.next().await {
                cx.update(|cx| match signal {
                    Signal::OpenWindow => show_window(view.clone(), cx),
                    Signal::Quit => cx.quit(),
                    Signal::Server(outcome) => view.update(cx, |view, cx| view.record(outcome, cx)),
                });
            }
        })
        .detach();
    });
}

fn show_window(view: Entity<Clipferry>, cx: &mut App) {
    if let Some(window) = cx.windows().first() {
        window.update(cx, |_, window, _| window.activate_window()).ok();
        return;
    }
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
            None,
            size(px(400.), px(660.)),
            cx,
        ))),
        titlebar: Some(TitlebarOptions {
            title: Some("Clipferry".into()),
            appears_transparent: true,
            ..Default::default()
        }),
        window_min_size: Some(size(px(360.), px(360.))),
        ..Default::default()
    };
    cx.open_window(options, move |_, _| view).detach_and_log_err(cx);
}

fn build_tray(signals: UnboundedSender<Signal>) -> TrayIcon {
    let open = MenuItem::new("Open", true, None);
    let quit = MenuItem::new("Quit", true, None);
    let menu = Menu::new();
    menu.append_items(&[&open, &quit]).expect("tray menu");

    let quit_id = quit.id().clone();
    let menu_signals = signals.clone();
    MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
        let signal = if event.id == quit_id { Signal::Quit } else { Signal::OpenWindow };
        let _ = menu_signals.unbounded_send(signal);
    })));
    TrayIconEvent::set_event_handler(Some(move |event| {
        if let TrayIconEvent::Click {
            button: MouseButton::Left,
            button_state: MouseButtonState::Up,
            ..
        } = event
        {
            let _ = signals.unbounded_send(Signal::OpenWindow);
        }
    }));

    TrayIconBuilder::new()
        .with_tooltip("Clipferry")
        .with_icon(white_disc_with_black_ring())
        .with_menu(Box::new(menu))
        .with_menu_on_left_click(false)
        .build()
        .expect("tray icon")
}

fn white_disc_with_black_ring() -> Icon {
    const SIZE: i32 = 32;
    let pixels = (0..SIZE * SIZE)
        .flat_map(|index| {
            let (x, y) = (index % SIZE - SIZE / 2, index / SIZE - SIZE / 2);
            match x * x + y * y {
                0..=100 => [255, 255, 255, 255],
                101..=196 => [0, 0, 0, 255],
                _ => [0; 4],
            }
        })
        .collect();
    Icon::from_rgba(pixels, SIZE as u32, SIZE as u32).expect("tray image")
}
