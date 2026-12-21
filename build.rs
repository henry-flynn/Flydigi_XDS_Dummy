use std::fs;
use std::path::{Path, PathBuf};

fn write_res_record(out: &mut Vec<u8>, type_id: u16, name_id: u16, data: &[u8]) {
    // Standard 32-byte Win32 resource header for ordinal type & name.
    out.extend_from_slice(&(data.len() as u32).to_le_bytes()); // DataSize
    out.extend_from_slice(&32u32.to_le_bytes()); // HeaderSize
    out.extend_from_slice(&0xFFFFu16.to_le_bytes()); // TYPE ordinal marker
    out.extend_from_slice(&type_id.to_le_bytes());
    out.extend_from_slice(&0xFFFFu16.to_le_bytes()); // NAME ordinal marker
    out.extend_from_slice(&name_id.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes()); // DataVersion
    out.extend_from_slice(&0x1030u16.to_le_bytes()); // MemoryFlags: MOVEABLE|PURE|DISCARDABLE
    out.extend_from_slice(&0u16.to_le_bytes()); // LanguageId
    out.extend_from_slice(&0u32.to_le_bytes()); // Version
    out.extend_from_slice(&0u32.to_le_bytes()); // Characteristics
    out.extend_from_slice(data);

    let pad = (4 - (data.len() % 4)) % 4;
    out.resize(out.len() + pad, 0);
}

fn build_icon_res(ico_path: &Path, res_path: &Path) {
    let ico = fs::read(ico_path).expect("failed to read assets/icon.ico");
    assert!(ico.len() >= 6, "assets/icon.ico is too short");
    let count = u16::from_le_bytes([ico[4], ico[5]]) as usize;
    assert!(
        count > 0 && ico.len() >= 6 + count * 16,
        "invalid assets/icon.ico directory"
    );

    const RT_ICON: u16 = 3;
    const RT_GROUP_ICON: u16 = 14;

    let mut res = Vec::with_capacity(ico.len() + 512);
    // Required 32-byte leading null header in 32-bit .res format.
    write_res_record(&mut res, 0, 0, &[]);

    let mut group = Vec::with_capacity(6 + count * 14);
    group.extend_from_slice(&0u16.to_le_bytes()); // idReserved
    group.extend_from_slice(&1u16.to_le_bytes()); // idType = icon
    group.extend_from_slice(&(count as u16).to_le_bytes()); // idCount

    for i in 0..count {
        let entry = &ico[6 + i * 16..6 + (i + 1) * 16];
        let bytes_in_res =
            u32::from_le_bytes([entry[8], entry[9], entry[10], entry[11]]) as usize;
        let offset = u32::from_le_bytes([entry[12], entry[13], entry[14], entry[15]]) as usize;
        let img = &ico[offset..offset + bytes_in_res];

        let icon_id = (i + 1) as u16;
        write_res_record(&mut res, RT_ICON, icon_id, img);

        // GRPICONDIRENTRY: first 12 bytes match ICONDIRENTRY + 2-byte nID.
        group.extend_from_slice(&entry[..12]);
        group.extend_from_slice(&icon_id.to_le_bytes());
    }

    write_res_record(&mut res, RT_GROUP_ICON, 1, &group);
    fs::write(res_path, res).expect("failed to write app_icon.res");
}

fn main() {
    println!("cargo:rerun-if-changed=app.manifest");
    println!("cargo:rerun-if-changed=assets/icon.ico");

    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
        let manifest_path = manifest_dir.join("app.manifest");
        println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
        println!(
            "cargo:rustc-link-arg-bins=/MANIFESTINPUT:{}",
            manifest_path.display()
        );
        println!("cargo:rustc-link-arg-bins=/MANIFESTUAC:NO");

        let ico_path = manifest_dir.join("assets").join("icon.ico");
        if ico_path.exists() {
            let out_dir = PathBuf::from(std::env::var("OUT_DIR").unwrap());
            let res_path = out_dir.join("app_icon.res");
            build_icon_res(&ico_path, &res_path);
            println!("cargo:rustc-link-arg-bins={}", res_path.display());
        }
    }
}
