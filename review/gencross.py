import sys
S=[l.rstrip('\n') for l in open('stm.txt')]; skip=set(map(int,sys.argv[2:]))
pre='''
#[derive(Clone, Copy, PartialEq, Debug)] enum E { A, B(i32) }
#[inline(never)] fn id(x: u32) -> u32 { x } fn two(a: u32, b: u32) -> u32 { a * 3 + b } struct P { a: u32, b: u32 }
'''
kinds={'loop':'for j in 0..=i {{ println!("{k} {{}} {{}} {{}}", j, {{ {s} j }}, 5i16.wrapping_add(1)); }}','print':'println!("{k} {{}} {{}} {{}}", id(i), {{ {s} i }}, 5i16.wrapping_add(1));','call':'let z = two(id(i), {{ {s} i }}); println!("{k} {{z}}");','bin':'let z = id(i) + {{ {s} i }}; println!("{k} {{z}}");','lit':'let z = P {{ a: id(i), b: {{ {s} i }} }}; println!("{k} {{}} {{}}", z.a, z.b);'}
form=kinds[sys.argv[1]]; o=pre; m='fn main() {\n'
for k,s in enumerate(S):
    if k in skip: continue
    D={'s':'let s = "12";','st':'let st = String::from("12");','v':'let v = vec![1, 2, 3];','a':'let a = [1, 2, 3];','t':'let t = (1, 2);','o':'let o = Some(3);','r':'let r: Result<i32, u8> = Ok(3);','e':'let e = E::A;'}
    A={'w':('u128','77'),'n':('i32','-7'),'f':('f64','2.5'),'b':('bool','true'),'c':('char',"'b'")}
    import re
    W=set(re.findall(r"(?<![\w'.\"])[a-z]+\b",re.sub(r'"[^"{]*"','',s)))
    loc=' '.join(D[x] for x in D if x in W); ps=[x for x in A if x in W]
    o+=f"fn g{k}(i: u32"+''.join(f', {x}: {A[x][0]}' for x in ps)+f") {{ {loc} "+form.format(k=k,s=s)+" }\n"
    m+=f" g{k}(3"+''.join(', '+A[x][1] for x in ps)+");\n"
print(o+m+'}')
