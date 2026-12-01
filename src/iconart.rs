//! Vẽ icon vector (chữ V / E trên nền squircle bo góc) với khử răng cưa 4x4.
//! Dùng chung cho icon khay, icon cửa sổ, HUD toast và icon file .exe (qua build.rs).

#[derive(Clone, Copy)]
struct P(f32, f32);

fn dist_seg(p: P, a: P, b: P) -> f32 {
    let (abx, aby) = (b.0 - a.0, b.1 - a.1);
    let len2 = abx * abx + aby * aby;
    let t = (((p.0 - a.0) * abx + (p.1 - a.1) * aby) / len2).clamp(0.0, 1.0);
    let (cx, cy) = (a.0 + t * abx, a.1 + t * aby);
    ((p.0 - cx).powi(2) + (p.1 - cy).powi(2)).sqrt()
}

/// Khoảng cách có dấu tới hình vuông bo góc (âm bên trong, dương bên ngoài).
fn sdf_rrect(p: P, margin: f32, radius: f32) -> f32 {
    let inner = 0.5 - margin - radius;
    let dx = (p.0 - 0.5).abs() - inner;
    let dy = (p.1 - 0.5).abs() - inner;
    dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - radius
}

fn in_glyph(p: P, vietnamese: bool) -> bool {
    let (half, segs): (f32, &[(P, P)]) = if vietnamese {
        (
            0.074,
            &[(P(0.27, 0.28), P(0.5, 0.74)), (P(0.73, 0.28), P(0.5, 0.74))],
        )
    } else {
        (
            0.068,
            &[
                (P(0.34, 0.27), P(0.34, 0.73)),
                (P(0.34, 0.27), P(0.67, 0.27)),
                (P(0.34, 0.50), P(0.61, 0.50)),
                (P(0.34, 0.73), P(0.67, 0.73)),
            ],
        )
    };
    segs.iter().any(|&(a, b)| dist_seg(p, a, b) <= half)
}

/// Trả về RGBA (alpha thẳng, không nhân trước), `n` x `n`.
pub fn render(n: usize, vietnamese: bool) -> Vec<u8> {
    let (top, bot, fg): ([f32; 3], [f32; 3], [f32; 3]) = if vietnamese {
        (
            [246.0, 70.0, 54.0],
            [190.0, 22.0, 24.0],
            [255.0, 232.0, 92.0],
        )
    } else {
        (
            [106.0, 114.0, 132.0],
            [62.0, 68.0, 82.0],
            [248.0, 250.0, 252.0],
        )
    };
    const SS: usize = 4;
    let nf = n.max(1) as f32;
    let rim_w = 1.15 / nf.max(16.0);
    let mut out = vec![0u8; n * n * 4];
    for y in 0..n {
        for x in 0..n {
            let (mut bg_cov, mut fg_cov, mut rim_sum) = (0u32, 0u32, 0.0f32);
            for sy in 0..SS {
                for sx in 0..SS {
                    let p = P(
                        (x as f32 + (sx as f32 + 0.5) / SS as f32) / nf,
                        (y as f32 + (sy as f32 + 0.5) / SS as f32) / nf,
                    );
                    let dist = sdf_rrect(p, 0.04, 0.24);
                    if dist <= 0.0 {
                        bg_cov += 1;
                        if -dist < rim_w {
                            let rim_t = 1.0 - (-dist / rim_w).clamp(0.0, 1.0);
                            rim_sum += rim_t * (0.08 + 0.18 * (1.0 - p.1));
                        }
                        if in_glyph(p, vietnamese) {
                            fg_cov += 1;
                        }
                    }
                }
            }
            if bg_cov == 0 {
                continue;
            }
            let grad = ((x as f32 + 0.5) * 0.25 + (y as f32 + 0.5) * 0.75) / nf;
            let t = grad.clamp(0.0, 1.0);
            let f = fg_cov as f32 / bg_cov as f32;
            let rim = (rim_sum / bg_cov as f32).clamp(0.0, 0.32);
            let o = (y * n + x) * 4;
            for c in 0..3 {
                let base = top[c] + (bot[c] - top[c]) * t;
                let bg = base * (1.0 - rim) + 255.0 * rim;
                out[o + c] = (bg * (1.0 - f) + fg[c] * f).round().clamp(0.0, 255.0) as u8;
            }
            out[o + 3] = (bg_cov as f32 / (SS * SS) as f32 * 255.0).round() as u8;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn render_dimensions_and_alpha() {
        for &n in &[16, 32, 64] {
            for &vi in &[true, false] {
                let buf = render(n, vi);
                assert_eq!(buf.len(), n * n * 4);
                // Góc ngoài cùng phải trong suốt, tâm phải đục hoàn toàn
                assert_eq!(buf[3], 0);
                let center = ((n / 2) * n + (n / 2)) * 4;
                assert_eq!(buf[center + 3], 255);
            }
        }
    }
}
