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

pub struct GuestLapic {
    destination: u32,
    command: u32,
    ap: ApState,
}

impl GuestLapic {
    pub const fn new() -> Self {
        Self {
            destination: 0,
            command: 0,
            ap: ApState::AwaitInit,
        }
    }

    pub fn read(&self, cpu: AppCpu, gpa: u64, width: u8) -> Option<u32> {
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
                self.ap = ApState::AwaitSipi;
                Effect::ResetAp
            }
            (ApState::AwaitSipi, value)
                if value & !(1 << 14) == (SIPI_EDGE | u32::from(AP_TRAMPOLINE_VECTOR)) =>
            {
                self.ap = ApState::Runnable;
                Effect::LaunchAp {
                    vector: AP_TRAMPOLINE_VECTOR,
                }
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
