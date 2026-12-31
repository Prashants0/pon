"""endless.py TOVI [PART/OF] [check|debug|release] [PATTERN] [WORKERS]: programs with types, traits, functions, constants and texts that
grow, some without an end. Tovi must come to an end for each, with no more than SECONDS of processor time, either with a clear
error or with what rustc does. It may refuse what rustc accepts, but not accept what rustc refuses, unless only for a limit."""
import os, re, resource, subprocess, sys, tempfile
from concurrent.futures import ThreadPoolExecutor

TOVI = os.path.abspath(sys.argv[1])
part, of = map(int, sys.argv[2].split('/')) if len(sys.argv) > 2 else (1, 1)
mode = sys.argv[3] if len(sys.argv) > 3 else 'check'
pattern = re.compile(sys.argv[4] if len(sys.argv) > 4 else '.')
workers = int(sys.argv[5]) if len(sys.argv) > 5 else max(2, (os.cpu_count() or 2) - 1)
SECONDS = 10

def run(seconds, *command):
    """The limit is inherited, so nothing goes on even if this script or a process between is killed."""
    def limits(): resource.setrlimit(resource.RLIMIT_CPU, (seconds, seconds + 1))
    p = subprocess.run(command, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.PIPE, preexec_fn=limits)
    return p.returncode, p.stdout.decode('utf8', 'replace'), p.stderr.decode('utf8', 'replace')

# One line for each kind of program. `@` in a pattern stands for what is put into it again and again.
def nest(w,n,x):
    for _ in range(n): x=w.replace("@",x)
    return x
P={}
def add(k,t): P[k]=t+("" if "fn main" in t else "\nfn main(){}")+"\n"
# ---- endless types
G={"opt":"Option<T>","tup":"(T,T)","vec":"Vec<T>","arr":"[T;2]","own":"N<T>","two":"(T,u8)","ref":"&'static T","fn":"fn(T)->T","box":"Box<T>","res":"Result<T,T>","dyn":"Box<dyn Fn(T)->T>"}
B={"optbox":"Option<Box<N<@>>>","vec":"Vec<N<@>>","ref":"Option<&'static N<@>>","fnptr":"fn(N<@>)","rc":"std::rc::Rc<N<@>>","phantom":"std::marker::PhantomData<N<@>>","direct":"Option<N<@>>","opt2":"(Option<Box<N<@>>>,Option<Box<N<@>>>)","cellvec":"std::cell::RefCell<Vec<N<@>>>","dyn":"Box<dyn Fn(N<@>)>","map":"std::collections::HashMap<u8,N<@>>"}
for g,x in G.items():
    for b,y in B.items():
        if b not in("optbox","ref","fnptr") and g not in("opt","tup","own"): continue
        S1=f"struct N<T:'static>{{v:Option<Box<T>>,k:{y.replace('@',x)}}}"
        add(f"type {g} {b} declared",S1)
        add(f"type {g} {b} param",S1+" fn f(x:N<u8>){}")
        add(f"type {g} {b} refparam",S1+" fn f(x:&N<u8>){}")
        add(f"type {g} {b} used",S1+" fn f(x:&N<u8>)->bool{x.v.is_some()}")
E="struct N<T>{v:T,k:Option<Box<N<(T,T)>>>}"
add("type value none","struct N<T>{v:T,k:Option<Box<N<Option<T>>>>} fn main(){let x=N{v:1u8,k:None};}")
add("type value none tup",E+" fn main(){let x=N{v:1u8,k:None};}")
add("type derive","#[derive(Clone,Debug,PartialEq)] struct N<T>{v:T,k:Option<Box<N<Option<T>>>>}")
add("type derive used","#[derive(Clone,Debug,PartialEq)] struct N<T>{v:T,k:Option<Box<N<Option<T>>>>} fn f(x:&N<u8>)->bool{x==x}")
add("type derive tup","#[derive(Clone,Debug,PartialEq)] struct N<T>{v:T,k:Option<Box<N<(T,T)>>>}")
add("type derive tup used","#[derive(Clone,Debug,PartialEq)] struct N<T>{v:T,k:Option<Box<N<(T,T)>>>} fn f(x:&N<u8>)->bool{x==x}")
add("type mutual","struct A<T>{b:Option<Box<B<(T,T)>>>,v:Option<T>} struct B<T>{a:Vec<A<T>>,v:Option<T>} fn f(x:A<u8>){}")
add("type enum tup","enum N<T>{L(T),K(Box<N<(T,T)>>)} fn f(x:N<u8>){}")
add("type swap finite","struct N<A,B>{a:Option<A>,b:Option<B>,k:Option<Box<N<B,A>>>} fn f(x:N<u8,i32>){} fn main(){let x=N::<u8,i32>{a:None,b:None,k:None};}")
add("type fn body only","fn f(){enum N<T>{L(T),K(Box<N<(T,T)>>)} let x=N::L(1);}")
add("type assoc grows","trait H{type O;} struct N<T:H>{v:Option<T>,k:Option<Box<N<T::O>>>} impl<T> H for Vec<T>{type O=Vec<Vec<T>>;} fn f(x:N<Vec<u8>>){}")
add("type const grows","struct N<const K:usize>{k:Option<Box<N<{K+1}>>>}")
# ---- alias
add("alias self","type X=Vec<X>; fn f(x:X){}"); add("alias self unused","type X=Vec<X>;")
add("alias two","type X=Vec<Y>; type Y=Option<X>; fn f(x:X){}"); add("alias generic grows","type X<T>=Vec<X<(T,T)>>; fn f(x:X<u8>){}")
add("alias ref","type X=&'static X; fn f(x:X){}"); add("alias direct","type X=X; fn f(x:X){}"); add("alias fn","type X=fn(X)->X; fn f(x:X){}")
add("alias box struct","type X=Box<S>; struct S{x:Option<X>} fn f(x:X){}")
add("alias in struct","type X=Vec<X>; struct S{x:X}"); add("alias in impl","type X=Vec<X>; trait T{} impl T for X{}"); add("alias in body","type X=Vec<X>; fn f(){let x:X=vec![];}")
add("alias assoc","trait H{type O;} impl H for u8{type O=X;} type X=Vec<<u8 as H>::O>; fn f(x:X){}")
add("alias dyn","type X=Box<dyn Fn(X)>; fn f(x:X){}"); add("alias array","type X=[X;2]; fn f(x:X){}")
for n in(30,60,100,128,200,1000,20000):
    add(f"alias chain {n}","".join(f"type T{i}=Vec<T{i+1}>;\n" for i in range(n))+f"type T{n}=u8; fn f(x:&T0)->usize{{x.len()}}")
    add(f"alias plain chain {n}","".join(f"type T{i}=T{i+1};\n" for i in range(n))+f"type T{n}=u8; fn f(x:T0)->u8{{x}}")
