//! The tray icon, drawn in code.
//!
//! A speaker glyph: a rounded cabinet outline with a woofer ring and a tweeter
//! dot. Rendering it from signed distance fields keeps it crisp at any size
//! and avoids shipping (and decoding) image files for each platform.

/// A square RGBA image, 8 bits per channel, not premultiplied.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IconImage {
    pub size: u32,
    pub rgba: Vec<u8>,
}

/// The design grid the shape constants below are expressed in.
const GRID: f32 = 44.0;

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
    let centre_x = GRID / 2.0;

    let cabinet = ring(rounded_rect(x - centre_x, y - 22.0, 11.0, 17.0, 5.5), 1.6);
    let woofer = ring(circle(x - centre_x, y - 27.0, 5.6), 1.4);
    let tweeter = circle(x - centre_x, y - 13.0, 2.4);

    cabinet.min(woofer).min(tweeter)
}

fn circle(dx: f32, dy: f32, radius: f32) -> f32 {
    dx.hypot(dy) - radius
}

fn rounded_rect(dx: f32, dy: f32, half_width: f32, half_height: f32, radius: f32) -> f32 {
    let qx = dx.abs() - (half_width - radius);
    let qy = dy.abs() - (half_height - radius);
    qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - radius
}

/// Turns a filled shape into an outline of the given half-thickness.
fn ring(distance: f32, half_thickness: f32) -> f32 {
    distance.abs() - half_thickness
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
        let image = render(44, [0, 0, 0]);
        // Corners lie outside the rounded cabinet.
        assert_eq!(alpha(&image, 0, 0), 0);
        assert_eq!(alpha(&image, 43, 43), 0);
        // The tweeter dot is filled.
        assert_eq!(alpha(&image, 22, 13), 255);
        // The middle of the woofer ring is hollow.
        assert_eq!(alpha(&image, 22, 27), 0);
        // The cabinet's left edge is a solid stroke.
        assert_eq!(alpha(&image, 11, 22), 255);
    }

    #[test]
    fn glyph_is_horizontally_symmetric() {
        let image = render(44, [0, 0, 0]);
        for y in 0..44 {
            for x in 0..22 {
                assert_eq!(alpha(&image, x, y), alpha(&image, 43 - x, y));
            }
        }
    }
}
