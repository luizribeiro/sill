mod mapping;
mod pool;

use core::fmt::Write;

use crate::{
    linux::BootWrite,
    memory::{GUEST_SIZE, GuestRole},
    serial::Serial,
};

use self::pool::Owner;
use super::{
    classifier::classify_application,
    frames::{MapError, RAM},
    revocation::{DriverFlush, Revocation},
};
use crate::svm::{Aligned, PAGE_SIZE, Vmcb, exits::GuestExit, tables};

pub(in crate::svm) struct Flush([Option<DriverFlush>; 2]);

#[derive(Clone, Copy)]
struct Retirement {
    cpu: Revocation,
    scrubbed: usize,
}

pub(crate) struct Shared {
    retirements: [Retirement; 2],
}

impl Shared {
    /// # Safety
    /// Boot has admitted the exclusive arena and no VM or device can access it.
    pub(crate) unsafe fn prepare(limit: usize) -> Self {
        assert!(crate::svm::platform::is_qemu_tcg());
        mapping::prepare(limit);
        Self {
            retirements: [Retirement {
                cpu: Revocation::Dormant,
                scrubbed: 0,
            }; 2],
        }
    }

    pub(crate) fn writer(&self, role: GuestRole) -> Option<BootWrite> {
        match Owner::for_role(role)? {
            Owner::Application => Some(write_application),
            Owner::Peer => Some(write_peer),
        }
    }

    pub(in crate::svm) fn leaf_tables(&self, role: GuestRole) -> Option<usize> {
        Owner::for_role(role).map(mapping::leaf_tables)
    }

    pub(in crate::svm) fn fault(&self, role: GuestRole, vmcb: &Vmcb) -> Result<bool, GuestExit> {
        let Some(owner) = Owner::for_role(role) else {
            return Ok(false);
        };
        let Some(fault) =
            classify_application(vmcb.exit_code(), vmcb.exit_info1(), vmcb.exit_info2())
        else {
            return Ok(false);
        };
        match mapping::map(owner, fault.page_index, RAM) {
            Ok((_, true)) => Ok(true),
            Err(MapError::Limit) => Err(GuestExit::BackingLimit),
            _ => Ok(false),
        }
    }

    pub(in crate::svm) fn retire(&mut self, role: GuestRole) {
        let Some(owner) = Owner::for_role(role) else {
            return;
        };
        tables::detach_guest(role);
        if let Some(pages) = mapping::retire(owner) {
            self.retirements[owner.slot()].cpu.detached();
            let _ = writeln!(Serial, "\nSILL_SHARED_RETIRED {role:?} pages={pages}");
        }
    }

    pub(in crate::svm) fn request(&self, role: GuestRole) -> Option<Flush> {
        let requests = self
            .retirements
            .each_ref()
            .map(|retirement| retirement.cpu.request(role));
        requests
            .iter()
            .any(Option::is_some)
            .then_some(Flush(requests))
    }

    pub(in crate::svm) fn observe(&mut self, requests: Flush, exit: u64) {
        for (owner, request) in Owner::ALL.into_iter().zip(requests.0) {
            let retirement = &mut self.retirements[owner.slot()];
            if retirement.cpu.observe(request, exit) {
                let _ = writeln!(Serial, "\nSILL_SHARED_FLUSH_CONFIRMED {:?}", owner.role());
            }
        }
    }

    pub(in crate::svm) fn scrub(&mut self) {
        for owner in Owner::ALL {
            let retirement = &mut self.retirements[owner.slot()];
            let (released, remaining) = mapping::reclaim(owner, &retirement.cpu);
            if released == 0 {
                continue;
            }
            retirement.scrubbed += released;
            if remaining == 0 {
                let _ = writeln!(
                    Serial,
                    "\nSILL_SHARED_SCRUBBED {:?} pages={}",
                    owner.role(),
                    retirement.scrubbed,
                );
            }
            break;
        }
    }

    pub(in crate::svm) fn report(&self) {
        let driver = GUEST_SIZE / PAGE_SIZE;
        let application = mapping::resident(Owner::Application);
        let peer = mapping::resident(Owner::Peer);
        let total = driver + application + peer;
        let _ = writeln!(
            Serial,
            "\nSILL_SHARED_BACKING driver={driver} application={application} peer={peer} total={total}",
        );
    }
}

impl Owner {
    fn for_role(role: GuestRole) -> Option<Self> {
        match role {
            GuestRole::Application => Some(Self::Application),
            GuestRole::ApplicationPeer => Some(Self::Peer),
            _ => None,
        }
    }

    fn role(self) -> GuestRole {
        match self {
            Self::Application => GuestRole::Application,
            Self::Peer => GuestRole::ApplicationPeer,
        }
    }
}

fn write_application(gpa: usize, bytes: &[u8]) -> Result<(), &'static str> {
    mapping::write(Owner::Application, gpa, bytes)
}

fn write_peer(gpa: usize, bytes: &[u8]) -> Result<(), &'static str> {
    mapping::write(Owner::Peer, gpa, bytes)
}
