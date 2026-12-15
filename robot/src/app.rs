use std::sync::{Arc, Mutex};
use std::thread;

use egui::{Color32, RichText, Ui};

use crate::robot::{Angles, Coords, MyCobot};

// ── background worker ─────────────────────────────────────────────────────────

#[derive(Debug, Clone)]
pub enum RobotCmd {
    Connect { port: String, baud: u32 },
    Disconnect,
    RawDump,
    GetAngles,
    SendAngles { angles: [f32; 6], speed: u8 },
    SendAngle { joint: u8, angle: f32, speed: u8 },
    GetCoords,
    SendCoords { coords: [f32; 6], speed: u8, mode: u8 },
    Stop,
    Pause,
    Resume,
    PowerOn,
    PowerOff,
    ReleaseAll,
    SetSpeed(u8),
    GetSpeed,
    SetGripperState { open: bool, speed: u8 },
    SetGripperValue { value: u8, speed: u8 },
    GetGripperValue,
    SetColor { r: u8, g: u8, b: u8 },
}

#[derive(Debug, Clone)]
pub enum RobotResult {
    Connected,
    Disconnected,
    RawDump(String),
    Angles(Angles),
    Coords(Coords),
    Speed(u8),
    GripperValue(u8),
    Ok,
    Err(String),
}

// ── shared state between UI thread and worker thread ─────────────────────────

#[derive(Default)]
struct Shared {
    result: Option<RobotResult>,
    busy: bool,
}

// ── App ───────────────────────────────────────────────────────────────────────

pub struct RobotApp {
    // connection
    port_input: String,
    baud_input: String,
    connected: bool,

    // channel to worker
    cmd_tx: std::sync::mpsc::Sender<RobotCmd>,
    shared: Arc<Mutex<Shared>>,

    // displayed state
    angles: [f32; 6],
    target_angles: [f32; 6],
    coords: [f32; 6],
    target_coords: [f32; 6],
    speed: u8,
    gripper_value: u8,
    led: [u8; 3],
    coord_mode: u8,

    // log
    log: Vec<String>,

    // available ports
    ports: Vec<String>,
}

