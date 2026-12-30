//! Only this module calls the optional artwork library. The generated symbols
//! encode the ABI version and layout digest. Rendering runs on the Slint thread.
use slint::Image;

include!("frame.rs");

pub const HAS_ARTWORK: bool = cfg!(u60_native);

#[cfg(u60_native)]
pub type Backend = screen_engine::compositor::Rgb565;
#[cfg(not(u60_native))]
pub type Backend = screen_engine::compositor::Slint;

#[cfg(u60_native)]
pub fn paint_rgb565(frame: &Frame) -> Option<Vec<u16>> {
    let mut pixels = vec![0u16; 320 * 480];
    // SAFETY: both sides check the layout and bounds and retain neither pointer.
    let result =
        unsafe { u60_render_rgb565(frame, size_of::<Frame>(), pixels.as_mut_ptr(), pixels.len()) };
    (result == 0).then_some(pixels)
}

#[cfg(u60_native)]
pub fn paint(frame: &Frame) -> Option<Image> {
    use slint::{Rgb8Pixel, SharedPixelBuffer};
    let mut pixels = SharedPixelBuffer::<Rgb8Pixel>::new(320, 480);
    let buf = pixels.make_mut_bytes();
    // SAFETY: the byte count covers the full native target, including for the cropped bar.
    let result = unsafe { u60_render(frame, size_of::<Frame>(), buf.as_mut_ptr(), buf.len()) };
    if result != 0 {
        return None;
    }
    if frame.page == 6 {
        let mut bar = SharedPixelBuffer::<Rgb8Pixel>::new(320, 28);
        bar.make_mut_bytes().copy_from_slice(&buf[..320 * 28 * 3]);
        return Some(Image::from_rgb8(bar));
    }
    Some(Image::from_rgb8(pixels))
}

#[cfg(not(u60_native))]
pub fn paint_rgb565(_: &Frame) -> Option<Vec<u16>> {
    None
}

#[cfg(not(u60_native))]
pub fn paint(_: &Frame) -> Option<Image> {
    None
}
