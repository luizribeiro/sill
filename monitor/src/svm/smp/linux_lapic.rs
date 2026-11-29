#[path = "linux_lapic/ipi.rs"]
mod ipi;

use super::{AppCpu, interrupts::Interrupts, local_config::LocalConfig, timer::Timer};

#[derive(Clone, Copy)]
struct LocalCpu {
    config: LocalConfig,
    irq: Interrupts,
    timer: Timer,
    command: u32,
    destination: u32,
}

impl LocalCpu {
    const fn new() -> Self {
        Self {
            config: LocalConfig::new(),
            irq: Interrupts::new(),
            timer: Timer::new(),
            command: 0,
            destination: 0,
        }
    }
}

pub(super) struct LinuxLapic {
    cpus: [LocalCpu; 2],
    now: u64,
}

impl LinuxLapic {
    pub(super) const fn new() -> Self {
        Self {
            cpus: [LocalCpu::new(); 2],
            now: 0,
        }
    }

    pub(super) fn update_timer(&mut self, cpu: AppCpu, now: u64) {
        self.now = now;
        let local = &mut self.cpus[cpu.index()];
        if let Some(vector) = local.timer.poll(now, local.config.timer()) {
            local.irq.raise(vector);
        }
    }

    pub(super) fn accept_irq(&mut self, cpu: AppCpu) -> Option<u8> {
        let local = &mut self.cpus[cpu.index()];
        if !local.config.enabled() {
            return None;
        }
        local.irq.accept(local.config.task_priority())
    }

    pub(super) fn read(&self, cpu: AppCpu, offset: u64) -> Option<u32> {
        let local = &self.cpus[cpu.index()];
        match offset {
            0x30 => Some(0x50014),
            0xa0 => Some(local.irq.priority(local.config.task_priority())),
            0xb0 | 0x280 => Some(0),
            0x300 => Some(local.command),
            0x310 => Some(local.destination),
            _ => local
                .config
                .read(offset)
                .or_else(|| local.irq.read(offset))
                .or_else(|| local.timer.read(offset, self.now)),
        }
    }

    pub(super) fn writable(&self, offset: u64) -> bool {
        self.cpus[0].config.read(offset).is_some() || matches!(offset, 0xb0 | 0x280 | 0x380 | 0x3e0)
    }

    pub(super) fn write(&mut self, cpu: AppCpu, offset: u64, value: u32, ap_active: bool) -> bool {
        let local = &mut self.cpus[cpu.index()];
        match offset {
            0xb0 => local.irq.eoi(),
            0x280 => {}
            0x300 => {
                local.command = value & !(1 << 12);
                if value & 0x700 != 0 {
                    return false;
                }
                self.fixed_ipi(cpu, value, ap_active);
            }
            0x310 => {
                local.destination = value & 0xff00_0000;
                return false;
            }
            _ => {
                return local.config.write(offset, value)
                    || local.timer.write(offset, value, self.now);
            }
        }
        true
    }
}
