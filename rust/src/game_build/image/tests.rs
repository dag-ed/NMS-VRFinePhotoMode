use super::*;

fn put(bytes: &mut [u8], at: usize, value: impl AsRef<[u8]>) {
    let value = value.as_ref();
    bytes[at..at + value.len()].copy_from_slice(value);
}

fn image(raw: usize, base: u64) -> Vec<u8> {
    let mut bytes = vec![0; raw + 0x400];
    put(&mut bytes, 0, b"MZ");
    put(&mut bytes, 0x3c, 0x80u32.to_le_bytes());
    put(&mut bytes, 0x80, b"PE\0\0");
    put(&mut bytes, 0x84, 0x8664u16.to_le_bytes());
    put(&mut bytes, 0x86, 2u16.to_le_bytes());
    put(&mut bytes, 0x94, 0xf0u16.to_le_bytes());
    let optional = 0x98;
    put(&mut bytes, optional, 0x20bu16.to_le_bytes());
    put(&mut bytes, optional + 16, 0x1000u32.to_le_bytes());
    put(&mut bytes, optional + 24, base.to_le_bytes());
    put(&mut bytes, optional + 32, 0x1000u32.to_le_bytes());
    put(&mut bytes, optional + 36, 0x200u32.to_le_bytes());
    put(&mut bytes, optional + 56, 0x3000u32.to_le_bytes());
    put(&mut bytes, optional + 60, 0x200u32.to_le_bytes());
    put(&mut bytes, optional + 108, 16u32.to_le_bytes());
    put(&mut bytes, optional + 112 + 5 * 8, 0x2000u32.to_le_bytes());
    put(&mut bytes, optional + 116 + 5 * 8, 12u32.to_le_bytes());
    let mut section = |index: usize, name: &[u8], rva, file: usize, flags| {
        let start = optional + 0xf0 + index * 40;
        put(&mut bytes, start, name);
        put(&mut bytes, start + 8, 0x200u32.to_le_bytes());
        put(&mut bytes, start + 12, u32::to_le_bytes(rva));
        put(&mut bytes, start + 16, 0x200u32.to_le_bytes());
        put(&mut bytes, start + 20, (file as u32).to_le_bytes());
        put(&mut bytes, start + 36, u32::to_le_bytes(flags));
    };
    section(0, b".text", 0x1000, raw, 0x60000020);
    section(1, b".reloc", 0x2000, raw + 0x200, 0x42000040);
    put(&mut bytes, raw, [0x48, 0xb8]);
    put(&mut bytes, raw + 2, (base + 0x1010).to_le_bytes());
    bytes[raw + 10] = 0xc3;
    put(&mut bytes, raw + 0x200, 0x1000u32.to_le_bytes());
    put(&mut bytes, raw + 0x204, 12u32.to_le_bytes());
    put(&mut bytes, raw + 0x208, 0xa002u16.to_le_bytes());
    bytes
}

#[test]
fn recognizes_raw_repacking_and_a_verified_pe_rebase() {
    let reference = image(0x200, 0x140000000);
    let moved = image(0x600, 0x150000000);
    let expected = fingerprint(reference).unwrap();
    assert_eq!(fingerprint(moved).unwrap(), expected);
}

#[test]
fn refuses_changed_code_data_or_rva_and_corrupt_relocations() {
    let original = image(0x200, 0x140000000);
    let expected = fingerprint(original.clone()).unwrap();
    for address in [0x200, 0x204, 0x20a, 0x338] {
        let mut changed = original.clone();
        changed[address] ^= 1;
        assert_ne!(fingerprint(changed).ok(), Some(expected));
    }
    let mut changed = original.clone();
    changed[0x409] = 0xf0;
    assert!(fingerprint(changed).is_err());
    let mut changed = original;
    changed.extend_from_slice(b"unexpected overlay");
    assert!(fingerprint(changed).is_err());
}

#[test]
fn fails_on_truncated_overlapping_or_nonzero_padding() {
    let mut truncated = image(0x200, 0x140000000);
    truncated.truncate(0x405);
    assert!(fingerprint(truncated).is_err());
    let mut overlapping = image(0x200, 0x140000000);
    put(
        &mut overlapping,
        0x98 + 0xf0 + 40 + 20,
        0x200u32.to_le_bytes(),
    );
    assert!(fingerprint(overlapping).is_err());
    let mut extra = image(0x600, 0x140000000);
    extra[0x300] = 7;
    assert!(fingerprint(extra).is_err());
}

#[test]
#[ignore = "requires the supported game executable"]
fn verifies_the_reference_layout() {
    let path = std::env::var_os("NMSVR_TEST_EXE").unwrap();
    let digest = fingerprint(std::fs::read(path).unwrap()).unwrap();
    assert_eq!(digest, super::super::compatibility::REFERENCE_LAYOUT);
}
