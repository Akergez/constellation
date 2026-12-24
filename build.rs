fn main() {
    println!("cargo:rerun-if-changed=src/h264.c");
    let avcodec = pkg_config::Config::new()
        .cargo_metadata(false)
        .probe("libavcodec")
        .expect("libavcodec development files are required (install ffmpeg-devel)");
    let avutil = pkg_config::Config::new()
        .cargo_metadata(false)
        .probe("libavutil")
        .expect("libavutil development files are required (install ffmpeg-devel)");

    let mut build = cc::Build::new();
    build.file("src/h264.c");
    for path in avcodec.include_paths.iter().chain(&avutil.include_paths) {
        build.include(path);
    }
    build.compile("constellation_h264");

    // Emit FFmpeg link flags after the static C shim so GNU ld resolves symbols cleanly.
    pkg_config::Config::new().probe("libavcodec").unwrap();
    pkg_config::Config::new().probe("libavutil").unwrap();
}
