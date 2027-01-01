use std::{
    path::{Path, PathBuf},
    sync::{Arc, LazyLock},
};

use futures::lock::Mutex;
use gpui::{App, Asset, ImageCacheError, RenderImage};
use image::{DynamicImage, Frame, ImageDecoder, ImageReader, ImageResult, RgbaImage};

pub const SHOWN_HEIGHT: u32 = 132;
const PIXEL_HEIGHT: u32 = SHOWN_HEIGHT * 2;

static ONE_FULL_SIZE_IMAGE_AT_A_TIME: LazyLock<Mutex<()>> = LazyLock::new(Mutex::default);

pub struct Thumbnail;

impl Asset for Thumbnail {
    type Source = PathBuf;
    type Output = Result<Arc<RenderImage>, ImageCacheError>;

    fn load(path: PathBuf, _: &mut App) -> impl Future<Output = Self::Output> + Send + 'static {
        async move {
            let _turn = ONE_FULL_SIZE_IMAGE_AT_A_TIME.lock().await;
            let frame = Frame::new(bgra_thumbnail(&path)?);
            Ok(Arc::new(RenderImage::new(vec![frame])))
        }
    }
}

pub fn release(path: &PathBuf, cx: &mut App) {
    if let Some(Ok(image)) = cx.fetch_asset::<Thumbnail>(path) {
        cx.drop_image(image, None);
    }
    cx.remove_asset::<Thumbnail>(path);
}

fn bgra_thumbnail(path: &Path) -> ImageResult<RgbaImage> {
    let mut decoder = ImageReader::open(path)?.into_decoder()?;
    let orientation = decoder.orientation()?;
    let mut image = DynamicImage::from_decoder(decoder)?;
    image.apply_orientation(orientation);
    if image.height() > PIXEL_HEIGHT {
        image = image.thumbnail(u32::MAX, PIXEL_HEIGHT);
    }
    let mut pixels = image.into_rgba8();
    for pixel in pixels.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    Ok(pixels)
}
