//! Icons drawn with the painter, so they look the same on every platform and never depend on a font.

use egui::{pos2, vec2, Color32, Painter, Pos2, Shape, Stroke};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Glyph {
    Today,
    Ideas,
    Notes,
    Tasks,
    Trips,
    Archive,
    Settings,
    Plus,
    Search,
    Check,
    Close,
    Back,
    Mark,
    ChevronDown,
    ChevronRight,
    /// Two chain links: the same idea shown under another parent.
    Link,
    Calendar,
    /// Three dots: the rest of what can be done here.
    More,
    /// A paper clip: a file or a link.
    Attach,
}

/// Draws `glyph` centred on `center`, fitting a square of `size` points.
pub fn paint(painter: &Painter, center: Pos2, size: f32, glyph: Glyph, color: Color32) {
    let u = size / 24.0; // the shapes below are laid out on a 24 x 24 grid
    let at = |x: f32, y: f32| center + vec2((x - 12.0) * u, (y - 12.0) * u);
    let stroke = Stroke::new((1.6 * u).max(1.2), color);
    let line = |a: Pos2, b: Pos2| {
        painter.line_segment([a, b], stroke);
    };
    let poly = |pts: &[(f32, f32)], closed: bool| {
        let pts: Vec<Pos2> = pts.iter().map(|&(x, y)| at(x, y)).collect();
        painter.add(if closed {
            Shape::closed_line(pts, stroke)
        } else {
            Shape::line(pts, stroke)
        });
    };
    match glyph {
        Glyph::Settings => {
            // Three sliders.
            for (y, knob) in [(7.0, 15.0), (12.0, 8.0), (17.0, 13.0)] {
                line(at(4.0, y), at(knob - 2.2, y));
                line(at(knob + 2.2, y), at(20.0, y));
                painter.circle_stroke(at(knob, y), 2.2 * u, stroke);
            }
        }
        Glyph::Today => {
            painter.circle_stroke(at(12.0, 12.0), 4.5 * u, stroke);
            for k in 0..8 {
                let a = k as f32 * std::f32::consts::FRAC_PI_4;
                let (s, c) = a.sin_cos();
                line(at(12.0 + 8.0 * c, 12.0 + 8.0 * s), at(12.0 + 10.5 * c, 12.0 + 10.5 * s));
            }
        }
        Glyph::Ideas => {
            // A small tree: one node above, two below.
            for (x, y) in [(12.0, 5.0), (6.0, 18.0), (18.0, 18.0)] {
                painter.circle_stroke(at(x, y), 2.8 * u, stroke);
            }
            poly(&[(12.0, 7.8), (12.0, 11.0), (6.0, 11.0), (6.0, 15.2)], false);
            poly(&[(12.0, 11.0), (18.0, 11.0), (18.0, 15.2)], false);
        }
        Glyph::Notes => {
            poly(&[(6.0, 3.5), (18.0, 3.5), (18.0, 20.5), (6.0, 20.5)], true);
            for y in [9.0, 13.0, 17.0] {
                line(at(9.0, y), at(15.0, y));
            }
        }
        Glyph::Archive => {
            poly(&[(3.5, 4.0), (20.5, 4.0), (20.5, 9.0), (3.5, 9.0)], true);
            poly(&[(5.0, 9.0), (5.0, 20.0), (19.0, 20.0), (19.0, 9.0)], false);
            line(at(10.0, 13.0), at(14.0, 13.0));
        }
        Glyph::Tasks => {
            poly(&[(4.0, 4.0), (20.0, 4.0), (20.0, 20.0), (4.0, 20.0)], true);
            poly(&[(8.0, 12.5), (11.0, 15.5), (16.5, 9.0)], false);
        }
        Glyph::Trips => {
            poly(&[(3.5, 11.0), (20.5, 3.5), (13.0, 20.5), (11.0, 13.0)], true);
            line(at(11.0, 13.0), at(20.5, 3.5));
        }
        Glyph::Plus => {
            line(at(12.0, 5.0), at(12.0, 19.0));
            line(at(5.0, 12.0), at(19.0, 12.0));
        }
        Glyph::Search => {
            painter.circle_stroke(at(10.5, 10.5), 6.0 * u, stroke);
            line(at(15.0, 15.0), at(20.0, 20.0));
        }
        Glyph::Check => poly(&[(5.0, 12.5), (10.0, 17.5), (19.0, 7.0)], false),
        Glyph::Close => {
            line(at(6.0, 6.0), at(18.0, 18.0));
            line(at(18.0, 6.0), at(6.0, 18.0));
        }
        Glyph::ChevronDown => {
            poly(&[(7.0, 9.5), (12.0, 15.0), (17.0, 9.5)], false);
        }
        Glyph::ChevronRight => {
            poly(&[(9.5, 7.0), (15.0, 12.0), (9.5, 17.0)], false);
        }
        Glyph::Link => {
            painter.rect_stroke(
                egui::Rect::from_min_max(at(3.0, 8.5), at(14.0, 15.5)),
                3.5 * u,
                stroke,
                egui::StrokeKind::Middle,
            );
            painter.rect_stroke(
                egui::Rect::from_min_max(at(10.0, 8.5), at(21.0, 15.5)),
                3.5 * u,
                stroke,
                egui::StrokeKind::Middle,
            );
        }
        Glyph::Calendar => {
            poly(&[(4.0, 6.0), (20.0, 6.0), (20.0, 20.0), (4.0, 20.0)], true);
            line(at(4.0, 10.5), at(20.0, 10.5));
            line(at(8.5, 3.5), at(8.5, 8.0));
            line(at(15.5, 3.5), at(15.5, 8.0));
        }
        Glyph::More => {
            for x in [5.5, 12.0, 18.5] {
                painter.circle_filled(at(x, 12.0), 1.7 * u, color);
            }
        }
        Glyph::Attach => {
            poly(
                &[
                    (17.0, 7.0),
                    (17.0, 16.5),
                    (14.5, 20.5),
                    (9.5, 20.5),
                    (7.0, 16.5),
                    (7.0, 6.5),
                    (9.0, 3.5),
                    (12.0, 3.5),
                    (13.5, 6.5),
                    (13.5, 15.5),
                ],
                false,
            );
        }
        Glyph::Back => {
            poly(&[(14.5, 5.5), (8.0, 12.0), (14.5, 18.5)], false);
        }
        Glyph::Mark => {
            // An open book with one idea (the dot) above its spine: the app's mark.
            poly(&[(12.0, 12.5), (4.0, 11.0), (4.0, 20.0), (12.0, 21.5)], true);
            poly(&[(12.0, 12.5), (20.0, 11.0), (20.0, 20.0), (12.0, 21.5)], true);
            painter.circle_filled(at(12.0, 5.0), 2.4 * u, color);
        }
    }
}

/// Where an icon of `size` sits inside `rect` on the left, vertically centred, `pad` from the edge.
pub fn left_center(rect: egui::Rect, size: f32, pad: f32) -> Pos2 {
    pos2(rect.left() + pad + size / 2.0, rect.center().y)
}
