struct SegmentTree<T, F> {
    n: usize,
    tree: Vec<T>,
    identity: T,
    combine: F,
}

impl<T: Clone, F: Fn(&T, &T) -> T> SegmentTree<T, F> {
    fn from_slice(data: &[T], identity: T, combine: F) -> Self {
        let n = data.len().next_power_of_two();
        let mut tree = vec![identity.clone(); 2 * n];
        for (i, item) in data.iter().enumerate() {
            tree[n + i] = item.clone();
        }
        for i in (1..n).rev() {
            tree[i] = combine(&tree[2 * i], &tree[2 * i + 1]);
        }
        Self { n, tree, identity, combine }
    }

    fn update(&mut self, mut pos: usize, val: T) {
        pos += self.n;
        self.tree[pos] = val;
        pos /= 2;
        while pos >= 1 {
            self.tree[pos] = (self.combine)(&self.tree[2 * pos], &self.tree[2 * pos + 1]);
            pos /= 2;
        }
    }

    fn query(&self, mut l: usize, mut r: usize) -> T {
        l += self.n;
        r += self.n;
        let mut res_l = self.identity.clone();
        let mut res_r = self.identity.clone();
        while l < r {
            if l % 2 == 1 {
                res_l = (self.combine)(&res_l, &self.tree[l]);
                l += 1;
            }
            if r % 2 == 1 {
                r -= 1;
                res_r = (self.combine)(&self.tree[r], &res_r);
            }
            l /= 2;
            r /= 2;
        }
        (self.combine)(&res_l, &res_r)
    }
}

fn main() {
    let arr = [5i64, 2, 9, 1, 7, 6, 3, 8, 4];
    let mut sum_st = SegmentTree::from_slice(&arr, 0i64, |a, b| a + b);
    let mut min_st = SegmentTree::from_slice(&arr, i64::MAX, |&a, &b| a.min(b));
    let mut max_st = SegmentTree::from_slice(&arr, i64::MIN, |&a, &b| a.max(b));

    println!("init sum[1..6]={} min[1..6]={} max[1..6]={}", sum_st.query(1, 6), min_st.query(1, 6), max_st.query(1, 6));
    sum_st.update(3, 15);
    min_st.update(3, 15);
    max_st.update(3, 15);
    println!("after arr[3]=15: sum[1..6]={} min[1..6]={} max[1..6]={}", sum_st.query(1, 6), min_st.query(1, 6), max_st.query(1, 6));
    println!("full [0..9]: sum={} min={} max={}", sum_st.query(0, 9), min_st.query(0, 9), max_st.query(0, 9));
}
