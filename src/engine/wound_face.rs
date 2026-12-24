//! Whole texels on the faces of a model part's box: where a wound decal or a wrap lies, as quads in the part's own space.

use mod_api::{ModelPart, ModelPolygon, ModelVertex, PartPose};

/// Side of the frost and bandage tiles, in texels.
const TILE: f32 = 16.0;

/// One face of a box as a grid of texels, seen from outside: `x` runs right, `y` runs down.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Grid {
    pub axis: usize,
    pub sign: f32,
    pub right: (usize, f32),
    pub down: (usize, f32),
    /// The upper left corner.
    corner: [f32; 3],
    pub size: [f32; 2],
}

/// A strip of a tile laid on a face: rows `y` to `y + h`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Strip {
    pub x: f32,
    pub w: f32,
    pub y: f32,
    pub h: f32,
    /// How many of its first and last rows show the tile's ends.
    pub ends: [f32; 2],
    /// How many rows of the tile are its upper and lower end.
    pub edge: [f32; 2],
    /// The tile column the strip starts at, so a wrap runs on from face to face.
    pub from: f32,
}

impl Grid {
    /// The face of the box `min` to `max` whose normal is `sign` along `axis`; `down` must be another axis.
    pub fn new(min: [f32; 3], max: [f32; 3], axis: usize, sign: f32, down: (usize, f32)) -> Grid {
        let across = 3 - axis - down.0;
        // Right is normal x down.
        let cyclic = if (axis + 1) % 3 == down.0 { 1.0 } else { -1.0 };
        let right = (across, sign * down.1 * cyclic);
        let mut corner = [0.0; 3];
        corner[axis] = if sign < 0.0 { min[axis] } else { max[axis] };
        for (k, s) in [right, down] {
            corner[k] = if s > 0.0 { min[k] } else { max[k] };
        }
        Grid {
            axis,
            sign,
            right,
            down,
            corner,
            size: [max[across] - min[across], max[down.0] - min[down.0]],
        }
    }

    /// The point `at` texels from the upper left corner, `lift` out from the face.
    pub fn point(&self, at: [f32; 2], lift: f32) -> [f32; 3] {
        let mut p = self.corner;
        p[self.right.0] += self.right.1 * at[0];
        p[self.down.0] += self.down.1 * at[1];
        p[self.axis] += self.sign * lift;
        p
    }

    /// A rectangle of `other`, a face with the same normal, as this grid counts it.
    pub fn across(&self, other: &Grid, [x, y, w, h]: [f32; 4]) -> [f32; 4] {
        let ends = [[x, y], [x + w, y + h]].map(|p| other.point(p, 0.0));
        let span = |(k, s): (usize, f32)| {
            let [a, b] = ends.map(|p| (p[k] - self.corner[k]) * s);
            [a.min(b), (a - b).abs()]
        };
        let ([x, w], [y, h]) = (span(self.right), span(self.down));
        [x, y, w, h]
    }

    /// How far out this face lies over `other`, a face with the same normal.
    pub fn above(&self, other: &Grid) -> f32 {
        (self.corner[self.axis] - other.corner[self.axis]) * self.sign
    }

    /// `rect` (x, y, width, height) showing `uv` (left, top, right, bottom); `flare` widens an edge on the box's edge by the lift.
    fn quad(
        &self,
        [x, y, w, h]: [f32; 4],
        [u0, v0, u1, v1]: [f32; 4],
        lift: f32,
        flare: bool,
    ) -> ModelPolygon {
        let out = |edge: bool| if flare && edge { lift } else { 0.0 };
        let (left, right) = (
            x - out(x <= 1e-4),
            x + w + out(x + w >= self.size[0] - 1e-4),
        );
        let vertex =
            |px: f32, py: f32, u: f32, v: f32| ModelVertex::new(self.point([px, py], lift), u, v);
        let mut normal = [0.0; 3];
        normal[self.axis] = self.sign;
        ModelPolygon::new(
            [
                vertex(right, y, u1, v0),
                vertex(left, y, u0, v0),
                vertex(left, y + h, u0, v1),
                vertex(right, y + h, u1, v1),
            ],
            normal,
        )
    }

    /// A sprite of `size` texels with its upper left at `at`, cut off where it would leave the face.
    pub fn decal(&self, at: [f32; 2], size: [f32; 2], lift: f32) -> Option<ModelPolygon> {
        self.decal_in(at, size, lift, [0.0, 0.0, self.size[0], self.size[1]])
    }

    /// A decal cut off at the edges of the rectangle `within`: x, y, width and height.
    pub fn decal_in(
        &self,
        at: [f32; 2],
        size: [f32; 2],
        lift: f32,
        within: [f32; 4],
    ) -> Option<ModelPolygon> {
        let from: [f32; 2] = std::array::from_fn(|i| at[i].max(within[i]));
        let to: [f32; 2] =
            std::array::from_fn(|i| (at[i] + size[i]).min(within[i] + within[i + 2]));
        if to[0] - from[0] < 0.45 || to[1] - from[1] < 0.45 {
            return None;
        }
        let uv = |p: [f32; 2]| [(p[0] - at[0]) / size[0], (p[1] - at[1]) / size[1]];
        let ([u0, v0], [u1, v1]) = (uv(from), uv(to));
        Some(self.quad(
            [from[0], from[1], to[0] - from[0], to[1] - from[1]],
            [u0, v0, u1, v1],
            lift,
            false,
        ))
    }

