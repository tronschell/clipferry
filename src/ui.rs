use std::{
    cmp::Reverse,
    fs,
    io::Read,
    net::IpAddr,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use chrono::{DateTime, Local};
use gpui::{
    App, AppContext as _, Bounds, ClipboardItem, Context, Div, ElementId, FontWeight, SharedString,
    Stateful, Svg, Window, WindowControlArea, black, canvas, div, fill, img, point, prelude::*, px,
    rgb, rgba, size, svg, white,
};
use qrcode::{Color, QrCode};

use crate::{
    server::{self, Outcome, PORT, Receiver},
    thumbnail::{self, Thumbnail},
};

const SHOWN_ITEMS: usize = 50;
const TEXT_PREVIEW_BYTES: u64 = 2048;
const REFRESH_EVERY: Duration = Duration::from_secs(5);
const QR_MODULE_PX: f32 = 5.;
const TAILSCALE_DOWNLOAD: &str = "https://tailscale.com/download/windows";

const BACKGROUND: u32 = 0x0a0a0b;
const TOOLTIP_BACKGROUND: u32 = 0x1c1c1f;
const PRIMARY: u32 = 0xededef;
const SECONDARY: u32 = 0x8b8b90;
const TERTIARY: u32 = 0x5f5f64;
const HAIRLINE: u32 = 0xffffff14;
const SURFACE: u32 = 0xffffff08;
const HOVER: u32 = 0xffffff12;

struct Item {
    path: PathBuf,
    bytes: u64,
    received: SystemTime,
    text: Option<SharedString>,
}

#[derive(Default)]
struct Received {
    newest: Vec<Item>,
    count: usize,
    bytes: u64,
}

pub struct Clipferry {
    receiver: Result<Receiver, String>,
    lan_ip: Option<IpAddr>,
    tailscale_ip: Option<IpAddr>,
    tailscale_installed: bool,
    received: Received,
    rejected: usize,
    last_error: Option<String>,
    qr_host: Option<IpAddr>,
    copied_host: Option<IpAddr>,
}

impl Clipferry {
    pub fn new(receiver: Result<Receiver, String>, cx: &mut Context<Self>) -> Self {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(REFRESH_EVERY).await;
                if this.update(cx, |this, cx| this.refresh(cx)).is_err() {
                    break;
                }
            }
        })
        .detach();

        let mut this = Self {
            receiver,
            lan_ip: None,
            tailscale_ip: None,
            tailscale_installed: false,
            received: Received::default(),
            rejected: 0,
            last_error: None,
            qr_host: None,
            copied_host: None,
        };
        this.refresh(cx);
        this
    }

    pub fn record(&mut self, outcome: Outcome, cx: &mut Context<Self>) {
        match outcome {
            Outcome::Received => self.last_error = None,
            Outcome::Rejected => self.rejected += 1,
            Outcome::Failed(error) => self.last_error = Some(error),
        }
        self.refresh(cx);
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        self.lan_ip = server::lan_ip();
        self.tailscale_ip = server::tailscale_ip();
        self.tailscale_installed = server::tailscale_installed();
        self.qr_host =
            self.qr_host.filter(|host| [self.lan_ip, self.tailscale_ip].contains(&Some(*host)));
        self.copied_host = None;
        if let Ok(receiver) = &self.receiver {
            let received = load_received(&receiver.received_dir);
            self.release_thumbnails_except(&received.newest, cx);
            self.received = received;
        }
        cx.notify();
    }

    pub fn release_thumbnails(&self, cx: &mut App) {
        self.release_thumbnails_except(&[], cx);
    }

    fn release_thumbnails_except(&self, still_shown: &[Item], cx: &mut App) {
        for item in self.received.newest.iter().filter(|item| item.text.is_none()) {
            if !still_shown.iter().any(|shown| shown.path == item.path) {
                thumbnail::release(&item.path, cx);
            }
        }
    }

    fn link(&self, host: IpAddr) -> Option<String> {
        let receiver = self.receiver.as_ref().ok()?;
        Some(format!("http://{host}:{PORT}/{}", receiver.token))
    }

    fn title_bar(&self) -> Div {
        let listening = self.receiver.is_ok();
        let status = div()
            .flex()
            .items_center()
            .gap_1p5()
            .h(px(22.))
            .px_2()
            .rounded_full()
            .border_1()
            .border_color(rgba(HAIRLINE))
            .text_size(px(12.))
            .child(
                div()
                    .size(px(7.))
                    .rounded_full()
                    .border_1()
                    .border_color(white())
                    .when(listening, |dot| dot.bg(white())),
            )
            .child(if listening { "Listening" } else { "Not listening" })
            .child(div().text_color(rgb(TERTIARY)).child(PORT.to_string()));

        let drag_area = div()
            .flex_1()
            .h_full()
            .flex()
            .items_center()
            .gap_2()
            .pl_4()
            .pr_2()
            .window_control_area(WindowControlArea::Drag)
            .child(div().size(px(10.)).rounded_full().bg(white()))
            .child(div().flex_1().font_weight(FontWeight::MEDIUM).child("Clipferry"))
            .child(status);

        div().h(px(44.)).flex().flex_none().items_center().pr_2().child(drag_area).child(
            icon_button("close", "close", "Close to tray")
                .on_click(|_, window, _| window.remove_window()),
        )
    }

    fn problems(&self) -> impl Iterator<Item = Div> {
        let not_listening = self.receiver.as_ref().err().cloned();
        let rejected =
            (self.rejected > 0).then(|| format!("{} rejected, wrong link", self.rejected));
        let failed = self.last_error.as_ref().map(|error| format!("Last failed: {error}"));
        not_listening.into_iter().chain(rejected).chain(failed).map(|problem| {
            div()
                .flex()
                .items_center()
                .gap_2p5()
                .px_3()
                .py_2()
                .rounded_lg()
                .bg(rgba(SURFACE))
                .text_color(rgb(SECONDARY))
                .child(icon("alert"))
                .child(problem)
        })
    }

    fn network_row(
        &self,
        name: &'static str,
        icon_name: &'static str,
        ip: Option<IpAddr>,
        cx: &mut Context<Self>,
    ) -> Div {
        let row = network_label(name, icon_name);
        let Some(ip) = ip else {
            return row.child(div().text_color(rgb(TERTIARY)).child("Not connected"));
        };
        let row =
            row.child(div().flex_1().text_color(rgb(SECONDARY)).child(format!("{ip}:{PORT}")));
        let Some(link) = self.link(ip) else {
            return row;
        };
        let (copy_icon, copy_tip) =
            if self.copied_host == Some(ip) { ("check", "Copied") } else { ("copy", "Copy link") };
        row.child(icon_button((name, 0usize), copy_icon, copy_tip).on_click(cx.listener(
            move |this, _, _, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(link.clone()));
                this.copied_host = Some(ip);
                cx.notify();
            },
        )))
        .child(
            icon_button((name, 1usize), "qr", "Show QR code")
                .when(self.qr_host == Some(ip), |button| button.bg(rgba(HOVER)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.qr_host = (this.qr_host != Some(ip)).then_some(ip);
                    cx.notify();
                })),
        )
    }

    fn tailscale_row(&self, cx: &mut Context<Self>) -> Div {
        if self.tailscale_ip.is_some() || self.tailscale_installed {
            return self.network_row("Tailscale", "globe", self.tailscale_ip, cx);
        }
        network_label("Tailscale", "globe")
            .child(div().flex_1().text_color(rgb(TERTIARY)).child("Not installed"))
            .child(
                text_button("install-tailscale", "download", "Install")
                    .on_click(|_, _, cx| cx.open_url(TAILSCALE_DOWNLOAD)),
            )
    }

    fn qr_panel(&self) -> Option<Div> {
        let code = QrCode::new(self.link(self.qr_host?)?).ok()?;
        let modules_per_side = code.width();
        let dark_modules: Vec<bool> =
            code.to_colors().into_iter().map(|color| color == Color::Dark).collect();
        let module = px(QR_MODULE_PX);

        let modules = canvas(
            |_, _, _| (),
            move |bounds, _, window, _| {
                for (index, _) in dark_modules.iter().enumerate().filter(|(_, dark)| **dark) {
                    let column = (index % modules_per_side) as f32;
                    let row = (index / modules_per_side) as f32;
                    let origin = bounds.origin + point(module * column, module * row);
                    window.paint_quad(fill(Bounds::new(origin, size(module, module)), black()));
                }
            },
        )
        .size(module * modules_per_side as f32);

        Some(
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap_3()
                .py_4()
                .border_t_1()
                .border_color(rgba(HAIRLINE))
                .child(div().p_3().rounded_lg().bg(white()).child(modules))
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(rgb(SECONDARY))
                        .child("Scan with the iPhone camera, then copy the link"),
                ),
        )
    }

    fn received_header(&self) -> Div {
        let totals = format!("{} · {}", self.received.count, human_size(self.received.bytes));
        let header = div()
            .flex()
            .flex_none()
            .items_center()
            .gap_2()
            .pl_4()
            .pr_3()
            .pt_4()
            .pb_1()
            .child(div().font_weight(FontWeight::MEDIUM).child("Received"))
            .child(div().flex_1().text_color(rgb(TERTIARY)).child(totals));
        let Ok(receiver) = &self.receiver else {
            return header;
        };
        let received_dir = receiver.received_dir.clone();
        header.child(
            text_button("open-folder", "folder", "Open folder")
                .on_click(move |_, _, cx| cx.open_with_system(&received_dir)),
        )
    }
}

