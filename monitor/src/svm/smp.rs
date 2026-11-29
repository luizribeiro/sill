#[path = "smp/interrupts.rs"]
mod interrupts;
#[path = "smp/linux_lapic.rs"]
mod linux_lapic;
#[path = "smp/local_config.rs"]
mod local_config;
#[path = "smp/timer.rs"]
mod timer;
use linux_lapic::LinuxLapic;

pub const LAPIC_BASE: u64 = 0xfee00000;
pub const AP_TRAMPOLINE_VECTOR: u8 = 0x80;
const AP_DESTINATION: u32 = 1 << 24;
const INIT_ASSERT: u32 = 0xc500;
const SIPI_EDGE: u32 = 0x0600;
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AppCpu {
    Bsp,
    Ap,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Effect {
    Ignored,
    ResetAp,
    LaunchAp { vector: u8 },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum ApState {
    AwaitInit,
    AwaitSipi,
    Runnable,
    Stopped,
}

impl AppCpu {
    pub(super) const fn index(self) -> usize {
        match self {
            Self::Bsp => 0,
            Self::Ap => 1,
        }
    }
}

pub struct GuestLapic {
    linux: Option<LinuxLapic>,
    destination: u32,
    command: u32,
    ap: ApState,
}

impl GuestLapic {
    pub const fn new() -> Self {
        Self {
            linux: None,
            destination: 0,
            command: 0,
            ap: ApState::AwaitInit,
        }
    }

    pub const fn linux() -> Self {
        Self {
            linux: Some(LinuxLapic::new()),
            ..Self::new()
        }
    }

    pub(super) fn update_timer(&mut self, cpu: AppCpu, now: u64) {
        if let Some(linux) = &mut self.linux {
            linux.update_timer(cpu, now);
        }
    }

    pub(super) fn accept_irq(&mut self, cpu: AppCpu) -> Option<u8> {
        self.linux.as_mut()?.accept_irq(cpu)
    }

    pub(super) fn accepts(&self, gpa: u64, width: u8, write: bool) -> bool {
        if !write {
            return self.read(AppCpu::Bsp, gpa, width).is_some();
        }
        if width != 4 {
            return false;
        }
        let Some(offset) = gpa.checked_sub(LAPIC_BASE) else {
            return false;
        };
        self.linux
            .as_ref()
            .is_some_and(|linux| linux.writable(offset))
            || matches!(offset, 0x300 | 0x310)
    }

    pub fn read(&self, cpu: AppCpu, gpa: u64, width: u8) -> Option<u32> {
        if width == 4
            && let Some(offset) = gpa.checked_sub(LAPIC_BASE)
            && let Some(value) = self
                .linux
                .as_ref()
                .and_then(|linux| linux.read(cpu, offset))
        {
            return Some(value);
        }
        match register(gpa, width)? {
            0x20 => Some(match cpu {
                AppCpu::Bsp => 0,
                AppCpu::Ap => AP_DESTINATION,
            }),
            0x300 => Some(if cpu == AppCpu::Bsp { self.command } else { 0 }),
            0x310 => Some(if cpu == AppCpu::Bsp {
                self.destination
            } else {
                0
            }),
            _ => None,
        }
    }

    pub fn write(&mut self, cpu: AppCpu, gpa: u64, width: u8, value: u32) -> Option<Effect> {
        if width == 4
            && let Some(offset) = gpa.checked_sub(LAPIC_BASE)
            && let Some(linux) = &mut self.linux
            && linux.write(cpu, offset, value, self.ap == ApState::Runnable)
        {
            return Some(Effect::Ignored);
        }
        let offset = register(gpa, width)?;
        if offset == 0x20 {
            return None;
        }
        if cpu != AppCpu::Bsp || self.ap == ApState::Stopped {
            return Some(Effect::Ignored);
        }
        if offset == 0x310 {
            self.destination = if value == AP_DESTINATION { value } else { 0 };
            return Some(Effect::Ignored);
        }
        if self.destination != AP_DESTINATION {
            return Some(Effect::Ignored);
        }
        let effect = match (self.ap, value) {
            (ApState::AwaitInit, INIT_ASSERT) => {
                if let Some(linux) = &mut self.linux {
                    linux.reset_ap();
                }
                self.ap = ApState::AwaitSipi;
                Effect::ResetAp
            }
            (ApState::AwaitSipi, 0x8500) if self.linux.is_some() => Effect::Ignored,
            (ApState::AwaitSipi, value) if value & !((1 << 14) | 0xff) == SIPI_EDGE => {
                let vector = value as u8;
                let allowed = if self.linux.is_some() {
                    (0x10..0x9f).contains(&vector) && vector != 0x20
                } else {
                    vector == AP_TRAMPOLINE_VECTOR
                };
                if !allowed {
                    return Some(Effect::Ignored);
                }
                self.ap = ApState::Runnable;
                Effect::LaunchAp { vector }
            }
            _ => return Some(Effect::Ignored),
        };
        self.command = value;
        Some(effect)
    }

    pub fn stop(&mut self) {
        self.ap = ApState::Stopped;
    }
}

pub(super) fn register(gpa: u64, width: u8) -> Option<u64> {
    let offset = gpa.checked_sub(LAPIC_BASE)?;
    (width == 4 && matches!(offset, 0x20 | 0x300 | 0x310)).then_some(offset)
}
