/// Процедурная иконка приложения: фиолетовый скруглённый квадрат с силуэтом календаря.
/// Возвращает (width, height, rgba).
pub fn app_icon_rgba(size: u32) -> (u32, u32, Vec<u8>) {
    let size = size.max(16);
    let n = (size * size * 4) as usize;
    let mut buf = vec![0u8; n];

    let s = size as f32;
    let cx = s * 0.5;
    let cy = s * 0.5;
    let half = s * 0.44; // полусторона скруглённого квадрата
    let radius = s * 0.16;
    let white: [u8; 3] = [255, 255, 255];
    let bg: [u8; 3] = [139, 124, 246];
    let top: [u8; 3] = [163, 150, 252];
    let dim: [u8; 3] = [220, 214, 255];

    for y in 0..size {
        for x in 0..size {
            let px = x as f32 + 0.5;
            let py = y as f32 + 0.5;
            if !in_rounded_rect(px, py, cx, cy, half, half, radius) {
                continue;
            }
            let nx = (px - cx) / half; // -1..1
            let ny = (py - cy) / half;

            // Белая верхняя полоса (шапка календаря) и «дужки» переплёта
            let header = ny < -0.35;
            let ring =
                ((nx > -0.42 && nx < -0.26) || (nx > 0.26 && nx < 0.42)) && ny < -0.15 && ny > -0.75;

            let mut col: [u8; 3] = if ring {
                white
            } else if header {
                top
            } else {
                bg
            };

            // Точки-«дни» в сетке календаря
            let dots: [(f32, f32); 4] = [(-0.38, 0.15), (0.0, 0.15), (0.38, 0.15), (-0.38, 0.5)];
            for (dx, dy) in dots {
                let ddx = px - (cx + dx * half);
                let ddy = py - (cy + dy * half);
                if ddx * ddx + ddy * ddy <= (s * 0.055).powi(2) {
                    // Последняя точка приглушённая — как «выходной»
                    col = if (dx, dy) == (-0.38, 0.5) { dim } else { white };
                }
            }

            let idx = ((y * size + x) * 4) as usize;
            buf[idx] = col[0];
            buf[idx + 1] = col[1];
            buf[idx + 2] = col[2];
            buf[idx + 3] = 255;
        }
    }

    (size, size, buf)
}

fn in_rounded_rect(px: f32, py: f32, cx: f32, cy: f32, hw: f32, hh: f32, r: f32) -> bool {
    let qx = (px - cx).abs() - (hw - r);
    let qy = (py - cy).abs() - (hh - r);
    let dx = qx.max(0.0);
    let dy = qy.max(0.0);
    let d = (dx * dx + dy * dy).sqrt() + qx.max(qy).min(0.0);
    d < 0.0
}
