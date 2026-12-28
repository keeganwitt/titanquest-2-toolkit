use std::cell::RefCell;
use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use fsbex::Bank;
use serde::{Deserialize, Serialize};

use crate::error::{Tq2Error, Tq2Result};

const FSB5_FREQ_TABLE: &[u32] = &[
    0, 8000, 11000, 11025, 16000, 22050, 24000, 32000, 44100, 48000,
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SoundtrackTrack {
    pub index: u32,
    pub raw_name: String,
    pub title: String,
    pub chapter: String,
    pub sample_rate: u32,
    pub channels: u8,
    pub duration_seconds: f64,
}

pub fn music_bank_path(install_dir: &Path) -> PathBuf {
    install_dir
        .join("TQ2")
        .join("Content")
        .join("FMOD")
        .join("Desktop")
        .join("music.bank")
}

pub fn list_soundtrack_tracks(install_dir: &Path) -> Tq2Result<Vec<SoundtrackTrack>> {
    let bank_path = music_bank_path(install_dir);
    if !bank_path.is_file() {
        return Ok(Vec::new());
    }
    let mut file = File::open(&bank_path)?;
    let fsb_offset = locate_fsb5_offset(&mut file)?;
    file.seek(SeekFrom::Start(fsb_offset))?;

    let mut hdr = [0u8; 60];
    file.read_exact(&mut hdr)?;
    if &hdr[0..4] != b"FSB5" {
        return Err(Tq2Error::InvalidGvas("Invalid FSB5 header in music.bank".into()));
    }
    let num_samples = u32::from_le_bytes(hdr[8..12].try_into().unwrap()) as usize;
    let shdr_size = u32::from_le_bytes(hdr[12..16].try_into().unwrap()) as usize;
    let name_size = u32::from_le_bytes(hdr[16..20].try_into().unwrap()) as usize;

    let mut shdrs = vec![0u8; shdr_size];
    file.read_exact(&mut shdrs)?;
    let mut names_buf = vec![0u8; name_size];
    if name_size > 0 {
        file.read_exact(&mut names_buf)?;
    }

    let names = parse_fsb5_name_table(&names_buf, num_samples);
    let mut tracks = Vec::with_capacity(num_samples);
    let mut off = 0usize;

    for idx in 0..num_samples {
        if off + 8 > shdrs.len() {
            break;
        }
        let val = u64::from_le_bytes(shdrs[off..off + 8].try_into().unwrap());
        off += 8;
        let mut has_next = (val & 1) != 0;
        let freq_idx = ((val >> 1) & 0xF) as usize;
        let ch_bits = ((val >> 5) & 0x3) as u8;
        let mut channels = match ch_bits {
            0 => 1,
            1 => 2,
            2 => 6,
            _ => 8,
        };
        let pcm_samples = ((val >> 34) & 0x3FFF_FFFF) as u32;
        let mut sample_rate = FSB5_FREQ_TABLE.get(freq_idx).copied().unwrap_or(48000);

        while has_next && off + 4 <= shdrs.len() {
            let chunk = u32::from_le_bytes(shdrs[off..off + 4].try_into().unwrap());
            off += 4;
            has_next = (chunk & 1) != 0;
            let csz = ((chunk >> 1) & 0x00FF_FFFF) as usize;
            let ctype = (chunk >> 25) & 0x7F;
            if off + csz > shdrs.len() {
                break;
            }
            let cdata = &shdrs[off..off + csz];
            off += csz;
            if ctype == 1 && !cdata.is_empty() {
                channels = cdata[0];
            } else if ctype == 2 && cdata.len() >= 4 {
                sample_rate = u32::from_le_bytes(cdata[0..4].try_into().unwrap());
            }
        }

        let raw_name = names
            .get(idx)
            .cloned()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| format!("track_{idx:02}"));
        let (chapter, title) = format_track_metadata(&raw_name);
        let duration_seconds = if sample_rate > 0 {
            f64::from(pcm_samples) / f64::from(sample_rate)
        } else {
            0.0
        };

        tracks.push(SoundtrackTrack {
            index: idx as u32,
            raw_name,
            title,
            chapter,
            sample_rate,
            channels,
            duration_seconds,
        });
    }

    tracks.sort_by(|a, b| a.chapter.cmp(&b.chapter).then(a.title.cmp(&b.title)));
    Ok(tracks)
}

