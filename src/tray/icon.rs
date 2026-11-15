//! The tray icon, drawn in code.
//!
//! This is the Sonibar mark from `assets/icons/sonibar.svg`: a bar with three
//! arcs of sound spreading out beneath it. Rendering it from signed distance
//! fields keeps it crisp at any size and avoids shipping (and decoding) an
//! image file per platform. The constants below mirror the SVG's geometry.

/// A square RGBA image, 8 bits per channel, not premultiplied.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IconImage {
    pub size: u32,
    pub rgba: Vec<u8>,
}

/// The design grid the shape constants below are expressed in.
const GRID: f32 = 24.0;
/// Half the stroke width of every line in the mark.
const HALF_STROKE: f32 = 1.0;
/// Where the arcs are centred, and their radii.
const ARC_CENTRE: (f32, f32) = (12.0, 8.0);
const ARC_RADII: [f32; 3] = [4.0, 7.5, 11.0];
/// Each arc sweeps this far either side of straight down.
const ARC_HALF_SWEEP_DEGREES: f32 = 60.0;

/// Renders the glyph in a single colour, with coverage in the alpha channel.
pub fn render(size: u32, [red, green, blue]: [u8; 3]) -> IconImage {
    let scale = GRID / size as f32;
    let mut rgba = Vec::with_capacity((size * size * 4) as usize);

    for y in 0..size {
        for x in 0..size {
            // Sample at the pixel centre, in grid units.
            let px = (x as f32 + 0.5) * scale;
            let py = (y as f32 + 0.5) * scale;
            // Dividing by `scale` turns the distance back into output pixels,
            // so the edge is antialiased over exactly one pixel at any size.
            let alpha = (0.5 - glyph_distance(px, py) / scale).clamp(0.0, 1.0);
            rgba.extend_from_slice(&[red, green, blue, (alpha * 255.0).round() as u8]);
        }
    }

    IconImage { size, rgba }
}

/// Signed distance from a point to the glyph: negative inside, positive outside.
fn glyph_distance(x: f32, y: f32) -> f32 {
    let bar = segment(x, y, (5.0, 4.5), (19.0, 4.5));
    let arcs = ARC_RADII
        .into_iter()
        .map(|radius| arc(x - ARC_CENTRE.0, y - ARC_CENTRE.1, radius))
        .fold(f32::INFINITY, f32::min);

    bar.min(arcs) - HALF_STROKE
}

/// Distance from a point to the line segment between `a` and `b`.
fn segment(x: f32, y: f32, a: (f32, f32), b: (f32, f32)) -> f32 {
    let (abx, aby) = (b.0 - a.0, b.1 - a.1);
    let (apx, apy) = (x - a.0, y - a.1);
    let along = ((apx * abx + apy * aby) / (abx * abx + aby * aby)).clamp(0.0, 1.0);
    (apx - abx * along).hypot(apy - aby * along)
}

/// Distance from a point (relative to the arc's centre) to a downward-opening
/// arc of the given radius.
fn arc(dx: f32, dy: f32, radius: f32) -> f32 {
    // Angle away from straight down; the arc is symmetric about that axis.
    let off_axis = dx.abs().atan2(dy).to_degrees();
    if off_axis <= ARC_HALF_SWEEP_DEGREES {
        (dx.hypot(dy) - radius).abs()
    } else {
        // Beyond the sweep, the nearest point is the arc's end on this side.
        let (sin, cos) = ARC_HALF_SWEEP_DEGREES.to_radians().sin_cos();
        (dx.abs() - radius * sin).hypot(dy - radius * cos)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn alpha(image: &IconImage, x: u32, y: u32) -> u8 {
        image.rgba[((y * image.size + x) * 4 + 3) as usize]
    }

    #[test]
    fn buffer_matches_the_requested_size() {
        for size in [16, 22, 32, 44, 64] {
            let image = render(size, [255, 255, 255]);
            assert_eq!(image.rgba.len(), (size * size * 4) as usize);
        }
    }

    #[test]
    fn glyph_is_drawn_in_the_requested_colour() {
        let image = render(44, [10, 20, 30]);
        let (pixels, rest) = image.rgba.as_chunks::<4>();
        assert!(rest.is_empty());
        assert!(pixels.iter().all(|pixel| pixel[..3] == [10, 20, 30]));
    }

    #[test]
    fn shape_has_solid_strokes_and_clear_gaps() {
        // 48px is exactly twice the design grid.
        let image = render(48, [0, 0, 0]);
        // Corners are empty.
        assert_eq!(alpha(&image, 0, 0), 0);
        assert_eq!(alpha(&image, 47, 47), 0);
        // The bar is solid, and stops short of the edges.
        assert_eq!(alpha(&image, 24, 8), 255);
        assert_eq!(alpha(&image, 4, 8), 0);
        // The lowest point of each arc is solid; the gaps between are clear.
        for y in [23, 30, 37] {
            assert_eq!(alpha(&image, 24, y), 255, "arc at y={y}");
        }
        for y in [14, 27, 34, 42] {
            assert_eq!(alpha(&image, 24, y), 0, "gap at y={y}");
        }
        // Arcs do not wrap round above their centre.
        assert_eq!(alpha(&image, 24, 12), 0);
    }

    #[test]
    fn glyph_is_horizontally_symmetric() {
        let image = render(44, [0, 0, 0]);
        for y in 0..44 {
            for x in 0..22 {
                // Compared loosely: the two sides are computed independently.
                let (left, right) = (alpha(&image, x, y), alpha(&image, 43 - x, y));
                assert!(left.abs_diff(right) <= 1, "({x}, {y}): {left} vs {right}");
            }
        }
    }
}
