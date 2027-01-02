//! The leaf on the button of Smirr. Windows has none; it is "Leaf Three" from the Fluent UI System Icons of Microsoft (MIT).
use crate::ui::*;
use smooth_compose::painter::Bitmap;
use smooth_core::color::Color;
use smooth_core::Rect;

pub fn leaf(ui: &Ui, r: Rect, size: f32, col: Color) {
    let tint = [col.r, col.g, col.b, col.a];
    let key = format!("smirr:{:?}", tint.map(|v| (v * 255.0).round() as u8));
    let mut icons = ui.st.icons.borrow_mut();
    let b = icons.entry(key).or_insert_with(|| {
        let mut p = smooth_platform::image::decode(include_bytes!("../../res/leaf.png"), 64).ok()?;
        for x in p.bgra.as_chunks_mut::<4>().0 {
            let seen = x[3] as f32 * tint[3];
            *x = [tint[2] * seen, tint[1] * seen, tint[0] * seen, seen].map(|v| v.round() as u8);
        }
        Some(Bitmap::new(p.w, p.h, p.bgra))
    });
    if let Some(b) = b {
        ui.p.image(b, r.center(size, size), 0.0, 1.0);
    }
}
