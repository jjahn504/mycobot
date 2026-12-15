use std::sync::{Arc, Mutex};
use std::thread;
use std::path::PathBuf;

use egui::{Color32, RichText, Ui, Vec2};
use serde::{Deserialize, Serialize};

use crate::robot::{Angles, MyCobot};

// ── Preset data ───────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Preset {
    pub name: String,
    pub angles: [f32; 6],
    pub speed: u8,
    pub gripper: Option<bool>,
}

impl Preset {
    fn new(name: impl Into<String>) -> Self {
        Self { name: name.into(), angles: [0.0; 6], speed: 50, gripper: None }
    }
}

// ── Worker ────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone)]
enum Cmd {
    Connect { port: String, baud: u32 },
    Disconnect,
    GetAngles,
    RunPreset { angles: [f32; 6], speed: u8, gripper: Option<bool> },
    Stop,
    PowerOn,
    PowerOff,
    ReleaseAll,
}

#[derive(Debug, Clone)]
enum WorkerResult {
    Connected,
    Disconnected,
    Angles([f32; 6]),
    Ok,
    Err(String),
}

#[derive(Default)]
struct Shared {
    result: Option<WorkerResult>,
    busy: bool,
}

// ── App ───────────────────────────────────────────────────────────────────────

#[derive(Default, PartialEq)]
enum EditMode {
    #[default]
    None,
    Add,
    Edit(usize),
}

pub struct PresetApp {
    port_input: String,
    baud_input: String,
    connected: bool,
    ports: Vec<String>,

    cmd_tx: std::sync::mpsc::Sender<Cmd>,
    shared: Arc<Mutex<Shared>>,

    current_angles: [f32; 6],

    presets: Vec<Preset>,
    presets_path: PathBuf,

    edit_mode: EditMode,
    edit_buf: Preset,

    log: Vec<String>,
}

impl PresetApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        // 한글 폰트 등록 (맑은 고딕)
        let mut fonts = egui::FontDefinitions::default();
        if let Ok(data) = std::fs::read("C:\\Windows\\Fonts\\malgun.ttf") {
            fonts.font_data.insert("malgun".into(), egui::FontData::from_owned(data).into());
            fonts.families.get_mut(&egui::FontFamily::Proportional).unwrap().insert(0, "malgun".into());
            fonts.families.get_mut(&egui::FontFamily::Monospace).unwrap().push("malgun".into());
        }
        cc.egui_ctx.set_fonts(fonts);

        let (cmd_tx, cmd_rx) = std::sync::mpsc::channel::<Cmd>();
        let shared = Arc::new(Mutex::new(Shared::default()));
        let shared_w = shared.clone();

        thread::spawn(move || {
            let mut robot: Option<MyCobot> = None;
            for cmd in cmd_rx {
                let result = match &cmd {
                    Cmd::Connect { port, baud } => match MyCobot::connect(port, *baud) {
                        Ok(r) => { robot = Some(r); WorkerResult::Connected }
                        Err(e) => WorkerResult::Err(e.to_string()),
                    },
                    Cmd::Disconnect => { robot = None; WorkerResult::Disconnected }
                    _ => {
                        if let Some(ref mut r) = robot {
                            dispatch(r, &cmd)
                        } else {
                            WorkerResult::Err("Not connected".into())
                        }
                    }
                };
                if let Ok(mut s) = shared_w.lock() {
                    s.result = Some(result);
                    s.busy = false;
                }
            }
        });

        let ports = list_ports();
        let presets_path = PathBuf::from("presets.json");
        let presets = load_presets(&presets_path);

        Self {
            port_input: ports.first().cloned().unwrap_or_else(|| "COM3".into()),
            baud_input: "115200".into(),
            connected: false,
            ports,
            cmd_tx,
            shared,
            current_angles: [0.0; 6],
            presets,
            presets_path,
            edit_mode: EditMode::None,
            edit_buf: Preset::new(""),
            log: Vec::new(),
        }
    }

    fn send(&self, cmd: Cmd) {
        if let Ok(mut s) = self.shared.lock() { s.busy = true; }
        let _ = self.cmd_tx.send(cmd);
    }

    fn is_busy(&self) -> bool {
        self.shared.lock().map(|s| s.busy).unwrap_or(false)
    }

    fn poll(&mut self) {
        let r = self.shared.lock().ok().and_then(|mut s| s.result.take());
        if let Some(r) = r {
            match r {
                WorkerResult::Connected => { self.connected = true; self.log("Connected."); }
                WorkerResult::Disconnected => { self.connected = false; self.log("Disconnected."); }
                WorkerResult::Angles(a) => {
                    self.current_angles = a;
                    self.log(format!(
                        "Angles: {:.1} {:.1} {:.1} {:.1} {:.1} {:.1}",
                        a[0], a[1], a[2], a[3], a[4], a[5]
                    ));
                }
                WorkerResult::Ok => { self.log("OK"); }
                WorkerResult::Err(e) => { self.log(format!("Error: {e}")); }
            }
        }
    }

    fn log(&mut self, msg: impl Into<String>) {
        if self.log.len() > 200 { self.log.remove(0); }
        self.log.push(msg.into());
    }

    fn save_presets(&self) {
        if let Ok(json) = serde_json::to_string_pretty(&self.presets) {
            let _ = std::fs::write(&self.presets_path, json);
        }
    }
}

