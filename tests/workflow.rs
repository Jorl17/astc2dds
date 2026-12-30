use astc2dds::{convert, inspect, Format};
use std::{fs, io::Cursor, ops::ControlFlow, process::Command};

fn ktx() -> Vec<u8> {
    let mut image = b"\xabKTX 11\xbb\r\n\x1a\n".to_vec();
    image.extend(
        [
            0x04030201u32,
            0,
            1,
            0,
            0x93b4,
            0x1908,
            4,
            4,
            0,
            0,
            1,
            1,
            0,
            16,
        ]
        .into_iter()
        .flat_map(u32::to_le_bytes),
    );
    // An ASTC void-extent block, orange at half alpha.
    image.extend([
        0xfc, 0xfd, 255, 255, 255, 255, 255, 255, 255, 255, 128, 128, 0, 0, 128, 128,
    ]);
    image
}
fn pack(names: &[&str]) -> Vec<u8> {
    let mut tar = tar::Builder::new(Vec::new());
    let data = ktx();
    for name in names {
        let mut h = tar::Header::new_gnu();
        h.set_size(data.len() as u64);
        h.set_mode(0o644);
        tar.append_data(&mut h, name, &data[..]).unwrap();
    }
    zstd::encode_all(Cursor::new(tar.into_inner().unwrap()), 1).unwrap()
}

const NAME: &str = "replacements/123abc-00001111.ktx";

#[test]
fn progress_reports_only_completed_textures() {
    let dir = tempfile::tempdir().unwrap();
    let data = pack(&[NAME, "2-00000000.ktx"]);
    let mut reports = vec![];
    let result = convert(&data[..], &dir.path().join("out"), Format::Bc7, |s| {
        reports.push((s.textures, s.base_pixels, s.output_bytes));
        ControlFlow::Continue(())
    })
    .unwrap();
    assert_eq!(reports, [(0, 0, 0), (1, 16, 164)]);
    assert_eq!(
        (result.textures, result.base_pixels, result.output_bytes),
        (2, 32, 328)
    );
}

#[test]
fn command_reads_a_pack_and_writes_matching_texture_ids() {
    let work = tempfile::tempdir().unwrap();
    fs::write(work.path().join("pack.tar.zst"), pack(&[NAME])).unwrap();
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_astc2dds"))
            .args(args)
            .current_dir(work.path())
            .output()
            .unwrap()
    };
    let info = run(&["inspect", "pack.tar.zst"]);
    assert!(info.status.success());
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&info.stdout).unwrap()["basePixels"],
        16
    );
    for mode in ["png", "bc3", "bc7"] {
        let cmd = [
            "convert",
            "pack.tar.zst",
            "--output",
            mode,
            "--format",
            mode,
        ];
        let result = run(&cmd);
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        let ext = if mode == "png" { "png" } else { "dds" };
        let path = work
            .path()
            .join(mode)
            .join(format!("123abc-00001111.{ext}"));
        let bytes = fs::read(&path).unwrap();
        if mode == "png" {
            let mut reader = png::Decoder::new(Cursor::new(&bytes)).read_info().unwrap();
            let mut pixels = [0; 64];
            reader.next_frame(&mut pixels).unwrap();
            assert_eq!(pixels.as_slice(), [255, 128, 0, 128].repeat(16));
        } else {
            assert_eq!(&bytes[..4], b"DDS ");
            if mode == "bc3" {
                assert_eq!(&bytes[84..88], b"DXT5");
                assert_eq!(bytes.len(), 144)
            } else {
                assert_eq!(&bytes[84..88], b"DX10");
                assert_eq!(bytes[128], 98);
                assert_eq!(bytes.len(), 164)
            }
        }
        assert!(!run(&cmd).status.success());
        assert_eq!(fs::read(&path).unwrap(), bytes);
    }
    let default = run(&["convert", "pack.tar.zst", "--output", "default"]);
    assert!(default.status.success());
    let output = |dir: &str| fs::read(work.path().join(dir).join("123abc-00001111.dds")).unwrap();
    assert_eq!(output("default"), output("bc3"));
    assert!(!run(&[
        "convert",
        "pack.tar.zst",
        "--output",
        "bad",
        "--format",
        "unknown"
    ])
    .status
    .success());
    assert!(!work.path().join("bad").exists());
}

#[test]
fn duplicate_names_and_cancellation_leave_no_files() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("out");
    let dup = pack(&[NAME, "other/123ABC-00001111.ktx"]);
    let err = convert(&dup[..], &out, Format::Png, |_| ControlFlow::Continue(())).unwrap_err();
    assert!(err.to_string().contains("Duplicate"));
    let data = pack(&[NAME, "2-00000000.ktx"]);
    assert!(
        convert(&data[..], &out, Format::Png, |s| if s.textures == 1 {
            ControlFlow::Break(())
        } else {
            ControlFlow::Continue(())
        })
        .is_err()
    );
    assert_eq!(dir.path().read_dir().unwrap().count(), 0);
    assert!(inspect(&data[..data.len() - 1]).is_err());
}

#[test]
fn rejects_broken_levels_and_other_formats() {
    let mut data = ktx();
    data[28] = 0;
    assert!(astc2dds::convert_image(&data, Format::Png).is_err());
    assert!(astc2dds::convert_image(&ktx()[..81], Format::Png).is_err());
    let mut data = ktx();
    data[68..].fill(0);
    assert!(astc2dds::convert_image(&data, Format::Png).is_err());
}
