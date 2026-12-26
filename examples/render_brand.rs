//! 品牌素材光栅化工具：cargo run --release --example render_brand -- <svg> <png> <width>
use resvg::{tiny_skia, usvg};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 4 {
        eprintln!("usage: render_brand <input.svg> <output.png> <width>");
        std::process::exit(2);
    }
    let data = std::fs::read(&args[1]).expect("read svg");
    let opts = usvg::Options::default();
    let tree = usvg::Tree::from_data(&data, &opts, &usvg::Resolvers::default()).expect("parse svg");
    let size = tree.size();
    let width: u32 = args[3].parse().expect("width");
    let scale = width as f32 / size.width();
    let height = (size.height() * scale).ceil() as u32;
    let mut pixmap = tiny_skia::Pixmap::new(width, height).expect("pixmap");
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    pixmap.save_png(&args[2]).expect("save png");
    println!("{} -> {} ({}x{})", args[1], args[2], width, height);
}
