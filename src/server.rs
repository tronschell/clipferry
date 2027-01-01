use std::{
    borrow::Cow,
    env, fs,
    io::{BufRead, Cursor, Read, Seek},
    net::{IpAddr, UdpSocket},
    path::{Path, PathBuf},
    thread,
};

use arboard::{Clipboard, ImageData};
use chrono::Local;
use futures::channel::mpsc::UnboundedSender;
use image::{
    DynamicImage, GrayAlphaImage, GrayImage, ImageDecoder, ImageReader, ImageResult, RgbImage,
    RgbaImage, codecs::jpeg::JpegEncoder,
};
use tiny_http::{Method, Request, Response, Server};
use zune_heic::{
    HeifDecoder,
    zune_core::{bytestream::ZCursor, colorspace::ColorSpace},
};

use crate::Signal;

pub const PORT: u16 = 8765;
const MAX_BODY_BYTES: u64 = 64 * 1024 * 1024;

pub type AnyResult<T> = Result<T, Box<dyn std::error::Error + Send + Sync>>;

pub enum Outcome {
    Received,
    Rejected,
    Failed(String),
}

pub struct Receiver {
    pub token: String,
    pub received_dir: PathBuf,
}

pub fn start(signals: UnboundedSender<Signal>) -> AnyResult<Receiver> {
    let exe = std::env::current_exe()?;
    let token = load_or_create_token(&exe.with_file_name("token.txt"))?;
    let received_dir = exe.with_file_name("received");
    fs::create_dir_all(&received_dir)?;
    let server = Server::http(("0.0.0.0", PORT))?;

    let receiver = Receiver { token: token.clone(), received_dir: received_dir.clone() };
    thread::spawn(move || {
        for mut request in server.incoming_requests() {
            let authorized = *request.method() == Method::Post
                && request.url().strip_prefix('/') == Some(token.as_str());
            let (response, outcome) = if !authorized {
                (Response::from_string("forbidden").with_status_code(403), Outcome::Rejected)
            } else {
                match receive(&mut request, &received_dir) {
                    Ok(kind) => (Response::from_string(kind), Outcome::Received),
                    Err(error) => (
                        Response::from_string(error.to_string()).with_status_code(500),
                        Outcome::Failed(error.to_string()),
                    ),
                }
            };
            let _ = request.respond(response);
            let _ = signals.unbounded_send(Signal::Server(outcome));
        }
    });
    Ok(receiver)
}

pub fn lan_ip() -> Option<IpAddr> {
    local_ip_toward("8.8.8.8:80").filter(|ip| !is_tailscale(ip))
}

pub fn tailscale_ip() -> Option<IpAddr> {
    local_ip_toward("100.100.100.100:80").filter(is_tailscale)
}

pub fn tailscale_installed() -> bool {
    env::var_os("ProgramFiles")
        .is_some_and(|programs| Path::new(&programs).join("Tailscale/tailscale.exe").exists())
}

fn local_ip_toward(target: &str) -> Option<IpAddr> {
    let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect(target).ok()?;
    Some(socket.local_addr().ok()?.ip())
}

fn is_tailscale(ip: &IpAddr) -> bool {
    matches!(ip, IpAddr::V4(v4) if v4.octets()[0] == 100 && v4.octets()[1] & 0xC0 == 64)
}

fn load_or_create_token(path: &Path) -> AnyResult<String> {
    if let Ok(saved) = fs::read_to_string(path)
        && !saved.trim().is_empty()
    {
        return Ok(saved.trim().to_owned());
    }
    let mut random = [0u8; 16];
    getrandom::fill(&mut random)?;
    let token: String = random.iter().map(|byte| format!("{byte:02x}")).collect();
    fs::write(path, &token)?;
    Ok(token)
}

fn receive(request: &mut Request, received_dir: &Path) -> AnyResult<&'static str> {
    let mut body = Vec::new();
    request.as_reader().take(MAX_BODY_BYTES).read_to_end(&mut body)?;
    if body.is_empty() {
        return Err("the phone sent an empty clipboard".into());
    }
    let mut clipboard = Clipboard::new()?;
    let file_stem = received_dir.join(Local::now().format("%Y-%m-%d_%H-%M-%S%.3f").to_string());

    let Some(picture) = decode_picture(&body) else {
        let text = String::from_utf8(body).map_err(|_| "not text, PNG, JPEG or HEIF")?;
        clipboard.set_text(text.as_str())?;
        fs::write(file_stem.with_added_extension("txt"), text)?;
        return Ok("text");
    };
    let pixels = picture.image.into_rgba8();
    clipboard.set_image(ImageData {
        width: pixels.width() as usize,
        height: pixels.height() as usize,
        bytes: Cow::from(pixels.as_raw()),
    })?;
    fs::write(
        file_stem.with_added_extension(picture.extension),
        picture.converted_file.as_deref().unwrap_or(&body),
    )?;
    Ok("image")
}

struct Picture {
    image: DynamicImage,
    extension: &'static str,
    converted_file: Option<Vec<u8>>,
}

fn decode_picture(body: &[u8]) -> Option<Picture> {
    let reader = ImageReader::new(Cursor::new(body)).with_guessed_format().ok()?;
    let format = reader.format();
    if let Ok(image) = decode_upright(reader) {
        let extension = format?.extensions_str()[0];
        return Some(Picture { image, extension, converted_file: None });
    }
    let image = decode_heif(body)?;
    let mut jpeg = Vec::new();
    image.to_rgb8().write_with_encoder(JpegEncoder::new_with_quality(&mut jpeg, 90)).ok()?;
    Some(Picture { image, extension: "jpg", converted_file: Some(jpeg) })
}

pub fn decode_upright(reader: ImageReader<impl BufRead + Seek>) -> ImageResult<DynamicImage> {
    let mut decoder = reader.into_decoder()?;
    let orientation = decoder.orientation()?;
    let mut image = DynamicImage::from_decoder(decoder)?;
    image.apply_orientation(orientation);
    Ok(image)
}

fn decode_heif(body: &[u8]) -> Option<DynamicImage> {
    if body.get(4..8) != Some(b"ftyp") {
        return None;
    }
    let mut decoder = HeifDecoder::new(ZCursor::new(body));
    let pixels = decoder.decode().ok()?;
    let (width, height) = (decoder.width()? as u32, decoder.height()? as u32);
    Some(match decoder.colorspace()? {
        ColorSpace::RGB => RgbImage::from_raw(width, height, pixels)?.into(),
        ColorSpace::RGBA => RgbaImage::from_raw(width, height, pixels)?.into(),
        ColorSpace::Luma => GrayImage::from_raw(width, height, pixels)?.into(),
        ColorSpace::LumaA => GrayAlphaImage::from_raw(width, height, pixels)?.into(),
        _ => return None,
    })
}