fn dispatch(robot: &mut MyCobot, cmd: &Cmd) -> WorkerResult {
    match cmd {
        Cmd::GetAngles => match robot.get_angles() {
            Ok(a) => WorkerResult::Angles(a.as_array()),
            Err(e) => WorkerResult::Err(e.to_string()),
        },
        Cmd::RunPreset { angles, speed, gripper } => {
            let a = Angles::from_array(*angles);
            if let Err(e) = robot.send_angles(&a, *speed) {
                return WorkerResult::Err(e.to_string());
            }
            if let Some(open) = gripper {
                if let Err(e) = robot.set_gripper_state(*open, *speed) {
                    return WorkerResult::Err(e.to_string());
                }
            }
            WorkerResult::Ok
        }
        Cmd::Stop => robot.stop().map(|_| WorkerResult::Ok)
            .unwrap_or_else(|e| WorkerResult::Err(e.to_string())),
        Cmd::PowerOn => robot.power_on().map(|_| WorkerResult::Ok)
            .unwrap_or_else(|e| WorkerResult::Err(e.to_string())),
        Cmd::PowerOff => robot.power_off().map(|_| WorkerResult::Ok)
            .unwrap_or_else(|e| WorkerResult::Err(e.to_string())),
        Cmd::ReleaseAll => robot.release_all_servos().map(|_| WorkerResult::Ok)
            .unwrap_or_else(|e| WorkerResult::Err(e.to_string())),
        Cmd::Connect { .. } | Cmd::Disconnect => unreachable!(),
    }
}

fn list_ports() -> Vec<String> {
    serialport::available_ports()
        .unwrap_or_default()
        .into_iter()
        .map(|p| p.port_name)
        .collect()
}

fn load_presets(path: &PathBuf) -> Vec<Preset> {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

// ── eframe::App ───────────────────────────────────────────────────────────────

impl eframe::App for PresetApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll();
        ctx.request_repaint_after(std::time::Duration::from_millis(100));

        let busy = self.is_busy();

        egui::TopBottomPanel::top("conn").show(ctx, |ui| {
            self.connection_bar(ui, busy);
        });

        egui::TopBottomPanel::bottom("log").min_height(100.0).show(ctx, |ui| {
            ui.label(RichText::new("Log").strong());
            egui::ScrollArea::vertical().auto_shrink(false).stick_to_bottom(true).show(ui, |ui| {
                for line in &self.log {
                    let color = if line.starts_with("Error") { Color32::LIGHT_RED } else { Color32::GRAY };
                    ui.label(RichText::new(line).monospace().color(color));
                }
            });
        });

        if self.edit_mode != EditMode::None {
            self.edit_dialog(ctx);
        }

        egui::CentralPanel::default().show(ctx, |ui| {
            self.preset_panel(ui, busy);
        });
    }
}

