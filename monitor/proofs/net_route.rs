#[path = "../src/svm/net_link/route.rs"]
mod route;

#[kani::proof]
fn application_ports_only_forward_valid_ethernet_to_the_driver() {
    let source: usize = kani::any();
    let target: usize = kani::any();
    let length: usize = kani::any();
    let frame: [u8; 14] = kani::any();
    kani::assume(source < 3 && target < 3 && length <= frame.len());

    let link_exists = matches!((source, target), (0, 1 | 2) | (1 | 2, 0));
    let sender = [2, 0, 0, 0, 0, (source + 1) as u8];
    let receiver = [2, 0, 0, 0, 0, (target + 1) as u8];
    let permitted = link_exists
        && length == 14
        && (source == 0 || frame[6..12] == sender)
        && (frame[0] % 2 == 1 || frame[..6] == receiver);
    assert_eq!(
        route::delivers(source, target, &frame[..length], true),
        permitted
    );
}