impl Render for Clipferry {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let networks = div()
            .rounded_lg()
            .border_1()
            .border_color(rgba(HAIRLINE))
            .bg(rgba(SURFACE))
            .child(self.network_row("Wi-Fi", "wifi", self.lan_ip, cx))
            .child(self.tailscale_row(cx).border_t_1().border_color(rgba(HAIRLINE)))
            .children(self.qr_panel());

        let items = div().id("items").flex_1().px_2().pb_2().overflow_y_scroll();
        let items = if self.received.newest.is_empty() {
            items.child(
                div().px_2().py_2().text_color(rgb(TERTIARY)).child("Nothing received yet"),
            )
        } else {
            items.children(self.received.newest.iter().enumerate().map(item_row))
        };

        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(BACKGROUND))
            .text_color(rgb(PRIMARY))
            .text_size(px(13.))
            .child(self.title_bar())
            .child(
                div()
                    .flex()
                    .flex_none()
                    .flex_col()
                    .gap_2()
                    .px_3()
                    .children(self.problems())
                    .child(networks),
            )
            .child(self.received_header())
            .child(items)
    }
}

struct Tooltip(&'static str);

impl Render for Tooltip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .px_2()
            .py_1()
            .rounded_md()
            .border_1()
            .border_color(rgba(HAIRLINE))
            .bg(rgb(TOOLTIP_BACKGROUND))
            .text_color(rgb(PRIMARY))
            .text_size(px(12.))
            .child(self.0)
    }
}