for n in(10,20,40): add(f"alias doubling {n}","".join(f"type T{i}=(T{i+1},T{i+1});\n" for i in range(n))+f"type T{n}=u8; fn f(x:&T0){{}}")
for n in(10,20,40): add(f"alias doubling generic {n}","type D0<T>=(T,T);\n"+"".join(f"type D{i+1}<T>=D{i}<(T,T)>;\n" for i in range(n))+f"fn f(x:&D{n}<u8>){{}}")
for n in(10,20,40): add(f"struct doubling {n}","".join(f"struct T{i}(T{i+1},T{i+1});\n" for i in range(n))+f"struct T{n}(u8); fn f(x:&T0){{}}")
for n in(10,20,40): add(f"struct doubling vec {n}","".join(f"#[derive(Clone,PartialEq,Debug)] struct T{i}(Vec<T{i+1}>,Vec<T{i+1}>);\n" for i in range(n))+f"#[derive(Clone,PartialEq,Debug)] struct T{n}(u8); fn f(x:&T0)->T0{{x.clone()}} fn main(){{let x=T0(vec![],vec![]); println!(\"{{:?}}\",f(&x));}}")
for n in(30,100,300,1000,5000): add(f"struct chain {n}","".join(f"struct T{i}(T{i+1});\n" for i in range(n))+f"struct T{n}(u8); fn f(x:&T0){{}}")
for n in(30,100,300,1000,5000): add(f"struct vec chain {n}","".join(f"struct T{i}(Vec<T{i+1}>);\n" for i in range(n))+f"struct T{n}(u8); fn f(x:T0){{}}")
# ---- associated types
add("assoc self","trait H{type O;} impl H for u8{type O=Vec<<u8 as H>::O>;} fn f(x:<u8 as H>::O){}")
add("assoc self unused","trait H{type O;} impl H for u8{type O=Vec<<u8 as H>::O>;}")
add("assoc Self","trait H{type O;} impl H for u8{type O=Vec<<Self as H>::O>;} fn f(x:<u8 as H>::O){}")
add("assoc direct","trait H{type O;} impl H for u8{type O=<u8 as H>::O;} fn f(x:<u8 as H>::O){}")
add("assoc two","trait H{type O;type P;} impl H for u8{type O=Vec<<u8 as H>::P>;type P=Option<<u8 as H>::O>;} fn f(x:<u8 as H>::O){}")
add("assoc two types","trait H{type O;} impl H for u8{type O=<u16 as H>::O;} impl H for u16{type O=<u8 as H>::O;} fn f(x:<u8 as H>::O){}")
add("assoc grows","trait H{type O;} impl<T> H for Vec<T> where Vec<Vec<T>>:H{type O=<Vec<Vec<T>> as H>::O;} fn f(x:<Vec<u8> as H>::O){}")
add("assoc grows free","trait H{type O;} impl<T> H for T{type O=<Option<T> as H>::O;} fn f(x:<u8 as H>::O){}")
add("assoc grows tup","trait H{type O;} impl<T> H for T{type O=<(T,T) as H>::O;} fn f(x:<u8 as H>::O){}")
add("assoc through struct","trait H{type O;} struct S(Option<Box<<S as H>::O>>); impl H for S{type O=S;} fn f(x:S){}")
add("assoc through struct direct","trait H{type O;} struct S(<S as H>::O); impl H for S{type O=S;} fn f(x:S){}")
add("assoc method","trait H{type O;fn m(&self)->Self::O;} impl H for u8{type O=<u8 as H>::O;fn m(&self)->Self::O{loop{}}} fn f(){1u8.m();}")
add("assoc bound loop","trait H{type O:H;} fn f<T:H>(x:<<T::O as H>::O as H>::O){} impl H for u8{type O=u8;} fn main(){f::<u8>(1)}")
add("assoc bound grows","trait H{type O:H;} impl<T:H> H for Vec<T>{type O=Vec<Vec<T>>;} impl H for u8{type O=u8;} fn f<T:H>(){} fn main(){f::<Vec<u8>>()}")
add("assoc eq loop","trait H{type O;} fn f<T:H<O=Vec<T::O>>>(x:T){}")
add("assoc eq loop2","trait H{type O;} fn f<A:H<O=B::O>,B:H<O=A::O>>(x:A,y:B,z:A::O){}")
add("iter peel","fn f<I:Iterator>(i:I,n:u8)->usize{if n==0{0}else{f(i.map(|x|Some(x)),n-1)}} fn main(){println!(\"{}\",f(0..3,2))}")
# ---- traits
add("super self","trait A:A{}"); add("super two","trait A:B{} trait B:A{} fn f<T:A>(x:T){}"); add("super generic","trait A<T>:A<Vec<T>>{} fn f<X:A<u8>>(x:X){}")
add("super generic tup","trait A<T>:A<(T,T)>{} fn f<X:A<u8>>(x:X){}"); add("super dyn","trait A<T>:A<(T,T)>{} fn f(x:&dyn A<u8>){}"); add("super where","trait A where Vec<Self>:A,Self:Sized{} fn f<T:A>(x:T){}")
for n in(20,30,60,100,1000): add(f"super chain {n}","".join(f"trait T{i}:T{i+1}{{}}\n" for i in range(n))+f"trait T{n}{{fn m(&self)->i32{{7}}}} "+"".join(f"impl T{i} for u8{{}}\n" for i in range(n+1))+"fn f<T:T0>(x:T)->i32{x.m()} fn d(x:&dyn T0)->i32{x.m()} fn main(){println!(\"{} {}\",f(1u8),d(&2u8))}")
for n in(20,40): add(f"super doubling {n}","".join(f"trait T{i}:T{i+1}+T{i+1}a{{}} trait T{i+1}a:T{i+1}{{}}\n" for i in range(n))+f"trait T{n}{{}} fn f<T:T0>(x:T){{}}")
def doubling(n,p,body=""): return "".join(f"trait T{i}{p}:T{i+1}{p}+T{i+1}a{p}{{}} trait T{i+1}a{p}:T{i+1}{p}{{}}\n" for i in range(n))+f"trait T{n}{p}{{{body}}}"
for n in(20,40):
    add(f"super doubling type {n}",doubling(n,"","type O; fn o(&self)->Self::O;")+" fn f<T:T0>(x:T)->T::O{x.o()}")
    add(f"super doubling param {n}",doubling(n,"<A>")+" fn f<A,T:T0<A>>(x:T,y:A){}")
    add(f"super doubling lifetime {n}",doubling(n,"<'a>","fn g(&self)->&'a u8;")+" fn f<'a,T:T0<'a>>(x:T)->&'a u8{x.g()}")
    add(f"super doubling impls {n}",doubling(n,"")+f" impl<'a> T{n} for &'a u8{{}}"+"".join(f" impl<'a> T{i} for &'a u8{{}} impl<'a> T{i+1}a for &'a u8{{}}" for i in range(n))+" fn f<T:T0>(x:T){} fn main(){let a=1u8; f(&a);}")
