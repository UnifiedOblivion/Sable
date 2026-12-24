//! How long a film or a sound is, and bringing a file here that lies in a
//! cloud. Whoever knows the type of a file is asked, and that may be other
//! makers' code: this is for the process that makes pictures.
use super::*;
use std::{fs::File, io::Read};
use windows::{
    core::HSTRING,
    Win32::{
        Foundation::PROPERTYKEY,
        Storage::EnhancedStorage::*,
        System::Com::StructuredStorage::PropVariantToUInt64,
        UI::Shell::{Common::*, PropertiesSystem::*, *},
    },
};

/// What a film says of itself. A sound has no size.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Film {
    /// In seconds.
    pub long: Option<f64>,
    pub size: Option<(u32, u32)>,
}
/// Whether files of this type take time. Only the registry is asked.
pub fn is_film(ending: &str) -> bool {
    let (mut kind, mut how) = (PERCEIVED::default(), 0);
    let ending = HSTRING::from(format!(".{ending}"));
    let asked = unsafe { AssocGetPerceivedType(&ending, &mut kind, &mut how, None) };
    asked.is_ok() && matches!(kind, PERCEIVED_TYPE_VIDEO | PERCEIVED_TYPE_AUDIO)
}
pub fn film(path: &Path) -> Film {
    crate::listing::waits::may();
    if out_of_reach(path) {
        return Film::default();
    }
    unsafe {
        let store: windows::core::Result<IPropertyStore> =
            SHGetPropertyStoreFromParsingName(&HSTRING::from(path), None, GPS_DEFAULT);
        let Ok(store) = store else {
            return Film::default();
        };
        let number = |key: &PROPERTYKEY| {
            let value = store.GetValue(key).ok()?;
            PropVariantToUInt64(&value).ok().filter(|n| *n > 0)
        };
        let side = |key| number(key).and_then(|n| u32::try_from(n).ok());
        let size = side(&PKEY_Video_FrameWidth).zip(side(&PKEY_Video_FrameHeight));
        // One that was filmed with the phone held upright lies on its side.
        let lies = number(&PKEY_Video_Orientation).is_some_and(|turn| turn % 180 == 90);
        Film {
            long: number(&PKEY_Media_Duration).map(|n| n as f64 / 1e7),
            size: size.map(|(w, h)| if lies { (h, w) } else { (w, h) }),
        }
    }
}
/// Bring a file to this PC. Whoever keeps it in a cloud does so when it is
/// read, and this comes back when all of it is there.
pub fn fetch(path: &Path) -> bool {
    crate::listing::waits::may();
    if out_of_reach(path) {
        return false;
    }
    let Ok(mut file) = File::open(path) else {
        return false;
    };
    let mut some = vec![0; 1 << 20];
    loop {
        match file.read(&mut some) {
            Ok(0) => return true,
            Ok(_) => {}
            Err(_) => return false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::listing::tests::Scratch;

    /// Silence, as it is written on a disc.
    fn sound(seconds: u32) -> Vec<u8> {
        let data = seconds * 8000;
        let mut all = b"RIFF".to_vec();
        all.extend((36 + data).to_le_bytes());
        all.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
        all.extend(8000u32.to_le_bytes());
        all.extend(8000u32.to_le_bytes());
        all.extend(b"\x01\0\x08\0data");
        all.extend(data.to_le_bytes());
        all.resize(all.len() + data as usize, 128);
        all
    }
    #[test]
    fn a_sound_says_how_long_it_is() {
        let _apartment = crate::Apartment::enter();
        let dir = Scratch::new("film");
        let path = dir.join("quiet.wav");
        std::fs::write(&path, sound(3)).unwrap();
        let film = film(&path);
        assert!((film.long.unwrap() - 3.).abs() < 0.05, "{film:?}");
        assert_eq!(film.size, None);
        assert_eq!(super::film(&dir.join("gone.wav")), Film::default());
        assert!(is_film("wav") && is_film("mp4") && !is_film("txt") && !is_film(""));
        assert!(fetch(&path) && !fetch(&dir.join("gone.wav")))
    }
}
