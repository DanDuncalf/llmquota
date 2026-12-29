use std::path::PathBuf;

fn push_res_header(
    out: &mut Vec<u8>,
    data_size: u32,
    type_id: u16,
    name_id: u16,
    memory_flags: u16,
    language_id: u16,
) {
    out.extend_from_slice(&data_size.to_le_bytes());
    out.extend_from_slice(&32u32.to_le_bytes());
    out.extend_from_slice(&0xFFFFu16.to_le_bytes());
    out.extend_from_slice(&type_id.to_le_bytes());
    out.extend_from_slice(&0xFFFFu16.to_le_bytes());
    out.extend_from_slice(&name_id.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&memory_flags.to_le_bytes());
    out.extend_from_slice(&language_id.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
}

fn pad4(out: &mut Vec<u8>) {
    while out.len() % 4 != 0 {
        out.push(0);
    }
}

fn build_res_from_ico(ico: &[u8]) -> Vec<u8> {
    assert!(ico.len() >= 6, "ico too short");
    let reserved = u16::from_le_bytes([ico[0], ico[1]]);
    let icon_type = u16::from_le_bytes([ico[2], ico[3]]);
    let count = u16::from_le_bytes([ico[4], ico[5]]) as usize;
    assert_eq!(reserved, 0, "invalid ico reserved field");
    assert_eq!(icon_type, 1, "ico is not an icon file");
    assert!(count > 0, "ico has no images");
    assert!(ico.len() >= 6 + count * 16, "ico directory truncated");

    let mut res = Vec::new();
    // Required 32-byte null marker header for 32-bit .res files.
    push_res_header(&mut res, 0, 0, 0, 0, 0);

    let mut group = Vec::with_capacity(6 + count * 14);
    group.extend_from_slice(&0u16.to_le_bytes());
    group.extend_from_slice(&1u16.to_le_bytes());
    group.extend_from_slice(&(count as u16).to_le_bytes());

    for i in 0..count {
        let off = 6 + i * 16;
        let entry = &ico[off..off + 16];
        let size = u32::from_le_bytes([entry[8], entry[9], entry[10], entry[11]]) as usize;
        let data_off = u32::from_le_bytes([entry[12], entry[13], entry[14], entry[15]]) as usize;
        assert!(data_off + size <= ico.len(), "ico image {i} out of bounds");

        let icon_id = (i + 1) as u16;
        push_res_header(&mut res, size as u32, 3 /* RT_ICON */, icon_id, 0x1010, 0x0409);
        res.extend_from_slice(&ico[data_off..data_off + size]);
        pad4(&mut res);

        group.extend_from_slice(&entry[0..12]);
        group.extend_from_slice(&icon_id.to_le_bytes());
    }

    push_res_header(
        &mut res,
        group.len() as u32,
        14, /* RT_GROUP_ICON */
        1,
        0x1030,
        0x0409,
    );
    res.extend_from_slice(&group);
    pad4(&mut res);
    res
}

fn main() {
    println!("cargo:rerun-if-changed=assets/ferris-icon.ico");
    println!("cargo:rerun-if-changed=build.rs");

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let ico_path = manifest_dir.join("assets").join("ferris-icon.ico");
    let out_dir = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let target_env = std::env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();

    if target_env == "msvc" {
        let ico = std::fs::read(&ico_path).expect("read assets/ferris-icon.ico");
        let res = build_res_from_ico(&ico);
        let res_path = out_dir.join("ferris-icon.res");
        std::fs::write(&res_path, res).expect("write ferris-icon.res");
        println!("cargo:rustc-link-arg-bin=llmquota-egui={}", res_path.display());
    } else if target_env == "gnu" {
        let rc_path = out_dir.join("ferris-icon.rc");
        let o_path = out_dir.join("ferris-icon.o");
        let ico_fwd = ico_path.to_string_lossy().replace('\\', "/");
        std::fs::write(&rc_path, format!("1 ICON \"{ico_fwd}\"\n")).expect("write ferris-icon.rc");
        let status = ["windres", "x86_64-w64-mingw32-windres"].iter().find_map(|tool| {
            std::process::Command::new(tool)
                .args([rc_path.to_str().unwrap(), "-O", "coff", "-o", o_path.to_str().unwrap()])
                .status()
                .ok()
        });
        match status {
            Some(s) if s.success() => {
                println!("cargo:rustc-link-arg-bin=llmquota-egui={}", o_path.display());
            }
            Some(s) => panic!("windres failed with status {s}"),
            None => panic!("windres not found for windows-gnu target"),
        }
    }
}
