#![doc = include_str!("../README.md")]
mod codec;
use std::collections::HashSet;
use std::fs;
use std::io::Read;
use std::ops::ControlFlow;
use std::path::{Component, Path};

use anyhow::{bail, ensure, Context, Result};
use codec::Texture;

/// Choose PNG for lossless RGBA or BC3 (DXT5) or BC7 for DDS.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Format {
    Png,
    Bc3,
    Bc7,
}

impl Format {
    fn extension(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Bc3 | Self::Bc7 => "dds",
        }
    }
}

/// Totals for completed textures, in bytes before archive compression.
#[derive(Debug, Default, Clone, Copy)]
pub struct Stats {
    pub textures: u64,
    pub source_bytes: u64,
    pub base_pixels: u64,
    pub mip_levels_skipped: u64,
    pub output_bytes: u64,
}

/// Decode one KTX1 file into an encoded desktop image, with the original dimensions.
pub fn convert_image(ktx: &[u8], format: Format) -> Result<Vec<u8>> {
    Texture::parse(ktx)?.encode(format)
}

/// Check archive layout, dimensions, format, level lengths and duplicate IDs without decoding pixels.
pub fn inspect(input: impl Read) -> Result<Stats> {
    visit(input, |_, _, _| Ok(0))
}

/// Create a new replacements folder in an existing directory.
/// Before each image, we report totals for completed images. Return
/// `ControlFlow::Break(())` to cancel. We rename the temporary folder
/// to `output` only after a successful conversion.
pub fn convert(
    input: impl Read,
    output: &Path,
    format: Format,
    mut progress: impl FnMut(Stats) -> ControlFlow<()>,
) -> Result<Stats> {
    ensure!(
        output.file_name().is_some() && !output.try_exists()?,
        "Choose a new output directory"
    );
    let parent = output
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let stage = tempfile::Builder::new()
        .prefix(".astc2dds-")
        .tempdir_in(parent)?;
    let stats = visit(input, |id, tex, stats| {
        if progress(stats).is_break() {
            bail!("Conversion cancelled")
        }
        let bytes = tex.encode(format)?;
        let name = format!("{id}.{}", format.extension());
        fs::write(stage.path().join(name), &bytes)?;
        Ok(bytes.len() as u64)
    })?;
    ensure!(!output.try_exists()?, "Output directory already exists");
    fs::rename(stage.path(), output)?;
    Ok(stats)
}

const MAX_PACK: u64 = 32 * 1024 * 1024 * 1024;
const MAX_TEXTURE: u64 = 64 * 1024 * 1024;

/// Use only the filename stem as the PCSX2 texture ID. Never extract archive paths.
fn visit(
    input: impl Read,
    mut process: impl FnMut(&str, &Texture<'_>, Stats) -> Result<u64>,
) -> Result<Stats> {
    let mut decoder = zstd::Decoder::new(input)?;
    decoder.window_log_max(27)?;
    let mut archive = tar::Archive::new(decoder.take(MAX_PACK + 1));
    let mut stats = Stats::default();
    let mut seen = HashSet::new();
    for (index, entry) in archive.entries()?.raw(true).enumerate() {
        ensure!(index < 100_000, "Too many archive entries");
        let mut file = entry?;
        let path = file.path()?.into_owned();
        ensure!(
            path.components()
                .all(|c| matches!(c, Component::Normal(_) | Component::CurDir)),
            "Unsafe archive path"
        );
        let kind = file.header().entry_type();
        if kind.is_dir() {
            continue;
        }
        ensure!(
            kind.is_file() && file.size() <= MAX_TEXTURE,
            "Expected a regular texture up to 64 MiB"
        );
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .context("Invalid texture filename")?;
        let id = name
            .strip_suffix(".ktx")
            .context("Expected an ARMSX2 pack of .ktx files")?;
        ensure!(
            id.len() <= 160
                && id.contains('-')
                && id
                    .bytes()
                    .all(|b| b.is_ascii_hexdigit() || matches!(b, b'-' | b'r' | b'x')),
            "Unexpected texture ID {id}"
        );
        ensure!(
            seen.insert(id.to_ascii_lowercase()),
            "Duplicate texture ID {id}"
        );
        let mut data = Vec::with_capacity(file.size() as usize);
        file.read_to_end(&mut data)?;
        ensure!(file.size() == data.len() as u64, "Truncated texture {name}");
        let tex = Texture::parse(&data).with_context(|| name.to_owned())?;
        let pixels = u64::from(tex.width) * u64::from(tex.height);
        ensure!(
            stats.base_pixels + pixels <= MAX_PACK / 4,
            "Pack exceeds 32 GiB of decoded pixels"
        );
        stats.output_bytes += process(id, &tex, stats).with_context(|| name.to_owned())?;
        stats.base_pixels += pixels;
        stats.textures += 1;
        stats.source_bytes += data.len() as u64;
        stats.mip_levels_skipped += u64::from(tex.levels - 1);
    }
    // Read beyond the tar terminator to verify the zstd checksum and reject hidden members.
    let mut tail = archive.into_inner();
    let mut block = [0; 8192];
    loop {
        let n = tail.read(&mut block)?;
        if n == 0 {
            break;
        }
        ensure!(block[..n].iter().all(|&b| b == 0), "Trailing data in pack");
    }
    ensure!(tail.limit() != 0, "Archive exceeds 32 GiB");
    ensure!(stats.textures != 0, "No KTX textures in this pack");
    Ok(stats)
}
