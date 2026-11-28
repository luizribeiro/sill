mod assignment;
mod config;
mod registers;

use core::arch::asm;

use assignment::Assignment;
use config::Config;

const CONFIG_ADDRESS: u16 = 0xcf8;
const CONFIG_DATA: u16 = 0xcfc;
const CONFIG_ENABLE: u32 = 1 << 31;
const NIC_BDF: u32 = 5 << 11;
const NIC_ID: u32 = 0x8029_10ec;
const IO_ENABLE: u32 = 1;
const BAR_SIZE: u32 = 256;
pub const IO_SIZE: u16 = 32;

pub struct Upstream {
    assignment: Assignment,
    config: Config,
}

impl Upstream {
    pub fn discover(reserved_irq: u8) -> Option<Self> {
        Some(Self {
            assignment: Assignment::discover(reserved_irq)?,
            config: Config::new(),
        })
    }

    pub fn io_base(&self) -> u16 {
        self.assignment.io_base
    }

    pub fn irq(&self) -> u8 {
        self.assignment.irq
    }

    pub fn io_enabled(&self) -> bool {
        self.config.io_enabled()
    }

    pub fn interrupt_pending(&self) -> bool {
        const STOPPED_OR_OTHER_PAGE: u8 = 0xc1;
        const INTERRUPT_CAUSES: u8 = 0x3f;
        self.io_enabled()
            && inb(self.io_base()) & STOPPED_OR_OTHER_PAGE == 0
            && inb(self.io_base() + 7) & INTERRUPT_CAUSES != 0
    }

    pub fn config_read(&self, port: u16, width: u8) -> Option<u32> {
        self.config.read(port, width, self.assignment)
    }

    pub fn config_write(&mut self, port: u16, width: u8, value: u32) -> Option<()> {
        self.config.write(port, width, value)
    }
}

fn inb(port: u16) -> u8 {
    let value;
    unsafe { asm!("in al, dx", out("al") value, in("dx") port, options(nomem, nostack)) }
    value
}
