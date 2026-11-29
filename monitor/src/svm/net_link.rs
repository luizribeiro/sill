use crate::virtio::{Error, MAX_PACKET_SIZE, Net};

pub struct NetLink {
    interfaces: [Net; 2],
    frame: [u8; MAX_PACKET_SIZE],
}

impl NetLink {
    pub fn new() -> Self {
        Self {
            interfaces: [Net::new([2, 0, 0, 0, 0, 1]), Net::new([2, 0, 0, 0, 0, 2])],
            frame: [0; MAX_PACKET_SIZE],
        }
    }

    pub fn interface(&mut self, slot: usize) -> &mut Net {
        &mut self.interfaces[slot]
    }

    pub fn service(&mut self, ram: [Option<&mut [u8]>; 2]) -> [Result<(), Error>; 2] {
        let [driver, application] = &mut self.interfaces;
        let [mut driver_ram, mut app_ram] = ram;
        [
            transfer(
                &mut self.frame,
                driver,
                driver_ram.as_deref_mut(),
                application,
                app_ram.as_deref_mut(),
            ),
            transfer(&mut self.frame, application, app_ram, driver, driver_ram),
        ]
    }
}

fn transfer(
    frame: &mut [u8],
    src: &mut Net,
    src_ram: Option<&mut [u8]>,
    dst: &mut Net,
    dst_ram: Option<&mut [u8]>,
) -> Result<(), Error> {
    if let Some(src_ram) = src_ram
        && let Some(length) = src.take_tx(src_ram, frame)?
        && let Some(dst_ram) = dst_ram
    {
        dst.put_rx(dst_ram, &frame[..length])?;
    }
    Ok(())
}
