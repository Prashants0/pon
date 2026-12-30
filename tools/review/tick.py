"""Does a changed text always show in size, time and number of the file? A read is a mix; were the stamps before and after it the same?"""
import multiprocessing as mp, os, sys, tempfile, time, collections
B = getattr(os, 'O_BINARY', 0); N = 300000
def writer(f, gap):
    h = os.open(f, os.O_WRONLY | B); k = 0; t = [b'a' * N, b'b' * N]
    while 1:
        k += 1; os.lseek(h, 0, 0); os.write(h, t[k % 2])
        if gap: time.sleep(gap)
def stamp(h): s = os.fstat(h); return s.st_dev, s.st_ino, s.st_size, s.st_mtime_ns, s.st_ctime_ns if os.name != 'nt' else 0
if __name__ == '__main__':
    for gap in (0, .001, .005):
        f = tempfile.mkdtemp() + '/t'; open(f, 'wb').write(b'a' * N); w = mp.Process(target=writer, args=(f, gap), daemon=True); w.start(); time.sleep(.5); c = collections.Counter(); e = time.time() + 12
        while time.time() < e:
            h = os.open(f, os.O_RDONLY | B); a = stamp(h); d = b''
            while x := os.read(h, 1 << 20): d += x
            g = os.open(f, os.O_RDONLY | B); b = stamp(g); os.close(g); os.close(h)
            c[('mix' if len(set((d[0], d[-1]))) > 1 or d.count(d[:1]) != N else 'whole') + (', noticed' if a != b else ', NOT noticed' if len(set((d[0], d[-1]))) > 1 or d.count(d[:1]) != N else ', quiet')] += 1
        w.kill(); print(f'{sys.platform} pause {gap * 1e3:g} ms: {dict(c)}', flush=True)
