use std::fs;
fn main(){
    fs::create_dir("d").unwrap();
    fs::write("d/f","abc").unwrap();
    let e=fs::read_dir("d").unwrap().next().unwrap().unwrap();
    fs::write("d/f","z").unwrap();
    println!("{:?}",e.metadata().map(|m|m.len()));
    fs::remove_file("d/f").unwrap();
    println!("{:?}",e.metadata().map(|m|m.len()));
}
