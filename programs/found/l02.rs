use std::rc::Rc;
struct User { name: Rc<str>, age: u32 }
struct Db { users: Vec<User>, best: Option<u32> }
fn oldest(db: &Db) -> u32 { db.users.iter().map(|u| u.age).max().unwrap_or(0) }
fn find(db: &Db, i: usize) -> u32 { db.users.get(i).map(|u| u.age).unwrap_or(1) }
fn take(db: &mut Db) -> u32 { db.best.take().unwrap_or(2) }
fn main() {
    let mut db = Db { users: vec![User { name: "a".into(), age: 3 }], best: None };
    println!("{} {} {} {}", oldest(&db), find(&db, 0), take(&mut db), db.users[0].name);
}
