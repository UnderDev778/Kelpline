use std::{fs, path::Path};

use image::codecs::ico::{IcoEncoder, IcoFrame};
use resvg::{tiny_skia, usvg};

const SIZES: [u32; 8] = [16, 20, 24, 32, 40, 48, 64, 256];

fn draw(tree: &usvg::Tree, side: u32) -> Vec<u8> {
    let mut picture = tiny_skia::Pixmap::new(side, side).expect("sizes are not zero");
    let scale = side as f32 / tree.size().width();
    let scale = tiny_skia::Transform::from_scale(scale, scale);
    resvg::render(tree, scale, &mut picture.as_mut());
    picture.take_demultiplied()
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let options = usvg::Options::default();
    let read = |name: &str| -> Result<usvg::Tree, Box<dyn std::error::Error>> {
        Ok(usvg::Tree::from_data(&fs::read(assets.join(name))?, &options)?)
    };
    // Below 32 pixels the leaves need to be plainer and larger.
    let (large, small) = (read("logo.svg")?, read("logo-small.svg")?);
    let frames = SIZES
        .iter()
        .map(|&side| {
            let tree = if side < 32 { &small } else { &large };
            IcoFrame::as_png(&draw(tree, side), side, side, image::ColorType::Rgba8.into())
        })
        .collect::<Result<Vec<_>, _>>()?;
    IcoEncoder::new(fs::File::create(assets.join("kelpline.ico"))?).encode_images(&frames)?;
    let picture = image::RgbaImage::from_raw(512, 512, draw(&large, 512)).expect("512 by 512");
    picture.save(assets.join("logo.png"))?;

    // All sizes side by side, to judge them by eye.
    if let Some(sheet) = std::env::args_os().nth(1) {
        let mut all = image::RgbaImage::from_pixel(1010, 540, image::Rgba([120, 120, 124, 255]));
        image::imageops::overlay(&mut all, &picture, 12, 14);
        let mut x = 540;
        for &side in SIZES.iter().take(7) {
            let tree = if side < 32 { &small } else { &large };
            let small = image::RgbaImage::from_raw(side, side, draw(tree, side)).expect("square");
            image::imageops::overlay(&mut all, &small, x, 20);
            let zoomed = image::imageops::resize(&small, 96, 96, image::imageops::FilterType::Nearest);
            if side < 40 {
                let n = SIZES.iter().position(|s| *s == side).unwrap_or(0) as i64;
                image::imageops::overlay(&mut all, &zoomed, 540 + n * 110, 130);
            }
            x += i64::from(side) + 12;
        }
        all.save(sheet)?;
    }
    Ok(())
}
