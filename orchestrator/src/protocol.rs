use serde::{Deserialize, Serialize};

pub const PING: [u8; 2] = [0x44, 0xFF];
pub const ACK: [u8; 2] = [0x31, 0xFF];

#[derive(Debug, Serialize, Deserialize)]
pub enum AnvilPacket {
    JobStart,
    JobEnd,
    JobGpioInstruction(GpioInstruction),
}

#[derive(Debug, Serialize, Deserialize)]
pub enum GpioInstruction {
    /// Set a pin as an input to our hardware under test, meaning an output in code
    // SetAsGpioInput(u8),
    /// Set a pin as an output from our hardware under test, meaning an input in code
    // SetAsGpioOutput(u8),
    /// Set a pin configured as an input for the hardware under test to level bool
    SetInputLevel(u8, bool),
    /// Asserts that a pin is at the level represented by bool
    AssertLevel(u8, bool),
    /// Waits specified amount of milliseconds
    Wait(u16),
}
