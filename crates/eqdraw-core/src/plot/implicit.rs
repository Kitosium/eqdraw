//! marching squares with one cached row of field values

mod bounds;
use crate::eval::{Frame, eval};
use crate::model::Compiled;
use crate::plot::{DotBuffer, Projection, SampleStats};
use bounds::Tile;

/// scratch storage for sampling implicit curves.
#[derive(Debug, Default)]
pub struct Contours {
    row: Vec<f64>,
}

#[derive(Clone, Copy)]
struct Point {
    x: f64,
    y: f64,
}

struct Field<'a> {
    compiled: &'a Compiled,
    frame: &'a mut Frame,
    y_slot: u16,
    projection: &'a Projection,
    stats: SampleStats,
}

impl Field<'_> {
    fn value(&mut self, p: Point) -> f64 {
        let projection = self.projection;
        let x = projection.vp.x_min + p.x * projection.x_per_dot;
        let y = projection.vp.y_max - p.y * projection.y_per_dot;
        self.frame.set(self.y_slot, y);
        self.frame.set(self.compiled.x_slot, x);
        self.stats.evaluations += 1;
        eval(&self.compiled.ast, self.frame)
    }

    fn cell(&mut self, origin: Point, values: [f64; 4], dots: &mut DotBuffer, series: u8) {
        let inside = values.map(|value| value < 0.0);
        if inside.iter().all(|&sign| sign == inside[0]) || !values.iter().all(|v| v.is_finite()) {
            return;
        }
        let Point { x, y } = origin;
        let corners = [
            origin,
            Point { x: x + 1.0, y },
            Point {
                x: x + 1.0,
                y: y + 1.0,
            },
            Point { x, y: y + 1.0 },
        ];
        let mut crossings = [origin; 4];
        let mut count = 0;
        for i in 0..4 {
            let j = (i + 1) % 4;
            if inside[i] == inside[j] {
                continue;
            }
            let (a, b) = (values[i], values[j]);
            let scale = a.abs().max(b.abs());
            let t = (a / scale) / (a / scale - b / scale);
            let p = Point {
                x: corners[i].x + t * (corners[j].x - corners[i].x),
                y: corners[i].y + t * (corners[j].y - corners[i].y),
            };
            // reject sign changes across poles
            if t > 0.0 && t < 1.0 {
                let residual = self.value(p);
                if !residual.is_finite() || residual.abs() > scale {
                    return;
                }
            }
            crossings[count] = p;
            count += 1;
        }
        if count == 4 {
            let centre = self.value(Point {
                x: x + 0.5,
                y: y + 0.5,
            });
            if !centre.is_finite() {
                return;
            }
            if (centre < 0.0) != inside[0] {
                crossings.rotate_left(1);
            }
        }
        for &[a, b] in crossings[..count].as_chunks::<2>().0 {
            if a.x != b.x || a.y != b.y {
                dots.line(a.x, a.y, b.x, b.y, series);
                self.stats.segments += 1;
            }
        }
    }
}

impl Contours {
    /// strokes the zero set of an implicit equation's compiled residual.
    #[must_use]
    pub fn sample(
        &mut self,
        compiled: &Compiled,
        frame: &mut Frame,
        projection: &Projection,
        series: u8,
        dots: &mut DotBuffer,
    ) -> SampleStats {
        let Some(y_slot) = compiled.y_slot else {
            return SampleStats::default();
        };
        let width = projection.dots_w;
        let height = projection.dots_h;
        if width < 2 || height < 2 || width != dots.width() || height != dots.height() {
            return SampleStats::default();
        }
        let mut field = Field {
            compiled,
            frame,
            y_slot,
            projection,
            stats: SampleStats::default(),
        };
        self.row.resize(width as usize, 0.0);
        let tile = Tile {
            x0: 0,
            x1: width - 1,
            y0: 0,
            y1: height - 1,
        };
        field.scan(tile, &mut self.row, dots, series);
        field.stats
    }
}

