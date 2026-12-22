use std::str::FromStr;

/// The brands of HEIC still images and sequences.
const HEIC_BRANDS: [&[u8]; 6] = [b"heic", b"heix", b"hevc", b"hevx", b"heim", b"heis"];

/// The photos people can upload.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ImageType {
    Jpeg,
    Png,
    Webp,
    /// Stored so that it can be shown, but no AI provider reads it.
    Heic,
}

impl ImageType {
    /// Tells the type from the first bytes, never from what the sender claims.
    pub fn sniff(data: &[u8]) -> Option<Self> {
        if data.starts_with(&[0xFF, 0xD8, 0xFF]) {
            Some(Self::Jpeg)
        } else if data.starts_with(b"\x89PNG\r\n\x1a\n") {
            Some(Self::Png)
        } else if data.starts_with(b"RIFF") && data.get(8..12) == Some(b"WEBP") {
            Some(Self::Webp)
        } else if is_heic(data) {
            Some(Self::Heic)
        } else {
            None
        }
    }

    pub fn content_type(self) -> &'static str {
        match self {
            Self::Jpeg => "image/jpeg",
            Self::Png => "image/png",
            Self::Webp => "image/webp",
            Self::Heic => "image/heic",
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Self::Jpeg => "jpg",
            Self::Png => "png",
            Self::Webp => "webp",
            Self::Heic => "heic",
        }
    }
}

impl FromStr for ImageType {
    type Err = String;

    fn from_str(content_type: &str) -> Result<Self, Self::Err> {
        [Self::Jpeg, Self::Png, Self::Webp, Self::Heic]
            .into_iter()
            .find(|image| image.content_type() == content_type)
            .ok_or_else(|| content_type.to_owned())
    }
}

/// Whether an ISO media file is a HEIC image: its major brand is one of theirs, or it is a generic
/// HEIF file that lists one as compatible. AVIF files are HEIF too, but carry AV1.
fn is_heic(data: &[u8]) -> bool {
    if data.get(4..8) != Some(b"ftyp") {
        return false;
    }
    let is_brand = |brand: &[u8]| HEIC_BRANDS.contains(&brand);
    match data.get(8..12) {
        Some(major) if is_brand(major) => true,
        Some(b"mif1" | b"msf1") => {
            let size = data
                .first_chunk()
                .map_or(0, |size| u32::from_be_bytes(*size));
            data.get(16..size as usize).is_some_and(|brands| {
                brands
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .any(|brand| is_brand(brand))
            })
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tells_types_by_content() {
        let heif = |major: &[u8; 4], other: &[u8; 4]| {
            [
                &20_u32.to_be_bytes()[..],
                b"ftyp",
                major,
                b"\0\0\0\0",
                other,
            ]
            .concat()
        };
        for (data, expected) in [
            (b"\xFF\xD8\xFF\xE0".to_vec(), Some(ImageType::Jpeg)),
            (b"\x89PNG\r\n\x1a\n".to_vec(), Some(ImageType::Png)),
            (b"RIFF\0\0\0\0WEBPVP8 ".to_vec(), Some(ImageType::Webp)),
            (heif(b"heic", b"mif1"), Some(ImageType::Heic)),
            (heif(b"mif1", b"heic"), Some(ImageType::Heic)),
            (heif(b"mif1", b"avif"), None),
            (heif(b"avif", b"heic"), None),
            (b"\xFF\xFF\xFF\xFFftypmif1\0\0\0\0heic".to_vec(), None),
            (b"<svg onload=alert(1)>".to_vec(), None),
            (Vec::new(), None),
        ] {
            assert_eq!(ImageType::sniff(&data), expected, "{data:?}");
        }
    }
}
