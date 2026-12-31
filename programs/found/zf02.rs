// Doubling aliases without a circle: Tovi needed seconds, and time for twice as many types with each step.
type L0=i32;
type L1=(L0,L0);
type L2=(L1,L1);
type L3=(L2,L2);
type L4=(L3,L3);
type L5=(L4,L4);
type L6=(L5,L5);
type L7=(L6,L6);
type L8=(L7,L7);
type L9=(L8,L8);
type L10=(L9,L9);
type L11=(L10,L10);
type L12=(L11,L11);
type L13=(L12,L12);
type L14=(L13,L13);
type L15=(L14,L14);
type L16=(L15,L15);
type L17=(L16,L16);
type L18=(L17,L17);
type L19=(L18,L18);
type L20=(L19,L19);
type L21=(L20,L20);
type L22=(L21,L21);
type L23=(L22,L22);
type L24=(L23,L23);
#[derive(Clone)] struct B(L24);
#[derive(Clone)] struct A(Vec<B>);
fn f(x:A){let _=x.clone();} fn main(){}
