//! 압축하지 않는(STORED) ZIP 을 앞에서부터 차례로 만들어 내보낸다 (파이썬 zipfile 을 seek 할 수 없는 곳에 쓸 때와 같은 방식).
//! 크기를 미리 모르는 파일도 담을 수 있게 데이터 설명자(data descriptor)와 ZIP64 를 쓴다.
use chrono::{Datelike, Timelike};

struct Entry {
    name: Vec<u8>,
    utf8: bool,
    crc: u32,
    size: u64,
    offset: u64,
    time: u16,
    date: u16,
}

pub struct ZipWriter {
    offset: u64,
    entries: Vec<Entry>,
    crc: flate2::Crc,
    size: u64,
}

fn dos_time() -> (u16, u16) {
    let t = chrono::Local::now();
    let time = ((t.hour() << 11) | (t.minute() << 5) | (t.second() / 2)) as u16;
    let date = (((t.year().max(1980) - 1980) as u32) << 9 | (t.month() << 5) | t.day()) as u16;
    (time, date)
}

impl ZipWriter {
    pub fn new() -> Self {
        ZipWriter { offset: 0, entries: Vec::new(), crc: flate2::Crc::new(), size: 0 }
    }

    /// 파일 하나를 시작한다: 지역 헤더 바이트
    pub fn start(&mut self, name: &str) -> Vec<u8> {
        let (time, date) = dos_time();
        let utf8 = !name.is_ascii();
        let nb = name.as_bytes().to_vec();
        let mut h = Vec::with_capacity(30 + nb.len() + 20);
        h.extend_from_slice(&0x04034b50u32.to_le_bytes());
        h.extend_from_slice(&45u16.to_le_bytes());
        h.extend_from_slice(&(0x08u16 | if utf8 { 0x800 } else { 0 }).to_le_bytes());
        h.extend_from_slice(&0u16.to_le_bytes()); // stored
        h.extend_from_slice(&time.to_le_bytes());
        h.extend_from_slice(&date.to_le_bytes());
        h.extend_from_slice(&0u32.to_le_bytes()); // crc (설명자에)
        h.extend_from_slice(&0xFFFF_FFFFu32.to_le_bytes());
        h.extend_from_slice(&0xFFFF_FFFFu32.to_le_bytes());
        h.extend_from_slice(&(nb.len() as u16).to_le_bytes());
        h.extend_from_slice(&20u16.to_le_bytes());
        h.extend_from_slice(&nb);
        h.extend_from_slice(&1u16.to_le_bytes());
        h.extend_from_slice(&16u16.to_le_bytes());
        h.extend_from_slice(&0u64.to_le_bytes());
        h.extend_from_slice(&0u64.to_le_bytes());
        self.entries.push(Entry { name: nb, utf8, crc: 0, size: 0, offset: self.offset, time, date });
        self.crc = flate2::Crc::new();
        self.size = 0;
        self.offset += h.len() as u64;
        h
    }

    /// 내용 조각을 지나 보낸다 (CRC 와 크기를 센다)
    pub fn data(&mut self, b: &[u8]) {
        self.crc.update(b);
        self.size += b.len() as u64;
        self.offset += b.len() as u64;
    }

    /// 파일 하나를 끝낸다: 데이터 설명자 바이트
    pub fn end(&mut self) -> Vec<u8> {
        let crc = self.crc.sum();
        let e = self.entries.last_mut().expect("entry");
        e.crc = crc;
        e.size = self.size;
        let mut d = Vec::with_capacity(24);
        d.extend_from_slice(&0x08074b50u32.to_le_bytes());
        d.extend_from_slice(&crc.to_le_bytes());
        d.extend_from_slice(&self.size.to_le_bytes());
        d.extend_from_slice(&self.size.to_le_bytes());
        self.offset += d.len() as u64;
        d
    }

