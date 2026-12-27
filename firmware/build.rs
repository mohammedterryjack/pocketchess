use std::path::PathBuf;

fn main() {
    println!("cargo:rustc-link-search=.");
    println!("cargo:rustc-link-arg=-Tlinkall.x");
    println!("cargo:rerun-if-changed=rwtext.x");

    let tp_dir = PathBuf::from("../refs/tinypawn/engine");
    println!("cargo:rerun-if-changed={}", tp_dir.join("pawn_int8.c").display());
    println!("cargo:rerun-if-changed={}", tp_dir.join("pawn_int8.h").display());
    println!("cargo:rerun-if-changed={}", tp_dir.join("dot22_s3.S").display());
    println!("cargo:rerun-if-changed={}", tp_dir.join("chess_pos.c").display());
    println!("cargo:rerun-if-changed={}", tp_dir.join("chess_pos.h").display());

    // xtensa-esp32s3-elf-gcc selects ESP32-S3 LX7 + PIE SIMD automatically
    let gcc = std::env::var("XTENSA_GCC").unwrap_or_else(|_| "xtensa-esp32s3-elf-gcc".to_string());

    let mut build = cc::Build::new();
    build
        .compiler(&gcc)
        .include(&tp_dir)
        .file(tp_dir.join("pawn_int8.c"))
        .file(tp_dir.join("dot22_s3.S"))
        .file(tp_dir.join("chess_pos.c"))
        .flag("-mlongcalls")
        .flag("-mtext-section-literals")
        .flag("-O2")
        .flag("-ffp-contract=off")
        .flag("-ffunction-sections")
        .flag("-fdata-sections")
        .flag("-Wno-unused-parameter")
        .flag("-Wno-sign-compare")
        .define("PAWN_S3_SIMD", None)
        .define("PAWN_D", "96")
        .define("PAWN_L", "8")
        .define("PAWN_H", "4")
        .define("PAWN_HID", "192");

    build.compile("tinypawn");

}
