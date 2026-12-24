//! Pictures of files, small enough to stand in a list or as large as a
//! window. Three ways lead to one:
//!
//! - [`Store`] asks Windows for one that it has already, and never has it
//!   made or kept.
//! - [`Maker`] reads the common images itself, by Windows' own decoders, each
//!   named by its class, so nobody else's is ever loaded for it.
//! - [`extract`] has whoever knows a type of file make one. That may be other
//!   makers' code, so it is for the guest of Files and no other process.
//!
//! What is read here may have been made to do harm. A file is opened once,
//! its own bytes say what it is and how large, and what is too large is
//! turned away before a decoder sees it. The decoders are then asked for a
//! few lines at a time, so that whoever waits can give up in between.
use crate::icons::Image;

mod head;
mod made;
pub mod sample;
mod store;
pub use head::Form;
pub(crate) use made::{open, read, Made};
pub use made::{size, Maker, Miss};
pub use store::{extract, has_picture, Store};

/// The endings of images that are made here. The bytes decide later.
pub fn is_ours(ending: &str) -> bool {
    matches!(
        ending,
        "jpg" | "jpeg" | "jpe" | "jfif" | "png" | "gif" | "bmp" | "dib" | "webp"
    )
}
/// The size of a picture that fills a box as far as its shape lets it, and is
/// never larger than it was.
pub fn fit((w, h): (u32, u32), (wide, high): (u32, u32)) -> (u32, u32) {
    let k = (wide as f64 / w as f64).min(high as f64 / h as f64).min(1.);
    let side = |n: u32, most: u32| ((n as f64 * k).round() as u32).clamp(1, most.max(1));
    (side(w, wide), side(h, high))
}
/// Upright, however the camera was held.
fn turned(image: Image, turn: u8) -> Image {
    if !(2..=8).contains(&turn) {
        return image;
    }
    let (w, h) = (image.width as usize, image.height as usize);
    let from = image.pixels.as_chunks::<4>().0;
    let lies = turn >= 5;
    let (wide, high) = if lies { (h, w) } else { (w, h) };
    let mut pixels = Vec::with_capacity(from.len() * 4);
    for y in 0..high {
        for x in 0..wide {
            let (u, v) = match turn {
                2 => (w - 1 - x, y),
                3 => (w - 1 - x, h - 1 - y),
                4 => (x, h - 1 - y),
                5 => (y, x),
                6 => (y, h - 1 - x),
                7 => (w - 1 - y, h - 1 - x),
                _ => (w - 1 - y, x),
            };
            pixels.extend(from[v * w + u])
        }
    }
    Image {
        width: wide as u32,
        height: high as u32,
        pixels,
    }
}

#[test]
fn a_picture_fits_its_box_and_never_grows() {
    assert_eq!(fit((4000, 3000), (96, 96)), (96, 72));
    assert_eq!(fit((3000, 4000), (96, 96)), (72, 96));
    assert_eq!(fit((16, 16), (96, 96)), (16, 16));
    // A line stays a line.
    assert_eq!(fit((60000, 2), (96, 96)), (96, 1))
}
#[test]
fn every_way_a_camera_is_held_comes_out_upright() {
    // The letters of a picture two wide and three high, as the camera wrote
    // them down for each way it was held.
    let upright = "ABCDEF";
    let held = [
        (1, 2, "ABCDEF"),
        (2, 2, "BADCFE"),
        (3, 2, "FEDCBA"),
        (4, 2, "EFCDAB"),
        (5, 3, "ACEBDF"),
        (6, 3, "BDFACE"),
        (7, 3, "FDBECA"),
        (8, 3, "ECAFDB"),
    ];
    for (turn, wide, lies) in held {
        let image = Image {
            width: wide,
            height: 6 / wide,
            pixels: lies.bytes().flat_map(|b| [b; 4]).collect(),
        };
        let image = turned(image, turn);
        assert_eq!((image.width, image.height), (2, 3), "{turn}");
        let letters: Vec<u8> = image.pixels.iter().copied().step_by(4).collect();
        assert_eq!(String::from_utf8(letters).unwrap(), upright, "{turn}")
    }
}