A="trait A{fn m(&self)->i32;} "
add("impl grows",A+"impl<T> A for Vec<T> where Vec<Vec<T>>:A{fn m(&self)->i32{1}} fn f(x:Vec<u8>){x.m();}")
add("impl grows tup",A+"impl<T> A for (T,) where ((T,),T):A{fn m(&self)->i32{1}} impl<T,U> A for (T,U) where ((T,U),(T,U)):A{fn m(&self)->i32{1}} fn f(x:(u8,)){x.m();}")
add("impl grows own",A+"struct W<T>(T); impl<T> A for W<T> where W<W<T>>:A{fn m(&self)->i32{1}} fn f(x:W<u8>){x.m();} fn g<T:A>(x:T){} fn h(x:W<u8>){g(x)}")
add("impl grows dyn",A+"struct W<T>(T); impl<T> A for W<T> where W<W<T>>:A{fn m(&self)->i32{1}} fn h(x:&W<u8>){let y:&dyn A=x;}")
add("impl grows overlap",A+"struct W<T>(T); impl<T> A for W<T> where W<W<T>>:A{fn m(&self)->i32{1}} impl A for W<u8>{fn m(&self)->i32{2}} fn main(){println!(\"{}\",W(1u8).m())}")
add("impl loop overlap",A+"trait B{} impl<T:B> A for T{fn m(&self)->i32{1}} impl<T:A> B for T{} impl A for u8{fn m(&self)->i32{2}} fn main(){println!(\"{}\",1u8.m())}")
add("impl loop",A+"trait B{} impl<T:B> A for T{fn m(&self)->i32{1}} impl<T:A> B for T{} fn f(){1.m();}")
add("impl branch",A+"struct W<T>(T); impl<T> A for W<T> where W<(T,u8)>:A,W<(u8,T)>:A{fn m(&self)->i32{1}} fn f(x:W<u8>){x.m();}")
add("impl branch3",A+"struct W<T>(T); impl<T> A for W<T> where W<Option<T>>:A,W<Vec<T>>:A,W<(T,)>:A{fn m(&self)->i32{1}} fn f(x:W<u8>){x.m();}")
add("impl clone grows","struct W<T>(T); impl<T> Clone for W<T> where W<W<T>>:Clone{fn clone(&self)->Self{loop{}}} fn f(x:&W<u8>){let y=x.clone();}")
add("impl from grows","struct W<T>(T); impl<T> From<T> for W<T> where W<W<T>>:From<W<T>>{fn from(t:T)->Self{W(t)}} fn f(){let x:W<u8>=1u8.into();}")
add("impl add grows","struct W<T>(T); impl<T> std::ops::Add for W<T> where W<W<T>>:std::ops::Add{type Output=u8;fn add(self,o:Self)->u8{1}} fn f(){W(1)+W(2);}")
add("impl iter grows","struct W<T>(T); impl<T> Iterator for W<T> where W<W<T>>:Iterator{type Item=T;fn next(&mut self)->Option<T>{None}} fn f(){for x in W(1){}}")
for n in(10,20,23,24,25,26,30,60,100,120,130,200):
    add(f"impl deep {n}",A+"impl A for u8{fn m(&self)->i32{1}} struct W<T>(T); impl<T:A> A for W<T>{fn m(&self)->i32{1+self.0.m()}} fn main(){let x="+nest("W(@)",n,"1u8")+"; println!(\"{}\",x.m())}")
    add(f"impl deep vec {n}","fn main(){let x="+nest("vec![@]",n,"1u8")+"; let y=x.clone(); println!(\"{}\",x==y)}")
    add(f"trait chain {n}","".join(f"trait T{i}{{}} impl<X:T{i+1}> T{i} for X{{}}\n" for i in range(n))+f"trait T{n}{{}} impl T{n} for u8{{}} fn f<X:T0>(x:X){{}} fn main(){{f(1u8)}}")
    add(f"trait chain no {n}","".join(f"trait T{i}{{}} impl<X:T{i+1}> T{i} for X{{}}\n" for i in range(n))+f"trait T{n}{{}} fn f<X:T0>(x:X){{}} fn main(){{f(1u8)}}")
    add(f"trait chain overlap {n}","trait Q{fn q(&self)->i32;} "+"".join(f"trait T{i}{{}} impl<X:T{i+1}> T{i} for X{{}}\n" for i in range(n))+f"trait T{n}{{}} struct S; impl T{n} for S{{}} impl<X:T0> Q for X{{fn q(&self)->i32{{1}}}} impl Q for S{{fn q(&self)->i32{{2}}}} fn main(){{println!(\"{{}}\",S.q())}}")
