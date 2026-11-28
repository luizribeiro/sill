use crate::memory::{DUAL_GUEST_END, GUEST_END, GuestRole};

pub fn roles(arguments: &[u8]) -> &'static [GuestRole] {
    if arguments
        .split(|byte| byte.is_ascii_whitespace())
        .any(|argument| argument == b"sill.dual")
    {
        &[GuestRole::Driver, GuestRole::Application]
    } else {
        &[GuestRole::Single]
    }
}

pub fn guest_ram_end(roles: &[GuestRole]) -> usize {
    if roles.contains(&GuestRole::Application) {
        DUAL_GUEST_END
    } else {
        GUEST_END
    }
}
