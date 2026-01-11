#![no_std]
#![no_main]
#![allow(static_mut_refs)]

mod execution;
mod instructions;
mod protocol;

use core::cell::RefCell;

use heapless::Vec;
use rp_pico::hal::fugit::MicrosDurationU32;
use rp_pico::hal::pac::interrupt;
use rp_pico::hal::timer::{Alarm, Alarm0};
use rp_pico::hal::{Timer, gpio, prelude::*};
use rp_pico::{entry, hal, pac};

use critical_section::Mutex;

use panic_rtt_target as _;

// USB Device support
use usb_device::{class_prelude::*, prelude::*};

// USB Communications Class Device support
use usbd_serial::SerialPort;

use embedded_hal::digital::OutputPin;

use crate::execution::{Failure, InputGroup, OutputGroup};
use crate::instructions::GpioInstruction;
use crate::protocol::{ACK, AnvilPacket, NACK, TIMEOUT, make_finished};

use rtt_target::{rprintln, rtt_init_print};

static STATE: Mutex<RefCell<SignalGenState>> = Mutex::new(RefCell::new(SignalGenState::Ready));

static FAILURE: Mutex<RefCell<Option<u8>>> = Mutex::new(RefCell::new(None));

static INSTRUCTIONS: Mutex<RefCell<Vec<GpioInstruction, 64>>> =
    Mutex::new(RefCell::new(Vec::new()));

/// The USB Device Driver (shared with the interrupt).
static mut USB_DEVICE: Option<UsbDevice<hal::usb::UsbBus>> = None;

/// The USB Bus Driver (shared with the interrupt).
static mut USB_BUS: Option<UsbBusAllocator<hal::usb::UsbBus>> = None;

/// The USB Serial Device Driver (shared with the interrupt).
static mut USB_SERIAL: Option<SerialPort<hal::usb::UsbBus>> = None;

// consider rewriting using OnceCell instead of RefCell
static TIMER: Mutex<RefCell<Option<Alarm0>>> = Mutex::new(RefCell::new(None));

