use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use egui::{Color32, RichText};
use serde::{Deserialize, Serialize};

use crate::motions::{all_motions, Motion, HOME_ANGLES};
use crate::robot::{Angles, Coords, MyCobot};

// ── 사용자 저장 동작 ───────────────────────────────────────────────────────────

#[derive(Serialize, Deserialize, Clone)]
pub struct UserMotion {
    pub name: String,
    pub icon: String,
    pub waypoints: Vec<[f32; 6]>,
}

fn motions_path() -> std::path::PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|p| p.to_path_buf()))
        .unwrap_or_default()
        .join("user_motions.json")
}

fn load_user_motions() -> Vec<UserMotion> {
    std::fs::read_to_string(motions_path())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save_user_motions(motions: &[UserMotion]) {
    if let Ok(json) = serde_json::to_string_pretty(motions) {
        let _ = std::fs::write(motions_path(), json);
    }
}

// ── 녹화 상태 ─────────────────────────────────────────────────────────────────

const ICONS: &[&str] = &["🤖", "✋", "🖊", "🔧", "🌀", "⚡", "🎯", "🔄"];

struct Recorder {
    active: bool,
    name: String,
    icon_idx: usize,
    waypoints: Vec<[f32; 6]>,
    pending_record: bool, // GetCoords 응답 대기 중
}

impl Default for Recorder {
    fn default() -> Self {
        Self { active: false, name: String::new(), icon_idx: 0, waypoints: Vec::new(), pending_record: false }
    }
}

// ── commands & results ────────────────────────────────────────────────────────

#[derive(Debug, Clone)]
enum RobotCmd {
    Connect { port: String, baud: u32 },
    Disconnect,
    Stop,
    GoHome { speed: u8 },
    GetCoords,
    RunMotion { name: String, waypoints: Vec<[f32; 6]>, speed: u8 },
    ReleaseAll,
    FocusAll,
}

#[derive(Debug, Clone)]
enum RobotResult {
    Connected,
    Disconnected,
    Coords([f32; 6]),
    MotionDone(String),
    Stopped,
    Ok,
    Err(String),
}

// ── shared state ──────────────────────────────────────────────────────────────

#[derive(Default)]
struct Shared {
    result: Option<RobotResult>,
    busy: bool,
    motion_step: Option<(usize, usize)>,
    stop_requested: bool,
}

// ── App ───────────────────────────────────────────────────────────────────────

pub struct MotionApp {
    port_input: String,
    baud_input: String,
    connected: bool,

    cmd_tx: std::sync::mpsc::Sender<RobotCmd>,
    shared: Arc<Mutex<Shared>>,

    speed: u8,
    preset_motions: Vec<Motion>,
    user_motions: Vec<UserMotion>,
    running_motion: Option<String>,
    motion_step: Option<(usize, usize)>,

    recorder: Recorder,

    log: Vec<String>,
    ports: Vec<String>,
}

impl MotionApp {
    pub fn new(_cc: &eframe::CreationContext<'_>) -> Self {
        let (cmd_tx, cmd_rx) = std::sync::mpsc::channel::<RobotCmd>();
        let shared = Arc::new(Mutex::new(Shared::default()));
        let shared_worker = shared.clone();

        thread::spawn(move || {
            let mut robot: Option<MyCobot> = None;
            for cmd in cmd_rx {
                let result = match &cmd {
                    RobotCmd::Connect { port, baud } => match MyCobot::connect(port, *baud) {
                        Ok(r) => { robot = Some(r); RobotResult::Connected }
                        Err(e) => RobotResult::Err(e.to_string()),
                    },
                    RobotCmd::Disconnect => { robot = None; RobotResult::Disconnected }
                    _ => match robot {
                        Some(ref mut r) => dispatch(r, &cmd, &shared_worker),
                        None => RobotResult::Err("Not connected".into()),
                    },
                };
                if let Ok(mut s) = shared_worker.lock() {
                    s.result = Some(result);
                    s.busy = false;
                    s.motion_step = None;
                    s.stop_requested = false;
                }
            }
        });

        let ports = list_ports();
        Self {
            port_input: ports.first().cloned().unwrap_or_else(|| "COM3".into()),
            baud_input: "115200".into(),
            connected: false,
            cmd_tx,
            shared,
            speed: 30,
            preset_motions: all_motions(),
            user_motions: load_user_motions(),
            running_motion: None,
            motion_step: None,
            recorder: Recorder::default(),
            log: Vec::new(),
            ports,
        }
    }

    fn send(&mut self, cmd: RobotCmd) {
        if let Ok(mut s) = self.shared.lock() {
            s.busy = true;
            s.stop_requested = false;
        }
        let _ = self.cmd_tx.send(cmd);
    }

    fn request_stop(&mut self) {
        if let Ok(mut s) = self.shared.lock() {
            s.stop_requested = true;
        }
    }

    fn poll(&mut self) {
        let (result, motion_step) = {
            if let Ok(mut s) = self.shared.lock() {
                (s.result.take(), s.motion_step)
            } else {
                (None, None)
            }
        };
        self.motion_step = motion_step;

        if let Some(r) = result {
            match r {
                RobotResult::Connected => {
                    self.connected = true;
                    self.log("연결됨.");
                }
                RobotResult::Disconnected => {
                    self.connected = false;
                    self.running_motion = None;
                    self.log("연결 해제됨.");
                }
                RobotResult::Coords(c) => {
                    if self.recorder.pending_record {
                        self.recorder.waypoints.push(c);
                        self.recorder.pending_record = false;
                        self.log(format!(
                            "📍 웨이포인트 {} 기록: X={:.1} Y={:.1} Z={:.1}",
                            self.recorder.waypoints.len(), c[0], c[1], c[2]
                        ));
                    }
                }
                RobotResult::MotionDone(name) => {
                    self.running_motion = None;
                    self.log(format!("✅ {name} 완료"));
                }
                RobotResult::Stopped => {
                    self.running_motion = None;
                    self.log("⏹ 정지됨.");
                }
                RobotResult::Ok => {}
                RobotResult::Err(e) => {
                    self.running_motion = None;
                    self.recorder.pending_record = false;
                    self.log(format!("❌ Error: {e}"));
                }
            }
        }
    }

    fn is_busy(&self) -> bool {
        self.shared.lock().map(|s| s.busy).unwrap_or(false)
    }

    fn log(&mut self, msg: impl Into<String>) {
        let msg = msg.into();
        if self.log.len() > 200 { self.log.remove(0); }
        self.log.push(msg);
    }

    fn save_recorded_motion(&mut self) {
        let name = self.recorder.name.trim().to_string();
        if name.is_empty() || self.recorder.waypoints.is_empty() { return; }
        let icon = ICONS[self.recorder.icon_idx].to_string();
        self.user_motions.push(UserMotion { name: name.clone(), icon: icon.clone(), waypoints: self.recorder.waypoints.clone() });
        save_user_motions(&self.user_motions);
        self.log(format!("💾 '{name}' 저장 완료 (웨이포인트 {}개)", self.recorder.waypoints.len()));
        self.recorder = Recorder::default();
    }
}

// ── worker dispatch ───────────────────────────────────────────────────────────

fn dispatch(robot: &mut MyCobot, cmd: &RobotCmd, shared: &Arc<Mutex<Shared>>) -> RobotResult {
    match cmd {
        RobotCmd::ReleaseAll => robot.release_all_servos().map(|_| RobotResult::Ok).unwrap_or_else(|e| RobotResult::Err(e.to_string())),
        RobotCmd::FocusAll => robot.power_on().map(|_| RobotResult::Ok).unwrap_or_else(|e| RobotResult::Err(e.to_string())),
        RobotCmd::Stop => robot.stop().map(|_| RobotResult::Stopped).unwrap_or_else(|e| RobotResult::Err(e.to_string())),

        RobotCmd::GoHome { speed } => {
            let home = Angles::new(HOME_ANGLES[0], HOME_ANGLES[1], HOME_ANGLES[2], HOME_ANGLES[3], HOME_ANGLES[4], HOME_ANGLES[5]);
            robot.send_angles(&home, *speed).map(|_| RobotResult::Ok).unwrap_or_else(|e| RobotResult::Err(e.to_string()))
        }

        RobotCmd::GetCoords => match robot.get_coords() {
            Ok(c) => RobotResult::Coords([c.x, c.y, c.z, c.rx, c.ry, c.rz]),
            Err(e) => RobotResult::Err(e.to_string()),
        },

        RobotCmd::RunMotion { name, waypoints, speed } => {
            let total = waypoints.len();
            for (step, wp) in waypoints.iter().enumerate() {
                if shared.lock().map(|s| s.stop_requested).unwrap_or(false) {
                    robot.stop().ok();
                    return RobotResult::Stopped;
                }
                if let Ok(mut s) = shared.lock() { s.motion_step = Some((step, total)); }
                let c = Coords::new(wp[0], wp[1], wp[2], wp[3], wp[4], wp[5]);
                if let Err(e) = robot.send_coords(&c, *speed, 1) {
                    return RobotResult::Err(e.to_string());
                }
                let deadline = Instant::now() + Duration::from_secs(15);
                loop {
                    if shared.lock().map(|s| s.stop_requested).unwrap_or(false) { break; }
                    if Instant::now() > deadline { break; }
                    thread::sleep(Duration::from_millis(150));
                    match robot.is_moving() {
                        Ok(false) => break,
                        Ok(true) => continue,
                        Err(_) => break,
                    }
                }
            }
            if shared.lock().map(|s| s.stop_requested).unwrap_or(false) {
                robot.stop().ok();
                RobotResult::Stopped
            } else {
                RobotResult::MotionDone(name.clone())
            }
        }

        _ => RobotResult::Ok,
    }
}

fn list_ports() -> Vec<String> {
    serialport::available_ports().unwrap_or_default().into_iter().map(|p| p.port_name).collect()
}

// ── eframe::App ───────────────────────────────────────────────────────────────

impl eframe::App for MotionApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll();
        ctx.request_repaint_after(Duration::from_millis(100));
        let busy = self.is_busy();

        // ── 연결 패널 ─────────────────────────────────────────────────────────
        egui::TopBottomPanel::top("connection").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label("Port:");
                egui::ComboBox::from_id_salt("port_combo")
                    .selected_text(&self.port_input)
                    .show_ui(ui, |ui| {
                        for p in self.ports.clone() {
                            ui.selectable_value(&mut self.port_input, p.clone(), &p);
                        }
                    });
                ui.label("Baud:");
                ui.text_edit_singleline(&mut self.baud_input);

                ui.add_space(-100.0);

                let connect_label = if self.connected { "Disconnect" } else { "Connect" };
                if ui.button(connect_label).clicked() && !busy {
                    if self.connected {
                        self.send(RobotCmd::Disconnect);
                    } else {
                        let baud = self.baud_input.parse::<u32>().unwrap_or(115_200);
                        self.send(RobotCmd::Connect { port: self.port_input.clone(), baud });
                    }
                }
                if ui.button("🔄").on_hover_text("포트 목록 갱신").clicked() { self.ports = list_ports(); }
                let (color, text) = if self.connected { (Color32::GREEN, "● Connected") } else { (Color32::RED, "● Disconnected") };
                ui.label(RichText::new(text).color(color));
                if busy { ui.spinner(); }
            });
        });

        // ── 로그 패널 ─────────────────────────────────────────────────────────
        egui::TopBottomPanel::bottom("log").min_height(90.0).show(ctx, |ui| {
            ui.label(RichText::new("Log").strong());
            egui::ScrollArea::vertical().auto_shrink(false).stick_to_bottom(true).show(ui, |ui| {
                for line in &self.log {
                    let color = if line.contains("Error") { Color32::LIGHT_RED } else { Color32::GRAY };
                    ui.label(RichText::new(line).monospace().color(color));
                }
            });
        });

        // ── 중앙 패널 ─────────────────────────────────────────────────────────
        let preset_data: Vec<(String, String, Vec<[f32; 6]>)> = self.preset_motions.iter()
            .map(|m| (m.name.to_string(), m.icon.to_string(), m.waypoints.clone()))
            .collect();
        let user_data: Vec<(String, String, Vec<[f32; 6]>)> = self.user_motions.iter()
            .map(|m| (m.name.clone(), m.icon.clone(), m.waypoints.clone()))
            .collect();

        egui::CentralPanel::default().show(ctx, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                let en = self.connected && !busy;

                // 속도
                ui.horizontal(|ui| {
                    ui.label("속도:");
                    let mut s = self.speed as i32;
                    ui.add(egui::Slider::new(&mut s, 1..=100));
                    self.speed = s as u8;
                });
                ui.separator();

                // 프리셋 모션 버튼
                ui.label(RichText::new("기본 동작").strong());
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    for (name, icon, waypoints) in &preset_data {
                        let is_running = self.running_motion.as_deref() == Some(name.as_str());
                        let btn = egui::Button::new(RichText::new(format!("{icon}\n{name}")).size(14.0))
                            .min_size(egui::vec2(140.0, 60.0));
                        let btn = if is_running { btn.fill(Color32::from_rgb(30, 110, 30)) } else { btn };
                        if ui.add_enabled(en, btn).clicked() {
                            self.log(format!("{icon} {} 시작", name));
                            self.running_motion = Some(name.clone());
                            self.send(RobotCmd::RunMotion { name: name.clone(), waypoints: waypoints.clone(), speed: self.speed });
                        }
                    }
                });

                // 사용자 저장 동작
                if !user_data.is_empty() {
                    ui.add_space(8.0);
                    ui.separator();
                    ui.label(RichText::new("저장된 동작").strong());
                    ui.add_space(4.0);

                    let mut delete_idx: Option<usize> = None;
                    ui.horizontal_wrapped(|ui| {
                        for (i, (name, icon, waypoints)) in user_data.iter().enumerate() {
                            let is_running = self.running_motion.as_deref() == Some(name.as_str());
                            egui::Frame::none()
                                .inner_margin(egui::Margin::symmetric(2, 2))
                                .show(ui, |ui| {
                                    ui.vertical(|ui| {
                                        let btn = egui::Button::new(RichText::new(format!("{icon}\n{name}")).size(14.0))
                                            .min_size(egui::vec2(130.0, 55.0));
                                        let btn = if is_running { btn.fill(Color32::from_rgb(30, 110, 30)) } else { btn };
                                        if ui.add_enabled(en, btn).clicked() {
                                            self.log(format!("{icon} {} 시작", name));
                                            self.running_motion = Some(name.clone());
                                            self.send(RobotCmd::RunMotion { name: name.clone(), waypoints: waypoints.clone(), speed: self.speed });
                                        }
                                        if ui.small_button("🗑").on_hover_text("삭제").clicked() {
                                            delete_idx = Some(i);
                                        }
                                    });
                                });
                        }
                    });
                    if let Some(i) = delete_idx {
                        let name = self.user_motions[i].name.clone();
                        self.user_motions.remove(i);
                        save_user_motions(&self.user_motions);
                        self.log(format!("🗑 '{name}' 삭제됨"));
                    }
                }

                // 진행 상황
                if let Some((step, total)) = self.motion_step {
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if let Some(name) = &self.running_motion.clone() { ui.label(format!("{name}:")); }
                        ui.add(egui::ProgressBar::new((step + 1) as f32 / total as f32)
                            .text(format!("{}/{}", step + 1, total))
                            .animate(true));
                    });
                }

                ui.separator();

                // 제어 버튼
                ui.horizontal(|ui| {
                    if ui.add_enabled(en, egui::Button::new("🏠 Home").min_size(egui::vec2(80.0, 28.0))).clicked() {
                        self.send(RobotCmd::GoHome { speed: self.speed });
                        self.log("🏠 Home으로 이동 중...");
                    }
                    let stop_btn = egui::Button::new(RichText::new("⏹ STOP").color(Color32::WHITE).strong())
                        .fill(Color32::DARK_RED).min_size(egui::vec2(85.0, 28.0));
                    if ui.add_enabled(self.connected, stop_btn).clicked() {
                        self.request_stop();
                        self.log("⏹ 정지 요청...");
                    }
                });

                ui.separator();

                // ── 새 동작 등록 패널 ─────────────────────────────────────────
                self.recorder_panel(ui, en);
            });
        });
    }
}

