import subprocess as sp, tempfile, pathlib, sys, random
pon = str(pathlib.Path(sys.argv[1]).resolve())
def compare(name, src):
    with tempfile.TemporaryDirectory() as d:
        p=pathlib.Path(d)
        for ext in ['rs','pon']: (p/('test.'+ext)).write_text(src)
        for mode in [False,True]:
            results=[]
            for cmd in [['rustc','--edition=2024','-Awarnings','test.rs']+['-O']*mode,[pon,'build','--no-daemon','test.pon']+['--release']*mode]:
                sp.run(cmd+['-o','out'],cwd=d,check=True,timeout=60)
                r=sp.run(['./out'],cwd=d,capture_output=True,timeout=8)
                results.append((r.returncode,r.stdout))
            if results[0]!=results[1]:
                print(src,flush=True)
                raise Exception((name,mode,results))
            print(name,mode,len(r.stdout),r.returncode,flush=True)
def machine(k):
    rng=random.Random(k)
    arms=[]
    for i in range(4):
        stay=rng.randrange(2,10)
        arms.append(f'''{i} => {{
        x=x.wrapping_mul({3+2*i}).wrapping_add(b);
        if b%{stay}==0 {{s={i};continue;}}
        let mut j=0;
        while j<(b&7) {{
            if s=={i} {{ x^=j; if j=={k%5} {{s=(b+j)&3;}} }}
            else {{ x=x.wrapping_add(j); if x&7==1 {{break;}} }}
            j+=1;
        }}
        if b&1==0 {{s={i};}} else if x&3==0 {{s={(i+1)%4};}} else {{s=(s+b)&3;}}
        }}''')
    return f'''#[inline(never)] fn m{k}(a:&mut [u32],mut s:u32)->u32{{
        let mut i=0usize;let mut x=17u32;
        while i<700 {{
            let idx=i%a.len(); let b=a[idx]; a[idx]=x^b; i+=1;
            match s {{ {','.join(arms)}, _=>break }}
        }} x^s^a[1]
    }}'''
for n in range(0,32,8):
    compare('machine'+str(n),''.join(machine(k) for k in range(n,n+8))+
        'fn main(){let mut a=[1u32,5,12,9,17,31,66,33,7];'+''.join(f'println!("{{}}",m{k}(&mut a,{k%4}));' for k in range(n,n+8))+'}')
for ty in ['u64','f64']:
    variables=range(38)
    compare(ty,'''#[inline(never)] fn mix(x:u64)->u64{x.wrapping_mul(31337)^12345}
    #[inline(never)] fn pressure(mut x:u64){
    '''+''.join(f'let mut a{i}=(mix(x+{i})%997) as {ty};' for i in variables)+'''
    let mut i=0;while i<90 {i+=1;let mut j=0;while j<i {x=mix(x);j+=1;}
    match x%38 {'''+''.join(f'{i}=>a{i}+=((x%97) as {ty}),' for i in variables)+'_=>{} } }'+
    ''.join(f'println!("{{}}",a{i} as u64);' for i in variables)+'} fn main(){pressure(71);}')
for t in ['i8','u8','i16','u16']:
    compare(t,f'''#[inline(never)] fn g(x:{t})->{t}{{x.wrapping_add(91)}}
    #[inline(never)] fn h(a:&mut [{t}],i:usize,y:u64)->u64{{
        let z=a[i]; a[i]=y as {t};
        let v=(y as {t}).wrapping_mul(z).wrapping_sub(35);
        let w=if v<z {{v^z}} else {{v.wrapping_add(z)}};
        let q=(w>>2) as u64; let r=g(w);
        q ^ (r as u32 as u64) ^ ((w as i64) as u64) ^ ((w/3) as u64) ^ ((z%7) as u64)
    }}
    fn main(){{let mut a=[0{t};17];let mut i=0usize;let mut x=1234567890123456789u64;
    while i<65536 {{ x=x.wrapping_mul(31337)^h(&mut a,i%17,x);i+=1;if i%1024==0 {{println!("{{}}",x);}} }} }}''')