    /// Lays a tile over a strip of the face, repeating it where the strip is longer.
    pub fn strip(&self, strip: Strip, lift: f32, out: &mut Vec<ModelPolygon>) {
        self.strip_in(strip, lift, [strip.x, strip.y, strip.w, strip.h], out);
    }

    /// What of a strip lies in the rectangle `within`: x, y, width and height.
    pub fn strip_in(&self, strip: Strip, lift: f32, within: [f32; 4], out: &mut Vec<ModelPolygon>) {
        let Strip {
            x,
            w,
            y,
            h,
            ends: [top, bottom],
            edge: [first, last],
            from,
        } = strip;
        let middle = h - top - bottom;
        if w <= 0.0 || middle < 0.0 || first + last >= TILE {
            return;
        }
        let mut rows = vec![(y, top, first - top)];
        let mut done = 0.0;
        while done < middle - 1e-4 {
            let step = (middle - done).min(TILE - first - last);
            rows.push((y + top + done, step, first));
            done += step;
        }
        rows.push((y + h - bottom, bottom, TILE - last));
        for (row, height, v) in rows.into_iter().filter(|r| r.1 > 1e-4) {
            let mut at = 0.0;
            while at < w - 1e-4 {
                let u = (from + at).rem_euclid(TILE);
                let step = (w - at).min(TILE - u);
                let (x0, y0) = ((x + at).max(within[0]), row.max(within[1]));
                let (x1, y1) = (
                    (x + at + step).min(within[0] + within[2]),
                    (row + height).min(within[1] + within[3]),
                );
                if x1 - x0 > 1e-4 && y1 - y0 > 1e-4 {
                    let (u0, v0) = (u + x0 - x - at, v + y0 - row);
                    out.push(self.quad(
                        [x0, y0, x1 - x0, y1 - y0],
                        [u0, v0, u0 + x1 - x0, v0 + y1 - y0].map(|t| t / TILE),
                        lift,
                        true,
                    ));
                }
                at += step;
            }
        }
    }
}

