use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn pad_to_4(buf: &mut Vec<u8>) {
    while !buf.len().is_multiple_of(4) {
        buf.push(0);
    }
}

fn write_res_entry(out: &mut Vec<u8>, type_id: u16, name_id: u16, lang_id: u16, data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(&32u32.to_le_bytes());
    out.extend_from_slice(&0xFFFFu16.to_le_bytes());
    out.extend_from_slice(&type_id.to_le_bytes());
    out.extend_from_slice(&0xFFFFu16.to_le_bytes());
    out.extend_from_slice(&name_id.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes()); // DataVersion
    out.extend_from_slice(&0x1030u16.to_le_bytes()); // MemoryFlags
    out.extend_from_slice(&lang_id.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes()); // Version
    out.extend_from_slice(&0u32.to_le_bytes()); // Characteristics
    out.extend_from_slice(data);
    pad_to_4(out);
}

fn embed_ico_group(out: &mut Vec<u8>, group_id: u16, ico_bytes: &[u8], next_icon_id: &mut u16) {
    assert!(ico_bytes.len() >= 6, "invalid ICO header");
    let res_type = u16::from_le_bytes([ico_bytes[2], ico_bytes[3]]);
    assert_eq!(res_type, 1, "expected ICO type=1");
    let count = u16::from_le_bytes([ico_bytes[4], ico_bytes[5]]);

    let mut grp_data = Vec::with_capacity(6 + usize::from(count) * 14);
    grp_data.extend_from_slice(&ico_bytes[0..6]);

    for idx in 0..usize::from(count) {
        let entry_off = 6 + idx * 16;
        let entry = &ico_bytes[entry_off..entry_off + 16];
        let bytes_in_res = u32::from_le_bytes([entry[8], entry[9], entry[10], entry[11]]) as usize;
        let image_offset = u32::from_le_bytes([entry[12], entry[13], entry[14], entry[15]]) as usize;

        let icon_id = *next_icon_id;
        *next_icon_id += 1;

        write_res_entry(
            out,
            3, // RT_ICON
            icon_id,
            0x0409,
            &ico_bytes[image_offset..image_offset + bytes_in_res],
        );

        grp_data.extend_from_slice(&entry[0..12]);
        grp_data.extend_from_slice(&icon_id.to_le_bytes());
    }

    write_res_entry(out, 14, group_id, 0x0409, &grp_data);
}

fn push_utf16_nul(buf: &mut Vec<u8>, s: &str) {
    for unit in s.encode_utf16() {
        buf.extend_from_slice(&unit.to_le_bytes());
    }
    buf.extend_from_slice(&0u16.to_le_bytes());
}

fn build_version_node<F>(key: &str, value_len: u16, val_type: u16, write_body: F) -> Vec<u8>
where
    F: FnOnce(&mut Vec<u8>),
{
    let mut node = Vec::new();
    node.extend_from_slice(&0u16.to_le_bytes()); // wLength placeholder
    node.extend_from_slice(&value_len.to_le_bytes());
    node.extend_from_slice(&val_type.to_le_bytes());
    push_utf16_nul(&mut node, key);
    pad_to_4(&mut node);
    write_body(&mut node);
    let total_len = node.len() as u16;
    node[0..2].copy_from_slice(&total_len.to_le_bytes());
    node
}

fn build_version_info() -> Vec<u8> {
    let mut fixed = Vec::with_capacity(52);
    fixed.extend_from_slice(&0xFEEF04BDu32.to_le_bytes()); // dwSignature
    fixed.extend_from_slice(&0x00010000u32.to_le_bytes()); // dwStrucVersion
    fixed.extend_from_slice(&0x00030000u32.to_le_bytes()); // dwFileVersionMS (3.0)
    fixed.extend_from_slice(&0x00000000u32.to_le_bytes()); // dwFileVersionLS (0.0)
    fixed.extend_from_slice(&0x00030000u32.to_le_bytes()); // dwProductVersionMS (3.0)
    fixed.extend_from_slice(&0x00000000u32.to_le_bytes()); // dwProductVersionLS (0.0)
    fixed.extend_from_slice(&0x0000003Fu32.to_le_bytes()); // dwFileFlagsMask
    fixed.extend_from_slice(&0x00000000u32.to_le_bytes()); // dwFileFlags
    fixed.extend_from_slice(&0x00040004u32.to_le_bytes()); // dwFileOS (VOS_NT_WINDOWS32)
    fixed.extend_from_slice(&0x00000001u32.to_le_bytes()); // dwFileType (VFT_APP)
    fixed.extend_from_slice(&0x00000000u32.to_le_bytes()); // dwFileSubtype
    fixed.extend_from_slice(&0u32.to_le_bytes()); // dwFileDateMS
    fixed.extend_from_slice(&0u32.to_le_bytes()); // dwFileDateLS

    let strings = [
        ("CompanyName", "FuckCalibri.net"),
        ("FileDescription", "FuckCalibri.net - Microsoft OneNote Calibri 字体拦截工具"),
        ("FileVersion", "3.0.0.0"),
        ("InternalName", "FuckCalibri.exe"),
        ("LegalCopyright", "MIT License"),
        ("OriginalFilename", "FuckCalibri.exe"),
        ("ProductName", "FuckCalibri.net"),
        ("ProductVersion", "3.0"),
    ];

    let string_table = build_version_node("080404b0", 0, 1, |buf| {
        for (i, (k, v)) in strings.iter().enumerate() {
            let val_units = (v.encode_utf16().count() + 1) as u16;
            let entry = build_version_node(k, val_units, 1, |ebuf| {
                push_utf16_nul(ebuf, v);
            });
            buf.extend_from_slice(&entry);
            if i + 1 < strings.len() {
                pad_to_4(buf);
            }
        }
    });

    let string_file_info = build_version_node("StringFileInfo", 0, 1, |buf| {
        buf.extend_from_slice(&string_table);
    });

    let translation_var = build_version_node("Translation", 4, 0, |buf| {
        buf.extend_from_slice(&0x0804u16.to_le_bytes());
        buf.extend_from_slice(&0x04B0u16.to_le_bytes());
    });

    let var_file_info = build_version_node("VarFileInfo", 0, 1, |buf| {
        buf.extend_from_slice(&translation_var);
    });

    build_version_node("VS_VERSION_INFO", 52, 0, |buf| {
        buf.extend_from_slice(&fixed);
        pad_to_4(buf);
        buf.extend_from_slice(&string_file_info);
        pad_to_4(buf);
        buf.extend_from_slice(&var_file_info);
    })
}

