use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use crate::error::{Tq2Error, Tq2Result};

const UTOC_MAGIC: &[u8; 16] = b"-==--==--==--==-";
const DIR_NONE: u32 = 0xFFFF_FFFF;

#[derive(Debug, Clone, Copy)]
struct ChunkOffsetLength {
    offset: u64,
    length: u64,
}

#[derive(Debug, Clone, Copy)]
struct CompressionBlockEntry {
    offset: u64,
    compressed_size: u32,
    uncompressed_size: u32,
    compression_method_index: u8,
}

pub struct IoStoreArchive {
    ucas_path: PathBuf,
    compression_block_size: u32,
    compression_methods: Vec<String>,
    chunk_offsets: Vec<ChunkOffsetLength>,
    compression_blocks: Vec<CompressionBlockEntry>,
    files_by_lower_path: HashMap<String, (String, u32)>,
}

impl IoStoreArchive {
    pub fn open_from_install(install_dir: &Path) -> Tq2Result<Self> {
        let paks = install_dir.join("TQ2").join("Content").join("Paks");
        Self::open(&paks.join("TQ2-Windows.utoc"), &paks.join("TQ2-Windows.ucas"))
    }

    pub fn open(utoc_path: &Path, ucas_path: &Path) -> Tq2Result<Self> {
        let data = fs::read(utoc_path)?;
        if data.len() < 144 || &data[0..16] != UTOC_MAGIC {
            return Err(Tq2Error::InvalidGvas("Invalid .utoc magic header".into()));
        }

        let header_size = read_u32_le(&data, 20) as usize;
        let entry_count = read_u32_le(&data, 24) as usize;
        let comp_block_count = read_u32_le(&data, 28) as usize;
        let comp_block_entry_size = read_u32_le(&data, 32) as usize;
        let comp_method_count = read_u32_le(&data, 36) as usize;
        let comp_method_name_len = read_u32_le(&data, 40) as usize;
        let compression_block_size = read_u32_le(&data, 44);
        let dir_index_size = read_u32_le(&data, 48) as usize;
        let container_flags = data[80];
        let ph_seeds_count = read_u32_le(&data, 84) as usize;
        let no_ph_count = read_u32_le(&data, 96) as usize;

        if (container_flags & 0x02) != 0 {
            return Err(Tq2Error::InvalidGvas(
                "Encrypted IoStore containers are not supported".into(),
            ));
        }

        let mut off = header_size;
        off += entry_count * 12; // ChunkIds

        let mut chunk_offsets = Vec::with_capacity(entry_count);
        for _ in 0..entry_count {
            let offset = read_u40_be(&data[off..off + 5]);
            let length = read_u40_be(&data[off + 5..off + 10]);
            chunk_offsets.push(ChunkOffsetLength { offset, length });
            off += 10;
        }

        off += ph_seeds_count * 4;
        off += no_ph_count * 4;

        let mut compression_blocks = Vec::with_capacity(comp_block_count);
        for _ in 0..comp_block_count {
            let raw = &data[off..off + comp_block_entry_size];
            // FIoStoreTocCompressedBlockEntry (12 bytes):
            // 5 bytes offset (LE), 3 bytes compressed_size (LE), 3 bytes uncompressed_size (LE), 1 byte method index.
            let offset = read_u40_le(&raw[0..5]);
            let compressed_size = read_u24_le(&raw[5..8]);
            let uncompressed_size = read_u24_le(&raw[8..11]);
            let compression_method_index = raw[11];
            compression_blocks.push(CompressionBlockEntry {
                offset,
                compressed_size,
                uncompressed_size,
                compression_method_index,
            });
            off += comp_block_entry_size;
        }

        let mut compression_methods = Vec::with_capacity(comp_method_count);
        for _ in 0..comp_method_count {
            let raw = &data[off..off + comp_method_name_len];
            let end = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
            compression_methods.push(String::from_utf8_lossy(&raw[..end]).into_owned());
            off += comp_method_name_len;
        }

        let dir_slice = &data[off..off + dir_index_size];
        let files_by_lower_path = parse_directory_index(dir_slice)?;

        Ok(Self {
            ucas_path: ucas_path.to_path_buf(),
            compression_block_size,
            compression_methods,
            chunk_offsets,
            compression_blocks,
            files_by_lower_path,
        })
    }

    pub fn file_count(&self) -> usize {
        self.files_by_lower_path.len()
    }

    pub fn find_paths_matching(&self, predicate: impl Fn(&str) -> bool) -> Vec<String> {
        let mut out: Vec<String> = self
            .files_by_lower_path
            .values()
            .filter(|(p, _)| predicate(p))
            .map(|(p, _)| p.clone())
            .collect();
        out.sort();
        out
    }

    pub fn read_file_by_path(&self, virtual_path: &str) -> Tq2Result<Vec<u8>> {
        let key = virtual_path.replace('\\', "/").to_ascii_lowercase();
        let (_, chunk_idx) = self
            .files_by_lower_path
            .get(&key)
            .ok_or_else(|| Tq2Error::MissingSection(format!("IoStore asset not found: {virtual_path}")))?;
        self.read_chunk(*chunk_idx as usize)
    }