compare('div','''#[inline(never)] fn f(a:u64,b:u64){println!("{} {}",a/b,a%b);}
fn main(){let a=[1u64,65535,65536,2147483647,2147483648,4294967295,4294967296,4294967297,18446744073709551615];
for i in 0..9 {for j in 0..9 {f(a[i],a[j]);}}}''')
for name in ['scanner','machine']:
    src=pathlib.Path('crates/pon_fuzz/bench/'+name+'.pon').read_text()
    compare(name,src.replace('6000000','351').replace('200000','517').replace('0..40','0..3'))
compare('trap','''#[inline(never)] fn run(a:&mut [usize],mut s:usize){
    let mut i=0;
    loop {
        let b=a[i]; a[i]=i+3;
        println!("{} {} {}",s,i,b);
        i+=1;
        match s {
            0=>{ if b==3 {s=1;} else {s=0;} },
            1=>{ if b==7 {s=0;} else {s=1;} },
            _=>break
        }
    }
}
fn main(){run(&mut [0,1,3,5,6,7,4,5,3,1],0);}''')
compare('memory','''use std::sync::atomic::{AtomicU32,Ordering};
#[inline(never)] fn replace(a:&mut [u32],v:u32){a[0]=v;}
#[inline(never)] fn step(a:&mut [u32],b:&AtomicU32,x:u32)->u32{
    let prev=a[0];replace(a,x);
    let next=a[0];a[0]=prev^x;
    let old=b.fetch_add(next,Ordering::SeqCst);
    let y=prev.wrapping_add(next);
    if next<old {y^a[0]} else {y.wrapping_sub(b.load(Ordering::SeqCst))}
}
fn main(){let b=AtomicU32::new(0);let mut a=[19u32];let mut x=77u32;
for _ in 0..173 {x=step(&mut a,&b,x);println!("{}",x);}}''')
compare('signed','''#[inline(never)] fn f(a:i64,b:i64){if a!=i64::MIN||b!=-1 {println!("{} {}",a/b,a%b);}}
fn main(){let a=[-1i64,1,-65537,65535,2147483647,-2147483648,2147483648,4294967295,4294967296,4294967297,i64::MIN,i64::MAX];
for i in 0..12 {for j in 0..12 {f(a[i],a[j]);}}}''')
compare('bool','''#[inline(never)] fn probe(buf:&mut [bool],a:u64,b:u64,i:usize)->u64{
    let u=(a as u8).wrapping_add(223);
    let v=(b as i8).wrapping_mul(91);
    let z=(u<27) ^ (v>0);
    let before=buf[i];buf[i]=z;
    let other=buf[(i+1)%buf.len()];
    let n=(z as u8).wrapping_sub(before as u8);
    let lo=if z&other {n} else {v as u8};
    let r=(lo as i8) as u16;
    if buf[i]==other { (r as u64)^((v as u32) as u64) } else {(z as u64)^((lo as i8) as u64)}
}
fn main(){let mut buf=[false;13];let mut a=0xfeed0123456789abu64;
for i in 0..2048usize {a=a.wrapping_mul(31337)^probe(&mut buf,a,a>>17,i%13);if i%17==0{println!("{}",a);}}
println!("{:?}",buf);}''')
for t in ['u8','i8','u16','i16','u32','i32','u64','i64']:
    branches=''.join(f'if a[{j}] {op} b {{x=x.wrapping_mul({2*j+3}).wrapping_add({j});}}'
        for j,op in enumerate(['==','!=','<','>','<=','>=']))
    compare('load'+t,f'''#[inline(never)] fn check(a:&mut [{t}],b:{t},mut x:u64)->u64{{
        {branches}
        let old=a[0];a[0]=b;
        x^=(old.wrapping_add(a[1]) ^ a[3].wrapping_sub(a[5])) as u64;
        x=x.wrapping_add((a[2]|a[4]) as u64);
        x^((a[1]&a[5]) as u64)
    }}
    fn main(){{let mut a=[0{t};6];let mut x=0xfff00fff00000001u64;
    for i in 0..1000usize {{a[i%6]=(x>>11) as {t};x=check(&mut a,x as {t},x.wrapping_mul(31337));if i%31==0{{println!("{{}}",x);}}}}}}''')
