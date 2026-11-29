use super::{Lifecycle, wire};

const PEER_STATUS_PORT: u16 = 0x5e8;
const CREATE_FIRST: u32 = 0x0101;
const CREATE_PEER: u32 = 0x0201;
const STOP_PEER: u32 = 0x0202;

pub(in super::super) struct Slots {
    first: Lifecycle,
    peer: Option<Lifecycle>,
    reply_from_peer: bool,
}

#[cfg(test)]
#[test]
fn target_id_selects_one_lifecycle_and_its_status_register() {
    let mut slots = Slots::new(true);
    let transact = |slots: &mut Slots, word| slots.access(true, 0x5e0, 4, false, word);
    let read = |slots: &mut Slots, port| slots.access(true, port, 4, true, 0);

    assert_eq!(transact(&mut slots, 0x0201), Some((0, None)));
    assert_eq!(read(&mut slots, 0x5e0), Some((0x020101, None)));
    assert_eq!(read(&mut slots, 0x5e4), Some((1, None)));
    assert_eq!(read(&mut slots, 0x5e8), Some((0x020101, None)));
    assert_eq!(transact(&mut slots, 0x0101), Some((0, None)));
    assert_eq!(transact(&mut slots, 0x0202), Some((0, Some(true))));
    assert_eq!(read(&mut slots, 0x5e4), Some((0x010101, None)));
    assert_eq!(read(&mut slots, 0x5e8), Some((0x01020301, None)));
    assert_eq!(read(&mut Slots::new(false), 0x5e8), None);
}

impl Slots {
    pub(in super::super) fn new(concurrent: bool) -> Self {
        Self {
            first: Lifecycle::new(),
            peer: concurrent.then(Lifecycle::replacement),
            reply_from_peer: false,
        }
    }

    pub(in super::super) fn get(&self, peer: bool) -> Option<&Lifecycle> {
        if peer {
            self.peer.as_ref()
        } else {
            Some(&self.first)
        }
    }

    pub(in super::super) fn get_mut(&mut self, peer: bool) -> Option<&mut Lifecycle> {
        if peer {
            self.peer.as_mut()
        } else {
            Some(&mut self.first)
        }
    }

    pub(in super::super) fn access(
        &mut self,
        driver: bool,
        port: u16,
        width: u8,
        input: bool,
        word: u32,
    ) -> Option<(u32, Option<bool>)> {
        if !driver || width != 4 {
            return None;
        }
        let (peer, port, word) = match (port, input, self.peer.is_some(), word) {
            (PEER_STATUS_PORT, true, true, _) => (true, wire::STATUS_PORT, word),
            (wire::COMMAND_PORT, true, _, _) => (self.reply_from_peer, port, word),
            (wire::COMMAND_PORT, false, true, CREATE_FIRST) => (false, port, 1),
            (wire::COMMAND_PORT, false, true, CREATE_PEER) => (true, port, 1),
            (wire::COMMAND_PORT, false, true, STOP_PEER) => (true, port, word),
            _ => (false, port, word),
        };
        let slot = self.get_mut(peer)?;
        let was_runnable = slot.runnable();
        let value = slot.access(driver, port, width, input, word)?;
        let stopped = (was_runnable && !slot.runnable()).then_some(peer);
        if !input {
            self.reply_from_peer = peer;
        }
        Some((value, stopped))
    }
}