    pub fn read_chunk(&self, chunk_index: usize) -> Tq2Result<Vec<u8>> {
        let entry = self
            .chunk_offsets
            .get(chunk_index)
            .ok_or_else(|| Tq2Error::Validation(format!("Invalid chunk index {chunk_index}")))?;

        let block_size = self.compression_block_size as u64;
        let first_block = (entry.offset / block_size) as usize;
        let last_block = ((entry.offset + entry.length.saturating_sub(1)) / block_size) as usize;
        let offset_in_first = (entry.offset % block_size) as usize;

        let mut file = File::open(&self.ucas_path)?;
        let mut assembled = Vec::with_capacity(entry.length as usize + offset_in_first);
        let mut extractor = oozextract::Extractor::new();

        for b_idx in first_block..=last_block {
            let blk = self.compression_blocks.get(b_idx).ok_or_else(|| {
                Tq2Error::InvalidGvas(format!("Compression block {b_idx} out of bounds"))
            })?;
            file.seek(SeekFrom::Start(blk.offset))?;
            let mut comp_buf = vec![0u8; blk.compressed_size as usize];
            file.read_exact(&mut comp_buf)?;

            if blk.compression_method_index == 0 {
                assembled.extend_from_slice(&comp_buf);
            } else {
                let method = self
                    .compression_methods
                    .get((blk.compression_method_index - 1) as usize)
                    .map(String::as_str)
                    .unwrap_or("");
                if method.eq_ignore_ascii_case("Oodle") {
                    let mut out_buf = vec![0u8; blk.uncompressed_size as usize];
                    extractor
                        .read_from_slice(&comp_buf, &mut out_buf)
                        .map_err(|e| {
                            Tq2Error::InvalidGvas(format!(
                                "Oodle decompress failed on block {b_idx}: {e:?}"
                            ))
                        })?;
                    assembled.extend_from_slice(&out_buf);
                } else {
                    return Err(Tq2Error::InvalidGvas(format!(
                        "Unsupported IoStore compression method: {method}"
                    )));
                }
            }
        }

        let end = (offset_in_first + entry.length as usize).min(assembled.len());
        Ok(assembled[offset_in_first..end].to_vec())
    }
}

fn parse_directory_index(d: &[u8]) -> Tq2Result<HashMap<String, (String, u32)>> {
    let mut off = 0usize;
    let (_mount, next) = read_fstring(d, off)?;
    off = next;

    let dir_count = read_u32_le(d, off) as usize;
    off += 4;
    let mut dirs = Vec::with_capacity(dir_count);
    for _ in 0..dir_count {
        dirs.push((
            read_u32_le(d, off),
            read_u32_le(d, off + 4),
            read_u32_le(d, off + 8),
            read_u32_le(d, off + 12),
        ));
        off += 16;
    }

    let file_count = read_u32_le(d, off) as usize;
    off += 4;
    let mut files = Vec::with_capacity(file_count);
    for _ in 0..file_count {
        files.push((
            read_u32_le(d, off),
            read_u32_le(d, off + 4),
            read_u32_le(d, off + 8),
        ));
        off += 12;
    }

    let str_count = read_u32_le(d, off) as usize;
    off += 4;
    let mut strings = Vec::with_capacity(str_count);
    for _ in 0..str_count {
        let (s, next) = read_fstring(d, off)?;
        strings.push(s);
        off = next;
    }

    let mut map = HashMap::with_capacity(file_count);
    if !dirs.is_empty() {
        walk_dir_tree(0, "", &dirs, &files, &strings, &mut map);
    }
    Ok(map)
}

fn walk_dir_tree(
    dir_idx: usize,
    prefix: &str,
    dirs: &[(u32, u32, u32, u32)],
    files: &[(u32, u32, u32)],
    strings: &[String],
    out: &mut HashMap<String, (String, u32)>,
) {
    let (name_idx, first_child, _, first_file) = dirs[dir_idx];
    let cur = if name_idx == DIR_NONE {
        prefix.to_string()
    } else {
        format!("{prefix}{}/", strings[name_idx as usize])
    };

    let mut fi = first_file;
    while fi != DIR_NONE {
        let (fn_idx, next_f, chunk_idx) = files[fi as usize];
        let full = format!("{cur}{}", strings[fn_idx as usize]);
        out.insert(full.to_ascii_lowercase(), (full, chunk_idx));
        fi = next_f;
    }

    let mut ci = first_child;
    while ci != DIR_NONE {
        let next_sib = dirs[ci as usize].2;
        walk_dir_tree(ci as usize, &cur, dirs, files, strings, out);
        ci = next_sib;
    }
}

fn read_u32_le(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}

fn read_u24_le(b: &[u8]) -> u32 {
    u32::from(b[0]) | (u32::from(b[1]) << 8) | (u32::from(b[2]) << 16)
}

fn read_u40_le(b: &[u8]) -> u64 {
    u64::from(b[0])
        | (u64::from(b[1]) << 8)
        | (u64::from(b[2]) << 16)
        | (u64::from(b[3]) << 24)
        | (u64::from(b[4]) << 32)
}

fn read_u40_be(b: &[u8]) -> u64 {
    (u64::from(b[0]) << 32)
        | (u64::from(b[1]) << 24)
        | (u64::from(b[2]) << 16)
        | (u64::from(b[3]) << 8)
        | u64::from(b[4])
}

fn read_fstring(b: &[u8], off: usize) -> Tq2Result<(String, usize)> {
    let n = i32::from_le_bytes(b[off..off + 4].try_into().unwrap());
    let mut p = off + 4;
    if n == 0 {
        return Ok((String::new(), p));
    }
    if n > 0 {
        let len = n as usize;
        let slice = &b[p..p + len];
        let trimmed = slice.strip_suffix(&[0]).unwrap_or(slice);
        p += len;
        Ok((String::from_utf8_lossy(trimmed).into_owned(), p))
    } else {
        let cnt = n.unsigned_abs() as usize;
        let slice = &b[p..p + cnt * 2];
        let mut u16s = Vec::with_capacity(cnt);
        for ch in slice.chunks_exact(2) {
            u16s.push(u16::from_le_bytes([ch[0], ch[1]]));
        }
        if u16s.last() == Some(&0) {
            u16s.pop();
        }
        p += cnt * 2;
        Ok((String::from_utf16_lossy(&u16s), p))
    }
}
