#![allow(dead_code)]

#[path = "../src/memory.rs"]
mod memory;

use memory::{GuestRole, storage_layout::MailboxLayout};

#[kani::proof]
fn application_mailboxes_partition_the_reserved_driver_range() {
    let layout = if kani::any() {
        MailboxLayout::Single
    } else {
        MailboxLayout::Pair
    };
    let primary = layout.range(GuestRole::Application).unwrap();
    assert_eq!(primary, 0x0ffef000..0x10000000);
    assert!(layout.range(GuestRole::Driver).is_none());
    assert!(layout.range(GuestRole::Single).is_none());
    assert_eq!(
        GuestRole::Driver.ram_size_with_mailboxes(Some(layout)),
        layout.driver_ram_end()
    );
    assert_eq!(
        GuestRole::Application.ram_size_with_mailboxes(Some(layout)),
        0x10000000
    );
    assert_eq!(
        GuestRole::ApplicationPeer.ram_size_with_mailboxes(Some(layout)),
        0x10000000
    );

    if layout == MailboxLayout::Pair {
        let peer = layout.range(GuestRole::ApplicationPeer).unwrap();
        assert_eq!(peer, 0x0ffde000..0x0ffef000);
        assert_eq!(layout.driver_ram_end(), peer.start);
        assert_eq!(peer.end, primary.start);
        assert_eq!(peer.len(), primary.len());
    } else {
        assert!(layout.range(GuestRole::ApplicationPeer).is_none());
        assert_eq!(layout.driver_ram_end(), primary.start);
    }
}