#[entry]
fn main() -> ! {
    rtt_init_print!();
    let mut peripherals = pac::Peripherals::take().unwrap();
    let core = pac::CorePeripherals::take().unwrap();

    let mut doggy = hal::Watchdog::new(peripherals.WATCHDOG);

    let clocks = hal::clocks::init_clocks_and_plls(
        rp_pico::XOSC_CRYSTAL_FREQ,
        peripherals.XOSC,
        peripherals.CLOCKS,
        peripherals.PLL_SYS,
        peripherals.PLL_USB,
        &mut peripherals.RESETS,
        &mut doggy,
    )
    .ok()
    .unwrap();

    let mut timer = Timer::new(peripherals.TIMER, &mut peripherals.RESETS, &clocks);

    critical_section::with(|cs| {
        let mut alarm = timer.alarm_0().unwrap();

        alarm.enable_interrupt();

        TIMER.replace(cs, Some(alarm));
    });

    let usb_bus = UsbBusAllocator::new(hal::usb::UsbBus::new(
        peripherals.USBCTRL_REGS,
        peripherals.USBCTRL_DPRAM,
        clocks.usb_clock,
        true,
        &mut peripherals.RESETS,
    ));

    // SAFETY: Interrupts are not enabled, so the USB_BUS var will not be read by any other code
    // while this write takes place
    unsafe {
        USB_BUS = Some(usb_bus);
    }

    // SAFETY: We must guarantee that no mutable reference exists while this read-only one does. As
    // no code is accessing it concurrently, this is true.
    let bus_ref = unsafe { USB_BUS.as_ref().unwrap() };

    // SAFETY: Interrupts are not enabled, so the USB_SERIAL var will not be read by any other code
    // while this write takes place
    let serial = SerialPort::new(bus_ref);
    unsafe {
        USB_SERIAL = Some(serial);
    }

    let usb_device = UsbDeviceBuilder::new(bus_ref, UsbVidPid(0x6969, 0x6767))
        .strings(&[StringDescriptors::default()
            .manufacturer("Mariano Rodriguez")
            .product("Anvil HIL-Sim Platform")
            .serial_number("0x0001")])
        .unwrap()
        .device_class(2)
        .build();

    // SAFETY: Interrupts are not enabled, so the USB_DEVICE var will not be read by any other code
    // while this write takes place
    unsafe {
        USB_DEVICE = Some(usb_device);
    }

    unsafe {
        pac::NVIC::unmask(pac::Interrupt::USBCTRL_IRQ);
        pac::NVIC::unmask(pac::Interrupt::SW0_IRQ);
        pac::NVIC::unmask(pac::Interrupt::IO_IRQ_BANK0);
        pac::NVIC::unmask(pac::Interrupt::TIMER_IRQ_0);
    }
    pac::NVIC::unpend(pac::Interrupt::IO_IRQ_BANK0);
    pac::NVIC::unpend(pac::Interrupt::USBCTRL_IRQ);
    pac::NVIC::unpend(pac::Interrupt::TIMER_IRQ_0);

    // At this point, the USB is handled by the interrupt, and we shouldn't touch it due to this
    // fact

    let mut delay = cortex_m::delay::Delay::new(core.SYST, clocks.system_clock.freq().to_Hz());

    let sio = hal::Sio::new(peripherals.SIO);

    let pins = rp_pico::Pins::new(
        peripherals.IO_BANK0,
        peripherals.PADS_BANK0,
        sio.gpio_bank0,
        &mut peripherals.RESETS,
    );

    let mut led_pin = pins.led.into_push_pull_output();

    // a note on terminology, inputs refer to inputs for our hardware under test
    let in_pin1 = pins.gpio2.into_push_pull_output();
    let in_pin2 = pins.gpio3.into_push_pull_output();
    let in_pin3 = pins.gpio4.into_push_pull_output();
    let in_pin4 = pins.gpio5.into_push_pull_output();

    let mut inputs = InputGroup::new(in_pin1, in_pin2, in_pin3, in_pin4);

    // outputs from our hardware under test
    let out_pin1 = pins.gpio6.into_pull_down_input();
    let out_pin2 = pins.gpio7.into_pull_down_input();
    let out_pin3 = pins.gpio8.into_pull_down_input();
    let out_pin4 = pins.gpio9.into_pull_down_input();

    let mut outputs = OutputGroup::new(out_pin1, out_pin2, out_pin3, out_pin4);

    let start_input = pins.gpio22.into_pull_down_input();
    start_input.set_interrupt_enabled(gpio::Interrupt::LevelHigh, true);

    loop {
        // SAFETY: This should be safe because as it turns out, the match only reads STATE once per
        // loop, so if an interrupt changes it, then it won't take affect till the next loop, which
        // is desired behaviour anyways.
        //
        // Still, there's gotta be a better way to do this.
        // let curr_state = unsafe { STATE };
        // NOTE: Try again with debug probe to see what's really going on, might be cool

        // and there is, an interrupt safe Mutex courtesy of embedded rust ecosystem
        let mut curr_state = SignalGenState::Ready;

        critical_section::with(|cs| {
            let state = STATE.borrow_ref(cs);

            curr_state = *state;
        });

        rprintln!("{:#?}", curr_state);

        match curr_state {
            SignalGenState::Ready => {
                led_pin.set_high().unwrap();
                cortex_m::asm::wfi();
            }
            SignalGenState::Busy => {
                led_pin.set_high().unwrap();
                // at present, we invoke a critical section to actually run the instructions. this
                // is fine for a proof of concept, but man would it be stupid to ship like this
                //
                // What we need to do somehow, is get the instructions over to the main thread
                // outside of a critical section to allow interrupts again (eventually when this
                // thing can handle being an SPI slave it will need to be via interrupts)
                //
                // the answer is probably a clone() :(
                //
                // so here it is
                let mut instrs: Vec<GpioInstruction, 64> = Vec::new();
                critical_section::with(|cs| {
                    instrs = INSTRUCTIONS.borrow_ref_mut(cs).clone();
                });

                let mut failure: Option<Failure> = None;

                for (idx, instr) in instrs.iter().enumerate() {
                    match *instr {
                        GpioInstruction::SetInputLevel(pin, level) => {
                            rprintln!(
                                "Setting pin {} to {}",
                                pin,
                                if level { "high" } else { "low" }
                            );

                            if let Err(_) = inputs.set_level(pin, level) {
                                rprintln!("Error Occurred. Unable to set level of pin");
                            }
                        }
                        GpioInstruction::AssertLevel(pin, level) => {
                            rprintln!(
                                "Asserting that pin {} is {}",
                                pin,
                                if level { "high" } else { "low" }
                            );

                            if let Ok(res) = outputs.get_level(pin) {
                                if res != level {
                                    failure = Some(Failure::GpioAssertionFailure {
                                        idx,
                                        expected: level,
                                        actual: res,
                                    });

                                    critical_section::with(|cs| {
                                        FAILURE.replace(cs, Some(u8::try_from(idx).unwrap_or(0)))
                                    });

                                    break;
                                }
                            } else {
                                rprintln!("Error Occurred. Unable to get level of pin");
                            }
                        }
                        GpioInstruction::Wait(pause) => {
                            rprintln!("Sleeping for {}", pause);
                            delay.delay_ms(pause.into());
                        }
                    }
                }

                if let Err(_) = inputs.clear() {
                    rprintln!("Failed to clear inputs to hardware under test");
                }

                if let Some(fail) = failure {
                    rprintln!("FAILED");
                    match fail {
                        Failure::GpioAssertionFailure {
                            idx,
                            expected,
                            actual,
                        } => rprintln!(
                            "GPIO Assertion at Instruction {} failed:\nExpected: {}\nGot: {}",
                            idx,
                            if expected { "high" } else { "low" },
                            if actual { "high" } else { "low" }
                        ),
                    }
                } else {
                    rprintln!("PASSED");
                    rprintln!("All assertions successful");
                }
                pac::NVIC::pend(pac::interrupt::SW0_IRQ);
            }
            SignalGenState::Waiting => {
                led_pin.set_high().unwrap();
                delay.delay_ms(250);
                led_pin.set_low().unwrap();
                delay.delay_ms(250);
                led_pin.set_high().unwrap();
                delay.delay_ms(250);
                led_pin.set_low().unwrap();
                delay.delay_ms(750);
            }
            _ => {
                led_pin.set_high().unwrap();
                delay.delay_ms(500);
                led_pin.set_low().unwrap();
                delay.delay_ms(500);
            }
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum SignalGenState {
    Ready,
    Listening,
    Waiting,
    Busy,
}

#[allow(non_snake_case)]
#[interrupt]
unsafe fn USBCTRL_IRQ() {
    let usb_device = unsafe { USB_DEVICE.as_mut().unwrap() };
    let serial = unsafe { USB_SERIAL.as_mut().unwrap() };

    if usb_device.poll(&mut [serial]) {
        let mut buf = [0u8; 128];

        match serial.read(&mut buf) {
            // Nothing has been read so do nothing
            Ok(0) => (),
            Ok(len) => {
                // match on state, use to determine what to do next
                let packet = &buf[..len];

                if let Ok(packet) = AnvilPacket::try_from(packet) {
                    rprintln!("{:?}", packet);
                    match packet {
                        AnvilPacket::JobStart => {
                            critical_section::with(|cs| {
                                let mut state = STATE.borrow_ref_mut(cs);
                                if let SignalGenState::Ready = *state {
                                    *state = SignalGenState::Listening;
                                    let _ = serial.write(&ACK);
                                } else if let SignalGenState::Listening = *state {
                                    INSTRUCTIONS.borrow_ref_mut(cs).clear();
                                    let _ = serial.write(&ACK);
                                }
                            });
                        }
                        AnvilPacket::JobEnd => {
                            critical_section::with(|cs| {
                                let mut state = STATE.borrow_ref_mut(cs);
                                if let SignalGenState::Listening = *state {
                                    *state = SignalGenState::Waiting;
                                    let _ = serial.write(&ACK);

                                    // this is ugly
                                    if let Some(alarm) = TIMER.borrow_ref_mut(cs).as_mut() {
                                        alarm
                                            .schedule(MicrosDurationU32::secs(5))
                                            .expect("Should be able to set timer");
                                    } else {
                                        // specifically cuz i need to manually call panic!()
                                        panic!("Should be able to set a timer")
                                    }
                                }
                            });
                        }
                        AnvilPacket::JobGpioInstruction(gpio_instruction) => {
                            critical_section::with(|cs| {
                                let state = STATE.borrow_ref(cs);
                                if let SignalGenState::Listening = *state {
                                    if let Ok(()) =
                                        INSTRUCTIONS.borrow_ref_mut(cs).push(gpio_instruction)
                                    {
                                        let _ = serial.write(&ACK);
                                    } else {
                                        let _ = serial.write(&NACK);
                                    }
                                } else {
                                    let _ = serial.write(&NACK);
                                }
                            });
                        }
                        AnvilPacket::Ping => {
                            critical_section::with(|cs| {
                                let state = STATE.borrow_ref(cs);
                                if let SignalGenState::Ready = *state {
                                    let _ = serial.write(&ACK);
                                }
                            });
                        }
                    }
                } else {
                    let _ = serial.write(&NACK);
                }
            }
            Err(UsbError::WouldBlock) => (),
            Err(e) => {
                rprintln!("{:#?}", e)
            }
        }
    }
}

#[allow(non_snake_case)]
#[interrupt]
unsafe fn IO_IRQ_BANK0() {
    let state = critical_section::with(|cs| *STATE.borrow_ref(cs));

    match state {
        SignalGenState::Waiting => {
            critical_section::with(|cs| {
                STATE.replace(cs, SignalGenState::Busy);

                if let Some(alarm) = TIMER.borrow_ref_mut(cs).as_mut() {
                    alarm.cancel().unwrap();
                } else {
                    panic!("Unable to clear alarm interrupt");
                }
            });
        }
        _ => (),
    }

    pac::NVIC::unpend(pac::Interrupt::IO_IRQ_BANK0);
}

#[allow(non_snake_case)]
#[interrupt]
unsafe fn TIMER_IRQ_0() {
    rprintln!("Alarm!!!");
    let state = critical_section::with(|cs| *STATE.borrow_ref(cs));
    critical_section::with(|cs| {
        if let SignalGenState::Waiting = state {
            STATE.replace(cs, SignalGenState::Ready);
            INSTRUCTIONS.borrow_ref_mut(cs).clear();
        }

        if let Some(alarm) = TIMER.borrow_ref_mut(cs).as_mut() {
            alarm.clear_interrupt();
        } else {
            panic!("Unable to clear alarm interrupt");
        }

        let serial = unsafe { USB_SERIAL.as_mut().unwrap() };

        let _ = serial.write(&TIMEOUT);
    });
}

#[allow(non_snake_case)]
#[interrupt]
unsafe fn SW0_IRQ() {
    critical_section::with(|cs| {
        let serial = unsafe { USB_SERIAL.as_mut().unwrap() };

        let fail = FAILURE.borrow_ref(cs);

        let _ = serial.write(&make_finished(*fail));

        STATE.replace(cs, SignalGenState::Ready);
        INSTRUCTIONS.borrow_ref_mut(cs).clear();
    });
}
