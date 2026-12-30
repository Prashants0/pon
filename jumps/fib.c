#include "drive.h"
#include "fib_names.h"
#define X(n) uint64_t n(uint32_t);
ALL
#undef X
struct{const char*n;uint64_t(*f)(uint32_t);double t[15];}V[]={
#define X(n) {#n,n},
ALL};
int main(void){int n=sizeof V/sizeof*V;uint64_t r=0;for(int k=0;k<15;k++)for(int j=0;j<n;j++){int i=k&1?n-1-j:j;double a=now();uint64_t x=V[i].f(38);V[i].t[k]=now()-a;if(r&&x!=r)puts("DIFFERS");r=x;}
double b=0;for(int i=0;i<n;i++){qsort(V[i].t,15,8,cmp);if(!i)b=V[0].t[0];printf("fib   %-10s %7.1f %7.1f ms  %.2f\n",V[i].n,V[i].t[0],V[i].t[7],V[i].t[0]/b);}printf("%llu\n",(unsigned long long)r);}
