//! MyCobot 280 M5Stack serial protocol.
//!
//! Frame format: [0xFE][0xFE][LEN][CMD][DATA...][0xFA]
//!   LEN = 1 (CMD byte) + len(DATA)
//!
//! Encoding:
//!   joint angles   → i16 = round(deg  × 100), big-endian
//!   xyz position   → i16 = round(mm   × 10),  big-endian
//!   rx/ry/rz angle → i16 = round(deg  × 100), big-endian
//!
//! Command IDs match the pymycobot reference implementation.

pub const HEADER: u8 = 0xFE;
pub const FOOTER: u8 = 0xFA;
pub const DEFAULT_BAUD: u32 = 115_200;

#[allow(dead_code)]
pub mod cmd {
    // Power
    pub const POWER_ON: u8 = 0x10;
    pub const POWER_OFF: u8 = 0x11;
    pub const IS_POWER_ON: u8 = 0x12;
    pub const RELEASE_ALL_SERVOS: u8 = 0x13;
    pub const IS_CONTROLLER_CONNECTED: u8 = 0x14;

    // Motion
    pub const GET_ANGLES: u8 = 0x20;
    pub const SEND_ANGLE: u8 = 0x21;
    pub const SEND_ANGLES: u8 = 0x22;
    pub const GET_COORDS: u8 = 0x23;
    pub const SEND_COORD: u8 = 0x24;
    pub const SEND_COORDS: u8 = 0x25;
    pub const PAUSE: u8 = 0x26;
    pub const IS_PAUSED: u8 = 0x27;
    pub const RESUME: u8 = 0x28;
    pub const STOP: u8 = 0x29;
    pub const IS_IN_POSITION: u8 = 0x2A;
    pub const IS_MOVING: u8 = 0x2B;

    // Speed
    pub const GET_SPEED: u8 = 0x40;
    pub const SET_SPEED: u8 = 0x41;

    // Servo
    pub const IS_SERVO_ENABLED: u8 = 0x50;
    pub const IS_ALL_SERVO_ENABLED: u8 = 0x51;
    pub const SET_SERVO_CALIBRATION: u8 = 0x52;
    pub const JOINT_BRAKE: u8 = 0x55;
    pub const RELEASE_SERVO: u8 = 0x56;
    pub const FOCUS_SERVO: u8 = 0x57;

    // Gripper (adaptive gripper / basic gripper)
    pub const IS_GRIPPER_MOVING: u8 = 0x69;
    pub const SET_GRIPPER_STATE: u8 = 0x66;
    pub const SET_GRIPPER_VALUE: u8 = 0x67;
    pub const SET_GRIPPER_CALIBRATION: u8 = 0x68;
    pub const IS_GRIPPER_ENABLED: u8 = 0x64;
    pub const GET_GRIPPER_VALUE: u8 = 0x65;

    // Atom LED
    pub const SET_COLOR: u8 = 0x6A;

    // Firmware info
    pub const GET_ATOM_VERSION: u8 = 0x70;
}

pub fn build_frame(command: u8, data: &[u8]) -> Vec<u8> {
    // LEN = CMD(1) + DATA(n) + FOOTER(1), per protocol spec
    let len = (2 + data.len()) as u8;
    let mut frame = vec![HEADER, HEADER, len, command];
    frame.extend_from_slice(data);
    frame.push(FOOTER);
    frame
}

/// Encode joint angle (degrees) → big-endian i16 × 100
pub fn encode_angle(deg: f32) -> [u8; 2] {
    ((deg * 100.0).round() as i16).to_be_bytes()
}

/// Decode big-endian i16 × 100 → joint angle (degrees)
pub fn decode_angle(b: [u8; 2]) -> f32 {
    i16::from_be_bytes(b) as f32 / 100.0
}

/// Encode Cartesian position (mm) → big-endian i16 × 10
pub fn encode_pos(mm: f32) -> [u8; 2] {
    ((mm * 10.0).round() as i16).to_be_bytes()
}

/// Decode big-endian i16 × 10 → Cartesian position (mm)
pub fn decode_pos(b: [u8; 2]) -> f32 {
    i16::from_be_bytes(b) as f32 / 10.0
}

/// Encode orientation angle (degrees) → big-endian i16 × 100
pub fn encode_rot(deg: f32) -> [u8; 2] {
    ((deg * 100.0).round() as i16).to_be_bytes()
}

/// Decode big-endian i16 × 100 → orientation angle (degrees)
pub fn decode_rot(b: [u8; 2]) -> f32 {
    i16::from_be_bytes(b) as f32 / 100.0
}
