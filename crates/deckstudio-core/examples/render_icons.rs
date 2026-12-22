//! Dev tool: renders the SVG-only icons in `assets/icons/*.svg` (app, back,
//! camera, camera-off, folder, keyboard, link, mic, page, sound, source, text)
//! to 128×128 PNGs next to them. All other icons are cropped from the icon
//! sheets by `examples/crop_icon_tiles.rs` and have no SVG source.
//! Run: `cargo run -p deckstudio-core --example render_icons`.

use std::path::PathBuf;

const SIZE: u32 = 128;

fn main() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/icons");
    let opt = resvg::usvg::Options::default();
    let mut count = 0;
    let mut entries: Vec<_> = std::fs::read_dir(&dir)
        .expect("read assets/icons")
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "svg"))
        .collect();
    entries.sort();
    for svg in entries {
        let text = std::fs::read_to_string(&svg).expect("read svg");
        let tree = resvg::usvg::Tree::from_str(&text, &opt, &resvg::usvg::Resolvers::default())
            .unwrap_or_else(|e| panic!("{}: {e}", svg.display()));
        let mut pixmap = resvg::tiny_skia::Pixmap::new(SIZE, SIZE).expect("pixmap");
        let size = tree.size();
        let scale = resvg::tiny_skia::Transform::from_scale(
            SIZE as f32 / size.width(),
            SIZE as f32 / size.height(),
        );
        resvg::render(&tree, scale, &mut pixmap.as_mut());
        pixmap
            .save_png(svg.with_extension("png"))
            .expect("write png");
        count += 1;
    }
    println!("rendered {count} icons");
}