impl RobotApp {
    pub fn new(_cc: &eframe::CreationContext<'_>) -> Self {
        let (cmd_tx, cmd_rx) = std::sync::mpsc::channel::<RobotCmd>();
        let shared = Arc::new(Mutex::new(Shared::default()));
        let shared_worker = shared.clone();

        thread::spawn(move || {
            let mut robot: Option<MyCobot> = None;

            for cmd in cmd_rx {
                let result = match &cmd {
                    RobotCmd::Connect { port, baud } => {
                        match MyCobot::connect(port, *baud) {
                            Ok(r) => { robot = Some(r); RobotResult::Connected }
                            Err(e) => RobotResult::Err(e.to_string()),
                        }
                    }
                    RobotCmd::Disconnect => {
                        robot = None;
                        RobotResult::Disconnected
                    }
                    _ => {
                        if let Some(ref mut r) = robot {
                            dispatch(r, &cmd)
                        } else {
                            RobotResult::Err("Not connected".into())
                        }
                    }
                };

                if let Ok(mut s) = shared_worker.lock() {
                    s.result = Some(result);
                    s.busy = false;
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
            angles: [0.0; 6],
            target_angles: [0.0; 6],
            coords: [0.0; 6],
            target_coords: [0.0; 6],
            speed: 50,
            gripper_value: 0,
            led: [0, 255, 0],
            coord_mode: 0,
            log: Vec::new(),
            ports,
        }
    }

    fn send(&mut self, cmd: RobotCmd) {
        if let Ok(mut s) = self.shared.lock() {
            s.busy = true;
        }
        let _ = self.cmd_tx.send(cmd);
    }

    fn poll_result(&mut self) {
        let result = {
            if let Ok(mut s) = self.shared.lock() {
                s.result.take()
            } else {
                None
            }
        };

        if let Some(r) = result {
            match r {
                RobotResult::Connected => {
                    self.connected = true;
                    self.log("Connected. (M5Stack 부팅 대기 완료)");
                }
                RobotResult::Disconnected => {
                    self.connected = false;
                    self.log("Disconnected.");
                }
                RobotResult::RawDump(s) => {
                    self.log(format!("[RAW] {s}"));
                }
                RobotResult::Angles(a) => {
                    self.angles = a.as_array();
                    self.log(format!(
                        "Angles: {:.1} {:.1} {:.1} {:.1} {:.1} {:.1}",
                        self.angles[0], self.angles[1], self.angles[2],
                        self.angles[3], self.angles[4], self.angles[5]
                    ));
                }
                RobotResult::Coords(c) => {
                    self.coords = [c.x, c.y, c.z, c.rx, c.ry, c.rz];
                    self.log(format!(
                        "Coords: X={:.1} Y={:.1} Z={:.1} RX={:.1} RY={:.1} RZ={:.1}",
                        c.x, c.y, c.z, c.rx, c.ry, c.rz
                    ));
                }
                RobotResult::Speed(s) => {
                    self.speed = s;
                    self.log(format!("Speed: {s}"));
                }
                RobotResult::GripperValue(v) => {
                    self.gripper_value = v;
                    self.log(format!("Gripper: {v}"));
                }
                RobotResult::Ok => {
                    self.log("OK");
                }
                RobotResult::Err(e) => {
                    self.log(format!("Error: {e}"));
                }
            }
        }
    }

    fn log(&mut self, msg: impl Into<String>) {
        let msg = msg.into();
        if self.log.len() > 200 {
            self.log.remove(0);
        }
        self.log.push(msg);
    }

    fn is_busy(&self) -> bool {
        self.shared.lock().map(|s| s.busy).unwrap_or(false)
    }
}

fn dispatch(robot: &mut MyCobot, cmd: &RobotCmd) -> RobotResult {
    match cmd {
        RobotCmd::RawDump => RobotResult::RawDump(robot.raw_dump()),
        RobotCmd::GetAngles => match robot.get_angles() {
            Ok(a) => RobotResult::Angles(a),
            Err(e) => RobotResult::Err(e.to_string()),
        },
        RobotCmd::SendAngles { angles, speed } => {
            let a = Angles::from_array(*angles);
            robot.send_angles(&a, *speed).map(|_| RobotResult::Ok).unwrap_or_else(|e| RobotResult::Err(e.to_string()))
        }
        RobotCmd::SendAngle { joint, angle, speed } => {
            robot.send_angle(*joint, *angle, *speed).map(|_| RobotResult::Ok).unwrap_or_else(|e| RobotResult::Err(e.to_string()))
        }
        RobotCmd::GetCoords => match robot.get_coords() {
            Ok(c) => RobotResult::Coords(c),
            Err(e) => RobotResult::Err(e.to_string()),
        },
        RobotCmd::SendCoords { coords, speed, mode } => {
            let c = Coords::new(coords[0], coords[1], coords[2], coords[3], coords[4], coords[5]);
            robot.send_coords(&c, *speed, *mode).map(|_| RobotResult::Ok).unwrap_or_else(|e| RobotResult::Err(e.to_string()))
        }
        RobotCmd::Stop => robot.stop().map(|_| RobotResult::Ok).unwrap_or_else(|e| RobotResult::Err(e.to_string())),
        RobotCmd::Pause => robot.pause().map(|_| RobotResult::Ok).unwrap_or_else(|e| RobotResult::Err(e.to_string())),
        RobotCmd::Resume => robot.resume().map(|_| RobotResult::Ok).unwrap_or_else(|e| RobotResult::Err(e.to_string())),
        RobotCmd::PowerOn => robot.power_on().map(|_| RobotResult::Ok).unwrap_or_else(|e| RobotResult::Err(e.to_string())),
        RobotCmd::PowerOff => robot.power_off().map(|_| RobotResult::Ok).unwrap_or_else(|e| RobotResult::Err(e.to_string())),
        RobotCmd::ReleaseAll => robot.release_all_servos().map(|_| RobotResult::Ok).unwrap_or_else(|e| RobotResult::Err(e.to_string())),
        RobotCmd::SetSpeed(s) => robot.set_speed(*s).map(|_| RobotResult::Ok).unwrap_or_else(|e| RobotResult::Err(e.to_string())),
        RobotCmd::GetSpeed => match robot.get_speed() {
            Ok(s) => RobotResult::Speed(s),
            Err(e) => RobotResult::Err(e.to_string()),
        },
        RobotCmd::SetGripperState { open, speed } => {
            robot.set_gripper_state(*open, *speed).map(|_| RobotResult::Ok).unwrap_or_else(|e| RobotResult::Err(e.to_string()))
        }
        RobotCmd::SetGripperValue { value, speed } => {
            robot.set_gripper_value(*value, *speed).map(|_| RobotResult::Ok).unwrap_or_else(|e| RobotResult::Err(e.to_string()))
        }
        RobotCmd::GetGripperValue => match robot.get_gripper_value() {
            Ok(v) => RobotResult::GripperValue(v),
            Err(e) => RobotResult::Err(e.to_string()),
        },
        RobotCmd::SetColor { r, g, b } => {
            robot.set_color(*r, *g, *b).map(|_| RobotResult::Ok).unwrap_or_else(|e| RobotResult::Err(e.to_string()))
        }
        RobotCmd::Connect { .. } | RobotCmd::Disconnect => unreachable!(),
    }
}

fn list_ports() -> Vec<String> {
    serialport::available_ports()
        .unwrap_or_default()
        .into_iter()
        .map(|p| p.port_name)
        .collect()
}

// ── eframe::App impl ─────────────────────────────────────────────────────────

impl eframe::App for RobotApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_result();
        ctx.request_repaint_after(std::time::Duration::from_millis(100));

        let busy = self.is_busy();

        // ── top panel: connection ─────────────────────────────────────────
        egui::TopBottomPanel::top("connection").show(ctx, |ui| {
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
                // 숫자 한 글자 너비 × 8 + 여백으로 입력창 크기 결정
                let digit_w = ui.fonts(|f| {
                    f.glyph_width(&egui::FontId::proportional(14.0), '0')
                });
                let baud_w = digit_w * 8.0 + ui.spacing().button_padding.x * 2.0;
                ui.add(egui::TextEdit::singleline(&mut self.baud_input).desired_width(baud_w));

                ui.add_space(-30.0);

                let connect_label = if self.connected { "Disconnect" } else { "Connect" };
                if ui.button(connect_label).clicked() && !busy {
                    if self.connected {
                        self.send(RobotCmd::Disconnect);
                    } else {
                        let baud = self.baud_input.parse::<u32>().unwrap_or(115_200);
                        self.send(RobotCmd::Connect {
                            port: self.port_input.clone(),
                            baud,
                        });
                    }
                }

                if ui.button("Refresh ports").clicked() {
                    self.ports = list_ports();
                }

                let status_color = if self.connected { Color32::GREEN } else { Color32::RED };
                let status_text = if self.connected { "● Connected" } else { "● Disconnected" };
                ui.label(RichText::new(status_text).color(status_color));

                if ui.add_enabled(self.connected && !busy, egui::Button::new("🔍 Raw Debug")).clicked() {
                    self.send(RobotCmd::RawDump);
                }

                if busy {
                    ui.spinner();
                }
            });
        });

