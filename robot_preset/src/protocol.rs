pub const HEADER: u8 = 0xFE;
pub const FOOTER: u8 = 0xFA;

#[allow(dead_code)]
pub mod cmd {
    pub const POWER_ON: u8 = 0x10;
    pub const POWER_OFF: u8 = 0x11;
    pub const RELEASE_ALL_SERVOS: u8 = 0x13;
    pub const GET_ANGLES: u8 = 0x20;
    pub const SEND_ANGLE: u8 = 0x21;
    pub const SEND_ANGLES: u8 = 0x22;
    pub const GET_COORDS: u8 = 0x23;
    pub const SEND_COORDS: u8 = 0x25;
    pub const PAUSE: u8 = 0x26;
    pub const RESUME: u8 = 0x28;
    pub const STOP: u8 = 0x29;
    pub const IS_MOVING: u8 = 0x2B;
    pub const GET_SPEED: u8 = 0x40;
    pub const SET_SPEED: u8 = 0x41;
    pub const RELEASE_SERVO: u8 = 0x56;
    pub const FOCUS_SERVO: u8 = 0x57;
    pub const SET_GRIPPER_STATE: u8 = 0x66;
    pub const SET_GRIPPER_VALUE: u8 = 0x67;
    pub const GET_GRIPPER_VALUE: u8 = 0x65;
    pub const SET_COLOR: u8 = 0x6A;
}

pub fn build_frame(command: u8, data: &[u8]) -> Vec<u8> {
    // LEN = CMD(1) + DATA(n) + FOOTER(1), per protocol spec
    let len = (2 + data.len()) as u8;
    let mut frame = vec![HEADER, HEADER, len, command];
    frame.extend_from_slice(data);
    frame.push(FOOTER);
    frame
}

pub fn encode_angle(deg: f32) -> [u8; 2] {
    ((deg * 100.0).round() as i16).to_be_bytes()
}

pub fn decode_angle(b: [u8; 2]) -> f32 {
    i16::from_be_bytes(b) as f32 / 100.0
}