impl PresetApp {
    fn connection_bar(&mut self, ui: &mut Ui, busy: bool) {
        ui.horizontal(|ui| {
            ui.label("Port:");
            egui::ComboBox::from_id_salt("port_combo")
                .selected_text(&self.port_input)
                .show_ui(ui, |ui| {
                    for p in &self.ports.clone() {
                        ui.selectable_value(&mut self.port_input, p.clone(), p);
                    }
                });
            ui.label("Baud:");
            ui.add(egui::TextEdit::singleline(&mut self.baud_input).desired_width(70.0));

            let lbl = if self.connected { "Disconnect" } else { "Connect" };
            if ui.button(lbl).clicked() && !busy {
                if self.connected {
                    self.send(Cmd::Disconnect);
                } else {
                    let baud = self.baud_input.parse().unwrap_or(115_200);
                    self.send(Cmd::Connect { port: self.port_input.clone(), baud });
                }
            }
            if ui.button("↺").clicked() { self.ports = list_ports(); }

            let (color, text) = if self.connected {
                (Color32::GREEN, "● Connected")
            } else {
                (Color32::RED, "● Disconnected")
            };
            ui.label(RichText::new(text).color(color));
            if busy { ui.spinner(); }

            ui.separator();
            let en = self.connected && !busy;
            if ui.add_enabled(en, egui::Button::new("Power ON")).clicked() { self.send(Cmd::PowerOn); }
            if ui.add_enabled(en, egui::Button::new("Power OFF")).clicked() { self.send(Cmd::PowerOff); }
            if ui.add_enabled(en, egui::Button::new("Release")).clicked() { self.send(Cmd::ReleaseAll); }
            if ui.add_enabled(en, egui::Button::new(RichText::new("⏹ STOP").color(Color32::RED).strong())).clicked() {
                self.send(Cmd::Stop);
            }
        });
    }

