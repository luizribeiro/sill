use crate::memory::{DUAL_GUEST_END, GUEST_END, GuestRole};

pub fn roles(arguments: &[u8]) -> &'static [GuestRole] {
    if has_argument(arguments, b"sill.dual") {
        &[GuestRole::Driver, GuestRole::Application]
    } else {
        &[GuestRole::Single]
    }
}

pub fn has_argument(arguments: &[u8], name: &[u8]) -> bool {
    arguments
        .split(|byte| byte.is_ascii_whitespace())
        .any(|argument| argument == name)
}

pub fn guest_ram_end(roles: &[GuestRole]) -> usize {
    if roles.contains(&GuestRole::Application) {
        DUAL_GUEST_END
    } else {
        GUEST_END
    }
}
