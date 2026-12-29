use std::fmt;

struct RingBuffer<T> {
    buf: Vec<Option<T>>,
    head: usize,
    len: usize,
    overwrites: usize,
}

impl<T> RingBuffer<T> {
    fn with_capacity(cap: usize) -> Self {
        assert!(cap > 0);
        let mut buf = Vec::with_capacity(cap);
        for _ in 0..cap {
            buf.push(None);
        }
        Self { buf, head: 0, len: 0, overwrites: 0 }
    }

    fn capacity(&self) -> usize {
        self.buf.len()
    }

    fn len(&self) -> usize {
        self.len
    }

    fn push_overwrite(&mut self, item: T) -> Option<T> {
        let cap = self.capacity();
        if self.len == cap {
            let evicted = self.buf[self.head].replace(item);
            self.head = (self.head + 1) % cap;
            self.overwrites += 1;
            evicted
        } else {
            let tail = (self.head + self.len) % cap;
            self.buf[tail] = Some(item);
            self.len += 1;
            None
        }
    }

    fn pop_front(&mut self) -> Option<T> {
        if self.len == 0 {
            return None;
        }
        let item = self.buf[self.head].take();
        self.head = (self.head + 1) % self.capacity();
        self.len -= 1;
        item
    }

    fn get(&self, index: usize) -> Option<&T> {
        if index >= self.len {
            return None;
        }
        let pos = (self.head + index) % self.capacity();
        self.buf[pos].as_ref()
    }

    fn iter(&self) -> RingIter<'_, T> {
        RingIter { rb: self, idx: 0 }
    }
}

struct RingIter<'a, T> {
    rb: &'a RingBuffer<T>,
    idx: usize,
}

impl<'a, T> Iterator for RingIter<'a, T> {
    type Item = &'a T;
    fn next(&mut self) -> Option<Self::Item> {
        let item = self.rb.get(self.idx)?;
        self.idx += 1;
        Some(item)
    }
}

impl<T: fmt::Display> fmt::Display for RingBuffer<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[")?;
        for (i, v) in self.iter().enumerate() {
            if i > 0 {
                write!(f, ", ")?;
            }
            write!(f, "{v}")?;
        }
        write!(f, "]")
    }
}

fn main() {
    let mut rb = RingBuffer::with_capacity(4);
    for i in 1..=7 {
        let ev = rb.push_overwrite(i * 10);
        if let Some(old) = ev {
            println!("evicted {old} when pushing {}", i * 10);
        }
    }
    println!("buffer={rb} len={} overwrites={}", rb.len(), rb.overwrites);
    println!("pop={:?} pop={:?}", rb.pop_front(), rb.pop_front());
    rb.push_overwrite(80);
    rb.push_overwrite(90);
    println!("after refill={rb} sum={}", rb.iter().copied().sum::<i32>());
}
