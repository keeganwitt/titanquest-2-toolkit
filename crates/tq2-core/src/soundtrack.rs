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

struct FullRead<R: Read>(R);

impl<R: Read> Read for FullRead<R> {
    fn read(&mut self, mut buf: &mut [u8]) -> std::io::Result<usize> {
        let mut total = 0;
        while !buf.is_empty() {
            match self.0.read(buf) {
                Ok(0) => break,
                Ok(n) => {
                    total += n;
                    buf = &mut buf[n..];
                }
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(e),
            }
        }
        Ok(total)
    }
}

pub fn extract_soundtrack_ogg(install_dir: &Path, track_index: u32) -> Tq2Result<Vec<u8>> {
    let bank_path = music_bank_path(install_dir);
    let mut file = File::open(&bank_path)?;
    let fsb_offset = locate_fsb5_offset(&mut file)?;
    file.seek(SeekFrom::Start(fsb_offset))?;

    // fsbex calls Read::read once per slice; FullRead ensures partial BufReader fills complete.
    let reader = FullRead(BufReader::with_capacity(512 * 1024, file));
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
