use super::{AppCpu, LinuxLapic, LocalCpu};

impl LinuxLapic {
    pub(in super::super) fn reset_ap(&mut self) {
        self.cpus[AppCpu::Ap.index()] = LocalCpu::new();
    }

    pub(super) fn fixed_ipi(&mut self, cpu: AppCpu, value: u32, ap_active: bool) {
        let destination = self.cpus[cpu.index()].destination >> 24;
        for target in [AppCpu::Bsp, AppCpu::Ap] {
            if target == AppCpu::Ap && !ap_active {
                continue;
            }
            let local = &mut self.cpus[target.index()];
            let included = match (value >> 18) & 3 {
                1 => target == cpu,
                2 => true,
                3 => target != cpu,
                _ if value & (1 << 11) != 0 => local.config.logical_id() & destination != 0,
                _ => target.index() as u32 == destination || destination == 0xff,
            };
            if included {
                local.irq.raise(value as u8);
            }
        }
    }
}

#[cfg(test)]
#[test]
fn ipi_stays_with_the_selected_active_cpu() {
    let mut lapic = LinuxLapic::new();
    for cpu in [AppCpu::Bsp, AppCpu::Ap] {
        assert!(lapic.write(cpu, 0xf0, 0x1ff, false));
    }
    assert!(!lapic.write(AppCpu::Bsp, 0x310, 1 << 24, false));
    assert!(lapic.write(AppCpu::Bsp, 0x300, 0xf0, false));
    assert_eq!(lapic.accept_irq(AppCpu::Bsp), None);
    assert_eq!(lapic.accept_irq(AppCpu::Ap), None);
    assert!(lapic.write(AppCpu::Bsp, 0x300, 0xf0, true));
    assert_eq!(lapic.accept_irq(AppCpu::Bsp), None);
    assert_eq!(lapic.accept_irq(AppCpu::Ap), Some(0xf0));
    assert!(lapic.write(AppCpu::Ap, 0x300, 3 << 18 | 0xe0, true));
    assert_eq!(lapic.accept_irq(AppCpu::Bsp), Some(0xe0));
    assert_eq!(lapic.accept_irq(AppCpu::Ap), None);
}