# ---- functions made for growing types
add("fn grows","fn f<T>(x:T,n:u8){if n>0{f(Some(x),n-1)}} fn main(){f(1,3)}"); add("fn grows tup","fn f<T:Clone>(x:T,n:u8){if n>0{f((x.clone(),x),n-1)}} fn main(){f(1,3)}")
add("fn grows endless","fn f<T>(x:T){f(Some(x))} fn main(){f(1)}"); add("fn grows unused","fn f<T>(x:T){f(Some(x))}")
add("fn grows two","fn f<T>(x:T,n:u8){if n>0{g((x,1),n-1)}} fn g<T>(x:T,n:u8){if n>0{f(vec![x],n-1)}} fn main(){f(1,3)}")
add("fn grows branch","fn f<T:Copy>(x:T,n:u8){if n>0{f(Some(x),n-1);f((x,1),n-1);f([x;1],n-1)}} fn main(){f(1,3)}")
add("fn grows ref","fn f<T>(x:&T,n:u8){if n>0{f(&x,n-1)}} fn main(){f(&1,3)}"); add("fn grows closure","fn f<F:Fn()->i32>(g:F,n:u8)->i32{if n>0{f(||g()+1,n-1)}else{g()}} fn main(){println!(\"{}\",f(||1,3))}")
add("fn grows closure dyn","fn f(g:&dyn Fn()->i32,n:u8)->i32{if n>0{f(&||g()+1,n-1)}else{g()}} fn main(){println!(\"{}\",f(&||1,3))}")
add("fn grows method","struct W<T>(T); impl<T> W<T>{fn f(self,n:u8){if n>0{W(self).f(n-1)}}} fn main(){W(1).f(2)}")
add("fn grows trait","trait A{fn f(self,n:u8);} impl<T> A for T{fn f(self,n:u8){if n>0{Some(self).f(n-1)}}} fn main(){1.f(2)}")
add("fn grows const","fn f<const N:usize>(n:u8)->usize{if n>0{f::<{N+1}>(n-1)}else{N}} fn main(){f::<1>(2);}")
add("fn grows array","fn f<T:Copy>(x:T,n:u8){if n>0{f([x;10],n-1)}} fn main(){f(1u64,3)}")
add("fn hidden in itself iter","fn f(n:u8)->impl Iterator<Item=u8>{let v:Box<dyn Iterator<Item=u8>>=if n>0{Box::new(f(n-1))}else{Box::new(0..3)}; v.map(|x|x+1)} fn main(){for x in f(3){println!(\"{}\",x)}}")
add("fn hidden in itself value","fn f(n:u8)->impl Fn()->i32{let r=if n>0{let a:Box<dyn Fn()->i32>=Box::new(f(n-1));a()}else{1}; move||r} fn main(){println!(\"{}\",f(3)());}")
add("fn grows hidden","fn f(n:u8)->impl Fn()->i32{let g:Box<dyn Fn()->i32>=if n>0{Box::new(f(n-1))}else{Box::new(||1)};move||g()} fn main(){println!(\"{}\",f(3)())}")
add("fn hidden self","fn f(n:u8)->impl Fn()->i32{let g=f(n-1);move||g()} fn main(){f(3);}"); add("fn hidden two","fn f()->impl Sized{Some(g())} fn g()->impl Sized{Some(f())} fn main(){f();}")
add("fn hidden grows","fn f<T>(x:T)->impl Sized{f(Some(x))} fn main(){f(3);}")
add("fn hidden iter","fn f<'a>(n:u8,i:Box<dyn Iterator<Item=u8>+'a>)->Box<dyn Iterator<Item=u8>+'a>{if n==0{i}else{f(n-1,Box::new(i.map(|x|x+1)))}} fn main(){println!(\"{:?}\",f(3,Box::new(0..3)).collect::<Vec<_>>())}")
add("fn drop grows","struct W<T>(Option<T>); impl<T> Drop for W<T>{fn drop(&mut self){let w=W(Some(W::<T>(None)));}} fn main(){W(Some(1));}")
add("fn drop grows2","struct W<T>(Option<T>); impl<T> Drop for W<T>{fn drop(&mut self){let w:W<W<T>>=W(None);}} fn main(){W(Some(1));}")
add("fn clone grows","struct W<T>(Option<T>); impl<T> Clone for W<T>{fn clone(&self)->Self{let w:W<W<T>>=W(None);let q=w.clone();W(None)}} fn main(){W(Some(1)).clone();}")
add("fn display grows","struct W<T>(T); impl<T:std::fmt::Display> std::fmt::Display for W<T>{fn fmt(&self,f:&mut std::fmt::Formatter)->std::fmt::Result{write!(f,\"{}\",W(&self.0))}} fn main(){println!(\"{}\",W(1))}")
for n in(50,100,130,300): add(f"fn const steps {n}","fn main(){} "+"".join(f"fn g{i}<T>(x:T){{g{i+1}(Some(x))}}\n" for i in range(n))+f"fn g{n}<T>(x:T){{}} fn k(){{g0(1)}}".replace("fn k(){","fn k(){") )
for n in(50,100,130,300,2000): add(f"fn chain {n}","".join(f"fn g{i}<T>(x:T){{g{i+1}(x)}}\n" for i in range(n))+f"fn g{n}<T>(x:T){{}} fn main(){{g0(1)}}")
# ---- constants
add("const self","const A:i32=A;"); add("const two","const A:i32=B; const B:i32=A+1; fn main(){println!(\"{}\",A)}"); add("const fn endless","const fn f(n:u64)->u64{f(n+1)} const A:u64=f(0); fn main(){println!(\"{}\",A)}")
add("const fn loop","const fn f()->u64{let mut i=0u64;loop{i=i.wrapping_add(1);if i==0{return 1}}} const A:u64=f(); fn main(){println!(\"{}\",A)}")
add("const fn deep ok","const fn f(n:u64)->u64{if n==0{0}else{1+f(n-1)}} const A:u64=f(100); fn main(){println!(\"{}\",A)}"); add("const fn deep 1000","const fn f(n:u64)->u64{if n==0{0}else{1+f(n-1)}} const A:u64=f(1000); fn main(){println!(\"{}\",A)}")
add("const array len self","const N:usize=[0;N].len(); fn main(){println!(\"{}\",N)}"); add("const array huge","const N:[u8;1<<40]=[0;1<<40]; fn main(){}"); add("const array big","const N:[u8;1<<28]=[0;1<<28]; fn main(){println!(\"{}\",N[3])}")
add("const array loop","const fn f()->[u64;100000]{let mut a=[0u64;100000];let mut i=0;while i<100000{let b=a;a[i]=b[i]+1;i+=1;}a} const A:[u64;100000]=f(); fn main(){println!(\"{}\",A[5])}")
add("const enum loop","enum E{A=E::B as isize,B=E::A as isize}"); add("const enum loop2","const X:isize=E::A as isize; enum E{A=X} fn main(){println!(\"{}\",X)}")
add("const assoc loop","trait H{const N:usize;} impl H for u8{const N:usize=<u8 as H>::N+1;} fn main(){println!(\"{}\",<u8 as H>::N)}")
add("const assoc grows","trait H{const N:usize;} impl<T> H for Option<T> where Option<Option<T>>:H{const N:usize=<Option<Option<T>> as H>::N+1;} fn main(){println!(\"{}\",<Option<u8> as H>::N)}")
add("const assoc grows free","trait H{const N:usize;} impl<T> H for T{const N:usize=<Option<T> as H>::N+1;} fn main(){println!(\"{}\",<u8 as H>::N)}")
add("const len in type loop","const N:usize=std::mem::size_of::<[u8;N]>(); fn main(){println!(\"{}\",N)}"); add("static self","static A:&i32=&*A; fn main(){println!(\"{}\",A)}"); add("static ref cycle","struct S(&'static S); static A:S=S(&A); fn main(){let x=A.0;}")
for n in(30,100,300,3000): add(f"const chain {n}","".join(f"const C{i}:u64=C{i+1}+1;\n" for i in range(n))+f"const C{n}:u64=1; fn main(){{println!(\"{{}}\",C0)}}")
for n in(20,40): add(f"const doubling {n}","".join(f"const C{i}:u64=(C{i+1}+C{i+1})%1000;\n" for i in range(n))+f"const C{n}:u64=1; fn main(){{println!(\"{{}}\",C0)}}")
for n in(20,40): add(f"const fn doubling {n}","const fn f(n:u64)->u64{if n==0{1}else{(f(n-1)+f(n-1))%1000}} const A:u64=f(#); fn main(){println!(\"{}\",A)}".replace("#",str(n)))
# ---- what is found out about types one after the other
D="fn d<T>(x:&T)->Option<(T,T)>{None} fn o<T>(x:&T)->Option<Option<T>>{None} fn e<T>(x:&T)->Option<T>{None} "
for n in(5,12,20,40,100):
    V0="".join(f"let mut v{i}=None;" for i in range(n+1))
    for w,g in(("double","d"),("single","o")):
        up=[f"v{i+1}={g}(&v{i});" for i in range(n)]
        add(f"infer {w} forward {n}",D+"fn main(){"+V0+"v0=Some(1u8);"+"".join(up)+"}")
        add(f"infer {w} backward {n}",D+"fn main(){"+V0+"".join(up[::-1])+"v0=Some(1u8);}")
        add(f"infer {w} odd even {n}",D+"fn main(){"+V0+"".join(up[::2])+"".join(up[1::2])+"v0=Some(1u8);}")
        add(f"infer {w} shown {n}",D+"fn main(){"+V0+"".join(up[::-1])+f"v0=Some(1u8);println!(\"{{:?}}\",v{n});}}")
        add(f"infer {w} closure {n}",D+"fn main(){"+V0+"".join(f"let c{i}=|x|{{v{i+1}={g}(x);}};" for i in range(n))+"}")
