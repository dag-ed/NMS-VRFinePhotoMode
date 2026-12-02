use std::{io, ops::Range};

use sha2::{Digest, Sha256};

#[cfg(test)]
mod tests;

const SECTION_HEADER: usize = 40;
const DIRECTORY_TABLE: usize = 112;
const SECTION_LIMIT: usize = 96;

struct Section {
    header: usize,
    rva: usize,
    raw: Range<usize>,
}

fn invalid() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "Unsupported Windows image layout",
    )
}

fn word<const N: usize>(bytes: &[u8], at: usize) -> io::Result<[u8; N]> {
    bytes
        .get(at..at.checked_add(N).ok_or_else(invalid)?)
        .and_then(|part| part.try_into().ok())
        .ok_or_else(invalid)
}

fn u16_at(bytes: &[u8], at: usize) -> io::Result<usize> {
    Ok(usize::from(u16::from_le_bytes(word(bytes, at)?)))
}

fn u32_at(bytes: &[u8], at: usize) -> io::Result<usize> {
    Ok(u32::from_le_bytes(word(bytes, at)?) as usize)
}

fn raw_range(sections: &[Section], rva: usize, size: usize) -> io::Result<Range<usize>> {
    for section in sections {
        if let Some(offset) = rva.checked_sub(section.rva)
            && offset < section.raw.len()
            && size <= section.raw.len() - offset
        {
            let start = section.raw.start + offset;
            return Ok(start..start + size);
        }
    }
    Err(invalid())
}

fn directory(
    bytes: &[u8],
    optional: usize,
    sections: &[Section],
    index: usize,
) -> io::Result<Option<Range<usize>>> {
    let field = optional + DIRECTORY_TABLE + index * 8;
    match (u32_at(bytes, field)?, u32_at(bytes, field + 4)?) {
        (0, 0) => Ok(None),
        (0, _) | (_, 0) => Err(invalid()),
        (rva, size) => raw_range(sections, rva, size).map(Some),
    }
}

