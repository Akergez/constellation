use fiber::Palette;
use gpui_kit::{Bounds, Hsla, PathBuilder, Window, canvas, fill, point, prelude::*, px, rgb, size};

// Physical order in layout.json: up the left edge, then clockwise from the top left.
fn perimeter(i: usize) -> (usize, usize) {
    match i {
        0..=16 => (0, 17 - i),
        17..=47 => (i - 16, 0),
        48..=64 => (32, i - 47),
        _ => (96 - i, 18),
    }
}

pub fn monitor(colors: Vec<[u8; 3]>, palette: Palette, height: f32) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let width = f32::from(bounds.size.width);
            let height = f32::from(bounds.size.height);
            let unit = (width / 362.).min(height / 228.);
            let at = |x: f32, y: f32| {
                bounds.origin
                    + point(
                        px(width / 2. + (x - 165.) * unit),
                        px(height / 2. + (y - 114.) * unit),
                    )
            };
            let rect =
                |window: &mut Window, x: f32, y: f32, w: f32, h: f32, r: f32, color: Hsla| {
                    window.paint_quad(
                        fill(
                            Bounds::new(at(x, y), size(px(w * unit), px(h * unit))),
                            color,
                        )
                        .corner_radii(px(r * unit)),
                    );
                };
            let chassis = palette.on_primary_container;
            rect(window, 146., 178., 38., 32., 4., chassis);
            rect(window, 112., 207., 106., 7., 3.5, chassis);
            rect(window, -2., -2., 334., 194., 19., chassis);
            let ink = |hex| Hsla::from(rgb(hex));
            let sky = ink(0xb9adfa);
            rect(window, 13., 13., 304., 164., 7., sky);
            // Paper-cut landscape is a static illustration. Only the outer lamps show live data.
            rect(window, 198., 35., 62., 62., 31., ink(0xffedb5));
            let mut ridge = |start: f32, curves: &[[f32; 6]], color| {
                let mut path = PathBuilder::fill();
                path.move_to(at(13., start));
                for &[x1, y1, x2, y2, x, y] in curves {
                    path.cubic_bezier_to(at(x, y), at(x1, y1), at(x2, y2));
                }
                path.line_to(at(317., 170.));
                path.curve_to(at(310., 177.), at(317., 177.));
                path.line_to(at(20., 177.));
                path.curve_to(at(13., 170.), at(13., 177.));
                path.close();
                if let Ok(path) = path.build() {
                    window.paint_path(path, ink(color));
                }
            };
            ridge(
                102.,
                &[
                    [55., 93., 72., 34., 121., 68.],
                    [202., 130., 245., 49., 317., 74.],
                ],
                0x9479e2,
            );
            ridge(
                132.,
                &[
                    [85., 152., 101., 61., 179., 96.],
                    [236., 122., 265., 78., 317., 88.],
                ],
                0xf8a583,
            );
            ridge(
                100.,
                &[
                    [64., 74., 111., 160., 189., 125.],
                    [242., 99., 277., 103., 317., 135.],
                ],
                0x7051bc,
            );
            ridge(
                145.,
                &[
                    [75., 101., 154., 202., 238., 137.],
                    [271., 112., 293., 117., 317., 108.],
                ],
                0x432c83,
            );
            for i in 0..96 {
                let (col, row) = perimeter(i);
                let (w, h) = if col == 0 || col == 32 {
                    (5., 8.)
                } else {
                    (8., 5.)
                };
                let light = colors
                    .get(i)
                    .map(|&[r, g, b]| ink(u32::from_be_bytes([0, r, g, b])))
                    .unwrap_or(palette.primary_container.opacity(0.42));
                rect(
                    window,
                    5. + col as f32 * 10. - w / 2.,
                    5. + row as f32 * 10. - h / 2.,
                    w,
                    h,
                    2.,
                    light,
                );
            }
        },
    )
    .w_full()
    .h(px(height))
    .flex_shrink_0()
}
