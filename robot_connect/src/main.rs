#![windows_subsystem = "windows"]

use std::collections::VecDeque;
use std::io::{Read, Write as _};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use eframe::egui::{self, Color32, RichText};

// ── protocol ─────────────────────────────────────────────────────────────────

const HEADER: u8 = 0xFE;
const FOOTER: u8 = 0xFA;
const CMD_ATOM_STATUS: u8 = 0x12; // "Atom status query" – returns 01 if powered
const CMD_SET_COLOR: u8 = 0x6A;

fn build_frame(cmd: u8, data: &[u8]) -> Vec<u8> {
    // LEN = CMD(1) + DATA(n) + FOOTER(1)
    let len = (2 + data.len()) as u8;
    let mut frame = vec![HEADER, HEADER, len, cmd];
    frame.extend_from_slice(data);
    frame.push(FOOTER);
    frame
}

/// Read the first valid response frame for `expected_cmd` within `timeout`.
/// Returns `Some(data_bytes)` or `None` on timeout / parse error.
fn read_response(
    port: &mut Box<dyn serialport::SerialPort>,
    expected_cmd: u8,
    timeout: Duration,
) -> Option<Vec<u8>> {
    let deadline = Instant::now() + timeout;
    enum S { H1, H2, Len, Data, Footer }
    let mut s = S::H1;
    let mut frame: Vec<u8> = Vec::with_capacity(16);
    let mut frame_len = 0usize;

    loop {
        if Instant::now() > deadline { return None; }
        let mut b = [0u8; 1];
        let n = match port.read(&mut b) {
            Ok(n) => n,
            Err(ref e)
                if e.kind() == std::io::ErrorKind::TimedOut
                    || e.kind() == std::io::ErrorKind::WouldBlock => { 0 }
            Err(_) => return None,
        };
        if n == 0 { continue; }

        s = match s {
            S::H1 => { if b[0] == HEADER { S::H2 } else { S::H1 } }
            S::H2 => { if b[0] == HEADER { S::Len } else { S::H1 } }
            S::Len => {
                let l = b[0] as usize;
                // LEN includes FOOTER; actual CMD+DATA count is LEN-1
                if l < 2 { S::H1 } else { frame_len = l - 1; frame.clear(); S::Data }
            }
            S::Data => {
                frame.push(b[0]);
                if frame.len() >= frame_len { S::Footer } else { S::Data }
            }
            S::Footer => {
                if b[0] == FOOTER && frame.first() == Some(&expected_cmd) {
                    return Some(frame[1..].to_vec());
                }
                frame.clear();
                S::H1
            }
        };
    }
}

// ── worker thread messaging ───────────────────────────────────────────────────

enum Cmd {
    Connect { port: String },
    Disconnect,
    SetColor { r: u8, g: u8, b: u8 },
}

#[derive(Debug)]
enum Resp {
    Log(String),   // progress during multi-step connect
    Connected,
    Disconnected,
    Ok,
    Err(String),
}

// ── app ───────────────────────────────────────────────────────────────────────

struct App {
    ports: Vec<String>,
    port_sel: String,
    connected: bool,
    connecting: bool,
    rgb: [f32; 3],
    log: Vec<(String, bool)>, // (msg, is_err)

    cmd_tx: std::sync::mpsc::SyncSender<Cmd>,
    resp_queue: Arc<Mutex<VecDeque<Resp>>>,
}

