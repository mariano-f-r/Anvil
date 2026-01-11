/// This enum is a representation of the test instructions regarding digital IO that a signal generator
/// will receive from the host hub. These instructions contain what behavior the signal generator should
/// emulate for the Hardware-Under-Test, as well as what behavior should be asserted.
///
/// As to how this type appears when serialized, it is as so:
/// ```
/// packet_header suboperation data footer
/// ```
/// Where data is always byte aligned and in order
///
/// For example:
/// ```
/// 0x43 0x02 0x08 0x01 0xFF
/// ```
/// Which is to say, the packet kind is 0x43 (GpioInstruction Packet), a byte specifiying suboperation, in this case
/// 0x02, which maps to `GpioInstruction::SetInputLevel`, and the data required by this
/// suboperation, a byte corresponding to the pin, which will be deserialized into a u8, and a byte
/// corresponding to the level, which will be deserialized into a bool
#[derive(Debug, Clone, Copy)]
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

impl TryFrom<&[u8]> for GpioInstruction {
    type Error = InstructionError;

    /// Tries to construct a `DioInstruction` using bytes corresponding to the innards of a
    /// communication packet
    fn try_from(bytes: &[u8]) -> Result<Self, Self::Error> {
        if bytes.len() != 4 && bytes.len() != 5 {
            return Err(InstructionError);
        }

        if bytes[0] != 0x43 {
            return Err(InstructionError);
        }

        let sub_op = bytes[1];

        if sub_op == 0 {
            // reserved for GpioInstruction::SetAsGpioInput
            return Err(InstructionError);
        } else if sub_op == 1 {
            // reserved for GpioInstruction::SetInputLevel
            return Err(InstructionError);
        } else if sub_op == 2 {
            let pin_number = bytes[2];

            if pin_number > 3 {
                return Err(InstructionError);
            }

            return Ok(GpioInstruction::SetInputLevel(bytes[2], bytes[3] != 0));
        } else if sub_op == 3 {
            let pin_number = bytes[2];

            if pin_number > 3 {
                return Err(InstructionError);
            }

            return Ok(GpioInstruction::AssertLevel(bytes[2], bytes[3] != 0));
        } else if sub_op == 4 {
            let mut value = 0u16;

            value |= (bytes[2] as u16) << 8;
            value |= bytes[3] as u16;

            return Ok(GpioInstruction::Wait(value));
        }
        Err(InstructionError)
    }
}

pub struct InstructionError;