for n in(300,3000): add(f"infer single backward {n}",D+"fn main(){"+"".join(f"let mut v{i}=None;" for i in range(n+1))+"".join(f"v{i+1}=o(&v{i});" for i in range(n))[::1]+"v0=Some(1u8);}")
# ---- several ways to the same answer
for n in(5,14,20,30,60,100,140):
    w=lambda x,n=n:nest("W(@)",n,x)
    add(f"ways two bounds {n}","struct W<T>(T); impl<T:Clone+Copy> Copy for W<T>{} impl<T:Copy+Clone> Clone for W<T>{fn clone(&self)->Self{*self}} fn g<T:Copy>(x:T){} fn main(){let x="+w("1u8")+"; g(x); g(x)}")
    add(f"ways two bounds no {n}","struct W<T>(T); impl<T:Clone+Copy> Copy for W<T>{} impl<T:Copy+Clone> Clone for W<T>{fn clone(&self)->Self{*self}} fn g<T:Copy>(x:T){} fn main(){let x="+w("String::new()")+"; g(x)}")
    add(f"ways derive {n}","#[derive(Clone,Copy,PartialEq,Debug,PartialOrd)] struct W<T>(T); fn main(){let x="+w("1u8")+"; let y=x; println!(\"{}\",x==y)}")
    add(f"ways two impls {n}","trait C{} struct W<T>(T); impl C for u8{} impl<T:C> C for W<(T,u8)>{} impl<T:C> C for W<(T,i32)>{} fn g<T:C>(x:T){} fn main(){g("+nest("W((@,1i32))",n,"1u8")+")}")
    add(f"ways two impls no {n}","trait C{} struct W<T>(T); impl<T:C> C for W<(T,u8)>{} impl<T:C> C for W<(T,i32)>{} fn g<T:C>(x:T){} fn main(){g("+nest("W((@,1i32))",n,"1u8")+")}")
    add(f"ways two traits {n}","trait A{} trait B{} struct W<T>(T); impl A for u8{} impl B for u8{} impl<T:A+B> A for W<T>{} impl<T:B+A> B for W<T>{} fn g<T:A>(x:T){} fn main(){g("+w("1u8")+")}")
    add(f"ways two traits no {n}","trait A{} trait B{} struct W<T>(T); impl A for u8{} impl<T:A+B> A for W<T>{} impl<T:B+A> B for W<T>{} fn g<T:A>(x:T){} fn main(){g("+w("1u8")+")}")
    add(f"ways lifetimes {n}","trait P{fn p(&self)->&'static u8;} impl P for &'static u8{fn p(&self)->&'static u8{self}} struct W<T>(T); impl<T:P> P for W<T>{fn p(&self)->&'static u8{self.0.p()}} static X:u8=7; fn main(){println!(\"{}\","+w("&X")+".p())}")
    add(f"ways lifetimes short {n}","trait P{fn p(&self)->&'static u8;} impl P for &'static u8{fn p(&self)->&'static u8{self}} struct W<T>(T); impl<T:P> P for W<T>{fn p(&self)->&'static u8{self.0.p()}} fn main(){let r;{let x=5u8;r="+w("&x")+".p();} println!(\"{}\",r)}")
    add(f"ways lifetimes two {n}","trait P{} trait Q{} impl P for &'static u8{} impl<'a> Q for &'a u8{} struct W<T>(T); impl<T:P+Q> P for W<T>{} impl<T:Q+P> Q for W<T>{} fn g<T:P>(x:T){} static X:u8=7; fn main(){g("+w("&X")+")}")
    add(f"ways hidden {n}","fn h(f:impl Fn()->i32)->impl Fn()->i32{move||f()+1} fn main(){let x="+nest("h(@)",n,"||1")+"; println!(\"{}\",x())}")
    add(f"ways overlap {n}","trait C{fn c(&self)->u8{1}} struct W<T>(T); trait K{} impl<T:K> K for Vec<T>{} impl<T:K> K for Option<T>{} impl<T:K+Clone> K for Box<T>{} impl<T:K> C for W<T>{} impl C for W<"+nest("Vec<@>",n,"u8")+">{} fn main(){}")