impl App {
    fn new(_cc: &eframe::CreationContext<'_>) -> Self {
        let (cmd_tx, cmd_rx) = std::sync::mpsc::sync_channel::<Cmd>(4);
        let queue: Arc<Mutex<VecDeque<Resp>>> = Arc::new(Mutex::new(VecDeque::new()));
        let queue_w = queue.clone();

        thread::spawn(move || {
            let push = |q: &Arc<Mutex<VecDeque<Resp>>>, r: Resp| {
                q.lock().map(|mut g| g.push_back(r)).ok();
            };

            let mut port: Option<Box<dyn serialport::SerialPort>> = None;

            for cmd in cmd_rx {
                match cmd {
                    // ── connect ──────────────────────────────────────────────
                    Cmd::Connect { port: name } => {
                        // 1. Open port with explicit 8N1, no flow control
                        push(&queue_w, Resp::Log(format!("Opening {name} @ 115200 baud...")));
                        let p = serialport::new(&name, 115_200)
                            .data_bits(serialport::DataBits::Eight)
                            .parity(serialport::Parity::None)
                            .stop_bits(serialport::StopBits::One)
                            .flow_control(serialport::FlowControl::None)
                            .timeout(Duration::from_millis(100))
                            .open();

                        match p {
                            Err(e) => {
                                push(&queue_w, Resp::Err(format!("Port open failed: {e}")));
                            }
                            Ok(mut p) => {
                                // 2. DTR=false, RTS=false → prevent M5Stack reset
                                p.write_data_terminal_ready(false).ok();
                                p.write_request_to_send(false).ok();

                                // 3. Wait for M5Stack to boot (DTR may have already pulsed)
                                push(&queue_w, Resp::Log("Waiting for M5Stack boot (2 s)...".into()));
                                thread::sleep(Duration::from_millis(2_000));

                                // 4. Clear any boot garbage
                                p.clear(serialport::ClearBuffer::Input).ok();

                                // 5. Ping: Atom status query (CMD 0x12)
                                //    Response: FE FE 03 12 <01=on|00=off> FA
                                push(&queue_w, Resp::Log("Pinging Atom (0x12)...".into()));
                                let ping = build_frame(CMD_ATOM_STATUS, &[]);
                                let ping_ok = p.write_all(&ping).is_ok() && p.flush().is_ok();

                                if ping_ok {
                                    match read_response(&mut p, CMD_ATOM_STATUS, Duration::from_millis(3_000)) {
                                        Some(data) => {
                                            let powered = data.first().copied().unwrap_or(0);
                                            push(&queue_w, Resp::Log(format!(
                                                "Atom status: {}",
                                                if powered != 0 { "powered ON ✓" } else { "powered OFF" }
                                            )));
                                        }
                                        None => {
                                            // No response — firmware may not be "transponder".
                                            // Still keep the connection; user can try commands.
                                            push(&queue_w, Resp::Log(
                                                "Warning: no ping response. Check that Basic has \
                                                 \"transponder\" firmware and Atom has \"atomMain\"."
                                                    .into(),
                                            ));
                                        }
                                    }
                                }

                                port = Some(p);
                                push(&queue_w, Resp::Connected);
                            }
                        }
                    }

                    // ── disconnect ───────────────────────────────────────────
                    Cmd::Disconnect => {
                        port = None;
                        push(&queue_w, Resp::Disconnected);
                    }

                    // ── set LED ──────────────────────────────────────────────
                    Cmd::SetColor { r, g, b } => {
                        if let Some(ref mut p) = port {
                            let frame = build_frame(CMD_SET_COLOR, &[r, g, b]);
                            match p.write_all(&frame).and_then(|_| p.flush()) {
                                Ok(_)  => push(&queue_w, Resp::Ok),
                                Err(e) => push(&queue_w, Resp::Err(e.to_string())),
                            }
                        } else {
                            push(&queue_w, Resp::Err("Not connected".into()));
                        }
                    }
                }
            }
        });

        let ports = list_ports();
        let port_sel = ports.first().cloned().unwrap_or_else(|| "COM3".into());
        Self {
            ports,
            port_sel,
            connected: false,
            connecting: false,
            rgb: [0.0, 1.0, 0.0],
            log: Vec::new(),
            cmd_tx,
            resp_queue: queue,
        }
    }

    fn send(&self, cmd: Cmd) { let _ = self.cmd_tx.try_send(cmd); }

    fn poll(&mut self) {
        let items: Vec<Resp> = self.resp_queue
            .lock()
            .map(|mut g| g.drain(..).collect())
            .unwrap_or_default();

        for resp in items {
            match resp {
                Resp::Log(s) => { self.push_log(s, false); }
                Resp::Connected => {
                    self.connected = true;
                    self.connecting = false;
                    self.push_log("Connected.".into(), false);
                }
                Resp::Disconnected => {
                    self.connected = false;
                    self.connecting = false;
                    self.push_log("Disconnected.".into(), false);
                }
                Resp::Ok => {
                    let [r, g, b] = self.rgb.map(|v| (v * 255.0) as u8);
                    self.push_log(format!("LED → R:{r} G:{g} B:{b}"), false);
                }
                Resp::Err(e) => {
                    self.connecting = false;
                    self.push_log(format!("Error: {e}"), true);
                }
            }
        }
    }

