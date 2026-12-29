// The quick path of f64::cbrt beside 113-bit arithmetic: how large does the error of "rem" get?  Build with -ffp-contract=off.
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <stdint.h>
typedef long double Q; _Static_assert(sizeof(Q)==16 && __LDBL_MANT_DIG__==113,"quad");
static uint64_t s; static uint64_t rnd(void){s+=0x9e3779b97f4a7c15u;uint64_t z=s;z=(z^(z>>30))*0xbf58476d1ce4e5b9u;z=(z^(z>>27))*0x94d049bb133111ebu;return z^(z>>31);}
static double poly(double m){double m2=m*m,m4=m2*m2;return (2.84762086567345785-3.98066600739227239*m)+m2*(3.43602194071334788-1.70523599763337308*m)+m4*(0.451882214526268089-0.0496454734668386119*m);}
int main(int c,char**v){ s=atoll(v[1]); long n=atol(v[2]); double SR[3]={1.0,0.629960524947436595,0.396850262992049896},MU[3]={1,2,4};
 double worst=0,wx=1; for(long i=0;i<4000000;i++){double x=1+i/4000000.0;double e=fabs((double)((Q)poly(x)*cbrtl((Q)x*x)-1));if(e>worst){worst=e;wx=x;}}
 printf("polynomial: relative error at most %.3g at %.17g\n",worst,wx);
 double E=0,Ex=0,D=0,G=1;int Er=0;long slow=0,wrongside=0;
 for(long i=0;i<n;i++){ int r=rnd()%3; double u=(rnd()>>11)*0x1p-53; int k=rnd()%8; double x= k<5?1+u: k==5?1+pow(u,8): k==6?2-pow(u,8): wx+(u-.5)*1e-3; if(x<1)x=1; if(x>=2)x=2-0x1p-52;
  double zi=poly(x)*SR[r],m=x*MU[r],t0=m*zi,err=1.0-(t0*t0)*zi; double t=t0+t0*(err*(0.333333333333333333+err*(0.222222222222222222+err*0.172839506172839506)));
  double sq=t*t,sqe=fma(t,t,-sq),cb=sq*t,cbe=fma(sq,t,-cb)+sqe*t,res=(cb-m)+cbe,dt=-res*(zi*0.333333333333333333),z=t+dt,rem=(t-z)+dt;
  Q zz=z,d=((Q)m-zz*zz*zz)/(3*zz*zz); d-=d*d/zz; double e=fabs((double)(d-rem)); if(e>E){E=e;Ex=x;Er=r;}
  if(fabs(z-t)>D)D=fabs(z-t);
  double half=1.1102230246251565e-16; if(z>1&&z<2&&half-fabs(rem)>1e-19){ if(fabsl(d)>0x1p-53L)wrongside++; double g=half-(double)fabsl(d); if(g<G)G=g; } else slow++; }
 printf("%ld numbers: error of rem at most %.3g (x=%a r=%d), |z-t| at most %.3g, slow path %.4f%%, quick answers past the middle %ld, nearest to the middle %.3g\n",n,E,Ex,Er,D,100.0*slow/n,wrongside,G); }
