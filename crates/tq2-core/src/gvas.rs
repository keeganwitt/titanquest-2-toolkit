use crate::error::{Tq2Error, Tq2Result};

pub const UE5_PROPERTY_TAG_COMPLETE_TYPE_NAME: u32 = 1012;

const FLAG_HAS_ARRAY_INDEX: u8 = 0x01;
const FLAG_HAS_PROPERTY_GUID: u8 = 0x02;
const FLAG_HAS_PROPERTY_EXTENSIONS: u8 = 0x04;
const FLAG_HAS_BINARY_OR_NATIVE_SERIALIZE: u8 = 0x08;
const FLAG_BOOL_TRUE: u8 = 0x10;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CustomVersion {
    pub guid: [u8; 16],
    pub version: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GvasHeader {
    pub save_game_version: u32,
    pub package_file_version_ue4: u32,
    pub package_file_version_ue5: u32,
    pub engine_version_major: u16,
    pub engine_version_minor: u16,
    pub engine_version_patch: u16,
    pub engine_version_changelist: u32,
    pub engine_branch: String,
    pub custom_version_format: u32,
    pub custom_versions: Vec<CustomVersion>,
    pub save_game_class_name: String,
}

impl GvasHeader {
    pub fn uses_ue54_tags(&self) -> bool {
        self.package_file_version_ue5 >= UE5_PROPERTY_TAG_COMPLETE_TYPE_NAME
    }

    pub fn engine_version_string(&self) -> String {
        format!(
            "{}.{}.{}",
            self.engine_version_major, self.engine_version_minor, self.engine_version_patch
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PropertyTypeName {
    pub name: String,
    pub params: Vec<PropertyTypeName>,
}

impl PropertyTypeName {
    pub fn simple(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            params: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ue52TagMeta {
    None,
    Struct { name: String, guid: [u8; 16] },
    Bool { value: u8 },
    EnumOrByte { enum_name: String },
    ArrayOrSet { inner_type: String },
    Map { key_type: String, value_type: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PropertyTag {
    Ue54 {
        name: String,
        type_name: PropertyTypeName,
        flags: u8,
        array_index: Option<i32>,
        guid: Option<[u8; 16]>,
        extensions: Option<Vec<u8>>,
        value: Vec<u8>,
    },
    Ue52 {
        name: String,
        type_name: String,
        array_index: i32,
        meta: Ue52TagMeta,
        guid: Option<[u8; 16]>,
        value: Vec<u8>,
    },
}

impl PropertyTag {
    pub fn name(&self) -> &str {
        match self {
            PropertyTag::Ue54 { name, .. } | PropertyTag::Ue52 { name, .. } => name,
        }
    }

    pub fn kind(&self) -> &str {
        match self {
            PropertyTag::Ue54 { type_name, .. } => &type_name.name,
            PropertyTag::Ue52 { type_name, .. } => type_name,
        }
    }

    pub fn array_index(&self) -> i32 {
        match self {
            PropertyTag::Ue54 { array_index, .. } => array_index.unwrap_or(0),
            PropertyTag::Ue52 { array_index, .. } => *array_index,
        }
    }

    pub fn value(&self) -> &[u8] {
        match self {
            PropertyTag::Ue54 { value, .. } | PropertyTag::Ue52 { value, .. } => value,
        }
    }

    pub fn value_mut(&mut self) -> &mut Vec<u8> {
        match self {
            PropertyTag::Ue54 { value, .. } | PropertyTag::Ue52 { value, .. } => value,
        }
    }

    pub fn is_native_serialize(&self) -> bool {
        match self {
            PropertyTag::Ue54 { flags, .. } => (*flags & FLAG_HAS_BINARY_OR_NATIVE_SERIALIZE) != 0,
            PropertyTag::Ue52 { .. } => false,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            PropertyTag::Ue54 {
                type_name, flags, ..
            } if type_name.name == "BoolProperty" => Some((*flags & FLAG_BOOL_TRUE) != 0),
            PropertyTag::Ue52 {
                type_name,
                meta: Ue52TagMeta::Bool { value },
                ..
            } if type_name == "BoolProperty" => Some(*value != 0),
            _ => None,
        }
    }

    pub fn set_bool(&mut self, val: bool) -> Tq2Result<()> {
        match self {
            PropertyTag::Ue54 {
                type_name, flags, ..
            } if type_name.name == "BoolProperty" => {
                if val {
                    *flags |= FLAG_BOOL_TRUE;
                } else {
                    *flags &= !FLAG_BOOL_TRUE;
                }
                Ok(())
            }
            PropertyTag::Ue52 {
                type_name,
                meta: Ue52TagMeta::Bool { value },
                ..
            } if type_name == "BoolProperty" => {
                *value = u8::from(val);
                Ok(())
            }
            _ => Err(Tq2Error::InvalidGvas(format!(
                "Property '{}' is not a BoolProperty",
                self.name()
            ))),
        }
    }

    pub fn new_i32(ue54: bool, name: impl Into<String>, value: i32) -> Self {
        let bytes = value.to_le_bytes().to_vec();
        if ue54 {
            PropertyTag::Ue54 {
                name: name.into(),
                type_name: PropertyTypeName::simple("IntProperty"),
                flags: 0,
                array_index: None,
                guid: None,
                extensions: None,
                value: bytes,
            }
        } else {
            PropertyTag::Ue52 {
                name: name.into(),
                type_name: "IntProperty".to_string(),
                array_index: 0,
                meta: Ue52TagMeta::None,
                guid: None,
                value: bytes,
            }
        }
    }

    pub fn new_str(ue54: bool, name: impl Into<String>, value: &str) -> Self {
        let mut w = Writer::new();
        w.write_fstring(value);
        let bytes = w.into_bytes();
        if ue54 {
            PropertyTag::Ue54 {
                name: name.into(),
                type_name: PropertyTypeName::simple("StrProperty"),
                flags: 0,
                array_index: None,
                guid: None,
                extensions: None,
                value: bytes,
            }
        } else {
            PropertyTag::Ue52 {
                name: name.into(),
                type_name: "StrProperty".to_string(),
                array_index: 0,
                meta: Ue52TagMeta::None,
                guid: None,
                value: bytes,
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PropertyList {
    pub ue54: bool,
    pub properties: Vec<PropertyTag>,
}

impl PropertyList {
    pub fn parse(reader: &mut Reader<'_>, ue54: bool) -> Tq2Result<Self> {
        let mut properties = Vec::new();
        loop {
            let name = reader.read_fstring()?;
            if name == "None" {
                break;
            }
            if ue54 {
                let type_name = read_type_name(reader)?;
                let size = reader.read_u32()? as usize;
                let flags = reader.read_u8()?;
                let array_index = if (flags & FLAG_HAS_ARRAY_INDEX) != 0 {
                    Some(reader.read_i32()?)
                } else {
                    None
                };
                let guid = if (flags & FLAG_HAS_PROPERTY_GUID) != 0 {
                    Some(reader.read_guid()?)
                } else {
                    None
                };
                let extensions = if (flags & FLAG_HAS_PROPERTY_EXTENSIONS) != 0 {
                    let ext_flags = reader.read_u8()?;
                    let mut ext = vec![ext_flags];
                    if (ext_flags & 0x02) != 0 {
                        ext.extend_from_slice(reader.read_bytes(2)?);
                    }
                    Some(ext)
                } else {
                    None
                };
                let value = reader.read_bytes(size)?.to_vec();
                properties.push(PropertyTag::Ue54 {
                    name,
                    type_name,
                    flags,
                    array_index,
                    guid,
                    extensions,
                    value,
                });
            } else {
                let type_name = reader.read_fstring()?;
                let size = reader.read_u32()? as usize;
                let array_index = reader.read_i32()?;
                let meta = match type_name.as_str() {
                    "StructProperty" => {
                        let sname = reader.read_fstring()?;
                        let sguid = reader.read_guid()?;
                        Ue52TagMeta::Struct {
                            name: sname,
                            guid: sguid,
                        }
                    }
                    "BoolProperty" => Ue52TagMeta::Bool {
                        value: reader.read_u8()?,
                    },
                    "ByteProperty" | "EnumProperty" => Ue52TagMeta::EnumOrByte {
                        enum_name: reader.read_fstring()?,
                    },
                    "ArrayProperty" | "SetProperty" => Ue52TagMeta::ArrayOrSet {
                        inner_type: reader.read_fstring()?,
                    },
                    "MapProperty" => Ue52TagMeta::Map {
                        key_type: reader.read_fstring()?,
                        value_type: reader.read_fstring()?,
                    },
                    _ => Ue52TagMeta::None,
                };
                let has_guid = reader.read_u8()?;
                let guid = if has_guid != 0 {
                    Some(reader.read_guid()?)
                } else {
                    None
                };
                let value = reader.read_bytes(size)?.to_vec();
                properties.push(PropertyTag::Ue52 {
                    name,
                    type_name,
                    array_index,
                    meta,
                    guid,
                    value,
                });
            }
        }
        Ok(Self { ue54, properties })
    }

    pub fn parse_all(data: &[u8], ue54: bool) -> Tq2Result<Self> {
        let mut r = Reader::new(data);
        let list = Self::parse(&mut r, ue54)?;
        if r.remaining() != 0 {
            return Err(Tq2Error::InvalidGvas(format!(
                "Trailing {} bytes in property list",
                r.remaining()
            )));
        }
        Ok(list)
    }

    pub fn write(&self, writer: &mut Writer) {
        for prop in &self.properties {
            match prop {
                PropertyTag::Ue54 {
                    name,
                    type_name,
                    flags,
                    array_index,
                    guid,
                    extensions,
                    value,
                } => {
                    writer.write_fstring(name);
                    write_type_name(writer, type_name);
                    writer.write_u32(value.len() as u32);
                    let mut effective_flags = *flags;
                    if array_index.is_some() {
                        effective_flags |= FLAG_HAS_ARRAY_INDEX;
                    } else {
                        effective_flags &= !FLAG_HAS_ARRAY_INDEX;
                    }
                    if guid.is_some() {
                        effective_flags |= FLAG_HAS_PROPERTY_GUID;
                    } else {
                        effective_flags &= !FLAG_HAS_PROPERTY_GUID;
                    }
                    if extensions.is_some() {
                        effective_flags |= FLAG_HAS_PROPERTY_EXTENSIONS;
                    } else {
                        effective_flags &= !FLAG_HAS_PROPERTY_EXTENSIONS;
                    }
                    writer.write_u8(effective_flags);
                    if let Some(idx) = array_index {
                        writer.write_i32(*idx);
                    }
                    if let Some(g) = guid {
                        writer.write_bytes(g);
                    }
                    if let Some(ext) = extensions {
                        writer.write_bytes(ext);
                    }
                    writer.write_bytes(value);
                }
                PropertyTag::Ue52 {
                    name,
                    type_name,
                    array_index,
                    meta,
                    guid,
                    value,
                } => {
                    writer.write_fstring(name);
                    writer.write_fstring(type_name);
                    writer.write_u32(value.len() as u32);
                    writer.write_i32(*array_index);
                    match meta {
                        Ue52TagMeta::None => {}
                        Ue52TagMeta::Struct { name: sname, guid: sguid } => {
                            writer.write_fstring(sname);
                            writer.write_bytes(sguid);
                        }
                        Ue52TagMeta::Bool { value: b } => writer.write_u8(*b),
                        Ue52TagMeta::EnumOrByte { enum_name } => writer.write_fstring(enum_name),
                        Ue52TagMeta::ArrayOrSet { inner_type } => writer.write_fstring(inner_type),
                        Ue52TagMeta::Map {
                            key_type,
                            value_type,
                        } => {
                            writer.write_fstring(key_type);
                            writer.write_fstring(value_type);
                        }
                    }
                    if let Some(g) = guid {
                        writer.write_u8(1);
                        writer.write_bytes(g);
                    } else {
                        writer.write_u8(0);
                    }
                    writer.write_bytes(value);
                }
            }
        }
        writer.write_fstring("None");
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut w = Writer::new();
        self.write(&mut w);
        w.into_bytes()
    }

    pub fn find(&self, name: &str) -> Option<&PropertyTag> {
        self.properties.iter().find(|p| p.name() == name)
    }

    pub fn find_mut(&mut self, name: &str) -> Option<&mut PropertyTag> {
        self.properties.iter_mut().find(|p| p.name() == name)
    }

    pub fn find_all<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a PropertyTag> {
        self.properties.iter().filter(move |p| p.name() == name)
    }

    pub fn find_by_index(&self, name: &str, index: i32) -> Option<&PropertyTag> {
        self.properties
            .iter()
            .find(|p| p.name() == name && p.array_index() == index)
    }

    pub fn find_by_index_mut(&mut self, name: &str, index: i32) -> Option<&mut PropertyTag> {
        self.properties
            .iter_mut()
            .find(|p| p.name() == name && p.array_index() == index)
    }

    pub fn get_str(&self, name: &str) -> Option<String> {
        let prop = self.find(name)?;
        let mut r = Reader::new(prop.value());
        r.read_fstring().ok()
    }

    pub fn set_str(&mut self, name: &str, new_val: &str) -> Tq2Result<()> {
        let mut w = Writer::new();
        w.write_fstring(new_val);
        let bytes = w.into_bytes();
        if let Some(prop) = self.find_mut(name) {
            *prop.value_mut() = bytes;
            Ok(())
        } else {
            self.properties
                .push(PropertyTag::new_str(self.ue54, name, new_val));
            Ok(())
        }
    }

    pub fn get_i32(&self, name: &str) -> Option<i32> {
        let prop = self.find(name)?;
        let bytes: [u8; 4] = prop.value().try_into().ok()?;
        Some(i32::from_le_bytes(bytes))
    }

    pub fn upsert_i32(&mut self, name: &str, value: i32) {
        if let Some(prop) = self.find_mut(name) {
            *prop.value_mut() = value.to_le_bytes().to_vec();
        } else {
            self.properties
                .push(PropertyTag::new_i32(self.ue54, name, value));
        }
    }

    pub fn remove_by_name(&mut self, name: &str) {
        self.properties.retain(|p| p.name() != name);
    }

    pub fn get_i64(&self, name: &str) -> Option<i64> {
        let prop = self.find(name)?;
        let bytes: [u8; 8] = prop.value().try_into().ok()?;
        Some(i64::from_le_bytes(bytes))
    }

    pub fn get_f32(&self, name: &str) -> Option<f32> {
        let prop = self.find(name)?;
        let bytes: [u8; 4] = prop.value().try_into().ok()?;
        Some(f32::from_le_bytes(bytes))
    }

    pub fn get_f64(&self, name: &str) -> Option<f64> {
        let prop = self.find(name)?;
        let bytes: [u8; 8] = prop.value().try_into().ok()?;
        Some(f64::from_le_bytes(bytes))
    }

    pub fn get_bool(&self, name: &str) -> Option<bool> {
        self.find(name)?.as_bool()
    }

    pub fn get_byte_array(&self, name: &str) -> Option<&[u8]> {
        let prop = self.find(name)?;
        let v = prop.value();
        if v.len() < 4 {
            return None;
        }
        let len = u32::from_le_bytes(v[0..4].try_into().ok()?) as usize;
        v.get(4..4 + len)
    }

    pub fn get_gameplay_tags(&self, name: &str) -> Vec<String> {
        let Some(prop) = self.find(name) else {
            return Vec::new();
        };
        let mut r = Reader::new(prop.value());
        let Ok(count) = r.read_u32() else {
            return Vec::new();
        };
        let mut out = Vec::with_capacity(count as usize);
        for _ in 0..count {
            match r.read_fstring() {
                Ok(s) => out.push(s),
                Err(_) => break,
            }
        }
        out
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GvasFile {
    pub header: GvasHeader,
    pub lead_byte: Option<u8>,
    pub properties: PropertyList,
    pub trailing_bytes: Vec<u8>,
}

impl GvasFile {
    pub fn parse(data: &[u8]) -> Tq2Result<Self> {
        let mut r = Reader::new(data);
        let magic = r.read_bytes(4)?;
        if magic != b"GVAS" {
            return Err(Tq2Error::InvalidGvas(format!(
                "Expected GVAS magic, got {:?}",
                magic
            )));
        }
        let save_game_version = r.read_u32()?;
        let package_file_version_ue4 = r.read_u32()?;
        let package_file_version_ue5 = if save_game_version >= 3 {
            r.read_u32()?
        } else {
            0
        };
        let engine_version_major = r.read_u16()?;
        let engine_version_minor = r.read_u16()?;
        let engine_version_patch = r.read_u16()?;
        let engine_version_changelist = r.read_u32()?;
        let engine_branch = r.read_fstring()?;
        let custom_version_format = r.read_u32()?;
        let custom_version_count = r.read_u32()? as usize;
        let mut custom_versions = Vec::with_capacity(custom_version_count);
        for _ in 0..custom_version_count {
            let guid = r.read_guid()?;
            let version = r.read_i32()?;
            custom_versions.push(CustomVersion { guid, version });
        }
        let save_game_class_name = r.read_fstring()?;

        let header = GvasHeader {
            save_game_version,
            package_file_version_ue4,
            package_file_version_ue5,
            engine_version_major,
            engine_version_minor,
            engine_version_patch,
            engine_version_changelist,
            engine_branch,
            custom_version_format,
            custom_versions,
            save_game_class_name,
        };

        let ue54 = header.uses_ue54_tags();
        let lead_byte = if ue54 { Some(r.read_u8()?) } else { None };
        let properties = PropertyList::parse(&mut r, ue54)?;
        let trailing_bytes = r.read_remaining().to_vec();

        Ok(Self {
            header,
            lead_byte,
            properties,
            trailing_bytes,
        })
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut w = Writer::new();
        w.write_bytes(b"GVAS");
        w.write_u32(self.header.save_game_version);
        w.write_u32(self.header.package_file_version_ue4);
        if self.header.save_game_version >= 3 {
            w.write_u32(self.header.package_file_version_ue5);
        }
        w.write_u16(self.header.engine_version_major);
        w.write_u16(self.header.engine_version_minor);
        w.write_u16(self.header.engine_version_patch);
        w.write_u32(self.header.engine_version_changelist);
        w.write_fstring(&self.header.engine_branch);
        w.write_u32(self.header.custom_version_format);
        w.write_u32(self.header.custom_versions.len() as u32);
        for cv in &self.header.custom_versions {
            w.write_bytes(&cv.guid);
            w.write_i32(cv.version);
        }
        w.write_fstring(&self.header.save_game_class_name);
        if let Some(b) = self.lead_byte {
            w.write_u8(b);
        }
        self.properties.write(&mut w);
        w.write_bytes(&self.trailing_bytes);
        w.into_bytes()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FTextValue {
    Empty,
    Base {
        namespace: String,
        key: String,
        source_string: String,
    },
    StringTableEntry {
        table_id: String,
        key: String,
    },
    Other(String),
}

pub fn parse_ftext(bytes: &[u8]) -> Option<FTextValue> {
    let mut r = Reader::new(bytes);
    let _flags = r.read_u32().ok()?;
    let history_type = r.read_u8().ok()? as i8;
    match history_type {
        -1 => {
            let has_culture_invariant = r.read_u32().ok().unwrap_or(0);
            if has_culture_invariant != 0 {
                let s = r.read_fstring().ok().unwrap_or_default();
                Some(FTextValue::Other(s))
            } else {
                Some(FTextValue::Empty)
            }
        }
        0 => {
            let namespace = r.read_fstring().ok()?;
            let key = r.read_fstring().ok()?;
            let source_string = r.read_fstring().ok()?;
            Some(FTextValue::Base {
                namespace,
                key,
                source_string,
            })
        }
        11 => {
            let table_id = r.read_fstring().ok()?;
            let key = r.read_fstring().ok()?;
            Some(FTextValue::StringTableEntry { table_id, key })
        }
        _ => None,
    }
}

pub fn ue_datetime_ticks_to_iso(ticks: i64) -> Option<String> {
    // Unreal FDateTime ticks are 100ns intervals since 0001-01-01T00:00:00Z.
    const UNIX_EPOCH_TICKS: i64 = 621_355_968_000_000_000;
    let unix_secs = (ticks - UNIX_EPOCH_TICKS) / 10_000_000;
    let dt = time::OffsetDateTime::from_unix_timestamp(unix_secs).ok()?;
    dt.format(&time::format_description::well_known::Rfc3339).ok()
}

fn read_type_name(r: &mut Reader<'_>) -> Tq2Result<PropertyTypeName> {
    let name = r.read_fstring()?;
    let count = r.read_u32()? as usize;
    let mut params = Vec::with_capacity(count);
    for _ in 0..count {
        params.push(read_type_name(r)?);
    }
    Ok(PropertyTypeName { name, params })
}

fn write_type_name(w: &mut Writer, tn: &PropertyTypeName) {
    w.write_fstring(&tn.name);
    w.write_u32(tn.params.len() as u32);
    for p in &tn.params {
        write_type_name(w, p);
    }
}

pub struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    pub fn pos(&self) -> usize {
        self.pos
    }

    pub fn remaining(&self) -> usize {
        self.data.len().saturating_sub(self.pos)
    }

    pub fn read_remaining(&mut self) -> &'a [u8] {
        let out = &self.data[self.pos..];
        self.pos = self.data.len();
        out
    }

    pub fn read_bytes(&mut self, len: usize) -> Tq2Result<&'a [u8]> {
        if self.remaining() < len {
            return Err(Tq2Error::UnexpectedEof {
                offset: self.pos,
                needed: len,
                remaining: self.remaining(),
            });
        }
        let out = &self.data[self.pos..self.pos + len];
        self.pos += len;
        Ok(out)
    }

    pub fn read_u8(&mut self) -> Tq2Result<u8> {
        Ok(self.read_bytes(1)?[0])
    }

    pub fn read_u16(&mut self) -> Tq2Result<u16> {
        let b: [u8; 2] = self.read_bytes(2)?.try_into().unwrap();
        Ok(u16::from_le_bytes(b))
    }

    pub fn read_u32(&mut self) -> Tq2Result<u32> {
        let b: [u8; 4] = self.read_bytes(4)?.try_into().unwrap();
        Ok(u32::from_le_bytes(b))
    }

    pub fn read_i32(&mut self) -> Tq2Result<i32> {
        let b: [u8; 4] = self.read_bytes(4)?.try_into().unwrap();
        Ok(i32::from_le_bytes(b))
    }

    pub fn read_i64(&mut self) -> Tq2Result<i64> {
        let b: [u8; 8] = self.read_bytes(8)?.try_into().unwrap();
        Ok(i64::from_le_bytes(b))
    }

    pub fn read_f32(&mut self) -> Tq2Result<f32> {
        let b: [u8; 4] = self.read_bytes(4)?.try_into().unwrap();
        Ok(f32::from_le_bytes(b))
    }

    pub fn read_guid(&mut self) -> Tq2Result<[u8; 16]> {
        let b: [u8; 16] = self.read_bytes(16)?.try_into().unwrap();
        Ok(b)
    }

    pub fn read_fstring(&mut self) -> Tq2Result<String> {
        let len = self.read_i32()?;
        if len == 0 {
            return Ok(String::new());
        }
        if len > 0 {
            let bytes = self.read_bytes(len as usize)?;
            let slice = bytes.strip_suffix(&[0]).unwrap_or(bytes);
            Ok(String::from_utf8_lossy(slice).into_owned())
        } else {
            let units = len.unsigned_abs() as usize;
            let bytes = self.read_bytes(units * 2)?;
            let mut u16s = Vec::with_capacity(units);
            for chunk in bytes.chunks_exact(2) {
                u16s.push(u16::from_le_bytes([chunk[0], chunk[1]]));
            }
            if u16s.last() == Some(&0) {
                u16s.pop();
            }
            Ok(String::from_utf16_lossy(&u16s))
        }
    }
}

pub struct Writer {
    buf: Vec<u8>,
}

impl Writer {
    pub fn new() -> Self {
        Self { buf: Vec::new() }
    }

    pub fn into_bytes(self) -> Vec<u8> {
        self.buf
    }

    pub fn write_bytes(&mut self, bytes: &[u8]) {
        self.buf.extend_from_slice(bytes);
    }

    pub fn write_u8(&mut self, v: u8) {
        self.buf.push(v);
    }

    pub fn write_u16(&mut self, v: u16) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    pub fn write_u32(&mut self, v: u32) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    pub fn write_i32(&mut self, v: i32) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    pub fn write_fstring(&mut self, s: &str) {
        if s.is_empty() {
            self.write_i32(0);
            return;
        }
        if s.is_ascii() {
            let len = (s.len() + 1) as i32;
            self.write_i32(len);
            self.buf.extend_from_slice(s.as_bytes());
            self.buf.push(0);
        } else {
            let u16s: Vec<u16> = s.encode_utf16().chain(std::iter::once(0)).collect();
            self.write_i32(-(u16s.len() as i32));
            for unit in u16s {
                self.buf.extend_from_slice(&unit.to_le_bytes());
            }
        }
    }
}

impl Default for Writer {
    fn default() -> Self {
        Self::new()
    }
}