    fn push_log(&mut self, msg: String, is_err: bool) {
        if self.log.len() >= 200 { self.log.remove(0); }
        self.log.push((msg, is_err));
    }
}

fn list_ports() -> Vec<String> {
    serialport::available_ports()
        .unwrap_or_default()
        .into_iter()
        .map(|p| p.port_name)
        .collect()
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll();
        ctx.request_repaint_after(Duration::from_millis(100));

        // ── connection bar ────────────────────────────────────────────────────
        egui::TopBottomPanel::top("conn").show(ctx, |ui| {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label("Port:");
                egui::ComboBox::from_id_salt("port_combo")
                    .selected_text(&self.port_sel)
                    .width(100.0)
                    .show_ui(ui, |ui| {
                        for p in self.ports.clone() {
                            ui.selectable_value(&mut self.port_sel, p.clone(), &p);
                        }
                    });

                if ui.small_button("⟳").clicked() {
                    self.ports = list_ports();
                }

                let busy = self.connecting;
                let btn_label = if self.connected { "Disconnect" } else { "Connect" };
                if ui.add_enabled(!busy, egui::Button::new(btn_label)).clicked() {
                    if self.connected {
                        self.send(Cmd::Disconnect);
                    } else {
                        self.connecting = true;
                        self.send(Cmd::Connect { port: self.port_sel.clone() });
                    }
                }

                if self.connecting {
                    ui.spinner();
                }

                let (dot_color, dot_text) = if self.connected {
                    (Color32::GREEN, "● Connected")
                } else if self.connecting {
                    (Color32::YELLOW, "● Connecting...")
                } else {
                    (Color32::from_rgb(180, 60, 60), "● Disconnected")
                };
                ui.label(RichText::new(dot_text).color(dot_color));
            });
            ui.add_space(2.0);
        });

        // ── log ───────────────────────────────────────────────────────────────
        egui::TopBottomPanel::bottom("log_panel").min_height(90.0).show(ctx, |ui| {
            ui.label(RichText::new("Log").strong());
            egui::ScrollArea::vertical()
                .auto_shrink(false)
                .stick_to_bottom(true)
                .show(ui, |ui| {
                    for (line, is_err) in &self.log {
                        let color = if *is_err { Color32::LIGHT_RED } else { Color32::GRAY };
                        ui.label(RichText::new(line).monospace().color(color));
                    }
                });
        });

        // ── LED controls ─────────────────────────────────────────────────────
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.add_space(8.0);
            ui.heading("LED Color");
            ui.add_space(12.0);

            let labels = [("R", Color32::from_rgb(220, 80, 80)),
                          ("G", Color32::from_rgb(80, 200, 80)),
                          ("B", Color32::from_rgb(80, 130, 220))];

            for (i, (label, color)) in labels.iter().enumerate() {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(*label).color(*color).strong());
                    ui.add(egui::Slider::new(&mut self.rgb[i], 0.0..=1.0)
                        .show_value(true)
                        .custom_formatter(|v, _| format!("{}", (v * 255.0) as u8))
                        .custom_parser(|s| s.parse::<f64>().ok().map(|v| v / 255.0)));
                });
            }

            ui.add_space(16.0);

            ui.horizontal(|ui| {
                let preview = Color32::from_rgb(
                    (self.rgb[0] * 255.0) as u8,
                    (self.rgb[1] * 255.0) as u8,
                    (self.rgb[2] * 255.0) as u8,
                );
                let (rect, _) = ui.allocate_exact_size(egui::vec2(80.0, 40.0), egui::Sense::hover());
                ui.painter().rect_filled(rect, 6.0, preview);
                ui.add_space(12.0);
                if ui.add_enabled(
                    self.connected,
                    egui::Button::new("Set LED").min_size(egui::vec2(80.0, 40.0)),
                ).clicked() {
                    let [r, g, b] = self.rgb.map(|v| (v * 255.0) as u8);
                    self.send(Cmd::SetColor { r, g, b });
                }
            });
        });
    }
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("MyCobot LED")
            .with_inner_size([360.0, 320.0])
            .with_resizable(false),
        ..Default::default()
    };
    eframe::run_native(
        "MyCobot LED",
        options,
        Box::new(|cc| Ok(Box::new(App::new(cc)))),
    )
}
