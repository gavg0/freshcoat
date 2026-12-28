//! Files with the header of a loop and no frames macOS could show. Tests of other crates use this one, too.
#![allow(dead_code)]

pub fn boxed(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
    [&(body.len() as u32 + 8).to_be_bytes()[..], kind, body].concat()
}

pub fn numbers(numbers: &[u32]) -> Vec<u8> {
    numbers.iter().flat_map(|number| number.to_be_bytes()).collect()
}

pub struct Film {
    pub seconds: f64,
    pub kind: &'static [u8; 4],
    pub codec: &'static [u8; 4],
    pub is_elsewhere: bool,
    pub width: u32,
    pub tracks: usize,
}

impl Default for Film {
    fn default() -> Self {
        Self { seconds: 8.0, kind: b"vide", codec: b"hvc1", is_elsewhere: false, width: 1920, tracks: 1 }
    }
}

impl Film {
    fn track(&self) -> Vec<u8> {
        let tkhd = boxed(b"tkhd", &[vec![0; 76], numbers(&[self.width << 16, 1080 << 16])].concat());
        let hdlr = boxed(b"hdlr", &[&[0; 8][..], self.kind, &[0; 12]].concat());
        let place = boxed(b"url ", &numbers(&[u32::from(!self.is_elsewhere)]));
        let dinf = boxed(b"dinf", &boxed(b"dref", &[numbers(&[0, 1]), place].concat()));
        let stsd = boxed(b"stsd", &[numbers(&[0, 1]), boxed(self.codec, &[0; 70])].concat());
        let minf = boxed(b"minf", &[dinf, boxed(b"stbl", &stsd)].concat());
        boxed(b"trak", &[tkhd, boxed(b"mdia", &[hdlr, minf].concat())].concat())
    }

    /// A file as Freshcoat's loops are, with these bytes for its frames.
    pub fn bytes(&self, frames: &[u8]) -> Vec<u8> {
        let mvhd = boxed(b"mvhd", &[numbers(&[0, 0, 0, 600, (self.seconds * 600.0) as u32]), vec![0; 80]].concat());
        let tracks: Vec<u8> = (0..self.tracks).flat_map(|_| self.track()).collect();
        [boxed(b"ftyp", b"qt  \0\0\0\0qt  "), boxed(b"moov", &[mvhd, tracks].concat()), boxed(b"mdat", frames)].concat()
    }
}

pub fn film(frames: &[u8]) -> Vec<u8> {
    Film::default().bytes(frames)
}
