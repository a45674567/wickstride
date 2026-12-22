//! Layout data adapted from OpenBar work/layout.go (MIT, see indicators/LICENSE).
pub const PRESETS: [(&str, &str); 42] = [
    ("s", "0"),
    ("2h", "c(0,1)"),
    ("2v", "r(0,1)"),
    ("3h", "c(0,1,2)"),
    ("3s", "c(0,r(1,2))"),
    ("3r", "c(r(0,1),2)"),
    ("2-1", "r(c(0,2),1)"),
    ("1-2", "r(0,c(1,2))"),
    ("3v", "r(0,1,2)"),
    ("4", "r(c(0,2),c(1,3))"),
    ("4h", "c(0,1,2,3)"),
    ("1-3", "r(0,c(1,2,3))"),
    ("3-1", "r(c(0,1,2),3)"),
    ("4s", "c(0,r(1,2,3))"),
    ("4s-l", "c(r(1,2,3),0)"),
    ("2-2-l", "c(0,1,r(2,3))"),
    ("2-2-r", "c(r(0,1),2,3)"),
    ("2-2", "r(c(0,1),2,3)"),
    ("4v", "r(0,1,2,3)"),
    ("1-4", "r(0,c(1,2,3,4))"),
    ("5h", "c(0,1,2,3,4)"),
    ("4-1", "r(c(0,1,2,3),4)"),
    ("2-3", "r(c(0,1),c(2,3,4))"),
    ("3-2", "r(c(0,1,2),c(3,4))"),
    ("5s", "c(0,r(1,2,3,4))"),
    ("5s-l", "c(r(1,2,3,4),0)"),
    ("2-3-l", "c(0,1,r(2,3,4))"),
    ("2-3-r", "c(r(0,1,2),3,4)"),
    ("5v", "r(0,1,2,3,4)"),
    ("6", "r(c(0,2,4),c(1,3,5))"),
    ("6h", "c(0,1,2,3,4,5)"),
    ("6c", "r(c(0,1),c(2,3),c(4,5))"),
    ("2-4", "r(c(0,1),c(2,3,4,5))"),
    ("4-2", "r(c(0,1,2,3),c(4,5))"),
    ("6v", "r(0,1,2,3,4,5)"),
    ("4-3", "r(c(0,1,2,3),c(4,5,6))"),
    ("7h", "c(0,1,2,3,4,5,6)"),
    ("7s", "c(0,r(1,2,3,4,5,6))"),
    ("8", "r(c(0,2,4,6),c(1,3,5,7))"),
    ("8c", "r(c(0,1),c(2,3),c(4,5),c(6,7))"),
    ("8h", "c(0,1,2,3,4,5,6,7)"),
    ("8v", "r(0,1,2,3,4,5,6,7)"),
];
/// Unit rectangles in stable chart ID order. Rows split on y and columns on x.
pub fn tiles(index: usize) -> Vec<[f32; 4]> {
    arrange(index, &[0.; 7]).tiles
}

#[derive(Default)]
pub struct Geometry {
    pub tiles: Vec<[f32; 4]>,
    pub dividers: Vec<Divider>,
}

pub struct Divider {
    pub parent: [f32; 4],
    pub axis: usize,
    pub position: f32,
    pub origin: f32,
    pub min: f32,
    pub max: f32,
}

/// Divider offsets are fractions of their immediate parent. Allocate sibling
/// IDs before descending, so resizing a nested group never renumbers its cuts.
pub fn arrange(index: usize, offsets: &[f32; 7]) -> Geometry {
    fn visit(s: &str, rect: [f32; 4], out: &mut Geometry, offsets: &[f32; 7]) {
        if let Ok(id) = s.parse::<usize>() {
            out.tiles.resize(out.tiles.len().max(id + 1), [0.; 4]);
            out.tiles[id] = rect;
            return;
        }
        let axis = usize::from(s.starts_with('r'));
        let mut depth = 0i32;
        let parts: Vec<_> = s[2..s.len() - 1]
            .split(|c| {
                match c {
                    '(' => depth += 1,
                    ')' => depth -= 1,
                    _ => {}
                }
                c == ',' && depth == 0
            })
            .collect();
        let base = out.dividers.len();
        let n = parts.len();
        let gap = 0.4 / n as f32;
        let mut edges = [0.; 9];
        for j in 1..n {
            let ideal = j as f32 / n as f32;
            let delta = offsets[base + j - 1];
            let pos = if delta.is_finite() {
                ideal + delta
            } else {
                ideal
            };
            edges[j] = pos.max(edges[j - 1] + gap).min(1. - (n - j) as f32 * gap);
        }
        edges[n] = 1.;
        for j in 1..n {
            out.dividers.push(Divider {
                parent: rect,
                axis,
                position: edges[j],
                origin: j as f32 / n as f32,
                min: edges[j - 1] + gap,
                max: (edges[j + 1] - gap).max(edges[j - 1] + gap),
            });
        }
        for (i, part) in parts.iter().enumerate() {
            let mut sub = rect;
            sub[axis] += rect[axis + 2] * edges[i];
            sub[axis + 2] *= edges[i + 1] - edges[i];
            visit(part, sub, out, offsets)
        }
    }
    let mut out = Geometry::default();
    visit(
        PRESETS[index.min(41)].1,
        [0., 0., 1., 1.],
        &mut out,
        offsets,
    );
    out
}
#[test]
fn presets() {
    for i in 0..42 {
        let v = tiles(i);
        assert!((1..=8).contains(&v.len()));
        assert!((v.iter().map(|r| r[2] * r[3]).sum::<f32>() - 1.).abs() < 0.0001);
        assert!(v.iter().all(|r| r[2] > 0. && r[3] > 0.));
    }
}

#[test]
fn resizing_preserves_partition() {
    for i in 0..PRESETS.len() {
        for shifts in [[-1.; 7], [1.; 7], [0.35, -0.2, 0.1, -0.3, 0.2, 0.5, -0.7]] {
            let g = arrange(i, &shifts);
            assert_eq!(g.dividers.len() + 1, g.tiles.len());
            assert!((g.tiles.iter().map(|r| r[2] * r[3]).sum::<f32>() - 1.).abs() < 0.0001);
            for (j, a) in g.tiles.iter().enumerate() {
                assert!(a[2] > 0. && a[3] > 0.);
                for b in &g.tiles[..j] {
                    assert!(
                        (0..2).any(|k| a[k] + a[k + 2] <= b[k] + 0.00001
                            || b[k] + b[k + 2] <= a[k] + 0.00001)
                    );
                }
            }
        }
    }
}