/// A part that draws `quads` in the space it is submitted in.
pub(super) fn sheet(quads: Vec<ModelPolygon>) -> ModelPart {
    ModelPart::new(quads, Vec::new(), PartPose::ZERO)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIN: [f32; 3] = [-2.0, 0.0, -3.0];
    const MAX: [f32; 3] = [2.0, 12.0, 3.0];

    fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    }

    #[test]
    fn right_and_down_follow_the_face_as_seen_from_outside() {
        for axis in 0..3 {
            for sign in [-1.0, 1.0] {
                for down in (0..3)
                    .filter(|k| *k != axis)
                    .flat_map(|k| [(k, -1.0), (k, 1.0)])
                {
                    let grid = Grid::new(MIN, MAX, axis, sign, down);
                    let [o, x, y] =
                        [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]].map(|p| grid.point(p, 0.0));
                    let right: [f32; 3] = std::array::from_fn(|i| x[i] - o[i]);
                    let under: [f32; 3] = std::array::from_fn(|i| y[i] - o[i]);
                    let mut normal = [0.0; 3];
                    normal[axis] = sign;
                    assert_eq!(cross(normal, under), right, "{axis} {sign} {down:?}");
                    let far = grid.point(grid.size, 0.0);
                    for p in [o, far] {
                        assert!((0..3).all(|i| p[i] >= MIN[i] && p[i] <= MAX[i]), "{p:?}");
                        assert_eq!(p[axis], if sign < 0.0 { MIN[axis] } else { MAX[axis] });
                    }
                }
            }
        }
    }

    #[test]
    fn a_place_is_the_same_point_on_a_face_further_out() {
        let shirt = Grid::new(MIN, MAX, 2, -1.0, (1, 1.0));
        let coat = Grid::new(
            MIN.map(|v| v - 0.5),
            MAX.map(|v| v + 0.5),
            2,
            -1.0,
            (1, 1.0),
        );
        assert_eq!((coat.above(&shirt), shirt.above(&coat)), (0.5, -0.5));
        assert_eq!(
            coat.across(&shirt, [1.0, 2.0, 2.0, 3.0]),
            [1.5, 2.5, 2.0, 3.0]
        );
        // Counted along other axes the corner is another one.
        let turned = Grid::new(MIN, MAX, 2, -1.0, (0, 1.0));
        let [x, y, w, h] = turned.across(&shirt, [1.0, 2.0, 2.0, 3.0]);
        assert_eq!([w, h], [3.0, 2.0]);
        let (a, b) = (turned.point([x, y], 0.0), shirt.point([1.0, 2.0], 0.0));
        let far = turned.point([x + w, y + h], 0.0);
        assert!((0..2).all(|i| a[i].min(far[i]) <= b[i] && b[i] <= a[i].max(far[i])));
    }

    #[test]
    fn a_decal_is_cut_at_the_edge_without_stretching() {
        let front = Grid::new(MIN, MAX, 2, -1.0, (1, 1.0));
        let whole = front.decal([1.0, 2.0], [3.0, 4.0], 0.25).unwrap();
        assert_eq!(
            whole.vertices.map(|v| (v.pos, v.u, v.v)),
            [
                ([2.0, 2.0, -3.25], 1.0, 0.0),
                ([-1.0, 2.0, -3.25], 0.0, 0.0),
                ([-1.0, 6.0, -3.25], 0.0, 1.0),
                ([2.0, 6.0, -3.25], 1.0, 1.0)
            ]
        );
        assert_eq!(whole.normal, [0.0, 0.0, -1.0]);
        let cut = front.decal([-2.0, 10.0], [8.0, 8.0], 0.0).unwrap();
        assert_eq!(
            cut.vertices.map(|v| (v.u, v.v)),
            [(0.75, 0.0), (0.25, 0.0), (0.25, 0.25), (0.75, 0.25)]
        );
        assert_eq!(front.decal([4.0, 0.0], [3.0, 3.0], 0.0), None);
    }

    #[test]
    fn a_strip_keeps_one_texel_a_pixel_and_covers_its_rows() {
        let side = Grid::new([0.0; 3], [20.0, 40.0, 1.0], 2, 1.0, (1, 1.0));
        let mut quads = Vec::new();
        side.strip(
            Strip {
                x: 0.0,
                w: 20.0,
                y: 3.0,
                h: 30.0,
                ends: [1.0, 2.0],
                edge: [2.0, 2.0],
                from: 6.0,
            },
            0.0,
            &mut quads,
        );
        let mut area = 0.0;
        for q in &quads {
            let [a, b, c, _] = q.vertices;
            let (w, h) = ((a.pos[0] - b.pos[0]).abs(), (c.pos[1] - b.pos[1]).abs());
            assert!(
                (w - (a.u - b.u) * 16.0).abs() < 1e-4 && (h - (c.v - b.v) * 16.0).abs() < 1e-4,
                "{q:?}"
            );
            assert!(q.vertices.iter().all(|v| (0.0..=1.0).contains(&v.u)
                && (0.0..=1.0).contains(&v.v)
                && v.pos[1] >= 3.0
                && v.pos[1] <= 33.0));
            area += w * h;
        }
        assert!((area - 600.0).abs() < 1e-2, "{area}");
    }

    #[test]
    fn what_is_cut_to_a_window_keeps_its_texels() {
        let side = Grid::new([0.0, 0.0, 1.0], [20.0, 40.0, 2.0], 2, -1.0, (1, 1.0));
        // The texel at (x, y) of a quad laid from (left, top) shows the same pixel, cut or not.
        let uv = |q: &ModelPolygon| {
            q.vertices
                .map(|v| (v.pos[0] - v.u * 16.0, v.pos[1] - v.v * 16.0))
        };
        let whole = side.decal([2.0, 3.0], [16.0, 16.0], 0.0).unwrap();
        let cut = side
            .decal_in([2.0, 3.0], [16.0, 16.0], 0.0, [4.0, 5.0, 3.0, 2.0])
            .unwrap();
        assert_eq!(uv(&cut), uv(&whole));
        assert_eq!(cut.vertices[1].pos, [4.0, 5.0, 1.0]);
        assert_eq!(cut.vertices[3].pos, [7.0, 7.0, 1.0]);
        assert_eq!(
            side.decal_in([2.0, 3.0], [3.0, 3.0], 0.0, [8.0, 0.0, 4.0, 9.0]),
            None
        );
        let strip = Strip {
            x: 0.0,
            w: 10.0,
            y: 0.0,
            h: 6.0,
            ends: [0.0; 2],
            edge: [0.0; 2],
            from: 0.0,
        };
        let mut quads = Vec::new();
        side.strip_in(strip, 0.0, [4.0, 5.0, 3.0, 9.0], &mut quads);
        assert_eq!(quads.len(), 1);
        assert_eq!(quads[0].vertices[1].pos, [4.0, 5.0, 1.0]);
        assert_eq!(quads[0].vertices[3].pos, [7.0, 6.0, 1.0]);
        assert_eq!(uv(&quads[0])[0], (0.0, 0.0));
    }

    #[test]
    fn a_lifted_wrap_closes_at_the_corners() {
        let strip = Strip {
            x: 0.0,
            w: 4.0,
            y: 2.0,
            h: 4.0,
            ends: [0.0, 1.0],
            edge: [0.0, 1.0],
            from: 0.0,
        };
        let mut quads = Vec::new();
        Grid::new(MIN, MAX, 2, -1.0, (1, 1.0)).strip(strip, 0.5, &mut quads);
        let xs: Vec<f32> = quads
            .iter()
            .flat_map(|q| q.vertices.map(|v| v.pos[0]))
            .collect();
        assert!(xs.iter().all(|x| x.abs() == 2.5), "{xs:?}");
    }
}
