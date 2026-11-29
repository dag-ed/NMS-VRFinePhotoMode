use std::{
    collections::HashMap,
    fs::File,
    io::{self, BufReader, Read, Seek, SeekFrom},
    path::Path,
};

use super::invalid;
use ruzstd::decoding::StreamingDecoder;

const CHUNK: u64 = 0x10000;
const DATA_LIMIT: u64 = 32 * 1024 * 1024;
const MAX_ENTRIES: u64 = 1_000_000;

#[derive(Clone, Copy)]
struct Region {
    offset: u64,
    size: u64,
}

pub struct Archive {
    input: BufReader<File>,
    length: u64,
    data_offset: u64,
    compressed: bool,
    chunks: Vec<Region>,
    files: HashMap<String, Region>,
    cached: Option<(usize, Vec<u8>)>,
}

impl Archive {
    pub fn open(path: &Path) -> io::Result<Self> {
        let file = File::open(path)?;
        let length = file.metadata()?.len();
        let mut input = BufReader::new(file);
        let mut header = [0; 48];
        input.read_exact(&mut header)?;
        if !header.starts_with(b"HGPAK") || word(&header, 8) != 2 || header[32] > 1 {
            return Err(invalid("Unsupported HGPAK header"));
        }
        let file_count = word(&header, 16);
        let chunk_count = word(&header, 24);
        let compressed = header[32] != 0;
        let data_offset = word(&header, 40);
        if !(1..=MAX_ENTRIES).contains(&file_count)
            || chunk_count > MAX_ENTRIES
            || 48 + 32 * file_count + if compressed { 8 * chunk_count } else { 0 } > data_offset
            || data_offset > length
        {
            return Err(invalid("Invalid HGPAK index dimensions"));
        }
        let mut entries = Vec::with_capacity(file_count as usize);
        for _ in 0..file_count {
            let mut entry = [0; 32];
            input.read_exact(&mut entry)?;
            entries.push(Region {
                offset: word(&entry, 16),
                size: word(&entry, 24),
            });
        }
        let mut next = data_offset;
        let mut chunks = Vec::with_capacity(if compressed { chunk_count as usize } else { 0 });
        if compressed {
            for _ in 0..chunk_count {
                let mut value = [0; 8];
                input.read_exact(&mut value)?;
                let size = u64::from_le_bytes(value);
                if !(1..=CHUNK * 2).contains(&size) || next.saturating_add(size) > length {
                    return Err(invalid("Invalid HGPAK chunk"));
                }
                chunks.push(Region { offset: next, size });
                next += size.next_multiple_of(16);
            }
        }
        let mut archive = Self {
            input,
            length,
            data_offset,
            compressed,
            chunks,
            files: HashMap::new(),
            cached: None,
        };
        // The first payload contains one file name per following index entry.
        let manifest = archive.region(Region {
            offset: data_offset,
            size: entries[0].size,
        })?;
        let manifest = std::str::from_utf8(&manifest)
            .map_err(io::Error::other)?
            .trim_end_matches(['\r', '\n']);
        let names: Vec<_> = if manifest.is_empty() {
            Vec::new()
        } else {
            manifest.split("\r\n").collect()
        };
        if names.len() != entries.len() - 1 {
            return Err(invalid("HGPAK file names do not match the index"));
        }
        for (name, region) in names.into_iter().zip(entries.into_iter().skip(1)) {
            if archive
                .files
                .insert(name.to_ascii_lowercase(), region)
                .is_some()
            {
                return Err(invalid("Duplicate HGPAK file name"));
            }
        }
        Ok(archive)
    }

    pub fn read(&mut self, path: &str) -> io::Result<Vec<u8>> {
        let region = *self.files.get(&path.to_ascii_lowercase()).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                format!("Missing HGPAK asset: {path}"),
            )
        })?;
        self.region(region)
    }

    fn region(&mut self, region: Region) -> io::Result<Vec<u8>> {
        let start = region
            .offset
            .checked_sub(self.data_offset)
            .ok_or_else(|| invalid("HGPAK offset precedes data"))?;
        let end = start
            .checked_add(region.size)
            .ok_or_else(|| invalid("HGPAK offset overflow"))?;
        if region.size > DATA_LIMIT {
            return Err(invalid("HGPAK asset exceeds expected extraction limit"));
        }
        if !self.compressed {
            if end > self.length - self.data_offset {
                return Err(invalid("HGPAK asset exceeds archive length"));
            }
            return self.read_bytes(region);
        }
        if end > self.chunks.len() as u64 * CHUNK {
            return Err(invalid("HGPAK asset exceeds chunk index"));
        }
        let mut result = Vec::with_capacity(region.size as usize);
        let mut current = start;
        while current < end {
            let chunk = self.decode_chunk((current / CHUNK) as usize)?;
            let first = (current % CHUNK) as usize;
            let finish = (CHUNK - current % CHUNK).min(end - current) as usize + first;
            result.extend_from_slice(
                chunk
                    .get(first..finish)
                    .ok_or_else(|| invalid("Truncated HGPAK chunk"))?,
            );
            current += (finish - first) as u64;
        }
        Ok(result)
    }

    fn read_bytes(&mut self, region: Region) -> io::Result<Vec<u8>> {
        self.input.seek(SeekFrom::Start(region.offset))?;
        let mut bytes = vec![0; region.size as usize];
        self.input.read_exact(&mut bytes)?;
        Ok(bytes)
    }

    fn decode_chunk(&mut self, index: usize) -> io::Result<&[u8]> {
        if self
            .cached
            .as_ref()
            .is_none_or(|(previous, _)| *previous != index)
        {
            let bytes = self.read_bytes(self.chunks[index])?;
            let decoded = if bytes.starts_with(&[0x28, 0xb5, 0x2f, 0xfd]) {
                let mut decoded = Vec::new();
                StreamingDecoder::new_with_max_window_size(&bytes[..], CHUNK)
                    .map_err(io::Error::other)?
                    .take(CHUNK + 1)
                    .read_to_end(&mut decoded)?;
                if decoded.len() as u64 > CHUNK {
                    return Err(invalid("Oversized HGPAK chunk"));
                }
                decoded
            } else if bytes.len() as u64 == CHUNK {
                bytes
            } else {
                return Err(invalid("Unsupported HGPAK compression"));
            };
            self.cached = Some((index, decoded));
        }
        Ok(&self.cached.as_ref().unwrap().1)
    }
}

fn word(bytes: &[u8], offset: usize) -> u64 {
    u64::from_le_bytes(bytes[offset..offset + 8].try_into().unwrap())
}