    fn preset_panel(&mut self, ui: &mut Ui, busy: bool) {
        let en = self.connected && !busy;

        ui.horizontal(|ui| {
            ui.heading("프리셋");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("＋ 새 프리셋").clicked() {
                    self.edit_buf = Preset::new("새 프리셋");
                    self.edit_mode = EditMode::Add;
                }
                if ui.add_enabled(en, egui::Button::new("현재 위치 읽기")).clicked() {
                    self.send(Cmd::GetAngles);
                }
            });
        });

        ui.horizontal(|ui| {
            ui.label("현재:");
            for (i, lbl) in ["J1","J2","J3","J4","J5","J6"].iter().enumerate() {
                ui.label(format!("{}: {:.1}°", lbl, self.current_angles[i]));
            }
        });

        ui.separator();

        if self.presets.is_empty() {
            ui.vertical_centered(|ui| {
                ui.add_space(40.0);
                ui.label(RichText::new("프리셋이 없습니다.").color(Color32::GRAY));
                ui.label("'+ 새 프리셋'으로 추가하세요.");
            });
            return;
        }

        let btn_w = 160.0_f32;
        let cols = ((ui.available_width() / (btn_w + 8.0)).floor() as usize).max(1);

        let mut run_idx: Option<usize> = None;
        let mut edit_idx: Option<usize> = None;
        let mut del_idx: Option<usize> = None;

        egui::ScrollArea::vertical().show(ui, |ui| {
            egui::Grid::new("preset_grid")
                .num_columns(cols)
                .spacing([8.0, 8.0])
                .show(ui, |ui| {
                    for (i, preset) in self.presets.iter().enumerate() {
                        ui.vertical(|ui| {
                            let angle_text = format!(
                                "{:.0}° {:.0}° {:.0}°\n{:.0}° {:.0}° {:.0}°",
                                preset.angles[0], preset.angles[1], preset.angles[2],
                                preset.angles[3], preset.angles[4], preset.angles[5]
                            );
                            let label = format!("{}\n{}", preset.name, angle_text);
                            let run_btn = egui::Button::new(RichText::new(label))
                                .min_size(Vec2::new(btn_w, 80.0))
                                .fill(if en { Color32::from_rgb(40, 80, 140) } else { Color32::from_gray(60) });

                            if ui.add_enabled(en, run_btn).clicked() {
                                run_idx = Some(i);
                            }

                            ui.horizontal(|ui| {
                                ui.set_width(btn_w);
                                if ui.small_button("✏ 편집").clicked() { edit_idx = Some(i); }
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if ui.small_button(RichText::new("🗑").color(Color32::LIGHT_RED)).clicked() {
                                        del_idx = Some(i);
                                    }
                                });
                            });

                            let gripper_str = match preset.gripper {
                                Some(true) => " 🤏Open",
                                Some(false) => " 🤏Close",
                                None => "",
                            };
                            ui.label(RichText::new(format!("spd {}{}", preset.speed, gripper_str))
                                .small().color(Color32::GRAY));
                        });

                        if (i + 1) % cols == 0 { ui.end_row(); }
                    }
                });
        });

        // apply deferred actions (avoids borrow conflicts)
        if let Some(i) = run_idx {
            let (name, angles, speed, gripper) = {
                let p = &self.presets[i];
                (p.name.clone(), p.angles, p.speed, p.gripper)
            };
            self.log(format!("→ 프리셋 실행: {name}"));
            self.send(Cmd::RunPreset { angles, speed, gripper });
        }
        if let Some(i) = edit_idx {
            self.edit_buf = self.presets[i].clone();
            self.edit_mode = EditMode::Edit(i);
        }
        if let Some(i) = del_idx {
            let name = self.presets[i].name.clone();
            self.log(format!("프리셋 삭제: {name}"));
            self.presets.remove(i);
            self.save_presets();
        }
    }

    fn edit_dialog(&mut self, ctx: &egui::Context) {
        let title = match self.edit_mode {
            EditMode::Add => "프리셋 추가",
            EditMode::Edit(_) => "프리셋 편집",
            EditMode::None => return,
        };

        let mut confirmed = false;
        let mut cancelled = false;
        let mut fill_current = false;

        egui::Window::new(title)
            .collapsible(false)
            .resizable(false)
            .min_width(360.0)
            .show(ctx, |ui| {
                egui::Grid::new("edit_grid").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                    ui.label("이름:");
                    ui.text_edit_singleline(&mut self.edit_buf.name);
                    ui.end_row();

                    ui.label("속도:");
                    let mut s = self.edit_buf.speed as i32;
                    ui.add(egui::Slider::new(&mut s, 1..=100));
                    self.edit_buf.speed = s as u8;
                    ui.end_row();

                    for (i, lbl) in ["J1","J2","J3","J4","J5","J6"].iter().enumerate() {
                        ui.label(format!("{lbl} (°):"));
                        ui.add(egui::Slider::new(&mut self.edit_buf.angles[i], -170.0..=170.0).suffix("°"));
                        ui.end_row();
                    }

                    ui.label("그리퍼:");
                    ui.horizontal(|ui| {
                        let g = &mut self.edit_buf.gripper;
                        if ui.selectable_label(g.is_none(), "없음").clicked() { *g = None; }
                        if ui.selectable_label(*g == Some(true), "열기").clicked() { *g = Some(true); }
                        if ui.selectable_label(*g == Some(false), "닫기").clicked() { *g = Some(false); }
                    });
                    ui.end_row();
                });

                if ui.button("현재 각도 가져오기").clicked() { fill_current = true; }

                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button("저장").clicked() { confirmed = true; }
                    if ui.button("취소").clicked() { cancelled = true; }
                });
            });

        if fill_current {
            self.edit_buf.angles = self.current_angles;
        }
        if confirmed {
            match self.edit_mode {
                EditMode::Add => {
                    let name = self.edit_buf.name.clone();
                    self.log(format!("프리셋 추가: {name}"));
                    self.presets.push(self.edit_buf.clone());
                }
                EditMode::Edit(i) => {
                    let name = self.edit_buf.name.clone();
                    self.log(format!("프리셋 수정: {name}"));
                    self.presets[i] = self.edit_buf.clone();
                }
                EditMode::None => {}
            }
            self.save_presets();
            self.edit_mode = EditMode::None;
        } else if cancelled {
            self.edit_mode = EditMode::None;
        }
    }
}