/// Normalizes only raw file packing and Windows DIR64 rebasing. Virtual
/// addresses relative to the image, code bytes and all other data must match.
pub(super) fn fingerprint(mut bytes: Vec<u8>) -> io::Result<[u8; 32]> {
    if word::<2>(&bytes, 0)? != *b"MZ" {
        return Err(invalid());
    }
    let pe = u32_at(&bytes, 0x3c)?;
    if word::<4>(&bytes, pe)? != *b"PE\0\0" || u16_at(&bytes, pe + 4)? != 0x8664 {
        return Err(invalid());
    }
    let count = u16_at(&bytes, pe + 6)?;
    let optional_size = u16_at(&bytes, pe + 20)?;
    let optional = pe + 24;
    let table_start = optional + optional_size;
    let headers = u32_at(&bytes, optional + 60)?;
    let alignment = u32_at(&bytes, optional + 36)?;
    if !(1..=SECTION_LIMIT).contains(&count)
        || optional_size != DIRECTORY_TABLE + 16 * 8
        || u16_at(&bytes, optional)? != 0x20b
        || u32_at(&bytes, optional + 108)? != 16
        || !(0x200..=0x10000).contains(&alignment)
        || !alignment.is_power_of_two()
        || table_start + count * SECTION_HEADER > headers
        || headers > bytes.len()
        || word::<8>(&bytes, pe + 12)? != [0; 8] // COFF symbols use raw file offsets
        || word::<8>(&bytes, optional + DIRECTORY_TABLE + 4 * 8)? != [0; 8]
    // certificate table
    {
        return Err(invalid());
    }
    let mut sections = Vec::with_capacity(count);
    let mut virtual_end = headers;
    let image_size = u32_at(&bytes, optional + 56)?;
    for index in 0..count {
        let header = table_start + index * SECTION_HEADER;
        let rva = u32_at(&bytes, header + 12)?;
        let size = u32_at(&bytes, header + 16)?;
        let start = u32_at(&bytes, header + 20)?;
        let span = size.max(u32_at(&bytes, header + 8)?);
        if rva < virtual_end
            || rva.checked_add(span).is_none_or(|end| end > image_size)
            || word::<12>(&bytes, header + 24)? != [0; 12]
            || (size != 0
                && (start < headers || start % alignment != 0 || start + size > bytes.len()))
            || (size == 0 && start != 0)
        {
            return Err(invalid());
        }
        virtual_end = rva + span;
        sections.push(Section {
            header,
            rva,
            raw: start..start + size,
        });
    }
    let mut raw: Vec<_> = sections.iter().filter(|s| !s.raw.is_empty()).collect();
    raw.sort_unstable_by_key(|s| s.raw.start);
    let mut cursor = headers;
    for section in raw {
        if section.raw.start < cursor
            || bytes[cursor..section.raw.start]
                .iter()
                .any(|&byte| byte != 0)
        {
            return Err(invalid());
        }
        cursor = section.raw.end;
    }
    if cursor != bytes.len() {
        return Err(invalid()); // preserve the effects of any file overlay
    }

    if let Some(debug) = directory(&bytes, optional, &sections, 6)? {
        const RECORD: usize = 28;
        if debug.len() % RECORD != 0 {
            return Err(invalid());
        }
        for entry in debug.step_by(RECORD) {
            let size = u32_at(&bytes, entry + 16)?;
            let rva = u32_at(&bytes, entry + 20)?;
            let pointer = u32_at(&bytes, entry + 24)?;
            if (size, rva, pointer) == (0, 0, 0) {
                continue;
            }
            if raw_range(&sections, rva, size)?.start != pointer {
                return Err(invalid());
            }
            bytes[entry + 24..entry + 28].fill(0);
        }
    }

    let image_base = u64::from_le_bytes(word(&bytes, optional + 24)?);
    if image_base == 0
        || image_base & 0xffff != 0
        || image_base
            .checked_add(image_size as u64)
            .is_none_or(|end| end > (1u64 << 47))
    {
        return Err(invalid());
    }
    if let Some(relocations) = directory(&bytes, optional, &sections, 5)? {
        normalize_relocations(&mut bytes, &sections, relocations, image_base, image_size)?;
        bytes[optional + 24..optional + 32].fill(0);
    }
    bytes[optional + 64..optional + 68].fill(0); // PE checksum
    let mut digest = Sha256::new();
    for section in &sections {
        bytes[section.header + 20..section.header + 24].fill(0);
    }
    digest.update(&bytes[..headers]);
    for section in sections {
        digest.update(&bytes[section.raw]);
    }
    Ok(digest.finalize().into())
}

fn normalize_relocations(
    bytes: &mut [u8],
    sections: &[Section],
    directory: Range<usize>,
    base: u64,
    image_size: usize,
) -> io::Result<()> {
    let mut block = directory.start;
    let mut previous_rva = 0;
    while block < directory.end {
        let page = u32_at(bytes, block)?;
        let size = u32_at(bytes, block + 4)?;
        if size < 8 || size % 4 != 0 || block + size > directory.end || page % 4096 != 0 {
            return Err(invalid());
        }
        for entry in (block + 8..block + size).step_by(2) {
            let field = u16_at(bytes, entry)?;
            if field >> 12 == 0 {
                continue; // IMAGE_REL_BASED_ABSOLUTE padding
            }
            let rva = page + (field & 0xfff);
            if field >> 12 != 10 || rva < previous_rva {
                return Err(invalid());
            }
            previous_rva = rva + 8;
            let field = raw_range(sections, rva, 8)?;
            if field.start < directory.end && directory.start < field.end {
                return Err(invalid());
            }
            let address = u64::from_le_bytes(word(bytes, field.start)?);
            let normalized = address
                .checked_sub(base)
                .filter(|&offset| offset < image_size as u64)
                .ok_or_else(invalid)?;
            bytes[field].copy_from_slice(&normalized.to_le_bytes());
        }
        block += size;
    }
    Ok(())
}
