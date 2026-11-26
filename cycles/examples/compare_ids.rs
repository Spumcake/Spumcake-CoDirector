//! Compares two object-index images of the same size, such as Cycles' pass and the viewport's object-id
//! render, for the proof's R4: at most 0.5 % of pixels may differ, and every one that differs must lie within
//! one pixel of an object's edge in either image.
//!
//! cargo run --release --example compare_ids -- <a.png> <b.png>
//!
//! Both are 16-bit greyscale, or 8-bit RGB where the id is r + 256 g + 65536 b.

fn load(path: &str) -> (u32, u32, Vec<u32>) {
    let image = image::open(path).unwrap_or_else(|e| panic!("{path}: {e}"));
    let (w, h) = (image.width(), image.height());
    let ids = match image {
        image::DynamicImage::ImageLuma16(g) => g.pixels().map(|p| p.0[0] as u32).collect(),
        other => other.to_rgb8().pixels().map(|p| p.0[0] as u32 + 256 * p.0[1] as u32 + 65536 * p.0[2] as u32).collect(),
    };
    (w, h, ids)
}

fn near_edge(ids: &[u32], w: u32, h: u32, x: u32, y: u32) -> bool {
    let id = ids[(y * w + x) as usize];
    for dy in -1i32..=1 {
        for dx in -1i32..=1 {
            let (nx, ny) = (x as i32 + dx, y as i32 + dy);
            if nx >= 0 && ny >= 0 && (nx as u32) < w && (ny as u32) < h && ids[(ny as u32 * w + nx as u32) as usize] != id {
                return true;
            }
        }
    }
    false
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (w, h, a) = load(&args[0]);
    let (w2, h2, b) = load(&args[1]);
    assert_eq!((w, h), (w2, h2), "the images differ in size");
    let mut differing = 0usize;
    let mut away_from_edges = 0usize;
    for y in 0..h {
        for x in 0..w {
            let i = (y * w + x) as usize;
            if a[i] != b[i] {
                differing += 1;
                if !near_edge(&a, w, h, x, y) && !near_edge(&b, w, h, x, y) {
                    away_from_edges += 1;
                }
            }
        }
    }
    let share = 100.0 * differing as f64 / (w * h) as f64;
    let pass = share <= 0.5 && away_from_edges == 0;
    println!(
        "{} × {}: {differing} pixels differ ({share:.3} %), {away_from_edges} of them away from an edge: {}",
        w,
        h,
        if pass { "pass" } else { "FAIL" }
    );
    std::process::exit(if pass { 0 } else { 1 });
}
