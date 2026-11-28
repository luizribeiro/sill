use super::Pic;

fn configured_pic() -> Pic {
    let mut pic = Pic::new();
    for (command, vector, cascade) in [(0x20, 0x30, 4), (0xa0, 0x38, 2)] {
        pic.write(command, 0x11);
        for data in [vector, cascade, 1, 0] {
            pic.write(command + 1, data);
        }
    }
    pic
}

#[test]
fn delivers_reprogrammed_cascade_vectors_after_unmasking_and_acknowledgment() {
    let mut pic = configured_pic();
    pic.write(0xa1, 0xff);
    pic.raise(10);
    assert_eq!(pic.accept_vector(), None);
    pic.write(0xa1, 0xfb);
    assert_eq!(pic.accept_vector(), Some(0x3a));
    pic.raise(10);
    assert_eq!(pic.accept_vector(), None);
    pic.write(0xa0, 0x62);
    pic.write(0x20, 0x62);
    assert_eq!(pic.accept_vector(), Some(0x3a));
}

#[test]
fn exposes_pending_and_serviced_irqs_to_linux() {
    let mut pic = configured_pic();
    pic.raise(0);
    assert_eq!(pic.read(0x20), Some(1));
    assert_eq!(pic.accept_vector(), Some(0x30));
    pic.write(0x20, 0x0b);
    assert_eq!(pic.read(0x20), Some(1));
    pic.write(0x20, 0x20);
    assert_eq!(pic.read(0x20), Some(0));
    assert_eq!(pic.write(0x61, 0), None);
}
