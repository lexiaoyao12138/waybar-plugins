fn main() {
    let sxtwl_dir = "../../plugins/clock/src/third_party/sxtwl";
    let sources = [
        "src/sxtwl_ffi.cpp",
        &format!("{sxtwl_dir}/day.cpp"),
        &format!("{sxtwl_dir}/eph.cpp"),
        &format!("{sxtwl_dir}/JD.cpp"),
        &format!("{sxtwl_dir}/SSQ.cpp"),
        &format!("{sxtwl_dir}/sxtwl.cpp"),
        &format!("{sxtwl_dir}/XL.cpp"),
    ];

    let mut build = cc::Build::new();
    build
        .cpp(true)
        .std("c++17")
        .include(sxtwl_dir)
        .warnings(false);
    for src in &sources {
        println!("cargo:rerun-if-changed={src}");
        build.file(src);
    }
    build.compile("sxtwl_ffi");
}