        // ── bottom panel: log ─────────────────────────────────────────────
        egui::TopBottomPanel::bottom("log_panel")
            .min_height(120.0)
            .show(ctx, |ui| {
                ui.label(RichText::new("Log").strong());
                egui::ScrollArea::vertical()
                    .auto_shrink(false)
                    .stick_to_bottom(true)
                    .show(ui, |ui| {
                        for line in &self.log {
                            let color = if line.starts_with("Error") {
                                Color32::LIGHT_RED
                            } else if line.starts_with("[RAW]") {
                                Color32::YELLOW
                            } else {
                                Color32::GRAY
                            };
                            ui.label(RichText::new(line).monospace().color(color));
                        }
                    });
            });

        // ── central: tabs ─────────────────────────────────────────────────
        egui::CentralPanel::default().show(ctx, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                egui::CollapsingHeader::new("⚙  Power & Motion").default_open(true).show(ui, |ui| {
                    self.power_panel(ui, busy);
                });
                ui.separator();
                egui::CollapsingHeader::new("🦾  Joint Angles").default_open(true).show(ui, |ui| {
                    self.angles_panel(ui, busy);
                });
                ui.separator();
                egui::CollapsingHeader::new("📍  Coordinates").default_open(false).show(ui, |ui| {
                    self.coords_panel(ui, busy);
                });
                ui.separator();
                egui::CollapsingHeader::new("✊  Gripper").default_open(false).show(ui, |ui| {
                    self.gripper_panel(ui, busy);
                });
                ui.separator();
                egui::CollapsingHeader::new("💡  LED Color").default_open(false).show(ui, |ui| {
                    self.led_panel(ui, busy);
                });
            });
        });
    }
}