# ---- texts
for n in(30,60,100,190,210,1000,100000):
    m=lambda b:"fn main(){let x=%s; println!(\"{}\",x)}"%b
    add(f"text paren {n}",m("("*n+"1"+")"*n)); add(f"text neg {n}",m("-"*n+"1")); add(f"text not {n}",m("!"*n+"true")); add(f"text block {n}",m("{"*n+"1"+"}"*n)); add(f"text array {n}","fn main(){let x="+"["*n+"1"+"]"*n+";}")
    add(f"text plus {n}",m("+".join(["1"]*n))); add(f"text and {n}",m("&&".join(["true"]*n))); add(f"text concat {n}",m('String::new()'+'+"a"'*n)); add(f"text shift {n}",m("1u64"+"<<0"*n))
    add(f"text method {n}",m("1i32"+".abs()"*n)); add(f"text iter {n}","fn main(){let x=(0..3)"+".map(|x|x+1)"*n+"; println!(\"{}\",x.sum::<i32>())}"); add(f"text box dyn {n}","fn main(){let x:Box<dyn Iterator<Item=i32>>=Box::new(0..3);"+"let x:Box<dyn Iterator<Item=i32>>=Box::new(x.map(|x|x+1));"*n+" println!(\"{}\",x.sum::<i32>())}")
    add(f"text if {n}","fn main(){"+"if true {"*n+"println!(\"a\")"+"}"*n+"}"); add(f"text else {n}","fn main(){let y=5; let x="+"".join(f"if y=={i+10}{{{i}}}else " for i in range(n))+"{9}; println!(\"{}\",x)}"); add(f"text loop {n}","fn main(){"+"loop {"*n+"break"+"}"*n+"}")
    add(f"text match {n}","fn main(){let x="+"match 1{_=>"*n+"1"+"}"*n+"; println!(\"{}\",x)}"); add(f"text closure {n}","fn main(){let x="+"||"*n+"1;}"); add(f"text closure call {n}","fn main(){let x="+"(||"*n+"1"+")()"*n+"; println!(\"{}\",x)}")
    add(f"text pattern paren {n}","fn main(){let "+"("*n+"x"+")"*n+"=1; println!(\"{}\",x)}"); add(f"text pattern tuple {n}","fn main(){let "+"("*n+"x"+",)"*n+"="+"("*n+"1"+",)"*n+"; println!(\"{}\",x)}"); add(f"text pattern or {n}","fn main(){let x=match 3{"+"|".join(map(str,range(n)))+"=>1,_=>2}; println!(\"{}\",x)}"); add(f"text pattern ref {n}","fn main(){match 1{"+"&"*n+"x=>{},}}")
    add(f"text type opt {n}","fn f(x:"+nest("Option<@>",n,"u8") +"){}" if n<=1000 else "fn f(x:"+"Option<"*n+"u8"+">"*n+"){}"); add(f"text type ref {n}","fn f(x:"+"&"*n+"u8){}"); add(f"text type tup {n}","fn f(x:"+"("*n+"u8"+",)"*n+"){}"); add(f"text type paren {n}","fn f(x:"+"("*n+"u8"+")"*n+"){}"); add(f"text type arr {n}","fn f(x:"+"["*n+"u8"+";1]"*n+"){}"); add(f"text type fn {n}","fn f(x:"+"fn("*n+"u8"+")"*n+"){}"); add(f"text type dyn {n}","fn f(x:"+"Box<dyn Fn("*n+"u8"+")>"*n+"){}"); add(f"text type ret {n}","fn f(x:"+"fn()->"*n+"u8){}")
    add(f"text value some {n}","fn main(){let x="+"Some("*n+"1"+")"*n+";}"); add(f"text value box {n}","fn main(){let x="+"Box::new("*n+"1"+")"*n+";}"); add(f"text value vec {n}","fn main(){let x="+"vec!["*n+"1"+"]"*n+";}"); add(f"text ref {n}","fn main(){let x="+"& "*n+"1;}"); add(f"text deref {n}","fn main(){let x="+"*"*n+"1;}"); add(f"text let shadow {n}","fn main(){let x=1;"+"let x=Some(x);"*n+"}"); add(f"text let shadow box {n}","fn main(){let x=1;"+"let x=Box::new(x);"*n+"}"); add(f"text let shadow tup {n}","fn main(){let x=1;"+"let x=(x,x);"*n+"}"); add(f"text let shadow closure {n}","fn main(){let x=||1;"+"let x=move||x();"*n+" println!(\"{}\",x())}")
    add(f"text mod {n}","mod a{"*n+"}"*n); add(f"text fn {n}","fn a(){"*n+"}"*n); add(f"text path {n}","fn f(){"+"a::"*n+"b();}"); add(f"text field {n}","fn f(x:(u8,)){x"+".0"*n+";}"); add(f"text use {n}","use "+"std::{"*n+"rc"+"}"*n+";"); add(f"text format {n}","fn main(){println!(\""+"{}"*n+"\""+",1"*n+")}"); add(f"text index {n}","fn main(){let v=[0usize];let x="+"v["*n+"0"+"]"*n+"; println!(\"{}\",x)}"); add(f"text call {n}","fn i(x:i32)->i32{x} fn main(){let x="+"i("*n+"1"+")"*n+"; println!(\"{}\",x)}"); add(f"text question {n}","fn f()->Option<i32>{None"+"?"*n+"}"); add(f"text generic {n}","fn main(){let x=Vec::<"+"Vec<"*n+"u8"+">"*n+">::new();}"); add(f"text comment {n}","/*"*n+"*/"*n+" fn main(){}"); add(f"text attr {n}","#[allow(unused)]"*n+" fn main(){}"); add(f"text range {n}","fn main(){let x=0"+"..(0"*n+")"*n+";}"); add(f"text as {n}",m("1"+" as i32"*n)); add(f"text assign {n}","fn main(){let mut x=();x"+"=x"*n+";}"); add(f"text return {n}","fn main(){"+"return "*n+"}"); add(f"text semi {n}","fn main(){"+";"*n+"}"); add(f"text let else {n}","fn main(){"+"let Some(x)=Some(1) else{"*n+"return"+"};"*n+"}"); add(f"text struct lit {n}","struct S<T>{a:T} fn main(){let x="+"S{a:"*n+"1"+"}"*n+";}"); add(f"text where {n}","fn f<T>() where "+"Option<"*n+"T"+">"*n+":Clone{}"); add(f"text pat range {n}","fn f(x:Option<u8>){match x{"+"Some(1)|"*n+"None=>{},_=>{}}}")
