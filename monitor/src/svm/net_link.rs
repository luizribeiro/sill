#[path = "net_link/route.rs"]
mod route;

use crate::virtio::{Error, MAX_PACKET_SIZE, Net};
use route::{MACS, delivers};

const PORTS: usize = MACS.len();

pub struct NetLink {
    interfaces: [Net; PORTS],
    frame: [u8; MAX_PACKET_SIZE],
}

impl NetLink {
    pub fn new() -> Self {
        Self {
            interfaces: MACS.map(Net::new),
            frame: [0; MAX_PACKET_SIZE],
        }
    }

    pub fn interface(&mut self, slot: usize) -> &mut Net {
        &mut self.interfaces[slot]
    }

    pub fn service(
        &mut self,
        mut ram: [Option<&mut [u8]>; PORTS],
        routed: bool,
    ) -> [Result<(), Error>; PORTS] {
        let mut results = [Ok(()); PORTS];
        for source in 0..PORTS {
            let Some(memory) = ram[source].as_deref_mut() else {
                continue;
            };
            let length = match self.interfaces[source].take_tx(memory, &mut self.frame) {
                Ok(Some(length)) => length,
                Ok(None) => continue,
                Err(error) => {
                    results[source] = Err(error);
                    continue;
                }
            };
            let packet = &self.frame[..length];
            for (target, memory) in ram.iter_mut().enumerate() {
                if let Some(memory) = memory
                    && delivers(source, target, packet, routed)
                    && let Err(error) = self.interfaces[target].put_rx(memory, packet)
                {
                    results[target] = Err(error);
                }
            }
        }
        results
    }
}