    /// 중앙 디렉터리와 끝 레코드
    pub fn finish(&mut self) -> Vec<u8> {
        let cd_start = self.offset;
        let mut c = Vec::new();
        for e in &self.entries {
            c.extend_from_slice(&0x02014b50u32.to_le_bytes());
            c.extend_from_slice(&((3u16 << 8) | 45).to_le_bytes());
            c.extend_from_slice(&45u16.to_le_bytes());
            c.extend_from_slice(&(0x08u16 | if e.utf8 { 0x800 } else { 0 }).to_le_bytes());
            c.extend_from_slice(&0u16.to_le_bytes());
            c.extend_from_slice(&e.time.to_le_bytes());
            c.extend_from_slice(&e.date.to_le_bytes());
            c.extend_from_slice(&e.crc.to_le_bytes());
            c.extend_from_slice(&0xFFFF_FFFFu32.to_le_bytes());
            c.extend_from_slice(&0xFFFF_FFFFu32.to_le_bytes());
            c.extend_from_slice(&(e.name.len() as u16).to_le_bytes());
            c.extend_from_slice(&28u16.to_le_bytes());
            c.extend_from_slice(&0u16.to_le_bytes()); // comment
            c.extend_from_slice(&0u16.to_le_bytes()); // disk
            c.extend_from_slice(&0u16.to_le_bytes()); // internal attr
            c.extend_from_slice(&((0o100644u32) << 16).to_le_bytes());
            c.extend_from_slice(&0xFFFF_FFFFu32.to_le_bytes());
            c.extend_from_slice(&e.name);
            c.extend_from_slice(&1u16.to_le_bytes());
            c.extend_from_slice(&24u16.to_le_bytes());
            c.extend_from_slice(&e.size.to_le_bytes());
            c.extend_from_slice(&e.size.to_le_bytes());
            c.extend_from_slice(&e.offset.to_le_bytes());
        }
        let cd_size = c.len() as u64;
        let n = self.entries.len() as u64;
        let z64_start = cd_start + cd_size;
        // ZIP64 끝 레코드
        c.extend_from_slice(&0x06064b50u32.to_le_bytes());
        c.extend_from_slice(&44u64.to_le_bytes());
        c.extend_from_slice(&45u16.to_le_bytes());
        c.extend_from_slice(&45u16.to_le_bytes());
        c.extend_from_slice(&0u32.to_le_bytes());
        c.extend_from_slice(&0u32.to_le_bytes());
        c.extend_from_slice(&n.to_le_bytes());
        c.extend_from_slice(&n.to_le_bytes());
        c.extend_from_slice(&cd_size.to_le_bytes());
        c.extend_from_slice(&cd_start.to_le_bytes());
        // ZIP64 위치 표시
        c.extend_from_slice(&0x07064b50u32.to_le_bytes());
        c.extend_from_slice(&0u32.to_le_bytes());
        c.extend_from_slice(&z64_start.to_le_bytes());
        c.extend_from_slice(&1u32.to_le_bytes());
        // 끝 레코드
        let n16 = if n > 0xFFFF { 0xFFFF } else { n as u16 };
        c.extend_from_slice(&0x06054b50u32.to_le_bytes());
        c.extend_from_slice(&0u16.to_le_bytes());
        c.extend_from_slice(&0u16.to_le_bytes());
        c.extend_from_slice(&n16.to_le_bytes());
        c.extend_from_slice(&n16.to_le_bytes());
        c.extend_from_slice(&(cd_size.min(0xFFFF_FFFF) as u32).to_le_bytes());
        c.extend_from_slice(&(cd_start.min(0xFFFF_FFFF) as u32).to_le_bytes());
        c.extend_from_slice(&0u16.to_le_bytes());
        self.offset += c.len() as u64;
        c
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn python_can_read() {
        let mut z = ZipWriter::new();
        let mut out = Vec::new();
        for (name, data) in [("a.jpg", b"hello".to_vec()), ("사진.mov", vec![7u8; 100_000])] {
            out.extend(z.start(name));
            z.data(&data);
            out.extend(&data);
            out.extend(z.end());
        }
        out.extend(z.finish());
        let p = std::env::temp_dir().join("zipstream-test.zip");
        std::fs::write(&p, &out).unwrap();
        let r = std::process::Command::new("python3")
            .args(["-c", "import sys,zipfile;z=zipfile.ZipFile(sys.argv[1]);assert z.testzip() is None;print(sorted((i.filename,i.file_size) for i in z.infolist()))"])
            .arg(&p)
            .output();
        if let Ok(o) = r {
            if o.status.code().is_some() && !String::from_utf8_lossy(&o.stderr).contains("No such file") {
                assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
                assert!(String::from_utf8_lossy(&o.stdout).contains("('사진.mov', 100000)"));
            }
        }
    }
}
