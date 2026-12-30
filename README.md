# astc2dds

A Rust library and command-line tool for converting ARMSX2 texture packs to DDS or PNG for PCSX2.

ARMSX2 packs contain textures compressed for mobile GPUs using ASTC. With `astc2dds`, you can convert them for desktop use while keeping the original texture names and resolution.

If a native PCSX2 pack is available, use it to avoid recompression.

## Installation

```sh
cargo install --locked --git https://github.com/Jorl17/astc2dds
```

## Usage

Convert a pack to **BC3 (DXT5)**, the default DDS format.

```sh
astc2dds convert pack.tar.zst --output replacements
```

You’ll get a new `replacements` directory with one DDS file per texture, ready for PCSX2.

For higher quality at the cost of slower encoding, use **BC7**.

```sh
astc2dds convert pack.tar.zst --output replacements-bc7 --format bc7
```

To preserve the decoded pixels without further quality loss, use **PNG**.

```sh
astc2dds convert pack.tar.zst --output replacements-png --format png
```

## Supported input

We support ARMSX2 `.tar.zst` packs containing KTX1 textures (linear RGBA, ASTC 6×6). We convert only the full-resolution image of each texture.

To check the pack format and count textures without converting them, run

```sh
astc2dds inspect pack.tar.zst
```

## Rust library

```sh
cargo add astc2dds --git https://github.com/Jorl17/astc2dds
```

Use `inspect` and `convert` for whole packs or `convert_image` for a single KTX file.

```rust
use astc2dds::{convert_image, Format};

fn to_dds(ktx: &[u8]) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    Ok(convert_image(ktx, Format::Bc3)?)
}
```

[Agent skill](skills/astc2dds/SKILL.md)

## License

The library and command-line tool are licensed under the [GNU General Public License v3.0](LICENSE) or later.
