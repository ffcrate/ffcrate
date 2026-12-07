use crate::Bitmap;
pub(crate) use ffcrate_image::svg::normalize;

pub(crate) const SIDE: usize = 384;

pub(crate) fn render(source: &str) -> Result<Bitmap, String> {
    let image = ffcrate_image::svg::render(source, SIDE as u32, SIDE as u32, 0.92)?;
    let pixels = image.pixels().as_chunks::<4>().0.to_vec();
    Bitmap::rgba(SIDE, SIDE, pixels)
}