impl Field<'_> {
    fn scan(&mut self, tile: Tile, row: &mut [f64], dots: &mut DotBuffer, series: u8) {
        let Tile { x0, x1, y0, y1 } = tile;
        let (w, h) = (x1 - x0, y1 - y0);
        // corner signs alone cannot rule out a closed contour
        if w.max(h) > 6 {
            match self.may_cross(tile) {
                Some(false) => return,
                Some(true) => {
                    let (a, b) = if w >= h {
                        let mid = x0 + w / 2;
                        (Tile { x1: mid, ..tile }, Tile { x0: mid, ..tile })
                    } else {
                        let mid = y0 + h / 2;
                        (Tile { y1: mid, ..tile }, Tile { y0: mid, ..tile })
                    };
                    self.scan(a, row, dots, series);
                    self.scan(b, row, dots, series);
                    return;
                }
                None => {}
            }
        }
        self.scan_dense(tile, row, dots, series);
    }

    fn scan_dense(&mut self, tile: Tile, row: &mut [f64], dots: &mut DotBuffer, series: u8) {
        let Tile { x0, x1, y0, y1 } = tile;
        for col in x0..=x1 {
            row[col as usize] = self.value(Point {
                x: f64::from(col),
                y: f64::from(y0),
            });
        }
        for line in y0 + 1..=y1 {
            let y = f64::from(line);
            let mut upper_left = row[x0 as usize];
            let mut lower_left = self.value(Point {
                x: f64::from(x0),
                y,
            });
            row[x0 as usize] = lower_left;
            for col in x0 + 1..=x1 {
                let x = f64::from(col);
                let lower_right = self.value(Point { x, y });
                let upper_right = core::mem::replace(&mut row[col as usize], lower_right);
                self.cell(
                    Point {
                        x: x - 1.0,
                        y: y - 1.0,
                    },
                    [upper_left, upper_right, lower_right, lower_left],
                    dots,
                    series,
                );
                upper_left = upper_right;
                lower_left = lower_right;
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;
    use crate::model::Expression;
    use crate::plot::{EMPTY, Viewport};

    fn sample(source: &str) -> DotBuffer {
        let compiled = Expression::new(1, source).compiled.expect("implicit curve");
        let vp = Viewport::new(-2.0, 2.0, -2.0, 2.0).expect("viewport");
        let projection = Projection::new(vp, 80, 80).expect("projection");
        let mut dots = DotBuffer::new(80, 80).expect("dots");
        let _ =
            Contours::default().sample(&compiled, &mut compiled.frame(), &projection, 3, &mut dots);
        dots
    }

    #[test]
    fn tile_pruning_matches_full_resolution_even_for_enclosed_curves() {
        let vp = Viewport::new(-170.0, 170.0, -100.0, 126.0).expect("viewport");
        let projection = Projection::new(vp, 301, 201).expect("projection");
        for source in [
            "(x-26)^2+(y+12)^2=16",
            "5*(x-t)^2 + 5*((0.3*sin(pi*t/15)+1)*(y-15*abs(sin(pi*t/30)))-5)^2 - 6*abs(x-t)*((0.3*sin(pi*t/15)+1)*(y-15*abs(sin(pi*t/30)))-5)=125",
            "sin(x)+y=0",
        ] {
            let compiled = Expression::new(1, source).compiled.expect("compiled");
            let mut frame = compiled.frame();
            frame.set(2, -48.5);
            let mut actual = DotBuffer::new(301, 201).expect("dots");
            let mut expected = actual.clone();
            let stats =
                Contours::default().sample(&compiled, &mut frame, &projection, 1, &mut actual);
            let mut field = Field {
                compiled: &compiled,
                frame: &mut frame,
                y_slot: 1,
                projection: &projection,
                stats: SampleStats::default(),
            };
            field.scan_dense(
                Tile {
                    x0: 0,
                    x1: 300,
                    y0: 0,
                    y1: 200,
                },
                &mut [0.0; 301],
                &mut expected,
                1,
            );
            assert!(stats.segments > 0);
            assert_eq!(stats.segments, field.stats.segments);
            assert!(actual == expected, "{source}");
            if !source.starts_with("sin") {
                assert!(stats.evaluations < field.stats.evaluations / 5);
            }
        }
    }

    #[test]
    fn unit_circle_has_four_extrema_and_an_empty_interior() {
        let dots = sample("x^2+y^2=1");
        for (x, y) in [(20, 40), (60, 40), (40, 20), (40, 60)] {
            assert_eq!(dots.get(x, y), 3, "missing point {x},{y}");
        }
        assert_eq!(dots.get(40, 40), EMPTY);
        for y in 0..80 {
            for x in 0..80 {
                if dots.get(x, y) != EMPTY {
                    let radius = f64::from(x - 40).hypot(f64::from(y - 40));
                    assert!((radius - 20.0).abs() < 1.0);
                }
            }
        }
    }

    #[test]
    fn vertical_line_is_continuous_but_a_pole_is_not_a_zero() {
        let line = sample("x=0.5");
        let pole = sample("1/(x-0.025)+0*y=0");
        for y in 0..80 {
            assert_eq!(line.get(50, y), 3);
            assert_eq!(pole.get(40, y), EMPTY);
            assert_eq!(pole.get(41, y), EMPTY);
        }
    }
}
