use anyhow::{bail, Context, Result};
use astc2dds::{convert, inspect, Format};
use std::{env, fs::File, ops::ControlFlow, path::Path};

const HELP: &str = "astc2dds inspect PACK.tar.zst
astc2dds convert PACK.tar.zst --output NEW_FOLDER [--format bc3|bc7|png]

Write full-resolution replacements to a new folder. The default is BC3 (DXT5).
Read progress on stderr and the final JSON summary on stdout.";

fn main() -> Result<()> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    let open = |p: &std::ffi::OsStr| {
        File::open(p).with_context(|| format!("Cannot open {}", Path::new(p).display()))
    };
    let stats = match args.as_slice() {
        [cmd] if cmd == "--help" || cmd == "-h" => {
            println!("{HELP}");
            return Ok(());
        }
        [cmd, src] if cmd == "inspect" => inspect(open(src)?)?,
        [cmd, src, output, dst, rest @ ..] if cmd == "convert" && output == "--output" => {
            let format = match rest {
                [] => Format::Bc3,
                [flag, fmt] if flag == "--format" => match fmt.to_str() {
                    Some("png") => Format::Png,
                    Some("bc3") => Format::Bc3,
                    Some("bc7") => Format::Bc7,
                    _ => bail!("Choose bc3, bc7 or png"),
                },
                _ => bail!("{HELP}"),
            };
            convert(open(src)?, Path::new(dst), format, |s| {
                if s.textures.is_multiple_of(100) {
                    eprintln!("{} textures converted", s.textures);
                }
                ControlFlow::Continue(())
            })?
        }
        _ => bail!("{HELP}"),
    };
    println!(
        "{}",
        serde_json::json!({
            "textures": stats.textures,
            "sourceBytes": stats.source_bytes,
            "basePixels": stats.base_pixels,
            "outputBytes": stats.output_bytes,
            "mipLevelsSkipped": stats.mip_levels_skipped
        })
    );
    Ok(())
}
