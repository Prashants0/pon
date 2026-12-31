//! Memory for the interpreters: finds every access outside a live object and
//! every read of bytes that were never written.
use tovi_ir::Ty;

/// Addresses are far apart from small integers, and objects from each other.
const BASE: u64 = 1 << 20;
const GAP: usize = 32;
/// Programs that need more than this are given up on.
pub const LIMIT: usize = 64 << 20;

struct Object { start: usize, size: usize, live: bool, constant: bool, heap: bool }

#[derive(Default)]
pub struct Memory { bytes: Vec<u8>, written: Vec<bool>, objects: Vec<Object> }

pub type Res<T> = Result<T, String>;

impl Memory {
    /// A new object with undefined contents, or None beyond the limit.
    pub fn alloc(&mut self, size: usize) -> Option<u64> { self.object(size, false, false) }

    /// Fill in what is known only now of a constant.
    pub fn fill_constant(&mut self, at: u64, bytes: &[u8]) { self.bytes[(at - BASE) as usize..][..bytes.len()].copy_from_slice(bytes) }
    pub fn constant(&mut self, text: &[u8]) -> Option<u64> {
        let at = self.object(text.len(), true, false)?;
        let i = (at - BASE) as usize;
        self.bytes[i..i + text.len()].copy_from_slice(text);
        self.written[i..i + text.len()].fill(true);
        Some(at)
    }

    pub fn malloc(&mut self, size: u64) -> Option<u64> { self.object(usize::try_from(size).ok()?, false, true) }

    fn object(&mut self, size: usize, constant: bool, heap: bool) -> Option<u64> {
        let start = (self.bytes.len() + GAP).next_multiple_of(16);
        let end = start.checked_add(size).filter(|&e| e <= LIMIT)?;
        self.bytes.resize(end, 0xAA);
        self.written.resize(end, false);
        self.objects.push(Object { start, size, live: true, constant, heap });
        Some(BASE + start as u64)
    }

    /// End the life of an object from `alloc`.
    pub fn end(&mut self, at: u64) {
        if let Some(i) = self.find(at) { self.objects[i].live = false }
        while let Some(o) = self.objects.last() && !o.live {
            let start = o.start;
            self.objects.pop();
            let keep = self.objects.last().map_or(0, |o| o.start + o.size);
            self.bytes.truncate(keep.min(start));
            self.written.truncate(keep.min(start));
        }
    }

    pub fn free(&mut self, at: u64) -> Res<()> {
        if at == 0 { return Ok(()) }
        match self.find(at) {
            Some(i) if self.objects[i].live && self.objects[i].heap && self.objects[i].start as u64 + BASE == at => { self.end(at); Ok(()) }
            _ => Err(format!("free of {at:#x}, which is not a live heap object")),
        }
    }

    /// None beyond the limit.
    pub fn realloc(&mut self, at: u64, size: u64) -> Res<Option<u64>> {
        if at == 0 { return Ok(self.malloc(size)) }
        let old = match self.find(at) {
            Some(i) if self.objects[i].live && self.objects[i].heap && self.objects[i].start as u64 + BASE == at => self.objects[i].size,
            _ => return Err(format!("realloc of {at:#x}, which is not a live heap object")),
        };
        let Some(new) = self.malloc(size) else { return Ok(None) };
        self.copy(new, at, old.min(size as usize) as u64)?;
        self.free(at)?;
        Ok(Some(new))
    }

    /// Heap objects that were not freed.
    pub fn leaks(&self) -> usize { self.objects.iter().filter(|o| o.heap && o.live).count() }

    fn find(&self, at: u64) -> Option<usize> {
        let at = at.checked_sub(BASE)? as usize;
        self.objects.partition_point(|o| o.start <= at).checked_sub(1)
    }

