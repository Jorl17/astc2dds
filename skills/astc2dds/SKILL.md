---
name: astc2dds
description: Inspect an ARMSX2 .tar.zst texture pack or convert KTX1 ASTC 6×6 textures to BC3, BC7 or PNG for PCSX2.
---

Run `astc2dds inspect "pack.tar.zst"` first. In a source checkout, use `cargo run --release --locked --` in place of `astc2dds`. For inspection alone, report the texture count and any errors, then stop.

For conversion, choose a new folder under an existing directory.

```sh
astc2dds convert "pack.tar.zst" --output "replacements"
```

Use the default BC3 (DXT5) unless the user requests `--format bc7` or `--format png`. Keep the original archive. For dimensions that aren’t divisible by four, suggest PNG.

Read progress on stderr. On success, compare `textures` and `basePixels` in the JSON on stdout with the inspection results. Verify the file count and report the folder, format and size. Only the full-resolution image of each texture is in the output.