fn main() {
    println!("cargo:rerun-if-changed=app.manifest");
    println!("cargo:rerun-if-changed=resources/fuckcalibri-gray.ico");
    println!("cargo:rerun-if-changed=resources/fuckcalibri-green.ico");
    println!("cargo:rerun-if-changed=resources/fuckcalibri-blue.ico");

    let mut res = Vec::new();
    // Standard 32-byte Win32 .res null header
    res.extend_from_slice(&0u32.to_le_bytes());
    res.extend_from_slice(&32u32.to_le_bytes());
    res.extend_from_slice(&0xFFFFu16.to_le_bytes());
    res.extend_from_slice(&0u16.to_le_bytes());
    res.extend_from_slice(&0xFFFFu16.to_le_bytes());
    res.extend_from_slice(&0u16.to_le_bytes());
    res.extend_from_slice(&[0u8; 16]);

    let green_ico = fs::read("resources/fuckcalibri-green.ico").expect("missing fuckcalibri-green.ico");
    let gray_ico = fs::read("resources/fuckcalibri-gray.ico").expect("missing fuckcalibri-gray.ico");
    let blue_ico = fs::read("resources/fuckcalibri-blue.ico").expect("missing fuckcalibri-blue.ico");

    let mut next_icon_id = 1u16;
    embed_ico_group(&mut res, 1, &green_ico, &mut next_icon_id);
    embed_ico_group(&mut res, 101, &gray_ico, &mut next_icon_id);
    embed_ico_group(&mut res, 102, &green_ico, &mut next_icon_id);
    embed_ico_group(&mut res, 103, &blue_ico, &mut next_icon_id);

    let manifest = fs::read("app.manifest").expect("missing app.manifest");
    write_res_entry(&mut res, 24, 1, 0x0409, &manifest);

    let version_info = build_version_info();
    write_res_entry(&mut res, 16, 1, 0x0804, &version_info);

    let out_dir = env::var_os("OUT_DIR").expect("OUT_DIR not set");
    let res_path = Path::new(&out_dir).join("app.res");
    fs::write(&res_path, &res).expect("failed to write app.res");

    if env::var("TARGET").as_deref() == Ok("x86_64-pc-windows-gnullvm") {
        let rustc = env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
        if let Ok(output) = Command::new(rustc).args(["--print", "sysroot"]).output()
            && output.status.success()
        {
            let sysroot_str = String::from_utf8_lossy(&output.stdout).trim().to_string();
            let sysroot = PathBuf::from(sysroot_str);
            let gnu_lib_dir = sysroot
                .join("lib")
                .join("rustlib")
                .join("x86_64-pc-windows-gnu")
                .join("lib")
                .join("self-contained");
            if gnu_lib_dir.is_dir() {
                println!("cargo:rustc-link-search=native={}", gnu_lib_dir.display());
                let crt2 = gnu_lib_dir.join("crt2.o");
                if crt2.is_file() {
                    println!("cargo:rustc-link-arg={}", crt2.display());
                }
                let libgcc_eh = gnu_lib_dir.join("libgcc_eh.a");
                if libgcc_eh.is_file() {
                    let libunwind_dst = Path::new(&out_dir).join("libunwind.a");
                    fs::copy(&libgcc_eh, &libunwind_dst).expect("failed to copy libgcc_eh.a to libunwind.a");
                    println!("cargo:rustc-link-search=native={}", Path::new(&out_dir).display());
                }
            }
        }
    }

    println!("cargo:rustc-link-arg-bin=FuckCalibri={}", res_path.display());
}