// ── panels ───────────────────────────────────────────────────────────────────

impl RobotApp {
    fn power_panel(&mut self, ui: &mut Ui, busy: bool) {
        let en = self.connected && !busy;
        ui.horizontal_wrapped(|ui| {
            if ui.add_enabled(en, egui::Button::new("Power ON")).clicked() {
                self.send(RobotCmd::PowerOn);
            }
            if ui.add_enabled(en, egui::Button::new("Power OFF")).clicked() {
                self.send(RobotCmd::PowerOff);
            }
            if ui.add_enabled(en, egui::Button::new("Release All")).clicked() {
                self.send(RobotCmd::ReleaseAll);
            }
            ui.separator();
            if ui.add_enabled(en, egui::Button::new("⏸ Pause")).clicked() {
                self.send(RobotCmd::Pause);
            }
            if ui.add_enabled(en, egui::Button::new("▶ Resume")).clicked() {
                self.send(RobotCmd::Resume);
            }
            if ui.add_enabled(en, egui::Button::new(RichText::new("⏹ STOP").color(Color32::RED).strong())).clicked() {
                self.send(RobotCmd::Stop);
            }
        });

        ui.horizontal(|ui| {
            ui.label("Speed:");
            let mut s = self.speed as i32;
            if ui.add(egui::Slider::new(&mut s, 1..=100)).changed() {
                self.speed = s as u8;
            }
            if ui.add_enabled(en, egui::Button::new("Set Speed")).clicked() {
                self.send(RobotCmd::SetSpeed(self.speed));
            }
            if ui.add_enabled(en, egui::Button::new("Get Speed")).clicked() {
                self.send(RobotCmd::GetSpeed);
            }
        });
    }

    fn angles_panel(&mut self, ui: &mut Ui, busy: bool) {
        let en = self.connected && !busy;

        ui.horizontal(|ui| {
            if ui.add_enabled(en, egui::Button::new("Read Angles")).clicked() {
                self.send(RobotCmd::GetAngles);
            }
        });

        egui::Grid::new("angles_grid").num_columns(3).spacing([8.0, 4.0]).show(ui, |ui| {
            let labels = ["J1", "J2", "J3", "J4", "J5", "J6"];
            for i in 0..6 {
                ui.label(labels[i]);
                ui.label(RichText::new(format!("{:.2}°", self.angles[i])).monospace());
                ui.add(egui::Slider::new(&mut self.target_angles[i], -170.0_f32..=170.0).suffix("°"));
                ui.end_row();
            }
        });

        ui.horizontal(|ui| {
            if ui.add_enabled(en, egui::Button::new("Send All Angles")).clicked() {
                self.send(RobotCmd::SendAngles {
                    angles: self.target_angles,
                    speed: self.speed,
                });
            }
            if ui.add_enabled(en, egui::Button::new("Copy Current → Target")).clicked() {
                self.target_angles = self.angles;
            }
        });
    }

