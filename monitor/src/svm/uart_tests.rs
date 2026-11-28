use super::{UART_PORT, Uart};

#[test]
fn writing_divisor_does_not_transmit_or_enable_interrupts() {
    assert_eq!(UART_PORT, 0x3f8);
    let mut uart = Uart::new();
    uart.write(3, 0x80);
    assert_eq!(uart.write(0, 12), None);
    assert_eq!(uart.write(1, 3), None);
    assert_eq!(uart.read(0), 12);
    assert_eq!(uart.read(1), 3);
    uart.write(3, 3);
    assert_eq!(uart.read(1), 0);
    assert!(!uart.interrupts_pending());
}

#[test]
fn transmit_sets_an_interrupt_that_iir_acknowledges() {
    let mut uart = Uart::new();
    uart.write(1, 2);
    assert_eq!(uart.read(2), 2);
    assert!(!uart.interrupts_pending());
    assert_eq!(uart.write(0, b'\n'), Some(b'\n'));
    assert!(uart.interrupts_pending());
    assert_eq!(uart.read(2), 2);
    assert_eq!(uart.read(2), 1);
    assert_eq!(uart.read(5), 0x60);
}

#[test]
fn loopback_fifo_is_ordered_bounded_and_private() {
    let mut driver = Uart::new();
    let mut application = Uart::new();
    driver.write(4, 0x1a);
    driver.write(2, 1);
    driver.write(1, 1);
    assert_eq!(driver.read(6), 0x90);
    for byte in 0..20 {
        assert_eq!(driver.write(0, byte), None);
    }
    assert!(driver.interrupts_pending());
    assert_eq!(driver.read(2), 0xc4);
    assert_eq!(application.read(5), 0x60);
    for byte in 0..16 {
        assert_eq!(driver.read(0), byte);
    }
    assert!(!driver.interrupts_pending());
    assert_eq!(driver.read(5), 0x60);
}

#[test]
fn external_receive_fills_one_byte_and_signals_the_guest() {
    let mut uart = Uart::new();
    uart.write(1, 1);
    assert!(uart.can_receive_external());
    uart.receive_external(b'a');
    assert!(!uart.can_receive_external());
    uart.receive_external(b'b');
    assert_eq!(uart.read(5), 0x61);
    assert!(uart.interrupts_pending());
    assert_eq!(uart.read(2), 0x04);
    assert_eq!(uart.read(0), b'a');
    assert!(uart.can_receive_external());
    assert!(!uart.interrupts_pending());
    assert_eq!(uart.read(5), 0x60);
}

#[test]
fn external_receive_fifo_stops_at_capacity_and_resumes_in_order() {
    let mut uart = Uart::new();
    uart.write(2, 1);
    for byte in 0..16 {
        assert!(uart.can_receive_external());
        uart.receive_external(byte);
    }
    assert!(!uart.can_receive_external());
    uart.receive_external(0xff);
    assert_eq!(uart.read(0), 0);
    assert!(uart.can_receive_external());
    uart.receive_external(16);
    assert!(!uart.can_receive_external());
    for byte in 1..=16 {
        assert_eq!(uart.read(0), byte);
    }
    assert!(uart.can_receive_external());
}

#[test]
fn loopback_excludes_external_bytes_even_with_room_to_receive() {
    let mut uart = Uart::new();
    uart.write(2, 1);
    uart.write(4, 0x10);
    assert!(!uart.can_receive_external());
    uart.receive_external(b'a');
    assert_eq!(uart.read(5), 0x60);
    assert_eq!(uart.write(0, b'b'), None);
    uart.write(4, 0);
    assert!(uart.can_receive_external());
    uart.receive_external(b'c');
    assert_eq!(uart.read(0), b'b');
    assert_eq!(uart.read(0), b'c');
    assert_eq!(uart.read(5), 0x60);
}
