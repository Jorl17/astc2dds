use anyhow::{ensure, Result};
use astc_decode::{astc_decode_block, Footprint};
use intel_tex_2::{bc3, bc7, RgbaSurface};

use crate::Format;

pub(crate) struct Texture<'a> {
    pub width: u32,
    pub height: u32,
    pub levels: u32,
    base: &'a [u8],
}

impl<'a> Texture<'a> {
    // KTX 1, little-endian, linear GL_COMPRESSED_RGBA_ASTC_6x6_KHR.
    pub fn parse(bytes: &'a [u8]) -> Result<Self> {
        ensure!(
            bytes.len() >= 64 && bytes.starts_with(b"\xabKTX 11\xbb\r\n\x1a\n"),
            "Expected a KTX1 texture"
        );
        let u32_at = |i: usize| u32::from_le_bytes(bytes[i..i + 4].try_into().unwrap());
        ensure!(
            u32_at(12) == 0x04030201
                && u32_at(16) == 0
                && u32_at(20) == 1
                && u32_at(24) == 0
                && u32_at(28) == 0x93b4
                && u32_at(32) == 0x1908
                && u32_at(44) == 0
                && u32_at(48) == 0
                && u32_at(52) == 1,
            "Expected a single linear RGBA ASTC 6x6 image"
        );
        let (width, height) = (u32_at(36), u32_at(40));
        ensure!(
            (1..=8192).contains(&width) && (1..=8192).contains(&height),
            "Invalid or oversized texture"
        );
        let levels = u32_at(56).max(1);
        ensure!(
            levels <= width.max(height).ilog2() + 1,
            "Too many mip levels"
        );
        let metadata = u32_at(60) as usize;
        ensure!(
            metadata <= bytes.len() - 64 && metadata.is_multiple_of(4),
            "Invalid KTX metadata size"
        );
        let mut at = 64 + metadata;
        let mut base = &bytes[..0];
        for level in 0..levels {
            let w = (width >> level).max(1);
            let h = (height >> level).max(1);
            let size = (w.div_ceil(6) * h.div_ceil(6) * 16) as usize;
            ensure!(
                at + 4 + size <= bytes.len() && u32_at(at) as usize == size,
                "Invalid ASTC mip level {level}"
            );
            at += 4;
            if level == 0 {
                base = &bytes[at..at + size];
            }
            at += size;
        }
        ensure!(at == bytes.len(), "Unexpected data after KTX mip levels");
        Ok(Self {
            width,
            height,
            levels,
            base,
        })
    }

    pub fn encode(&self, format: Format) -> Result<Vec<u8>> {
        let (w, h) = (self.width, self.height);
        let mut rgba = vec![0; (w * h * 4) as usize];
        let stride = w.div_ceil(6);
        for (i, block) in self.base.chunks_exact(16).enumerate() {
            let left = i as u32 % stride * 6;
            let top = i as u32 / stride * 6;
            let valid = astc_decode_block(
                block.try_into().unwrap(),
                Footprint::ASTC_6X6,
                |x, y, pixel| {
                    if left + x < w && top + y < h {
                        let p = ((top + y) * w + left + x) as usize * 4;
                        rgba[p..p + 4].copy_from_slice(&pixel);
                    }
                },
            );
            ensure!(valid, "Invalid ASTC block {i}");
        }
        let mut out = Vec::new();
        if format == Format::Png {
            let mut png = png::Encoder::new(&mut out, w, h);
            png.set_color(png::ColorType::Rgba);
            png.set_depth(png::BitDepth::Eight);
            png.set_deflate_compression(png::DeflateCompression::Level(6));
            let mut writer = png.write_header()?;
            writer.write_image_data(&rgba)?;
            writer.finish()?;
        } else {
            ensure!(
                w.is_multiple_of(4) && h.is_multiple_of(4),
                "For DDS, use dimensions divisible by four or choose PNG."
            );
            let image = RgbaSurface {
                width: w,
                height: h,
                stride: w * 4,
                data: &rgba,
            };
            let bc7 = format == Format::Bc7;
            let blocks = if bc7 {
                bc7::compress_blocks(&bc7::alpha_basic_settings(), &image)
            } else {
                bc3::compress_blocks(&image)
            };
            // Each 4x4 block is 16 bytes. For BC7, include the DX10 header.
            out.extend_from_slice(b"DDS ");
            let mut header = [0u32; 31];
            header[..5].copy_from_slice(&[124, 0x81007, h, w, blocks.len() as u32]);
            header[18..21].copy_from_slice(&[
                32,
                4,
                u32::from_le_bytes(if bc7 { *b"DX10" } else { *b"DXT5" }),
            ]);
            header[26] = 0x1000;
            out.extend(header.into_iter().flat_map(u32::to_le_bytes));
            if bc7 {
                out.extend([98, 3, 0, 1, 0].into_iter().flat_map(u32::to_le_bytes));
            }
            out.extend_from_slice(&blocks);
        }
        Ok(out)
    }
}
