//! An inventory with typed ids, errors, and a checked `impl` of traits by macros over generics.
use std::collections::BTreeMap;
use std::fmt::{Debug, Display, Formatter};
use std::marker::PhantomData;

pub struct Id<T> { raw: u32, _of: PhantomData<T> }

macro_rules! simple_impls {
    ($ty:ident<$g:ident> by $field:ident) => {
        impl<$g> Clone for $ty<$g> { fn clone(&self) -> Self { *self } }
        impl<$g> Copy for $ty<$g> {}
        impl<$g> PartialEq for $ty<$g> { fn eq(&self, o: &Self) -> bool { self.$field == o.$field } }
        impl<$g> Eq for $ty<$g> {}
        impl<$g> PartialOrd for $ty<$g> { fn partial_cmp(&self, o: &Self) -> Option<std::cmp::Ordering> { Some(self.cmp(o)) } }
        impl<$g> Ord for $ty<$g> { fn cmp(&self, o: &Self) -> std::cmp::Ordering { self.$field.cmp(&o.$field) } }
    };
}
simple_impls!(Id<T> by raw);

trait Entity { const PREFIX: char; const KIND: &'static str; }
impl<T: Entity> Display for Id<T> { fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result { write!(f, "{}{:04}", T::PREFIX, self.raw) } }
impl<T: Entity> Debug for Id<T> { fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result { write!(f, "Id({self})") } }

pub struct Store<T> { items: BTreeMap<Id<T>, T>, next: u32 }
impl<T: Entity> Store<T> {
    fn add(&mut self, t: T) -> Id<T> { self.next += 1; let id = Id { raw: self.next, _of: PhantomData }; self.items.insert(id, t); id }
    fn get(&self, id: Id<T>) -> Result<&T, StoreError> { self.items.get(&id).ok_or(StoreError::Missing { kind: T::KIND, id: id.raw }) }
    fn get_mut(&mut self, id: Id<T>) -> Result<&mut T, StoreError> { self.items.get_mut(&id).ok_or(StoreError::Missing { kind: T::KIND, id: id.raw }) }
}
impl<T> Default for Store<T> { fn default() -> Self { Store { items: BTreeMap::new(), next: 0 } } }

macro_rules! errors {
    ($(#[$m:meta])* $vis:vis enum $name:ident { $($(#[$vm:meta])* $v:ident { $($f:ident: $t:ty),* } => $fmt:literal),+ $(,)? }) => {
        $(#[$m])* $vis enum $name { $($(#[$vm])* $v { $($f: $t),* }),+ }
        impl Display for $name {
            fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result { match self { $(Self::$v { $($f),* } => write!(f, $fmt, $($f = $f),*)),+ } }
        }
        impl std::error::Error for $name {}
    };
}
errors! {
    #[derive(Debug, PartialEq)]
    #[non_exhaustive]
    pub enum StoreError {
        Missing { kind: &'static str, id: u32 } => "no {kind} number {id}",
        /// Somebody wants more than there is.
        TooFew { name: String, wanted: u32, there: u32 } => "{wanted} of {name:?} wanted, {there} there",
        Closed {} => "closed",
    }
}

macro_rules! entities {
    ($($name:ident($prefix:literal) in $store:ident { $($f:ident: $t:ty $(= $d:expr)?),* $(,)? })+) => {
        $(
            #[derive(Debug, Clone)] pub struct $name { $($f: $t),* }
            impl Entity for $name { const PREFIX: char = $prefix; const KIND: &'static str = stringify!($store); }
        )+
        #[derive(Default)] pub struct Shop { $($store: Store<$name>,)+ closed: bool }
        impl Shop { fn sizes(&self) -> Vec<(&'static str, usize)> { vec![$((stringify!($store), self.$store.items.len())),+] } }
    };
}
entities! {
    Product('P') in products { name: String, price: u64, left: u32 }
    Customer('C') in customers { name: String, owes: u64 }
    Order('O') in orders { by: Id<Customer>, of: Vec<(Id<Product>, u32)> }
}

impl Shop {
    fn order(&mut self, by: Id<Customer>, of: &[(Id<Product>, u32)]) -> Result<Id<Order>, StoreError> {
        if self.closed { return Err(StoreError::Closed {}); }
        let mut sum = 0;
        for &(id, n) in of {
            let p = self.products.get(id)?;
            if p.left < n { return Err(StoreError::TooFew { name: p.name.clone(), wanted: n, there: p.left }); }
            sum += p.price * u64::from(n);
        }
        self.customers.get_mut(by)?.owes += sum;
        for &(id, n) in of { self.products.get_mut(id)?.left -= n; }
        Ok(self.orders.add(Order { by, of: of.to_vec() }))
    }
}

fn main() {
    let mut shop = Shop::default();
    let [tea, pot] = [("tea", 450, 10), ("pot", 2_300, 1)].map(|(n, price, left)| shop.products.add(Product { name: n.into(), price, left }));
    let ann = shop.customers.add(Customer { name: "Ann".into(), owes: 0 });
    let nobody = Id { raw: 77, _of: PhantomData };
    macro_rules! show { ($e:expr) => { match $e { Ok(v) => println!("{} => {v:?}", stringify!($e)), Err(e) => println!("{} => error: {e}", stringify!($e)) } }; }
    show!(shop.order(ann, &[(tea, 2), (pot, 1)]));
    show!(shop.order(ann, &[(tea, 8), (pot, 1)]));
    show!(shop.order(nobody, &[(tea, 1)]));
    show!(shop.order(ann, &[(Id { raw: 9, _of: PhantomData }, 1)]));
    shop.closed = true;
    show!(shop.order(ann, &[]));
    println!("{} owes {}.{:02}", shop.customers.get(ann).unwrap().name, shop.customers.items[&ann].owes / 100, shop.customers.items[&ann].owes % 100);
    println!("{:?}", shop.sizes());
    for (id, o) in &shop.orders.items { println!("{id}: {o:?} {}", o.by); }
    println!("{:?}", shop.products.items);
}