    fn coords_panel(&mut self, ui: &mut Ui, busy: bool) {
        let en = self.connected && !busy;

        ui.horizontal(|ui| {
            if ui.add_enabled(en, egui::Button::new("Read Coords")).clicked() {
                self.send(RobotCmd::GetCoords);
            }
        });

        let labels = ["X (mm)", "Y (mm)", "Z (mm)", "RX (°)", "RY (°)", "RZ (°)"];
        let ranges: [(f32, f32); 6] = [
            (-350.0, 350.0), (-350.0, 350.0), (-100.0, 500.0),
            (-180.0, 180.0), (-180.0, 180.0), (-180.0, 180.0),
        ];

        egui::Grid::new("coords_grid").num_columns(3).spacing([8.0, 4.0]).show(ui, |ui| {
            for i in 0..6 {
                ui.label(labels[i]);
                ui.label(RichText::new(format!("{:.1}", self.coords[i])).monospace());
                ui.add(egui::Slider::new(&mut self.target_coords[i], ranges[i].0..=ranges[i].1));
                ui.end_row();
            }
        });

        ui.horizontal(|ui| {
            ui.label("Mode:");
            ui.radio_value(&mut self.coord_mode, 0, "Angular");
            ui.radio_value(&mut self.coord_mode, 1, "Linear");
        });

        ui.horizontal(|ui| {
            if ui.add_enabled(en, egui::Button::new("Send Coords")).clicked() {
                self.send(RobotCmd::SendCoords {
                    coords: self.target_coords,
                    speed: self.speed,
                    mode: self.coord_mode,
                });
            }
            if ui.add_enabled(en, egui::Button::new("Copy Current → Target")).clicked() {
                self.target_coords = self.coords;
            }
        });
    }

    fn gripper_panel(&mut self, ui: &mut Ui, busy: bool) {
        let en = self.connected && !busy;

        ui.horizontal(|ui| {
            if ui.add_enabled(en, egui::Button::new("Open")).clicked() {
                self.send(RobotCmd::SetGripperState { open: true, speed: self.speed });
            }
            if ui.add_enabled(en, egui::Button::new("Close")).clicked() {
                self.send(RobotCmd::SetGripperState { open: false, speed: self.speed });
            }
            if ui.add_enabled(en, egui::Button::new("Read")).clicked() {
                self.send(RobotCmd::GetGripperValue);
            }
        });

        ui.horizontal(|ui| {
            ui.label("Value:");
            let mut v = self.gripper_value as i32;
            if ui.add(egui::Slider::new(&mut v, 0..=100).text("0=close / 100=open")).changed() {
                self.gripper_value = v as u8;
            }
            if ui.add_enabled(en, egui::Button::new("Set")).clicked() {
                self.send(RobotCmd::SetGripperValue { value: self.gripper_value, speed: self.speed });
            }
        });
    }

    fn led_panel(&mut self, ui: &mut Ui, busy: bool) {
        let en = self.connected && !busy;
        ui.horizontal(|ui| {
            ui.label("R:");
            let mut r = self.led[0] as i32;
            ui.add(egui::Slider::new(&mut r, 0..=255));
            self.led[0] = r as u8;

            ui.label("G:");
            let mut g = self.led[1] as i32;
            ui.add(egui::Slider::new(&mut g, 0..=255));
            self.led[1] = g as u8;

            ui.label("B:");
            let mut b = self.led[2] as i32;
            ui.add(egui::Slider::new(&mut b, 0..=255));
            self.led[2] = b as u8;

            let preview = Color32::from_rgb(self.led[0], self.led[1], self.led[2]);
            egui::color_picker::show_color(ui, preview, egui::Vec2::new(32.0, 24.0));

            if ui.add_enabled(en, egui::Button::new("Set LED")).clicked() {
                self.send(RobotCmd::SetColor { r: self.led[0], g: self.led[1], b: self.led[2] });
            }
        });
    }
}