fn item_row((index, item): (usize, &Item)) -> Div {
    let path = item.path.clone();
    let (icon_name, preview) = match &item.text {
        Some(text) => ("text", div().line_clamp(3).child(text.clone()).into_any_element()),
        None => {
            let path = item.path.clone();
            let thumbnail =
                img(move |window: &mut Window, cx: &mut App| window.use_asset::<Thumbnail>(&path, cx));
            let height = px(thumbnail::SHOWN_HEIGHT as f32);
            ("image", thumbnail.h(height).rounded_md().into_any_element())
        }
    };
    let received = DateTime::<Local>::from(item.received).format("%b %-d, %H:%M");
    div()
        .flex()
        .gap_2p5()
        .px_2()
        .py_2()
        .rounded_lg()
        .hover(|style| style.bg(rgba(SURFACE)))
        .child(div().pt(px(1.)).child(icon(icon_name)))
        .child(
            div().flex_1().min_w_0().flex().flex_col().gap_1p5().child(preview).child(
                div()
                    .text_size(px(12.))
                    .text_color(rgb(TERTIARY))
                    .child(format!("{received} · {}", human_size(item.bytes))),
            ),
        )
        .child(
            icon_button(("reveal", index), "folder", "Show in folder")
                .on_click(move |_, _, cx| cx.reveal_path(&path)),
        )
}

fn icon(name: &'static str) -> Svg {
    svg().path(name).size(px(15.)).flex_none().text_color(rgb(SECONDARY))
}

fn icon_button(id: impl Into<ElementId>, icon_name: &'static str, tip: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(28.))
        .rounded_md()
        .cursor_pointer()
        .hover(|style| style.bg(rgba(HOVER)))
        .tooltip(move |_, cx| cx.new(|_| Tooltip(tip)).into())
        .child(icon(icon_name))
}

fn text_button(id: &'static str, icon_name: &'static str, label: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .gap_1p5()
        .h(px(26.))
        .px_2()
        .rounded_md()
        .border_1()
        .border_color(rgba(HAIRLINE))
        .text_size(px(12.))
        .cursor_pointer()
        .hover(|style| style.bg(rgba(HOVER)))
        .child(icon(icon_name))
        .child(label)
}

fn network_label(name: &'static str, icon_name: &'static str) -> Div {
    div()
        .h(px(42.))
        .flex()
        .items_center()
        .gap_2p5()
        .pl_3()
        .pr_2()
        .child(icon(icon_name))
        .child(div().w(px(70.)).child(name))
}

fn load_received(dir: &Path) -> Received {
    let mut files: Vec<(SystemTime, u64, PathBuf)> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let metadata = entry.metadata().ok().filter(|metadata| metadata.is_file())?;
            Some((metadata.modified().ok()?, metadata.len(), entry.path()))
        })
        .collect();
    files.sort_by_key(|(modified, ..)| Reverse(*modified));

    Received {
        count: files.len(),
        bytes: files.iter().map(|(_, bytes, _)| bytes).sum(),
        newest: files
            .into_iter()
            .take(SHOWN_ITEMS)
            .map(|(received, bytes, path)| Item { text: text_preview(&path), received, bytes, path })
            .collect(),
    }
}

fn text_preview(path: &Path) -> Option<SharedString> {
    if path.extension()? != "txt" {
        return None;
    }
    let mut head = Vec::new();
    fs::File::open(path).ok()?.take(TEXT_PREVIEW_BYTES).read_to_end(&mut head).ok()?;
    Some(String::from_utf8_lossy(&head).into_owned().into())
}

fn human_size(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["B", "KB", "MB", "GB"];
    let exponent = (bytes.max(1).ilog(1024) as usize).min(UNITS.len() - 1);
    if exponent == 0 {
        return format!("{bytes} B");
    }
    format!("{:.1} {}", bytes as f64 / 1024f64.powi(exponent as i32), UNITS[exponent])
}
