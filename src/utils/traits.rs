use crate::*;

// ——— Traits —————————————————————————————————————————————————————————————————————————————————————————————————————————

pub trait ByteConversion {
    fn to_bytes(&self) -> [u8; 6];
    fn from_bytes(bytes: &[u8; 6]) -> Self;
}

impl ByteConversion for FrameFormat {
    fn to_bytes(&self) -> [u8; 6] {
        let str = format!("{:\0<6}", self.to_string());
        str.as_bytes().try_into().unwrap()
    }

    fn from_bytes(bytes: &[u8; 6]) -> Self {
        let str = String::from_utf8_lossy(bytes);
        let str = str.trim_matches('\0');
        str.parse().unwrap()
    }
}

