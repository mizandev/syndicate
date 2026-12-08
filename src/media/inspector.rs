//! Binary header image dimension parser ported from `echosphere/src/utils/imageInspector.ts`.
//! Inspects PNG, GIF, WebP (VP8/VP8L/VP8X), and JPEG SOF headers from small byte slices.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImageFormat {
    Png,
    Jpeg,
    Webp,
    Gif,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct ImageDimensions {
    pub width: u32,
    pub height: u32,
    pub format: ImageFormat,
}

impl ImageDimensions {
    pub fn aspect_ratio(self) -> f32 {
        self.width as f32 / self.height.max(1) as f32
    }
}

/// Parses image width/height from the leading bytes of PNG, GIF, WebP, or JPEG payloads.
pub fn parse_image_dimensions(bytes: &[u8]) -> Option<ImageDimensions> {
    if bytes.len() >= 24 && &bytes[..8] == b"\x89PNG\r\n\x1a\n" {
        let width = u32::from_be_bytes(bytes[16..20].try_into().ok()?);
        let height = u32::from_be_bytes(bytes[20..24].try_into().ok()?);
        if width > 0 && height > 0 {
            return Some(ImageDimensions {
                width,
                height,
                format: ImageFormat::Png,
            });
        }
    }

    if bytes.len() >= 10 && (&bytes[..6] == b"GIF87a" || &bytes[..6] == b"GIF89a") {
        let width = u16::from_le_bytes(bytes[6..8].try_into().ok()?) as u32;
        let height = u16::from_le_bytes(bytes[8..10].try_into().ok()?) as u32;
        if width > 0 && height > 0 {
            return Some(ImageDimensions {
                width,
                height,
                format: ImageFormat::Gif,
            });
        }
    }

    if bytes.len() >= 30 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        let chunk = &bytes[12..16];
        if chunk == b"VP8 " && bytes[23..26] == [0x9d, 0x01, 0x2a] {
            let width = ((bytes[26] as u32) | ((bytes[27] as u32) << 8)) & 0x3fff;
            let height = ((bytes[28] as u32) | ((bytes[29] as u32) << 8)) & 0x3fff;
            if width > 0 && height > 0 {
                return Some(ImageDimensions {
                    width,
                    height,
                    format: ImageFormat::Webp,
                });
            }
        } else if chunk == b"VP8L" && bytes[20] == 0x2f {
            let width = 1 + ((((bytes[22] & 0x3f) as u32) << 8) | bytes[21] as u32);
            let height = 1
                + ((((bytes[24] & 0x0f) as u32) << 10)
                    | ((bytes[23] as u32) << 2)
                    | (((bytes[22] & 0xc0) >> 6) as u32));
            if width > 0 && height > 0 {
                return Some(ImageDimensions {
                    width,
                    height,
                    format: ImageFormat::Webp,
                });
            }
        } else if chunk == b"VP8X" {
            let width =
                1 + ((bytes[24] as u32) | ((bytes[25] as u32) << 8) | ((bytes[26] as u32) << 16));
            let height =
                1 + ((bytes[27] as u32) | ((bytes[28] as u32) << 8) | ((bytes[29] as u32) << 16));
            if width > 0 && height > 0 {
                return Some(ImageDimensions {
                    width,
                    height,
                    format: ImageFormat::Webp,
                });
            }
        }
    }

    if bytes.len() >= 4 && bytes[0] == 0xff && bytes[1] == 0xd8 {
        return parse_jpeg_sof(bytes);
    }

    None
}

fn parse_jpeg_sof(bytes: &[u8]) -> Option<ImageDimensions> {
    let mut offset = 2;
    let len = bytes.len();
    while offset < len {
        if bytes[offset] != 0xff {
            offset += 1;
            continue;
        }
        while offset < len && bytes[offset] == 0xff {
            offset += 1;
        }
        if offset >= len {
            break;
        }
        let marker = bytes[offset];
        offset += 1;
        if marker == 0xd9 || marker == 0xda {
            break;
        }
        if marker == 0xd8 || (0xd0..=0xd7).contains(&marker) || marker == 0x01 {
            continue;
        }
        if offset + 2 > len {
            break;
        }
        let seg_len = u16::from_be_bytes([bytes[offset], bytes[offset + 1]]) as usize;
        let is_sof = matches!(marker, 0xc0..=0xc3 | 0xc5..=0xc7 | 0xc9..=0xcb | 0xcd..=0xcf);
        if is_sof {
            if offset + 7 <= len {
                let height = u16::from_be_bytes([bytes[offset + 3], bytes[offset + 4]]) as u32;
                let width = u16::from_be_bytes([bytes[offset + 5], bytes[offset + 6]]) as u32;
                if width > 0 && height > 0 {
                    return Some(ImageDimensions {
                        width,
                        height,
                        format: ImageFormat::Jpeg,
                    });
                }
            }
            break;
        }
        if seg_len < 2 {
            break;
        }
        offset += seg_len;
    }
    None
}

/// Checks if dimensions satisfy social-card editorial quality minimums.
pub fn is_editorial_dimensions(dims: ImageDimensions, min_width: u32, min_height: u32) -> bool {
    let ratio = dims.aspect_ratio();
    dims.width >= min_width && dims.height >= min_height && (0.45..=2.4).contains(&ratio)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_png_header_dimensions() {
        let mut png = vec![
            0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1a, b'\n', 0, 0, 0, 13, b'I', b'H', b'D', b'R',
        ];
        png.extend_from_slice(&1200u32.to_be_bytes());
        png.extend_from_slice(&630u32.to_be_bytes());
        let dims = parse_image_dimensions(&png).expect("png dims");
        assert_eq!(dims.width, 1200);
        assert_eq!(dims.height, 630);
        assert_eq!(dims.format, ImageFormat::Png);
        assert!(is_editorial_dimensions(dims, 600, 250));
    }
}
