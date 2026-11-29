#[derive(Debug, PartialEq, Eq)]
pub struct Access {
    pub write: bool,
    pub width: u8,
    pub register: u8,
    pub high_byte: bool,
    pub length: u8,
    pub immediate: Option<u8>,
}

pub fn decode(instruction: &[u8]) -> Option<Access> {
    let mut length = 0;
    let mut operand_size = 4;
    let mut rex = None;
    if instruction.get(length) == Some(&0x66) {
        length += 1;
        operand_size = 2;
    }
    if let Some(prefix @ 0x40..=0x4f) = instruction.get(length).copied() {
        rex = Some(prefix);
        length += 1;
    }
    let opcode = *instruction.get(length)?;
    let (write, width) = match opcode {
        0x88 | 0xc6 => (true, 1),
        0x8a => (false, 1),
        0x89 if rex.unwrap_or(0) & 8 == 0 => (true, operand_size),
        0x8b if rex.unwrap_or(0) & 8 == 0 => (false, operand_size),
        _ => return None,
    };
    let modrm = *instruction.get(length + 1)?;
    if opcode == 0xc6 && modrm & 0x38 != 0 {
        return None;
    }
    length += 2;
    let mode = modrm >> 6;
    let base = modrm & 7;
    if mode == 3 {
        return None;
    }
    let has_sib = base == 4;
    let sib_base = if has_sib {
        length += 1;
        *instruction.get(length - 1)? & 7
    } else {
        base
    };
    length += match mode {
        0 if sib_base == 5 => 4,
        1 => 1,
        2 => 4,
        _ => 0,
    };
    instruction.get(length - 1)?;
    let immediate = if opcode == 0xc6 {
        let immediate = *instruction.get(length)?;
        length += 1;
        Some(immediate)
    } else {
        None
    };

    let encoded_register = (modrm >> 3) & 7;
    let high_byte = width == 1 && rex.is_none() && encoded_register >= 4;
    let register = if high_byte {
        encoded_register - 4
    } else {
        encoded_register | ((rex.unwrap_or(0) & 4) << 1)
    };
    Some(Access {
        write,
        width,
        register,
        high_byte,
        length: length as u8,
        immediate,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_linux_register_accesses_and_displacements() {
        let read = decode(&[0x44, 0x8b, 0xa0, 0x38, 0, 0, 0]).unwrap();
        assert_eq!((read.width, read.register, read.length), (4, 12, 7));
        assert!(!read.write && !read.high_byte);
        let write = decode(&[0x66, 0x44, 0x89, 0x5c, 0x48, 0xf0]).unwrap();
        assert_eq!((write.width, write.register, write.length), (2, 11, 6));
        assert!(write.write && !write.high_byte);
    }

    #[test]
    fn recognizes_high_bytes_and_rip_relative_accesses() {
        let read = decode(&[0x8a, 0x25, 0x38, 0, 0, 0]).unwrap();
        assert_eq!((read.width, read.register, read.length), (1, 0, 6));
        assert!(!read.write && read.high_byte);
        let read = decode(&[0x40, 0x8a, 0x20]).unwrap();
        assert_eq!((read.width, read.register, read.length), (1, 4, 3));
        assert!(!read.write && !read.high_byte);
    }

    #[test]
    fn rejects_non_mmio_instructions_and_truncated_accesses() {
        assert_eq!(decode(&[0x89, 0xc0]), None);
        assert_eq!(decode(&[0x48, 0x8b, 0x00]), None);
        assert_eq!(decode(&[0x89, 0x04]), None);
        assert_eq!(decode(&[0x8b, 0x05, 0, 0]), None);
    }

    #[test]
    fn decodes_cfi_immediate_byte_stores_without_reusing_a_register() {
        let clear = decode(&[0xc6, 0x03, 0x50]).unwrap();
        assert!(clear.write);
        assert_eq!(
            (clear.width, clear.length, clear.immediate),
            (1, 3, Some(0x50))
        );
        let erase = decode(&[0x41, 0xc6, 0x84, 0x24, 0x10, 0, 0, 0, 0xd0]).unwrap();
        assert_eq!(
            (erase.width, erase.length, erase.immediate),
            (1, 9, Some(0xd0))
        );
        assert_eq!(decode(&[0xc6, 0x03]), None);
        assert_eq!(decode(&[0xc6, 0x0b, 0x50]), None);
        assert_eq!(decode(&[0xc6, 0xc3, 0x50]), None);
    }
}
