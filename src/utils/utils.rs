// use crate::*;

// ——— Utils ——————————————————————————————————————————————————————————————————————————————————————————————————————————

pub fn time() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64
}