impl MotionApp {
    fn recorder_panel(&mut self, ui: &mut egui::Ui, en: bool) {
        let header = if self.recorder.active { "▼ 새 동작 등록 중..." } else { "＋ 새 동작 등록" };
        if ui.button(RichText::new(header).size(13.0)).clicked() {
            self.recorder.active = !self.recorder.active;
            if !self.recorder.active {
                self.recorder = Recorder::default();
            }
        }

        if !self.recorder.active { return; }

        egui::Frame::none()
            .fill(Color32::from_gray(30))
            .inner_margin(egui::Margin::same(10))
            .rounding(egui::Rounding::same(6))
            .show(ui, |ui| {
                // 이름 입력
                ui.horizontal(|ui| {
                    ui.label("이름:");
                    ui.text_edit_singleline(&mut self.recorder.name);
                });

                // 아이콘 선택
                ui.horizontal(|ui| {
                    ui.label("아이콘:");
                    for (i, &icon) in ICONS.iter().enumerate() {
                        let selected = self.recorder.icon_idx == i;
                        let btn = egui::Button::new(RichText::new(icon).size(18.0))
                            .min_size(egui::vec2(32.0, 32.0));
                        let btn = if selected { btn.fill(Color32::from_rgb(50, 100, 180)) } else { btn };
                        if ui.add(btn).clicked() { self.recorder.icon_idx = i; }
                    }
                });

                ui.add_space(4.0);

                // 웨이포인트 목록
                if !self.recorder.waypoints.is_empty() {
                    ui.label(RichText::new(format!("웨이포인트 {}개 기록됨:", self.recorder.waypoints.len())).small());
                    egui::ScrollArea::vertical().max_height(80.0).show(ui, |ui| {
                        for (i, wp) in self.recorder.waypoints.iter().enumerate() {
                            ui.label(RichText::new(
                                format!("  {}: X={:.1} Y={:.1} Z={:.1}", i + 1, wp[0], wp[1], wp[2])
                            ).monospace().small().color(Color32::LIGHT_GRAY));
                        }
                    });
                } else {
                    ui.label(RichText::new("웨이포인트 없음 — 로봇을 원하는 위치로 이동 후 아래 버튼을 누르세요.").small().color(Color32::GRAY));
                }

                ui.add_space(4.0);

                // 서보 해제 / 고정
                ui.horizontal(|ui| {
                    let release_btn = egui::Button::new(
                        RichText::new("🔓 서보 해제").color(Color32::from_rgb(255, 200, 80))
                    );
                    if ui.add_enabled(en, release_btn)
                        .on_hover_text("모든 서보 토크를 끕니다 — 팔을 손으로 움직일 수 있습니다")
                        .clicked()
                    {
                        self.send(RobotCmd::ReleaseAll);
                        self.log("🔓 서보 해제 — 팔을 원하는 위치로 이동하세요");
                    }
                    let focus_btn = egui::Button::new(
                        RichText::new("🔒 서보 고정").color(Color32::from_rgb(100, 200, 255))
                    );
                    if ui.add_enabled(en, focus_btn)
                        .on_hover_text("모든 서보 토크를 다시 켭니다")
                        .clicked()
                    {
                        self.send(RobotCmd::FocusAll);
                        self.log("🔒 서보 고정");
                    }
                });

                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    // 현재 위치 기록
                    let record_en = en && !self.recorder.pending_record;
                    if ui.add_enabled(record_en, egui::Button::new("📍 현재 위치 기록")).clicked() {
                        self.recorder.pending_record = true;
                        self.send(RobotCmd::GetCoords);
                    }

                    // 마지막 삭제
                    if ui.add_enabled(!self.recorder.waypoints.is_empty(), egui::Button::new("↩ 마지막 삭제")).clicked() {
                        self.recorder.waypoints.pop();
                    }
                });

                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    let can_save = !self.recorder.name.trim().is_empty() && !self.recorder.waypoints.is_empty();
                    if ui.add_enabled(can_save, egui::Button::new(RichText::new("💾 저장").strong())).clicked() {
                        self.save_recorded_motion();
                    }
                    if ui.button("✕ 취소").clicked() {
                        self.recorder = Recorder::default();
                    }
                });
            });
    }
}