struct FastSkipFsbReader {
    inner: BufReader<File>,
    fsb_offset: u64,
    header_end: u64,
    target_start: u64,
    virtual_pos: u64,
    seeked_to_target: bool,
}

impl Read for FastSkipFsbReader {
    fn read(&mut self, mut buf: &mut [u8]) -> std::io::Result<usize> {
        let mut total = 0;
        while !buf.is_empty() {
            if self.virtual_pos < self.header_end {
                let avail = (self.header_end - self.virtual_pos).min(buf.len() as u64) as usize;
                match self.inner.read(&mut buf[..avail]) {
                    Ok(0) => break,
                    Ok(n) => {
                        self.virtual_pos += n as u64;
                        total += n;
                        buf = &mut buf[n..];
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                    Err(e) => return Err(e),
                }
            } else if self.virtual_pos < self.target_start {
                let skip = (self.target_start - self.virtual_pos).min(buf.len() as u64) as usize;
                self.virtual_pos += skip as u64;
                total += skip;
                buf = &mut buf[skip..];
            } else {
                if !self.seeked_to_target {
                    self.inner
                        .seek(SeekFrom::Start(self.fsb_offset + self.virtual_pos))?;
                    self.seeked_to_target = true;
                }
                match self.inner.read(buf) {
                    Ok(0) => break,
                    Ok(n) => {
                        self.virtual_pos += n as u64;
                        total += n;
                        buf = &mut buf[n..];
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                    Err(e) => return Err(e),
                }
            }
        }
        Ok(total)
    }
}

const VORBIS_SETUP_6D39BF3E: &[u8] = include_bytes!("vorbis_setup_6d39bf3e.bin");

struct Fsb5TrackSpec {
    header_end: u64,
    data_offset: u64,
    data_size: u64,
    format: u32,
    sample_rate: u32,
    channels: u8,
    pcm_samples: u64,
    vorbis_crc32: Option<u32>,
}

fn locate_fsb5_track_spec(
    file: &mut File,
    fsb_offset: u64,
    track_index: u32,
) -> Tq2Result<Fsb5TrackSpec> {
    file.seek(SeekFrom::Start(fsb_offset))?;
    let mut hdr = [0u8; 60];
    file.read_exact(&mut hdr)?;
    if &hdr[0..4] != b"FSB5" {
        return Err(Tq2Error::InvalidGvas(
            "Invalid FSB5 header in music.bank".into(),
        ));
    }
    let version = u32::from_le_bytes(hdr[4..8].try_into().unwrap());
    let base_header_size: u64 = if version == 0 { 64 } else { 60 };
    let num_samples = u32::from_le_bytes(hdr[8..12].try_into().unwrap()) as usize;
    let shdr_size = u32::from_le_bytes(hdr[12..16].try_into().unwrap()) as usize;
    let name_size = u32::from_le_bytes(hdr[16..20].try_into().unwrap()) as usize;
    let total_data_size = u32::from_le_bytes(hdr[20..24].try_into().unwrap()) as u64;
    let format = u32::from_le_bytes(hdr[24..28].try_into().unwrap());

    let target = track_index as usize;
    if target >= num_samples {
        return Err(Tq2Error::Validation(format!(
            "Soundtrack track index {track_index} out of range"
        )));
    }

    if base_header_size > 60 {
        file.seek(SeekFrom::Start(fsb_offset + base_header_size))?;
    }
    let mut shdrs = vec![0u8; shdr_size];
    file.read_exact(&mut shdrs)?;

    let mut off = 0usize;
    let mut target_data_offset = 0u64;
    let mut next_data_offset = total_data_size;
    let mut sample_rate = 48000u32;
    let mut channels = 2u8;
    let mut pcm_samples = 0u64;
    let mut vorbis_crc32 = None;

    for idx in 0..num_samples {
        if off + 8 > shdrs.len() {
            return Err(Tq2Error::InvalidGvas(
                "Truncated FSB5 stream header table".into(),
            ));
        }
        let val = u64::from_le_bytes(shdrs[off..off + 8].try_into().unwrap());
        off += 8;
        let mut has_next = (val & 1) != 0;
        let data_offset = ((val >> 7) & 0x07FF_FFFF) * 32;

        if idx == target {
            target_data_offset = data_offset;
            let freq_idx = ((val >> 1) & 0xF) as usize;
            sample_rate = FSB5_FREQ_TABLE.get(freq_idx).copied().unwrap_or(48000);
            channels = match ((val >> 5) & 0x3) as u8 {
                0 => 1,
                1 => 2,
                2 => 6,
                _ => 8,
            };
            pcm_samples = (val >> 34) & 0x3FFF_FFFF;
        } else if idx == target + 1 {
            next_data_offset = data_offset;
            break;
        }

        while has_next && off + 4 <= shdrs.len() {
            let chunk = u32::from_le_bytes(shdrs[off..off + 4].try_into().unwrap());
            off += 4;
            has_next = (chunk & 1) != 0;
            let csz = ((chunk >> 1) & 0x00FF_FFFF) as usize;
            let ctype = (chunk >> 25) & 0x7F;
            if idx == target && off + csz <= shdrs.len() {
                let cdata = &shdrs[off..off + csz];
                if ctype == 1 && !cdata.is_empty() {
                    channels = cdata[0];
                } else if ctype == 2 && cdata.len() >= 4 {
                    sample_rate = u32::from_le_bytes(cdata[0..4].try_into().unwrap());
                } else if ctype == 11 && cdata.len() >= 4 {
                    vorbis_crc32 = Some(u32::from_le_bytes(cdata[0..4].try_into().unwrap()));
                }
            }
            off = off.saturating_add(csz);
        }
    }

    let header_end = base_header_size + shdr_size as u64 + name_size as u64;
    Ok(Fsb5TrackSpec {
        header_end,
        data_offset: target_data_offset,
        data_size: next_data_offset.saturating_sub(target_data_offset),
        format,
        sample_rate,
        channels,
        pcm_samples,
        vorbis_crc32,
    })
}

fn ogg_crc32(data: &[u8]) -> u32 {
    let mut crc = 0u32;
    for &byte in data {
        crc ^= u32::from(byte) << 24;
        for _ in 0..8 {
            if (crc & 0x8000_0000) != 0 {
                crc = (crc << 1) ^ 0x04C1_1DB7;
            } else {
                crc <<= 1;
            }
        }
    }
    crc
}

fn write_ogg_page(
    out: &mut Vec<u8>,
    header_type: u8,
    granule_pos: u64,
    serial: u32,
    seq: &mut u32,
    segments: &[u8],
    body: &[u8],
) {
    let page_start = out.len();
    out.extend_from_slice(b"OggS");
    out.push(0);
    out.push(header_type);
    out.extend_from_slice(&granule_pos.to_le_bytes());
    out.extend_from_slice(&serial.to_le_bytes());
    out.extend_from_slice(&seq.to_le_bytes());
    *seq += 1;
    let crc_pos = out.len();
    out.extend_from_slice(&[0u8; 4]);
    out.push(segments.len() as u8);
    out.extend_from_slice(segments);
    out.extend_from_slice(body);
    let crc = ogg_crc32(&out[page_start..]);
    out[crc_pos..crc_pos + 4].copy_from_slice(&crc.to_le_bytes());
}

fn push_packet_segments(segments: &mut Vec<u8>, len: usize) {
    let mut rem = len;
    while rem >= 255 {
        segments.push(255);
        rem -= 255;
    }
    segments.push(rem as u8);
}

fn remux_fsb5_vorbis_to_ogg(
    raw_stream: &[u8],
    sample_rate: u32,
    channels: u8,
    pcm_samples: u64,
    setup_header: &[u8],
    serial: u32,
) -> Vec<u8> {
    let mut out = Vec::with_capacity(raw_stream.len() + setup_header.len() + 4096);
    let mut seq = 0u32;

    let mut id_header = Vec::with_capacity(30);
    id_header.push(1);
    id_header.extend_from_slice(b"vorbis");
    id_header.extend_from_slice(&0u32.to_le_bytes());
    id_header.push(channels);
    id_header.extend_from_slice(&sample_rate.to_le_bytes());
    id_header.extend_from_slice(&[0u8; 12]);
    id_header.push((11 << 4) | 8);
    id_header.push(1);

    let mut segs = Vec::with_capacity(255);
    push_packet_segments(&mut segs, id_header.len());
    write_ogg_page(&mut out, 0x02, 0, serial, &mut seq, &segs, &id_header);

    let comment_header: [u8; 16] = [
        3, b'v', b'o', b'r', b'b', b'i', b's', 0, 0, 0, 0, 0, 0, 0, 0, 1,
    ];
    segs.clear();
    push_packet_segments(&mut segs, comment_header.len());
    push_packet_segments(&mut segs, setup_header.len());
    let mut hdr_body = Vec::with_capacity(comment_header.len() + setup_header.len());
    hdr_body.extend_from_slice(&comment_header);
    hdr_body.extend_from_slice(setup_header);
    write_ogg_page(&mut out, 0x00, 0, serial, &mut seq, &segs, &hdr_body);

    let mut pos = 0usize;
    let mut packets: Vec<&[u8]> = Vec::new();
    while pos + 2 <= raw_stream.len() {
        let pkt_len = u16::from_le_bytes([raw_stream[pos], raw_stream[pos + 1]]) as usize;
        pos += 2;
        if pkt_len == 0 || pkt_len == 0xFFFF || pos + pkt_len > raw_stream.len() {
            break;
        }
        packets.push(&raw_stream[pos..pos + pkt_len]);
        pos += pkt_len;
    }

    let mut page_segs = Vec::with_capacity(255);
    let mut page_body = Vec::with_capacity(8192);
    let mut granule_pos = 0u64;
    let mut prev_bs: Option<u64> = None;

    for (i, pkt) in packets.iter().enumerate() {
        let is_last = i + 1 == packets.len();
        let pkt_segs = pkt.len() / 255 + 1;

        if !page_segs.is_empty() && (page_segs.len() + pkt_segs > 255 || page_body.len() >= 4096) {
            write_ogg_page(
                &mut out,
                0x00,
                granule_pos,
                serial,
                &mut seq,
                &page_segs,
                &page_body,
            );
            page_segs.clear();
            page_body.clear();
        }

        if !pkt.is_empty() {
            let mode = (pkt[0] >> 1) & 1;
            let cur_bs = if mode != 0 { 2048u64 } else { 256u64 };
            if let Some(prev) = prev_bs {
                granule_pos += (prev + cur_bs) / 4;
            }
            prev_bs = Some(cur_bs);
        }

        push_packet_segments(&mut page_segs, pkt.len());
        page_body.extend_from_slice(pkt);

        if is_last {
            let final_granule = if pcm_samples > 0 {
                granule_pos.min(pcm_samples)
            } else {
                granule_pos
            };
            write_ogg_page(
                &mut out,
                0x04,
                final_granule,
                serial,
                &mut seq,
                &page_segs,
                &page_body,
            );
            page_segs.clear();
            page_body.clear();
        }
    }

    out
}

pub fn extract_soundtrack_ogg(install_dir: &Path, track_index: u32) -> Tq2Result<Vec<u8>> {
    let bank_path = music_bank_path(install_dir);
    let mut file = File::open(&bank_path)?;
    let fsb_offset = locate_fsb5_offset(&mut file)?;
    let spec = locate_fsb5_track_spec(&mut file, fsb_offset, track_index)?;

    if spec.format == 15 && spec.vorbis_crc32 == Some(0x6D39_BF3E) && spec.data_size > 0 {
        file.seek(SeekFrom::Start(
            fsb_offset + spec.header_end + spec.data_offset,
        ))?;
        let mut raw_stream = vec![0u8; spec.data_size as usize];
        file.read_exact(&mut raw_stream)?;
        return Ok(remux_fsb5_vorbis_to_ogg(
            &raw_stream,
            spec.sample_rate,
            spec.channels,
            spec.pcm_samples,
            VORBIS_SETUP_6D39BF3E,
            0x5451_3200u32.wrapping_add(track_index),
        ));
    }

    let target_start = spec.header_end + spec.data_offset;
    file.seek(SeekFrom::Start(fsb_offset))?;

    // fsbex skips prior streams by reading every byte; FastSkipFsbReader jumps directly to target_start.
    let reader = FastSkipFsbReader {
        inner: BufReader::with_capacity(256 * 1024, file),
        fsb_offset,
        header_end: spec.header_end,
        target_start,
        virtual_pos: 0,
        seeked_to_target: false,
    };
    let bank = Bank::new(reader)
        .map_err(|e| Tq2Error::InvalidGvas(format!("Failed to open music.bank FSB5: {e}")))?;

    #[derive(Debug)]
    enum StopSignal {
        Found,
        Encode(String),
    }
    impl std::fmt::Display for StopSignal {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            match self {
                StopSignal::Found => write!(f, "found"),
                StopSignal::Encode(e) => write!(f, "{e}"),
            }
        }
    }
    impl std::error::Error for StopSignal {}

    let extracted: RefCell<Option<Vec<u8>>> = RefCell::new(None);
    let res = bank.read_streams(|lazy| {
        if lazy.index() == track_index {
            let buf = lazy
                .write(Vec::new())
                .map_err(|e| StopSignal::Encode(e.to_string()))?;
            *extracted.borrow_mut() = Some(buf);
            return Err(StopSignal::Found);
        }
        Ok(())
    });

    if let Some(ogg) = extracted.into_inner() {
        return Ok(ogg);
    }

    match res {
        Ok(()) => Err(Tq2Error::Validation(format!(
            "Soundtrack track index {track_index} out of range"
        ))),
        Err(e) => Err(Tq2Error::InvalidGvas(format!(
            "Failed to decode track {track_index}: {e}"
        ))),
    }
}

fn locate_fsb5_offset(file: &mut File) -> Tq2Result<u64> {
    file.seek(SeekFrom::Start(0))?;
    let mut riff = [0u8; 12];
    file.read_exact(&mut riff)?;
    if &riff[0..4] != b"RIFF" || &riff[8..12] != b"FEV " {
        return Err(Tq2Error::InvalidGvas(
            "music.bank is not a RIFF FEV container".into(),
        ));
    }
    let total_size = u32::from_le_bytes(riff[4..8].try_into().unwrap()) as u64 + 8;

    while file.stream_position()? < total_size {
        let mut chdr = [0u8; 8];
        if file.read_exact(&mut chdr).is_err() {
            break;
        }
        let cid = &chdr[0..4];
        let csz = u32::from_le_bytes(chdr[4..8].try_into().unwrap()) as u64;
        let payload_pos = file.stream_position()?;

        if cid == b"SND " {
            let mut probe = [0u8; 128];
            let n = file.read(&mut probe)?;
            if let Some(rel) = probe[..n].windows(4).position(|w| w == b"FSB5") {
                return Ok(payload_pos + rel as u64);
            }
            return Err(Tq2Error::InvalidGvas(
                "SND chunk in music.bank does not contain FSB5".into(),
            ));
        }

        let padded = csz + (csz & 1);
        file.seek(SeekFrom::Start(payload_pos + padded))?;
    }

    Err(Tq2Error::InvalidGvas(
        "No SND/FSB5 chunk found in music.bank".into(),
    ))
}

fn parse_fsb5_name_table(buf: &[u8], count: usize) -> Vec<String> {
    if buf.len() < count * 4 {
        return vec![String::new(); count];
    }
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let off = u32::from_le_bytes(buf[i * 4..i * 4 + 4].try_into().unwrap()) as usize;
        if off >= buf.len() {
            out.push(String::new());
            continue;
        }
        let slice = &buf[off..];
        let end = slice.iter().position(|&b| b == 0).unwrap_or(slice.len());
        out.push(String::from_utf8_lossy(&slice[..end]).into_owned());
    }
    out
}

fn format_track_metadata(raw: &str) -> (String, String) {
    let stripped = raw.strip_prefix("mus_").unwrap_or(raw);
    let chapter = if stripped.starts_with("maintheme") {
        "Main Theme"
    } else if stripped.contains("bossfight") {
        "Boss Encounters"
    } else if stripped.starts_with("intro_") {
        "Proti Island (Intro)"
    } else if stripped.starts_with("ichthian_") {
        "Ichthian Coast"
    } else if stripped.starts_with("centaur_") {
        "Arkadian Plains (Centaur)"
    } else if stripped.contains("combat") {
        "Combat"
    } else {
        "Greece & Ambient"
    };

    let clean_title = stripped
        .trim_start_matches("intro_chapter_")
        .trim_start_matches("ichthian_chapter_")
        .trim_start_matches("centaur_chapter_")
        .split('_')
        .filter(|p| !p.is_empty())
        .map(|p| {
            let mut chars = p.chars();
            match chars.next() {
                None => String::new(),
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ");

    (chapter.to_string(), clean_title)
}
