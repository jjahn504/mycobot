pub struct Motion {
    pub name: &'static str,
    pub icon: &'static str,
    pub waypoints: Vec<[f32; 6]>,
}

// 기본 작업 공간 설정 (MyCobot 280 기준)
const CX: f32 = 150.0; // 중심 X (mm)
const CY: f32 = 0.0;   // 중심 Y (mm)
const Z: f32 = 150.0;  // 작업 높이 (mm)
const RX: f32 = 180.0; // 툴 아래 방향
const RY: f32 = 0.0;
const RZ: f32 = 0.0;

pub const HOME_ANGLES: [f32; 6] = [0.0, 0.0, 0.0, 0.0, 0.0, 0.0];

fn wp(x: f32, y: f32) -> [f32; 6] {
    [x, y, Z, RX, RY, RZ]
}

pub fn all_motions() -> Vec<Motion> {
    vec![circle(), triangle(), square()]
}

fn circle() -> Motion {
    use std::f32::consts::PI;
    let r = 60.0_f32;
    let n = 16_usize;
    let waypoints = (0..=n)
        .map(|i| {
            let a = 2.0 * PI * i as f32 / n as f32;
            wp(CX + r * a.cos(), CY + r * a.sin())
        })
        .collect();
    Motion { name: "원 그리기", icon: "⭕", waypoints }
}

fn triangle() -> Motion {
    use std::f32::consts::PI;
    let r = 65.0_f32;
    // 꼭짓점이 위쪽을 향하도록 90° 회전
    let waypoints = (0..=3)
        .map(|i| {
            let a = PI / 2.0 + 2.0 * PI * i as f32 / 3.0;
            wp(CX + r * a.cos(), CY + r * a.sin())
        })
        .collect();
    Motion { name: "세모 그리기", icon: "🔺", waypoints }
}

fn square() -> Motion {
    let h = 55.0_f32;
    let corners = [
        (CX - h, CY + h), // 좌상
        (CX + h, CY + h), // 우상
        (CX + h, CY - h), // 우하
        (CX - h, CY - h), // 좌하
        (CX - h, CY + h), // 시작점으로 복귀 (닫기)
    ];
    let waypoints = corners.iter().map(|&(x, y)| wp(x, y)).collect();
    Motion { name: "네모 그리기", icon: "🟦", waypoints }
}
