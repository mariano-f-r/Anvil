//! This module contains types related to the Anvil commmunication protocol
//!
//! In general, an Anvil communication packet is a series of bytes of either a fixed size, or
//! variable width, and always contains a one byte long header detailing the kind of packet, and a
//! one byte long footer at the end of every packet. Between the header and footer, the data will
//! vary depending on the packet type, but, all included data will be aligned to multiples of a
//! byte.

use crate::instructions::GpioInstruction;

/// This value comes at the end of every packet as a footer
pub const PACKET_FOOTER: u8 = 0xFF;

pub const ACK_HEADER: u8 = 0x31;
pub const NACK_HEADER: u8 = 0x32;

pub const ACK: [u8; 2] = [ACK_HEADER, PACKET_FOOTER];
pub const NACK: [u8; 2] = [NACK_HEADER, PACKET_FOOTER];

pub const FINISHED_HEADER: u8 = 0x33;

pub fn make_finished(assert_failed: Option<u8>) -> [u8; 4] {
    if let Some(num) = assert_failed {
        return [FINISHED_HEADER, 0x01, num, PACKET_FOOTER];
    }

    [FINISHED_HEADER, 0x00, 0x00, PACKET_FOOTER]
}

pub const TIMEOUT_HEADER: u8 = 0x34;

pub const TIMEOUT: [u8; 2] = [TIMEOUT_HEADER, PACKET_FOOTER];

#[derive(Debug)]
pub enum AnvilPacket {
    JobStart,
    JobEnd,
    JobGpioInstruction(GpioInstruction),
    Ping,
}

impl AnvilPacket {
    /// Constant representing the beginning of the description of a SignalGen job. Will only be found
    /// in packets appearing like so:
    ///
    /// ```
    /// 0x41 0xFF
    /// ```
    pub const JOB_START_HEADER: u8 = 0x41;

    /// Constant representing the beginning of the end of a SignalGen job. Will only be found
    /// in packets appearing like so:
    ///
    /// ```
    /// 0x42 0xFF
    /// ```
    pub const JOB_END_HEADER: u8 = 0x42;

    pub const GPIO_INSTRUCTION_HEADER: u8 = 0x43;

    pub const PING_HEADER: u8 = 0x44;
}

impl TryFrom<&[u8]> for AnvilPacket {
    type Error = CommunicationError;

    fn try_from(value: &[u8]) -> Result<Self, Self::Error> {
        if value.len() < 2 {
            return Err(CommunicationError);
        }

        let footer = *value.last().unwrap();

        if footer != PACKET_FOOTER {
            return Err(CommunicationError);
        }

        let header = value[0];

        if header == Self::JOB_START_HEADER {
            return Ok(Self::JobStart);
        } else if header == Self::JOB_END_HEADER {
            return Ok(Self::JobEnd);
        } else if header == Self::GPIO_INSTRUCTION_HEADER {
            let instruction = GpioInstruction::try_from(value);

            if let Ok(instr) = instruction {
                return Ok(Self::JobGpioInstruction(instr));
            } else {
                return Err(CommunicationError);
            }
        } else if header == Self::PING_HEADER {
            return Ok(Self::Ping);
        } else {
            return Err(CommunicationError);
        }
    }
}

pub struct CommunicationError;