def look(job):
    name, text = job
    with tempfile.TemporaryDirectory() as d:
        src = d + '/program.rs'; open(src, 'w').write(text)
        command = {'check': ['check'], 'debug': ['build', '-o', d + '/p'], 'release': ['build', '--release', '-o', d + '/p']}[mode]
        code, out, err = run(SECONDS, TOVI, *command, '--no-daemon', src)
        first = next((l for l in (err + out).split('\n') if l.startswith('error')), '')[:150]
        if code not in (0, 1): return name, 'CRASH' if code != -24 else 'NO END', f'{code} {first}'
        if 'internal' in first or code == 1 and not first: return name, 'CRASH', first
        if code == 1: return name, 'refused', first
        # Rust has limits of its own, and its time for some of these has none.
        code, _, err = run(60, 'rustc', '--edition', '2024', '-Awarnings', src, '-o', d + '/r')
        if code < 0: return name, 'accepted, no end with rustc', ''
        if code: return name, 'accepted' if re.search('recursion limit|overflow evaluating|overflow while adding drop-check|type-length|too big for', err) else 'WRONG ACCEPT', err[:200]
        if mode == 'check' or 'println' not in text: return name, 'accepted', ''
        want, got = run(SECONDS, d + '/r'), run(SECONDS, d + '/p')
        return (name, 'same', '') if want[:2] == got[:2] else (name, 'DIFFERENT', f'{got[0]} {got[1][-60:]!r}, rustc {want[0]} {want[1][-60:]!r}')

jobs = [p for p in P.items() if pattern.search(p[0])][part - 1::of]
with ThreadPoolExecutor(workers) as pool: results = list(pool.map(look, jobs))
count = {}
for name, what, why in results:
    count[what] = count.get(what, 0) + 1
    if what[:2].isupper() and what[1:2] != ' ': print(what, '|', name, '|', why)
bad = sum(n for what, n in count.items() if what[:2].isupper())
print(f'part {part} of {of}, {mode}: {count}, {bad} faults')
sys.exit(bad > 0)