    /// Index of `size` accessible bytes. Nothing is accessible at any address when `size` is 0.
    fn range(&self, at: u64, size: u64, write: bool) -> Res<std::ops::Range<usize>> {
        if size == 0 { return Ok(0..0) }
        let o = self.find(at).map(|i| &self.objects[i]).ok_or_else(|| format!("access to {at:#x}, where nothing is"))?;
        let i = (at - BASE) as usize;
        if size > o.size as u64 || i - o.start > o.size - size as usize { return Err(format!("{size} bytes at offset {} of an object of {}", i - o.start, o.size)) }
        if !o.live { return Err("access to an object that is gone".into()) }
        if write && o.constant { return Err("write to a constant".into()) }
        Ok(i..i + size as usize)
    }

    /// Text is read and written several bytes at a time, wherever it is.
    fn misaligned(ty: Ty, at: u64) -> bool { !matches!(ty, Ty::U16 | Ty::U32 | Ty::U64) && at % ty.size() as u64 != 0 }

    pub fn load(&self, ty: Ty, at: u64) -> Res<u64> {
        if Self::misaligned(ty, at) { return Err(format!("misaligned read of {ty:?}")) }
        let b = self.read(at, ty.size() as u64)?;
        let v = b.iter().rev().fold(0, |v, &b| v << 8 | b as u64);
        if ty == Ty::Bool && v > 1 { return Err(format!("read of a bool that is {v}")) }
        Ok(v)
    }

    /// Like `load`, but None when some of the bytes were never written.
    pub fn load_any(&self, ty: Ty, at: u64) -> Res<Option<u64>> {
        let r = self.range(at, ty.size() as u64, false)?;
        if !Self::misaligned(ty, at) && self.written[r].contains(&false) { return Ok(None) }
        self.load(ty, at).map(Some)
    }

    /// Write a value that `load_any` did not know.
    pub fn store_undefined(&mut self, ty: Ty, at: u64) -> Res<()> {
        self.store(ty, at, 0)?;
        let i = (at - BASE) as usize;
        self.written[i..i + ty.size() as usize].fill(false);
        Ok(())
    }

    pub fn store(&mut self, ty: Ty, at: u64, v: u64) -> Res<()> {
        if Self::misaligned(ty, at) { return Err(format!("misaligned write of {ty:?}")) }
        self.write(at, &v.to_le_bytes()[..ty.size() as usize])
    }

    pub fn read(&self, at: u64, size: u64) -> Res<&[u8]> {
        let r = self.range(at, size, false)?;
        if let Some(i) = self.written[r.clone()].iter().position(|w| !w) { return Err(format!("byte {i} of {size} was never written")) }
        Ok(&self.bytes[r])
    }

    pub fn write(&mut self, at: u64, b: &[u8]) -> Res<()> {
        let r = self.range(at, b.len() as u64, true)?;
        self.bytes[r.clone()].copy_from_slice(b);
        self.written[r].fill(true);
        Ok(())
    }

    /// As C's `memmove`; undefined bytes stay undefined.
    pub fn copy(&mut self, to: u64, from: u64, size: u64) -> Res<()> {
        let (t, f) = (self.range(to, size, true)?, self.range(from, size, false)?);
        self.bytes.copy_within(f.clone(), t.start);
        self.written.copy_within(f, t.start);
        Ok(())
    }

    /// `copy` for places that must be the same or apart.
    pub fn copy_apart(&mut self, to: u64, from: u64, size: u64, align: u32) -> Res<()> {
        if to != from && to.abs_diff(from) < size { return Err("copy between overlapping places".into()) }
        if size > 0 && (to | from) % align as u64 != 0 { return Err("misaligned copy".into()) }
        self.copy(to, from, size)
    }
}

/// The text of `{:?}`.
pub fn debug_text(ty: Ty, bits: u64) -> String {
    match ty {
        Ty::F64 => format!("{:?}", f64::from_bits(bits)),
        Ty::F32 => format!("{:?}", f32::from_bits(bits as u32)),
        _ => text(ty, bits),
    }
}

/// The text `PrintVal` prints.
pub fn text(ty: Ty, bits: u64) -> String {
    match ty {
        Ty::Unit => "()".into(),
        Ty::Bool => (bits != 0).to_string(),
        Ty::F64 => f64::from_bits(bits).to_string(),
        Ty::F32 => f32::from_bits(bits as u32).to_string(),
        _ => crate::interp::wide(ty, bits).to_string(),
    }
}
