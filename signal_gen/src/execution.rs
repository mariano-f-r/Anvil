use embedded_hal::digital::InputPin;
use embedded_hal::digital::{OutputPin, StatefulOutputPin};
use rp_pico::hal::gpio::bank0::{Gpio2, Gpio3, Gpio4, Gpio5, Gpio6, Gpio7, Gpio8, Gpio9};
use rp_pico::hal::gpio::{FunctionSio, Pin, PullDown, SioInput, SioOutput};

/// This struct is a nicety to wrap a group of 4 pins for our preconfigured input group. We can
/// then toggle on and off these pins for inputs into the hardware under test
pub struct InputGroup {
    one: Pin<Gpio2, FunctionSio<SioOutput>, PullDown>,
    two: Pin<Gpio3, FunctionSio<SioOutput>, PullDown>,
    three: Pin<Gpio4, FunctionSio<SioOutput>, PullDown>,
    four: Pin<Gpio5, FunctionSio<SioOutput>, PullDown>,
}

impl InputGroup {
    pub fn new(
        one: Pin<Gpio2, FunctionSio<SioOutput>, PullDown>,
        two: Pin<Gpio3, FunctionSio<SioOutput>, PullDown>,
        three: Pin<Gpio4, FunctionSio<SioOutput>, PullDown>,
        four: Pin<Gpio5, FunctionSio<SioOutput>, PullDown>,
    ) -> Self {
        InputGroup {
            one,
            two,
            three,
            four,
        }
    }

    pub fn _get_level(&mut self, pin: u8) -> Result<bool, ExecutionError> {
        if pin == 0 {
            let result = self.one.is_set_high().map_err(|_e| ExecutionError)?;
            return Ok(result);
        } else if pin == 1 {
            let result = self.two.is_set_high().map_err(|_e| ExecutionError)?;
            return Ok(result);
        } else if pin == 2 {
            let result = self.three.is_set_high().map_err(|_e| ExecutionError)?;
            return Ok(result);
        } else if pin == 3 {
            let result = self.four.is_set_high().map_err(|_e| ExecutionError)?;
            return Ok(result);
        }

        return Err(ExecutionError);
    }

    pub fn set_level(&mut self, pin: u8, level: bool) -> Result<(), ExecutionError> {
        match level {
            true => {
                if pin == 0 {
                    self.one.set_high().map_err(|_| ExecutionError)?;
                    return Ok(());
                } else if pin == 1 {
                    self.two.set_high().map_err(|_| ExecutionError)?;
                    return Ok(());
                } else if pin == 2 {
                    self.three.set_high().map_err(|_| ExecutionError)?;
                    return Ok(());
                } else if pin == 3 {
                    self.four.set_high().map_err(|_| ExecutionError)?;
                    return Ok(());
                }
            }
            false => {
                if pin == 0 {
                    self.one.set_low().map_err(|_| ExecutionError)?;
                    return Ok(());
                } else if pin == 1 {
                    self.two.set_low().map_err(|_| ExecutionError)?;
                    return Ok(());
                } else if pin == 2 {
                    self.three.set_low().map_err(|_| ExecutionError)?;
                    return Ok(());
                } else if pin == 3 {
                    self.four.set_low().map_err(|_| ExecutionError)?;
                    return Ok(());
                }
            }
        }

        return Err(ExecutionError);
    }

    pub fn clear(&mut self) -> Result<(), ExecutionError> {
        self.one.set_low().map_err(|_| ExecutionError)?;
        self.two.set_low().map_err(|_| ExecutionError)?;
        self.three.set_low().map_err(|_| ExecutionError)?;
        self.four.set_low().map_err(|_| ExecutionError)?;

        Ok(())
    }
}

pub struct OutputGroup {
    one: Pin<Gpio6, FunctionSio<SioInput>, PullDown>,
    two: Pin<Gpio7, FunctionSio<SioInput>, PullDown>,
    three: Pin<Gpio8, FunctionSio<SioInput>, PullDown>,
    four: Pin<Gpio9, FunctionSio<SioInput>, PullDown>,
}

impl OutputGroup {
    pub fn new(
        one: Pin<Gpio6, FunctionSio<SioInput>, PullDown>,
        two: Pin<Gpio7, FunctionSio<SioInput>, PullDown>,
        three: Pin<Gpio8, FunctionSio<SioInput>, PullDown>,
        four: Pin<Gpio9, FunctionSio<SioInput>, PullDown>,
    ) -> Self {
        OutputGroup {
            one,
            two,
            three,
            four,
        }
    }

    pub fn get_level(&mut self, pin: u8) -> Result<bool, ExecutionError> {
        if pin == 0 {
            let result = self.one.is_high().map_err(|_e| ExecutionError)?;
            return Ok(result);
        } else if pin == 1 {
            let result = self.two.is_high().map_err(|_e| ExecutionError)?;
            return Ok(result);
        } else if pin == 2 {
            let result = self.three.is_high().map_err(|_e| ExecutionError)?;
            return Ok(result);
        } else if pin == 3 {
            let result = self.four.is_high().map_err(|_e| ExecutionError)?;
            return Ok(result);
        }

        return Err(ExecutionError);
    }
}

pub struct ExecutionError;

pub enum Failure {
    GpioAssertionFailure {
        idx: usize,
        expected: bool,
        actual: bool,
    },
}
