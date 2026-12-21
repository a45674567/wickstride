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
    fn visit(s: &str, rect: [f32; 4], out: &mut Vec<[f32; 4]>) {
        if let Ok(id) = s.parse::<usize>() {
            out.resize(out.len().max(id + 1), [0.; 4]);
            out[id] = rect;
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
        for (i, part) in parts.iter().enumerate() {
            let mut sub = rect;
            sub[axis + 2] /= parts.len() as f32;
            sub[axis] += sub[axis + 2] * i as f32;
            visit(part, sub, out)
        }
    }
    let mut out = vec![];
    visit(PRESETS[index.min(41)].1, [0., 0., 1., 1.], &mut out);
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
