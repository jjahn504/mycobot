use std::io::{Read, Write};
use std::time::{Duration, Instant};

use crate::error::{Error, Result};
use crate::protocol::{self, cmd, FOOTER, HEADER};

// ── data types ───────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Default)]
pub struct Angles {
    pub j1: f32,
    pub j2: f32,
    pub j3: f32,
    pub j4: f32,
    pub j5: f32,
    pub j6: f32,
}

impl Angles {
    pub fn new(j1: f32, j2: f32, j3: f32, j4: f32, j5: f32, j6: f32) -> Self {
        Self { j1, j2, j3, j4, j5, j6 }
    }

    pub fn as_array(&self) -> [f32; 6] {
        [self.j1, self.j2, self.j3, self.j4, self.j5, self.j6]
    }

    pub fn from_array(a: [f32; 6]) -> Self {
        Self { j1: a[0], j2: a[1], j3: a[2], j4: a[3], j5: a[4], j6: a[5] }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Coords {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub rx: f32,
    pub ry: f32,
    pub rz: f32,
}

impl Coords {
    pub fn new(x: f32, y: f32, z: f32, rx: f32, ry: f32, rz: f32) -> Self {
        Self { x, y, z, rx, ry, rz }
    }
}

// ── MyCobot ───────────────────────────────────────────────────────────────────

pub struct MyCobot {
    port: Box<dyn serialport::SerialPort>,
}

impl MyCobot {
    pub fn connect(port_name: &str, baud: u32) -> Result<Self> {
        let mut port = serialport::new(port_name, baud)
            .data_bits(serialport::DataBits::Eight)
            .parity(serialport::Parity::None)
            .stop_bits(serialport::StopBits::One)
            .flow_control(serialport::FlowControl::None)
            .timeout(Duration::from_millis(100))
            .open()?;
        port.write_data_terminal_ready(false).ok();
        port.write_request_to_send(false).ok();
        std::thread::sleep(Duration::from_millis(2_000));
        port.clear(serialport::ClearBuffer::Input).ok();
        Ok(Self { port })
    }

    fn write_frame(&mut self, command: u8, data: &[u8]) -> Result<()> {
        let frame = protocol::build_frame(command, data);
        self.port.write_all(&frame)?;
        self.port.flush()?;
        Ok(())
    }

    fn read_response(&mut self, expected_cmd: u8) -> Result<Vec<u8>> {
        let deadline = Instant::now() + Duration::from_millis(3_000);
        enum S { H1, H2, Len, Data, Footer }
        let mut s = S::H1;
        let mut frame: Vec<u8> = Vec::with_capacity(16);
        let mut frame_len = 0usize;

        loop {
            if Instant::now() > deadline {
                return Err(Error::Timeout);
            }
            let mut b = [0u8; 1];
            let n = match self.port.read(&mut b) {
                Ok(n) => n,
                Err(ref e)
                    if e.kind() == std::io::ErrorKind::TimedOut
                        || e.kind() == std::io::ErrorKind::WouldBlock =>
                { 0 }
                Err(e) => return Err(e.into()),
            };
            if n == 0 { continue; }

            s = match s {
                S::H1 => { if b[0] == HEADER { S::H2 } else { S::H1 } }
                S::H2 => { if b[0] == HEADER { S::Len } else { S::H1 } }
                S::Len => {
                    let l = b[0] as usize;
                    // LEN includes FOOTER byte; actual CMD+DATA count is LEN-1
                    if l < 2 { S::H1 } else { frame_len = l - 1; frame.clear(); S::Data }
                }
                S::Data => {
                    frame.push(b[0]);
                    if frame.len() >= frame_len { S::Footer } else { S::Data }
                }
                S::Footer => {
                    if b[0] == FOOTER && frame.first() == Some(&expected_cmd) {
                        return Ok(frame[1..].to_vec());
                    }
                    frame.clear();
                    S::H1
                }
            };
        }
    }

    fn query(&mut self, command: u8, data: &[u8]) -> Result<Vec<u8>> {
        self.port.clear(serialport::ClearBuffer::Input).ok();
        self.write_frame(command, data)?;
        self.read_response(command)
    }

    fn send(&mut self, command: u8, data: &[u8]) -> Result<()> {
        self.write_frame(command, data)
    }

    /// GET_ANGLES 프레임을 전송하고 2초간 수신된 모든 raw 바이트를 hex 문자열로 반환.
    /// 통신 진단용.
    pub fn raw_dump(&mut self) -> String {
        let frame = protocol::build_frame(cmd::GET_ANGLES, &[]);
        let sent_hex: String = frame.iter().map(|b| format!("{b:02X} ")).collect();

        self.port.clear(serialport::ClearBuffer::Input).ok();
        if self.port.write_all(&frame).is_err() || self.port.flush().is_err() {
            return format!("send failed | sent: {sent_hex}");
        }

        let deadline = Instant::now() + Duration::from_millis(2_000);
        let mut received: Vec<u8> = Vec::new();

        loop {
            if Instant::now() > deadline { break; }
            let mut b = [0u8; 1];
            match self.port.read(&mut b) {
                Ok(1) => received.push(b[0]),
                _ => {}
            }
        }

        let recv_hex: String = if received.is_empty() {
            "(no bytes received)".to_owned()
        } else {
            received.iter().map(|b| format!("{b:02X} ")).collect()
        };

        format!("sent: {sent_hex}| recv: {recv_hex}")
    }

    // ── power ─────────────────────────────────────────────────────────────────

    pub fn power_on(&mut self) -> Result<()> { self.send(cmd::POWER_ON, &[]) }
    pub fn power_off(&mut self) -> Result<()> { self.send(cmd::POWER_OFF, &[]) }
    pub fn release_all_servos(&mut self) -> Result<()> { self.send(cmd::RELEASE_ALL_SERVOS, &[]) }

    // ── motion ────────────────────────────────────────────────────────────────

    pub fn get_angles(&mut self) -> Result<Angles> {
        let r = self.query(cmd::GET_ANGLES, &[])?;
        if r.len() < 12 { return Err(Error::InvalidResponse); }
        Ok(Angles {
            j1: protocol::decode_angle([r[0], r[1]]),
            j2: protocol::decode_angle([r[2], r[3]]),
            j3: protocol::decode_angle([r[4], r[5]]),
            j4: protocol::decode_angle([r[6], r[7]]),
            j5: protocol::decode_angle([r[8], r[9]]),
            j6: protocol::decode_angle([r[10], r[11]]),
        })
    }

    fn wait_until_stopped(&mut self) {
        // M5Stack이 Atom에 명령을 릴레이할 시간을 줌
        std::thread::sleep(Duration::from_millis(200));
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            if Instant::now() > deadline { break; }
            match self.is_moving() {
                Ok(false) => break,
                Ok(true) => std::thread::sleep(Duration::from_millis(100)),
                Err(_) => break,
            }
        }
    }

    pub fn send_angles(&mut self, angles: &Angles, speed: u8) -> Result<()> {
        let speed = speed.clamp(1, 100);
        let mut data = Vec::with_capacity(13);
        for a in angles.as_array() {
            data.extend_from_slice(&protocol::encode_angle(a));
        }
        data.push(speed);
        self.send(cmd::SEND_ANGLES, &data)?;
        self.wait_until_stopped();
        Ok(())
    }

    pub fn send_angle(&mut self, joint: u8, angle: f32, speed: u8) -> Result<()> {
        if !(1..=6).contains(&joint) { return Err(Error::InvalidJoint(joint)); }
        let mut data = Vec::with_capacity(4);
        data.push(joint);
        data.extend_from_slice(&protocol::encode_angle(angle));
        data.push(speed.clamp(1, 100));
        self.send(cmd::SEND_ANGLE, &data)?;
        self.wait_until_stopped();
        Ok(())
    }

    pub fn get_coords(&mut self) -> Result<Coords> {
        let r = self.query(cmd::GET_COORDS, &[])?;
        if r.len() < 12 { return Err(Error::InvalidResponse); }
        Ok(Coords {
            x: protocol::decode_pos([r[0], r[1]]),
            y: protocol::decode_pos([r[2], r[3]]),
            z: protocol::decode_pos([r[4], r[5]]),
            rx: protocol::decode_rot([r[6], r[7]]),
            ry: protocol::decode_rot([r[8], r[9]]),
            rz: protocol::decode_rot([r[10], r[11]]),
        })
    }

    pub fn send_coords(&mut self, coords: &Coords, speed: u8, mode: u8) -> Result<()> {
        let mut data = Vec::with_capacity(14);
        data.extend_from_slice(&protocol::encode_pos(coords.x));
        data.extend_from_slice(&protocol::encode_pos(coords.y));
        data.extend_from_slice(&protocol::encode_pos(coords.z));
        data.extend_from_slice(&protocol::encode_rot(coords.rx));
        data.extend_from_slice(&protocol::encode_rot(coords.ry));
        data.extend_from_slice(&protocol::encode_rot(coords.rz));
        data.push(speed.clamp(1, 100));
        data.push(mode);
        self.send(cmd::SEND_COORDS, &data)?;
        self.wait_until_stopped();
        Ok(())
    }

    pub fn stop(&mut self) -> Result<()> { self.send(cmd::STOP, &[]) }
    pub fn pause(&mut self) -> Result<()> { self.send(cmd::PAUSE, &[]) }
    pub fn resume(&mut self) -> Result<()> { self.send(cmd::RESUME, &[]) }

    pub fn is_moving(&mut self) -> Result<bool> {
        let r = self.query(cmd::IS_MOVING, &[])?;
        Ok(r.first().copied().unwrap_or(0) != 0)
    }

    // ── speed ─────────────────────────────────────────────────────────────────

    pub fn get_speed(&mut self) -> Result<u8> {
        let r = self.query(cmd::GET_SPEED, &[])?;
        Ok(r.first().copied().unwrap_or(0))
    }

    pub fn set_speed(&mut self, speed: u8) -> Result<()> {
        self.send(cmd::SET_SPEED, &[speed.clamp(1, 100)])
    }

    // ── servos ────────────────────────────────────────────────────────────────

    pub fn release_servo(&mut self, joint: u8) -> Result<()> {
        if !(1..=6).contains(&joint) { return Err(Error::InvalidJoint(joint)); }
        self.send(cmd::RELEASE_SERVO, &[joint])
    }

    pub fn focus_servo(&mut self, joint: u8) -> Result<()> {
        if !(1..=6).contains(&joint) { return Err(Error::InvalidJoint(joint)); }
        self.send(cmd::FOCUS_SERVO, &[joint])
    }

    // ── gripper ───────────────────────────────────────────────────────────────

    pub fn set_gripper_state(&mut self, open: bool, speed: u8) -> Result<()> {
        let state = if open { 0u8 } else { 1u8 };
        self.send(cmd::SET_GRIPPER_STATE, &[state, speed.clamp(1, 100)])
    }

    pub fn set_gripper_value(&mut self, value: u8, speed: u8) -> Result<()> {
        self.send(cmd::SET_GRIPPER_VALUE, &[value.min(100), speed.clamp(1, 100)])
    }

    pub fn get_gripper_value(&mut self) -> Result<u8> {
        let r = self.query(cmd::GET_GRIPPER_VALUE, &[])?;
        Ok(r.first().copied().unwrap_or(0))
    }

    // ── LED ───────────────────────────────────────────────────────────────────

    pub fn set_color(&mut self, r: u8, g: u8, b: u8) -> Result<()> {
        self.send(cmd::SET_COLOR, &[r, g, b])
    }
}
