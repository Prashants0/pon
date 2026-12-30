#include "drive.h"
#include "stack_names.h"
typedef struct{uint64_t tag;int64_t v;}Op;typedef struct{Op*p;uint64_t cap,len;}Vec;
#define X(n) int64_t n(Vec*,int64_t);
ALL
#undef X
struct{const char*n;int64_t(*f)(Vec*,int64_t);double t[15];}V[]={
#define X(n) {#n,n},
ALL};
enum{Push,Add,Mul,Sub,Dup,Swap,Drop,Jnz,Halt};
Op code[]={{Push,7},{Swap},{Dup},{Push,5},{Mul},{Drop},{Swap},{Dup},{Push,3},{Mul},{Push,11},{Add},{Swap},{Drop},{Dup},{Dup},{Sub},{Add},{Dup},{Push,1},{Swap},{Drop},{Drop},{Swap},{Push,1},{Sub},{Dup},{Jnz,2},{Halt}};
int main(void){int n=sizeof V/sizeof*V;uint64_t r=0;Vec v={code,29,29};for(int k=0;k<15;k++)for(int j=0;j<n;j++){int i=k&1?n-1-j:j;double a=now();uint64_t x=0;for(int q=0;q<20;q++)x=x*7+V[i].f(&v,300000+q);V[i].t[k]=now()-a;if(k+j&&x!=r)puts("DIFFERS");r=x;}
double b=0;for(int i=0;i<n;i++){qsort(V[i].t,15,8,cmp);if(!i)b=V[0].t[0];printf("stack %-10s %7.1f %7.1f ms  %.2f\n",V[i].n,V[i].t[0],V[i].t[7],V[i].t[0]/b);}printf("%lld\n",(long long)r);}
