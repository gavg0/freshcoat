#include <metal_stdlib>
using namespace metal;
struct P { float2 size; float2 offset; float4 a; float4 b; int kind; float seed; float phase; int pad; float4 pal[10]; }; // 0-4 the colours, 5 paper, 6 ink, 7 and 8 the two spot inks
constant float PI2 = 6.2831853;
#ifdef MOVING // What M() holds is only there for the lock screen: `phase` goes round once, 0 to 2π, and everything starts from the still. In `fx` it is only there for the film: b.w is how much of a layer has come.
// Not Freshcoat's own, all MIT, see THIRD_PARTY_NOTICES.md: h21 and h22 are David Hoskins' hash12 and hash22 (shadertoy.com/view/4djSRW),
// smin and the way foldH warps its noise are from Inigo Quilez' articles (iquilezles.org/articles/smin and /warp).
// This stands in here because tests/stills.rs pins every word outside this block.
#define M(...) __VA_ARGS__
static float2 ring(float t,float a,float r){ return r*(float2(cos(t+a),sin(t+a))-float2(cos(a),sin(a))); }
static float wave(float t,float a){ return sin(t+a)-sin(a); }
static float2 bent(float2 u,constant P&q){ float2 d=u-q.pal[9].xy; return u-d*exp(-dot(d,d)*1.6)*.45*q.pal[9].z; } // the hand under the picture, only in the kernel where HAND calls it
#else
#define M(...)
#endif

static float h21(float2 p){ float3 q=fract(float3(p.xyx)*.1031); q+=dot(q,q.yzx+33.33); return fract((q.x+q.y)*q.z); }
static float2 h22(float2 p){ float3 q=fract(float3(p.xyx)*float3(.1031,.1030,.0973)); q+=dot(q,q.yzx+33.33); return fract((q.xx+q.yz)*q.zy); }
static float vn(float2 p){ float2 i=floor(p),f=fract(p),u=f*f*f*(f*(f*6-15)+10);
  return mix(mix(h21(i),h21(i+float2(1,0)),u.x),mix(h21(i+float2(0,1)),h21(i+1),u.x),u.y); }
static float fbm(float2 p,int o){ float a=.5,s=0; float2x2 m=float2x2(.8,.6,-.6,.8); for(int i=0;i<o;i++){ s+=a*vn(p); p=m*p*2.03+17.1; a*=.5; } return s; }
static float ridged(float2 p,int o){ float a=.55,s=0,w=1; float2x2 m=float2x2(.8,.6,-.6,.8); for(int i=0;i<o;i++){ float n=1-abs(vn(p)*2-1); n*=n; s+=a*n*w; w=saturate(n*1.6); p=m*p*2.07+11.3; a*=.5; } return s; }
static float2 rot(float2 p,float d){ float r=d*PI2/360,c=cos(r),s=sin(r); return float2(c*p.x-s*p.y,s*p.x+c*p.y); }
static float3 pal(constant P&q,float t){ t=saturate(t)*4; int i=min(int(t),3); float f=t-i; f=f*f*(3-2*f); float3 a=pow(q.pal[i].rgb,1./3),b=pow(q.pal[i+1].rgb,1./3); float3 c=mix(a,b,f); return c*c*c; }

// Soft pools of colour that push each other around.
static float veilT(float2 p,float sd M(,float t)){ float2 w=float2(fbm(p*.55+sd M(+ring(t,0,.12)),3),fbm(p*.55+sd+7.7 M(+ring(-t,2,.12)),3))-.47; p+=w*1.5; float2 v=float2(fbm(p*.8+sd*1.7 M(+ring(-t,4,.09)),2),fbm(p*.8+sd+3.1 M(+ring(t,1,.09)),2))-.4; return fbm(p*.62+v*1.6+sd*.3,3); }
static float4 veil(float2 u,constant P&q){ float t=veilT(u,q.seed M(,q.phase)); t=smoothstep(.2,.68,t+u.y*.09); return float4(pal(q,t),t); }

// Cloth: a folded height field with one light.
static float foldH(float2 p,float sd M(,float t,float m)){ float2 k=float2(fbm(p*.7+sd M(+ring(t,0,m)),3),fbm(p*.7+float2(5.2,1.3)+sd M(+ring(-t,2,m)),3)); float2 r=float2(fbm(p*.55+2.4*k+float2(1.7,9.2) M(+ring(-t,4,m*.8)),3),fbm(p*.55+2.1*k+float2(8.3,2.8) M(+ring(t,1,m*.8)),3)); return sin((fbm(p*.45+2.6*r,3)*2.2+p.x*.22+p.y*.35)*PI2)*.5+.5; }
static float4 folds(float2 u,constant P&q){ float2 p=u*q.a.x+q.seed; float e=.003,h=foldH(p,q.seed M(,q.phase,q.a.x*.075)),hx=foldH(p+float2(e,0),q.seed M(,q.phase,q.a.x*.075)),hy=foldH(p+float2(0,e),q.seed M(,q.phase,q.a.x*.075));
  float3 n=normalize(float3(-(hx-h)/e*.34,-(hy-h)/e*.34,1)); float3 l=normalize(float3(-.55,.6,.62)); float d=saturate(dot(n,l)); float3 r=reflect(float3(0,0,-1),n); float s=pow(saturate(dot(r,l)),18.);
  float t=.12+.72*d*(.45+.55*h); float3 c=pal(q,t)*(.35+.85*d)+pal(q,1)*s*.55; float rim=pow(1-n.z,2.5); c+=pal(q,.8)*rim*.28; return float4(c,h); }

// Sheets in a row, each lit along its edge and shading the one behind it.
static float4 ribbons(float2 u,constant P&q){ u=rot(u,q.a.y); float n=q.a.x; float3 c=pal(q,.98); float sd=q.seed;
  for(int i=0;i<int(n);i++){ float k=(i+.5)/n; float y0=1.15-2.3*k; float a=.34*(1-.35*k);
    float y=y0+a*sin(u.x*(.95+.5*h21(float2(i,sd)))+sd+i*.62 M(+.22*wave(q.phase,i*.7)))+.13*sin(u.x*2.1+i*1.35+sd*2 M(-q.phase))+.05*sin(u.x*3.7-i*.9+sd M(+q.phase));
    float g=.95*(.95+.5*h21(float2(i,sd)))*a; float sl=g*cos(u.x*(.95+.5*h21(float2(i,sd)))+sd+i*.62 M(+.22*wave(q.phase,i*.7))); float d=(y-u.y)/sqrt(1+sl*sl);
    float sh=exp(-max(-d,0.)*7.)*.62*step(d,0.); c*=1-sh;
    if(d>0){ float e=exp(-d*3.2),rim=exp(-d*46.); float t=mix(.92-.86*k,.98-.55*k,e); float3 s=pal(q,t)*(.62+.5*e)+pal(q,1)*rim*.42; float aa=smoothstep(0.,.004,d); c=mix(c,s,aa); } }
  return float4(c,.5); }

// Glossy balls that melt together, lit by a strip-light room.
static float smin(float a,float b,float k){ float h=saturate(.5+.5*(b-a)/k); return mix(b,a,h)-k*h*(1-h); }
static float orbD(float3 p,float sd M(,float2 z)){ float d=1e3; for(int i=0;i<9;i++){ float2 r=h22(float2(i*1.7,sd)),s=h22(float2(sd*2.1,i*3.3)); float3 c=float3((r.x-.5)*4.4,(r.y-.5)*2.7,(s.x-.5)*1.5); M(float2 k=(r.yx+s.xy-1)*.13; k+=.045*sign(k); c+=float3(k.x*z.x-k.y*z.y,k.y*z.x+k.x*z.y,k.y*z.y);) d=smin(d,length(p-c)-(.3+.62*s.y*s.y),.46); } return d; }
static float3 room(float3 r,constant P&q){ float t=r.y*.5+.5; float3 c=pal(q,.08+.62*t*t); float b1=smoothstep(.12,.0,abs(r.y-.55+.25*r.x)-.1),b2=smoothstep(.1,0.,abs(r.x+.72)-.05)*smoothstep(-.7,.4,r.y); c+=pal(q,1)*(b1*1.5+b2*.8); c+=pal(q,.55)*pow(saturate(-r.y),2.)*.7; return c; }
static float4 orbs(float2 u,constant P&q){ float3 ro=float3(0,0,5),rd=normalize(float3(u*.5,-1.55)); float t=2; float3 bg=pal(q,.1+.22*smoothstep(1.4,-1.2,u.y)+.1*fbm(u*.6+q.seed,2)); bool hit=false; float mn=1e3; M(float2 z=float2(cos(q.phase)-1,sin(q.phase));)
  for(int i=0;i<110;i++){ float d=orbD(ro+rd*t,q.seed M(,z)); mn=min(mn,d); if(d<.0012){hit=true;break;} t+=d*.85; if(t>9)break; }
  if(!hit) return float4(bg+pal(q,.6)*exp(-mn*5.)*.16,0);
  float3 p=ro+rd*t; float2 e=float2(.0018,0); float3 n=normalize(float3(orbD(p+e.xyy,q.seed M(,z))-orbD(p-e.xyy,q.seed M(,z)),orbD(p+e.yxy,q.seed M(,z))-orbD(p-e.yxy,q.seed M(,z)),orbD(p+e.yyx,q.seed M(,z))-orbD(p-e.yyx,q.seed M(,z))));
  float3 r=reflect(rd,n); float f=pow(1-saturate(dot(-rd,n)),3.2); float3 l=normalize(float3(-.5,.8,.6)); float d=saturate(dot(n,l)*.6+.4); float ao=saturate(orbD(p+n*.35,q.seed M(,z))/.35);
  float3 body=pal(q,.18+.62*d)*(.3+.8*d)*(.45+.55*ao); float3 c=mix(body,room(r,q),.16+.74*f); return float4(c,1); }

// Poured metal: the slope picks the colour, so it stays smooth and very glossy.
static float pourH(float2 p,float sd M(,float t,float m)){ float2 k=float2(fbm(p*.5+sd M(+ring(t,0,m)),2),fbm(p*.5+sd+4.4 M(+ring(-t,2,m)),2)); return fbm(p*.42+k*2.3+sd*.7,2); }
static float4 pour(float2 u,constant P&q){ float2 p=u*q.a.x; float e=.004,h=pourH(p,q.seed M(,q.phase,q.a.x*.048)); float2 g=float2(pourH(p+float2(e,0),q.seed M(,q.phase,q.a.x*.048))-h,pourH(p+float2(0,e),q.seed M(,q.phase,q.a.x*.048))-h)/e; float3 n=normalize(float3(-g*1.7,1)); float3 r=reflect(float3(0,0,-1),n);
  float t=.5+.5*sin((r.x*.9+r.y*1.35+h*1.9)*PI2*.62+.6); t=smoothstep(.02,.98,t); float3 c=pal(q,t*.92); float s=pow(saturate(dot(r,normalize(float3(-.35,.6,.7)))),26.); c+=pal(q,1)*s*.7; c*=.72+.34*n.z; return float4(c,h); }

// One light source behind haze.
static float4 halo(float2 u,constant P&q){ float2 c=float2(q.a.x,q.a.y); float2 d=u-c; float w=(fbm(d*.9+q.seed M(+ring(q.phase,0,.36)),3)-.47)*(q.a.w>0?q.a.w:.42); float r=length(d*float2(1,1.06))+w; float R=q.a.z M(*(1+.025*wave(q.phase,0))); float inner=smoothstep(R*1.02,R*.25,r),ring=exp(-pow((r-R)/(.16+.1*u.y*u.y),2.)),out=exp(-max(r-R,0.)*1.35); M(float fa=atan2(d.y,d.x); ring*=1+.2*(sin(fa-q.phase)-sin(fa));)
  float t=.05+.50*out+.34*ring-.18*inner*smoothstep(.9,-.6,d.y/R); float3 col=pal(q,t); col+=pal(q,1)*ring*.18; return float4(col,t); }

// Discs turned around one point, seen through each other.
static float4 petals(float2 u,constant P&q){ int n=int(q.a.x); float3 c=pal(q,.04)*(1.1-.25*length(u)); u=rot(u,q.a.y M(+q.phase/PI2*360/n)); float lum=0;
  for(int i=0;i<n;i++){ float2 p=rot(u,360.*i/n); p.y-=.56 M(+.018*wave(q.phase,0)); float d=length(p*float2(1.42,1.))-.60; float m=smoothstep(.004,-.004,d); float e=exp(d*5.5); float k=(float)i/n; float tt=.28+.6*(.5+.5*sin(k*PI2+q.seed M(+q.phase/n))); float3 s=pal(q,tt)*(.13+.62*e); c=c+m*s*(1-.38*saturate(c)); lum+=m*.1; c+=pal(q,.9)*exp(-abs(d)*160.)*.16*step(d,.0); }
  return float4(c,lum); }

// Two sets of rings beating against each other.
static float4 echo(float2 u,constant P&q){ float2 a=float2(-.62,.18),b=float2(.72,-.3); float w=(fbm(u*.8+q.seed M(+ring(q.phase,0,.2)),3)-.5)*.35; float x=length(u-a)+w,y=length(u-b)-w; float f=q.a.x; float s=.5+.5*sin(x*f M(-q.phase)),t=.5+.5*sin(y*f M(-q.phase)); float k=s*t+(1-s)*(1-t); k=smoothstep(.1,.9,k); float g=.5+.5*sin((x-y)*2.2+q.seed); float3 c=mix(pal(q,.06+.3*g),pal(q,.48+.5*g),k); return float4(c*(.8+.3*k),k); }


// Plumes of warm light rising through haze.
static float4 flame(float2 u,constant P&q){ int n=int(q.a.x); float keep=1; float y=u.y*.5+.5; for(int i=0;i<n;i++){ float2 h=h22(float2(i*3.1,q.seed)); float cx=(n==1?0.:mix(-1.45,1.45,(i+.5)/n)+(h.x-.5)*.5); float w=(fbm(float2(u.y*.42+i*7.,q.seed+i) M(+ring(i%2?q.phase:-q.phase,1.57+i,.3)),2)-.42 M(+.035*(sin(u.y*2.4+i*2-q.phase)-sin(u.y*2.4+i*2))))*1.5*q.a.y; float wd=mix(.60,.20,smoothstep(-.2,1.2,y))*(.7+.6*h.y)*q.a.z; float d=(u.x-cx-w*(y+.25))/wd; float lift=1.12-(.92-.35*h.y)*y M(+.1*wave(q.phase,i*2.1)*y); float t=lift/(1+d*d*1.15); keep*=1-saturate(t*.86); } float t=1-keep; t+=(fbm(u*.7+q.seed M(+ring(q.phase,3,.2)),2)-.45)*.30*(1-t); return float4(pal(q,smoothstep(.10,1.16,t)*.98),t); }

// Domes of colour, one inside the other.
static float4 arch(float2 u,constant P&q){ float2 p=rot(u,q.a.w)-float2(q.a.x,-1.02); M(p-=ring(q.phase,-1.57,1)*float2(.05,.028);) p.x+= .12*sin(p.y*1.3+q.seed M(+.5*wave(q.phase,1))); float k=q.a.y M(*(1+.045*wave(q.phase,0))); float r=length(p*float2(1.18,1.)) M(+.14*(fbm(p*.9+ring(q.phase,0,.36),1)-fbm(p*.9,1))); float n=q.a.z; if(n<1.5){ float t=1-smoothstep(.0,1.,(r-k)/1.05 M(/(1+.08*wave(q.phase,-.8)))); float v=r<k?mix(.26,0.,smoothstep(0.,.34,1-r/k)):.26+.74*(1-t); M(v+=.022*(sin(r*6-q.phase)-sin(r*6))*smoothstep(0,.12,v)*(1-v);) return float4(pal(q,v),v); }
  float3 c=pal(q,.98); for(int i=0;i<int(n);i++){ float R=k*(1.75-1.2*i/n) M(*(1+.03*wave(q.phase,i*.7))); float2 o=p-float2(0,.12*i); float d=R-length(o*float2(1.05,1.)); float in=smoothstep(-.02,.012+.10*(1-float(i)/n),d); float f=exp(-max(d,0.)*(2.2+i*.5)); float3 s=mix(pal(q,.12+.62*fract(i*.37+.2)),pal(q,1),smoothstep(.35,.0,d)*.72); s=mix(s,pal(q,.4+.2*sin(i*2.+q.seed)),smoothstep(.25,.9,d)); c=mix(c,s,in*(.35+.65*f)); } return float4(c,.5); }

// Black film with coloured light caught in its creases.
static float foilH(float2 p,float sd M(,float t,float m)){ float2 w=float2(fbm(p*.45+sd M(+ring(t,0,m)),2),fbm(p*.45+sd+9.1 M(+ring(-t,2,m)),2))-.45; p+=w*2.8; float2 v=float2(fbm(p*.6+sd*2. M(+ring(-t,4,m)),2),fbm(p*.6+sd+3.3 M(+ring(t,1,m)),2))-.45; return fbm(p*.5+v*2.1,2); }
static float4 foil(float2 u,constant P&q){ float2 p=rot(u,-24)*float2(.8,1.25)*q.a.x; float e=.005,h=foilH(p,q.seed M(,q.phase,q.a.x*.05)); float2 g=float2(foilH(p+float2(e,0),q.seed M(,q.phase,q.a.x*.05))-h,foilH(p+float2(0,e),q.seed M(,q.phase,q.a.x*.05))-h)/e; float l=length(g); float a=g.x*.75+g.y*1.15+h*2.6; float3 sp; for(int k=0;k<3;k++) sp[k]=pow(.5+.5*sin((a+(k-1)*.030)*PI2*1.15+q.seed),22.)*smoothstep(.05,.9,l); float mn=min(min(sp.x,sp.y),sp.z),mx=max(max(sp.x,sp.y),sp.z); float3 c=pal(q,.04)*(.5+1.1*h)+pal(q,.22)*pow(.5+.5*sin(a*PI2*.8),3.)*.8; c+=pal(q,1)*mn*1.05; c+=pal(q,.5)*max(0.,sp.x-mn)*1.25; c+=pal(q,.76)*max(0.,sp.z-mn)*1.25; c+=pal(q,.76)*mx*.10; return float4(c,h); }

// Thin discs of soap film on paper.
static float4 bubbles(float2 u,constant P&q){ float3 c=pal(q,1)*(.97-.05*length(u)); int n=int(q.a.x); for(int i=0;i<n;i++){ float2 h=h22(float2(i*5.7,q.seed)),g=h22(float2(q.seed*1.3,i*2.9)); float R=mix(.16,.78,h.x*h.x)*q.a.y; float2 o=float2((h.y-.5)*3.,(g.x-.5)*1.9) M(+ring(i%2?q.phase:-q.phase,h.y*PI2,.035+.04*g.x)); float2 d=u-o; float w=(fbm(d*1.1+i*4. M(+ring(q.phase,i,.25)),2)-.45)*.22; float r=length(d*(1+.08*sin(atan2(d.y,d.x)*2+i)))+w*R; float in=smoothstep(.003,-.003,r-R); float x=r/R; float ph=x*x*1.15+.35*dot(normalize(d+1e-4),float2(.5,.8))*x+g.y+w*2.; float3 film=pal(q,.08+.78*(.5+.5*sin(ph*PI2*.85 M(-q.phase)))); float edge=smoothstep(.80,1.,x); float a=in*mix(.62,.98,edge); c=mix(c,mix(c*film*1.35,film,.62),a); c=mix(c,pal(q,.0),in*smoothstep(.972,1.,x)*.75); c+=in*exp(-pow((length(d-float2(-.34,.42)*R)/R)*3.4,2.))*.32; } return float4(c,.5); }

// Quarter circles, halves and discs on a grid, shaded like a print.
static float4 blocks(float2 u,constant P&q){ float s=q.a.x; float2 p=u*s*.5+float2(0,s*.5); float2 i=floor(p),f=fract(p); float r=h21(i+q.seed*3.1),r2=h21(i*1.7+q.seed),r3=h21(i.yx+q.seed*7.); int o=int(r2*4); float2 g=f; if(o==1)g=float2(f.y,1-f.x); if(o==2)g=1-f; if(o==3)g=float2(1-f.y,f.x); float d; if(r<.30)d=length(g)-1; else if(r<.52)d=max(length(g-float2(.5,0))-.5,0-g.y); else if(r<.68)d=length(g-.5)-.5; else if(r<.80)d=g.x+g.y-1; else if(r<.90)d=abs(length(g)-.72)-.28; else d=1; float aa=s/q.size.y*1.2; float m=smoothstep(aa,-aa,d); int ci=r3<.42?0:r3<.72?1:r3<.88?2:3; float3 ink=q.pal[ci].rgb,paper=(r2>.86&&r>.3)?q.pal[1].rgb:q.pal[4].rgb; float sh=smoothstep(-.1,1.15,dot(g,float2(.72,.5))); ink=mix(ink,mix(ink,q.pal[4].rgb,.62),sh*q.a.y); if(ci==0&&q.a.z>.5){ float ln=length(g)*14; float w=smoothstep(.36,.42,abs(fract(ln)-.5)); if(r<.2) ink=mix(paper,ink,w); } return float4(mix(paper,ink,m),m); }

// A landscape made only of points.
static float landH(float2 p,float sd){ float a=ridged(p*float2(.55,.8)+sd,4); return a*a*1.15+fbm(p*1.9+sd,3)*.22; }
static float4 terrain(float2 u,constant P&q){ float3 c=pal(q,.0); float rows=q.a.x; bool ln=q.a.z>.5; float lit=0; float3 col=c; for(int i=int(rows)-1;i>=0;i--){ float z=(i+.5)/rows; float per=mix(1.,.42,z); float by=mix(-1.25,.42,pow(z,.82)); float x=u.x/per; float env=exp(-pow((x-.2*sin(z*5.+q.seed M(+.6*wave(q.phase,0))))*.62,2.)); float cols=q.a.y; float xc=ln?x:(floor(x*cols)+.5)/cols; M(float far=u.y-by; if(far>1.11*per*q.a.w*env+.01||(ln?i>0&&mix(-1.25,.42,pow((i-.5)/rows,.82))>u.y:far<-.01||abs(x-xc)*per>.0034*per+2./q.size.y)) continue;) float hh=landH(float2(xc,z*4.2) M(+ring(q.phase,1.57,.05)),q.seed)*env; float y=by+hh*.78*per*q.a.w; float px=2./q.size.y; float fade=mix(1.,.35,z)*(.10+.25*env+.9*saturate(hh*1.25)); if(ln){ float d=abs(u.y-y)-.0016*per; if(u.y<y) col=pal(q,.02+.08*hh); float m=smoothstep(px*1.4,0.,d); col=mix(col,pal(q,.45+.55*saturate(hh)),m*fade); } else { float2 dd=float2((x-xc)*per,u.y-y); float m=smoothstep(.0034*per+px,.0034*per-px*.2,length(dd)); col+=pal(q,.4+.6*saturate(hh*1.1))*m*fade; } } return float4(col,.5); }

// Black and white lines pushed over a hidden relief.
static float4 lines(float2 u,constant P&q){ float2 p=rot(u,q.a.y); float w=(fbm(p*float2(.75,.6)+q.seed M(+ring(q.phase,0,.07)),3)-.45)*2.2*q.a.z+.18*sin(p.x*2.2+q.seed); float y=(p.y+w*.42)*q.a.x M(+q.phase/PI2); float f=abs(fract(y)-.5)*2; float grad=q.a.x/q.size.y*4.; float th=.5+.26*sin(w*4.+p.x*1.7); float m=smoothstep(th-grad,th+grad,f); float3 a=pal(q,.02),b=pal(q,.98); if(q.a.w>.5) a=pal(q,saturate(.1+.7*smoothstep(-.8,.8,w))); return float4(mix(a,b,m),m); }

// A disc in every cell, a little further along each time.
static float4 phases(float2 u,constant P&q){ float s=q.a.x; float2 p=u*s*.5+float2(0,s*.5); float2 i=floor(p),f=fract(p)-.5; float asp=q.size.x/q.size.y; float k=saturate((i.x/(s*asp)+.5)*.55+(1-i.y/s)*.5); float r=length(f*float2(1,1)+float2(0,mix(.55,-.1,k))); float d=r-.5; float glow=pow(smoothstep(.40*q.a.y,-.02,d),1.6); float t=d<0?1.:glow*.8; t=mix(t,t*.88,h21(i)); float3 c=pal(q,t); if(abs(f.x)>.496||abs(f.y)>.496) c=pal(q,.02); return float4(c,t); }

// One turn of a shell, hard on one side and glowing on the other.
static float4 shell(float2 u,constant P&q){ float2 p=rot(u-float2(q.a.x,q.a.y) M(-ring(q.phase,0,.03)),q.a.z M(+7*wave(q.phase,0))); float r=length(p)+1e-4,a=atan2(p.y,p.x)/PI2+.5; float b=.30; float turn=log(r*3.2)/b/PI2*1.55; M(turn+=.03*(sin(turn*PI2-q.phase)-sin(turn*PI2));) float s=fract(turn-a); float t=s<.5?mix(1.,.92,s*2):mix(.92,.04,smoothstep(.5,.93,s)); float g=smoothstep(.55,.80,s)*smoothstep(1.,.82,s); float3 c=pal(q,t); c=mix(c,pal(q,.58),g*.85); c=mix(c,pal(q,.04),smoothstep(.985,1.,s)); return float4(c,t); }

// Discs smeared out of focus, sharp only where they stop.
static float4 trails(float2 u,constant P&q){ float3 c=pal(q,.98); int n=int(q.a.x); for(int i=0;i<n;i++){ float2 h=h22(float2(i*2.3,q.seed)),g=h22(float2(q.seed,i*6.1)); float ang=(floor(h.x*4)*45.+q.a.y)*PI2/360; M(ang+=.06*wave(q.phase,i*1.9);) float2 dir=float2(cos(ang),sin(ang)); float col=float(i%4),row=float(i/4); float2 o=float2((col-1.5)*.72+(g.x-.5)*.25,(row-(ceil(n/4.)-1)*.5)*.62+(g.y-.5)*.18) M(+ring(i%2?q.phase:-q.phase,h.y*PI2,.03+.025*g.x)); float R=.24*q.a.z*(.8+.5*h.y); float L=(.35+1.1*g.x)*q.a.w M(*(1+.12*wave(q.phase,i*2.3))); float2 d=u-o; float al=saturate(dot(d,dir)/L); float2 cp=d-dir*al*L; float soft=.004+al*.30; float m=smoothstep(soft,-soft*.6,length(cp)-R*(1-.12*al))*(1-pow(al,1.5)*.94); c=mix(c,pal(q,.02+.42*al),m); } for(int i=0;i<n;i++){ float2 h=h22(float2(i*2.3,q.seed)),g=h22(float2(q.seed,i*6.1)); float col=float(i%4),row=float(i/4); float2 o=float2((col-1.5)*.72+(g.x-.5)*.25,(row-(ceil(n/4.)-1)*.5)*.62+(g.y-.5)*.18) M(+ring(i%2?q.phase:-q.phase,h.y*PI2,.03+.025*g.x)); float R=.24*q.a.z*(.8+.5*h.y); float d=length(u-o)-R; c=mix(c,pal(q,.0),smoothstep(.004,-.004,d)*.96); } return float4(c,.5); }

// One sheet of glossy ribs that swings through the dark: wide where it lies open, narrow where it turns away.
static float2 pleatAt(float2 p,constant P&q){ float bend=fbm(p*float2(.3,.42)+q.seed M(+ring(q.phase,0,.06)),2)-.47; float x=p.x+q.a.y*(bend*2.6+.34*sin(p.y*1.5+q.seed*2.3 M(+wave(q.phase,1)*.12))); float k=1.45,steep=q.b.x*3.,at=k*x+q.seed*1.7; return float2(x+.5*steep*steep*(x*.5-sin(2.*at)/(4.*k)),steep*sin(at)); }
static float4 pleats(float2 u,constant P&q){ float2 p=rot(u,q.a.z); float e=.004; float2 here=pleatAt(p,q); float2 g=float2(pleatAt(p+float2(e,0),q).x,pleatAt(p+float2(0,e),q).x)-here.x; float2 dir=normalize(g+1e-6); float narrow=length(g)/e;
  float x=2.*fract(here.x*q.a.x*.5)-1.; float tilt=atan(here.y)*.8+asin(x*.97)*.85; float3 n=float3(dir*sin(tilt),cos(tilt)); float along=p.y+.5*vn(p*.8+q.seed+5.); n=normalize(n+float3(-dir.y,dir.x,0)*.34*sin(along*1.6+q.seed));
  float3 back=float3(0,0,-1)+2.*n.z*n; float3 key=normalize(float3(-.55,.62,.6)); float lit=max(dot(n,key),0.),strip=pow(smoothstep(.55,1.,dot(back,key)),1.6),spark=pow(max(dot(back,normalize(float3(-.3,.5,.85))),0.),90.),under=pow(max(dot(back,normalize(float3(.8,-.45,.25))),0.),14.); float crease=1.-pow(abs(x),6.),pool=smoothstep(.3,.64,fbm(p*float2(.75,.42)+q.seed*1.3+9.,2)),deep=1./(1.+.16*max(narrow-1.5,0.));
  float shade=lit*lit*crease*(.18+.82*pool)*deep; float3 c=pal(q,.06+.66*shade)*(.02+.85*shade); c+=pal(q,.58+.2*strip)*strip*crease*q.a.w*(.05+.75*pool)*deep; c+=pal(q,1.)*spark*crease*q.a.w*(.25+1.3*pool); c+=pal(q,.46)*under*crease*(.12+.3*pool)*q.a.w; return float4(c,shade); }

constexpr sampler S0(filter::linear,address::mirrored_repeat);
kernel void base(texture2d<float,access::write> o [[texture(0)]],texture2d<float> ph [[texture(1)]],constant P&q [[buffer(0)]],uint2 g [[thread_position_in_grid]]){
  uint2 px=g+uint2(q.offset); if(px.x>=uint(q.size.x)||px.y>=uint(q.size.y)) return; float2 u=(float2(px)+.5-q.size*.5)/(q.size.y*.5); u.y=-u.y; M(HAND) float4 c;
  switch(q.kind){ case 0:c=veil(u,q);break; case 1:c=folds(u,q);break; case 2:c=ribbons(u,q);break; case 3:c=orbs(u,q);break; case 4:c=pour(u,q);break; case 5:c=halo(u,q);break; case 6:c=petals(u,q);break; case 7:c=echo(u,q);break; case 8:c=flame(u,q);break; case 9:c=arch(u,q);break; case 10:c=foil(u,q);break; case 11:c=bubbles(u,q);break; case 12:c=blocks(u,q);break; case 13:c=terrain(u,q);break; case 14:c=lines(u,q);break; case 15:c=phases(u,q);break; case 16:c=shell(u,q);break; case 17:c=trails(u,q);break; default:{ float2 v=(float2(px)+.5)/q.size; float ia=float(ph.get_width())/ph.get_height(),oa=q.size.x/q.size.y; float2 k=ia>oa?float2(oa/ia,1):float2(1,ia/oa); v=(v-.5)*k/max(q.a.x,.01)+.5+q.a.yz; c=float4(pow(ph.sample(S0,v).rgb,2.2),1); if(q.phase>0){ float lv=pow(saturate(dot(c.rgb,float3(.2126,.7152,.0722))),.45); float3 day=pal(q,lv); c.rgb=mix(c.rgb*(.35+.65*dot(day,float3(.333))/max(dot(c.rgb,float3(.333)),.02)),day,.42)*1.02; c.rgb=mix(c.rgb,day,(q.phase-1)); } break; } }
  o.write(float4(max(c.rgb,0),c.a),px); }

// A shape in a kernel of its own. This much more code in `base` had Metal round the ones in there another way.
#define ALONE(name) kernel void name##_alone(texture2d<float,access::write> o [[texture(0)]],constant P&q [[buffer(0)]],uint2 g [[thread_position_in_grid]]){ uint2 px=g+uint2(q.offset); if(px.x>=uint(q.size.x)||px.y>=uint(q.size.y)) return; float2 u=(float2(px)+.5-q.size*.5)/(q.size.y*.5); u.y=-u.y; M(HAND) float4 c=name(u,q); o.write(float4(max(c.rgb,0),c.a),px); }
ALONE(pleats)

constexpr sampler S(filter::linear,address::mirrored_repeat);
static float luma(float3 c){ return dot(c,float3(.2126,.7152,.0722)); }
static float bayer(uint2 p){ uint v=0; for(uint i=0;i<3;i++){ uint x=(p.x>>i)&1,y=(p.y>>i)&1; v|=((x^y)<<(2*(2-i)+1))|(y<<(2*(2-i))); } return (float(v)+.5)/64; }

kernel void fx(texture2d<float> s [[texture(0)]],texture2d<float,access::write> o [[texture(1)]],texture2d<float> x [[texture(2)]],constant P&q [[buffer(0)]],uint2 g [[thread_position_in_grid]]){
  uint2 px=g+uint2(q.offset); if(px.x>=uint(q.size.x)||px.y>=uint(q.size.y)) return; float2 asp=float2(q.size.x/q.size.y,1),uv=(float2(px)+.5)/q.size,p=(uv-.5)*asp; float am=q.a.x,sz=q.a.y,an=q.a.z,ex=q.a.w; float3 c=s.sample(S,uv).rgb; float al=s.sample(S,uv).a;
  switch(q.kind){
  case 0:{ // reeded glass
    float2 r=rot(p,an); float n=sz,f=fract(r.x*n)-.5,id=floor(r.x*n); float bend=f*(1.+5.*f*f); float3 z=0; for(int k=0;k<5;k++){ float2 t=float2((id+.5+bend*am*2.6+(k-2)*.05)/n,r.y+(h21(float2(id,k))-.5)*.006); M(t=mix(r,t,q.b.w);) z+=s.sample(S,rot(t,-an)/asp+.5).rgb; } c=z/5; M(float3 bare=c;) float edge=smoothstep(.5,.36,abs(f)); c*=.80+.26*edge; c+=c*.5*exp(-pow((f+.27)*13,2.)); c*=1-.22*exp(-pow((f-.45)*16,2.)); M(c=mix(bare,c,q.b.w);) break; }
  case 1:{ // glass blocks
    float2 r=rot(p,an)*sz,f=fract(r)-.5,id=floor(r); float l=length(f); float2 b=f*(.35+1.9*l*l*am*2); c=s.sample(S,rot((id+.5+b*2.1)/sz,-an)/asp+.5).rgb; float2 e=smoothstep(.5,.44,abs(f)); float m=e.x*e.y; c*=.62+.42*m; c+=c*.7*exp(-pow((f.x+f.y+.62)*7,2.))*m; break; }
  case 2:{ // frosted
    float3 z=0; for(int k=0;k<24;k++){ float2 h=h22(float2(px)+k*17.3); float a=h.x*PI2,rr=sqrt(h.y)*am*.12; z+=s.sample(S,uv+float2(cos(a),sin(a))*rr/asp).rgb; } c=z/24; break; }
  case 3:{ // halftone
    float2 r=rot(p,an)*sz; float2 id=floor(r)+.5,f=r-id; float3 k=s.sample(S,rot(id/sz,-an)/asp+.5).rgb; float v=pow(saturate(luma(k)),.42); float rad=mix(.12,.68,v)*am*1.35; float aa=sz/q.size.y*1.2; float m=smoothstep(rad+aa,rad-aa,length(f)); c=mix(q.pal[0].rgb*ex,k*1.18,m); break; }
  case 4:{ // ordered dither to the palette
    float u=max(1.,round(q.size.y/sz)); uint2 cell=uint2(float2(px)/u); float2 cu=(float2(cell)+.5)*u/q.size; float3 k=s.sample(S,cu).rgb; float v=pow(saturate(luma(k)*1.15),.45)*am*2; float n=ex; float lv=floor(v*n+bayer(cell)); c=pal(q,saturate(lv/n)); break; }
  case 5:{ // engraved lines, thickness from the light
    float2 r=rot(p,an); float3 k=s.sample(S,uv).rgb; float v=pow(saturate(luma(k)),.45); float w=(v-.5)*.9*am; float y=(r.y+w*.12)*sz; float f=abs(fract(y)-.5); float th=mix(.05,.46,v); float aa=sz/q.size.y*1.3; c=mix(q.pal[0].rgb*.9,k*1.25,smoothstep(th+aa,th-aa,f)); break; }
  case 6:{ // colour split
    float2 d=rot(float2(am*.05,0),an)/asp*(1+ex*length(p)); float3 z=0,wt=0; for(int k=0;k<15;k++){ float t=k/14.*2-1; float3 w=saturate(float3(1-abs(t+.62)*1.5,1-abs(t)*1.5,1-abs(t-.62)*1.5)); z+=s.sample(S,uv+d*t).rgb*w; wt+=w; } c=z/wt; break; }
  case 7:{ // swirl
    float2 r=p-float2(q.b.x,q.b.y); float l=length(r); c=s.sample(S,(rot(r,am*300*exp(-l*l/(sz*sz)))+q.b.xy)/asp+.5).rgb; break; }
  case 8:{ // stretch: everything past a line repeats that line
    float2 r=rot(p,an); float x=r.x-sz; float w=(fbm(float2(r.y*5,3.3),2)-.5)*.16*ex; if(x>w) r.x=sz+w+(x-w)*(1-am)*.12; c=s.sample(S,rot(r,-an)/asp+.5).rgb; if(x>w) c*=1-.10*exp(-(x-w)*9)+.04*(vn(float2(r.y*220,1))-.5); break; }
  case 9:{ // mirror
    float n=sz; float2 r=rot(p,an); float a=atan2(r.y,r.x),l=length(r),k=PI2/n; a=abs(fract(a/k)-.5)*k; c=s.sample(S,float2(cos(a),sin(a))*l*(1.2-am*.4)/asp+.5+float2(ex*.1,0)).rgb; break; }
  case 10:{ // bloom
    float3 z=0; float wt=0; for(int k=0;k<48;k++){ float a=k*2.39996+h21(float2(px))*PI2,rr=sqrt((k+h21(float2(px)+k))/48.)*sz; float w=exp(-rr*rr/(sz*sz)*2.); float3 t=s.sample(S,uv+float2(cos(a),sin(a))*rr/asp).rgb; z+=t*w*smoothstep(.12,.8,luma(t)); wt+=w; } c+=z/wt*am*1.6; break; }
  case 11:{ // shards: flat cells, each looking somewhere else
    float2 r=p*sz,i=floor(r); float m=9,m2=9; float2 id=0; for(int y=-1;y<=1;y++)for(int x=-1;x<=1;x++){ float2 n=i+float2(x,y); float2 h=n+.5+(h22(n+q.seed)-.5)*.9; float d=distance(r,h); if(d<m){m2=m;m=d;id=n;}else if(d<m2)m2=d; } float2 h=h22(id+q.seed*3)-.5; c=s.sample(S,uv+h*am*.45/asp).rgb*(.86+.3*h22(id).x); float e=smoothstep(.0,.05,m2-m); c=mix(c*1.7,c,e); break; }
  case 12:{ // slices
    float2 r=rot(p,an); float id=floor(r.y*sz),f=fract(r.y*sz); r.x+=(h21(float2(id,q.seed))-.5)*am; c=s.sample(S,rot(r,-an)/asp+.5).rgb; c*=1-.35*exp(-f*9); break; }
  case 13:{ // characters: a = size, ink (0 picture, 1 two inks, 2 on paper), picture behind, glyph count without the four edge strokes; b = contrast, outlines
    float h=q.size.y/q.a.x,w=h*.56; float2 cell=float2(w,h),id=floor(float2(px)/cell),f=(float2(px)+.5)/cell-id,cu=(id+.5)*cell/q.size,st=cell/q.size;
    float lo=1,hi=0; for(int j=0;j<100;j++){ float t=sqrt(luma(s.sample(S,(float2(j%10,j/10)+.5)/10.).rgb)); lo=min(lo,t); hi=max(hi,t); }
    float3 k=0; for(int j=0;j<4;j++) k+=s.sample(S,cu+(float2(j&1,j>>1)-.5)*.5*st).rgb; k/=4;
    auto L=[&](float2 o){ return sqrt(saturate(luma(s.sample(S,cu+o*st).rgb))); };
    float m=sqrt(saturate(luma(k))),near=0; for(int j=0;j<12;j++){ float a=j*2.39996; near+=L(float2(cos(a)*1.8,sin(a))*sqrt((j+.5)/12.)*7.); } near/=12;
    float cn=q.b.x>0?q.b.x:1; float v=saturate((m-lo)/max(hi-lo,.08)); v=saturate((v-.5)*cn+.5+(m-near)*1.6*cn); if(sz>1.5) v=1-v;
    float n=ex,all=n+4; float gi=clamp(floor(v*n+(bayer(uint2(id))-.5)*.9),0.,n-1);
    float gx=L(float2(1.2,0))-L(float2(-1.2,0)),gy=L(float2(0,.8))-L(float2(0,-.8)); if(q.b.y>0&&length(float2(gx,gy))>.26-.2*q.b.y){ float a=fract(atan2(gy,gx)/3.14159265+1.); gi=n+(a<.125||a>=.875?2.:a<.375?1.:a<.625?0.:3.); }
    float gl=x.sample(S0,float2((gi+f.x)/all,f.y)).r;
    float3 bg=0; for(int j=0;j<16;j++){ float a=j*2.39996,rr=sqrt((j+.5)/16.)*.02; bg+=s.sample(S,uv+float2(cos(a),sin(a))*rr/asp).rgb; } bg/=16;
    if(sz>1.5) c=mix(q.pal[5].rgb,mix(q.pal[6].rgb,k*.7,.35),gl); else if(sz>.5){ c=mix(q.pal[6].rgb,mix(pal(q,.55),pal(q,1),smoothstep(.35,.9,v)),gl); c=mix(c,c+bg*an,.5); } else c=mix(bg*an,k*1.6+.03+.10*v,gl); break; }
  case 14:{ // spray: edges fall apart into grain
    float2 gp=floor(float2(px)/max(1.,q.size.y/1500.)); float2 h=h22(gp+.31),h2=h22(gp*1.7+5.3); float rr=sqrt(-2*log(max(h.x,1e-4)))*.5; float a=h.y*PI2; float far=h2.x>.86?2.6:1.; float2 d=float2(cos(a),sin(a))*rr*am*.09*far; c=s.sample(S,uv+d/asp).rgb; c*=1+(h2.y-.5)*.22*sz; break; }
  case 15:{ // stipple: dots of ink on paper
    float2 r=p*sz; float2 i=floor(r); float3 paper=q.pal[5].rgb; c=paper; float aa=sz/q.size.y*1.1; for(int pass=0;pass<2;pass++){ float sc=pass?1.9:1.; float2 rr=r*sc+pass*3.7; i=floor(rr); for(int yy=-1;yy<=1;yy++)for(int xx=-1;xx<=1;xx++){ float2 n=i+float2(xx,yy); float2 h=h22(n+pass*17.); float2 o=n+.5+(h-.5)*an; float2 su=((o-pass*3.7)/sc/sz)/asp+.5; float3 k=s.sample(S,su).rgb; float v=1-pow(saturate(luma(k)/max(luma(paper),.05)),.5); float sat=max(max(k.r,k.g),k.b)-min(min(k.r,k.g),k.b); v=saturate(v*1.05+sat*.25)*am; if(h21(n+9.+pass)>v*1.9+.02) continue; float rad=mix(.10,.60,v); float m=smoothstep(rad+aa*sc,rad-aa*sc,length(rr-o)); float3 ink=mix(k,k*k*1.1,.35); c=mix(c,ink,m*.94); } } break; }
  case 16:{ // fall out: columns of points leaving the picture
    float2 r=rot(p,an); float n=sz; float id=floor(r.x*n); float cx=(id+.5)/n; float3 here=s.sample(S,uv).rgb; float3 bgc=s.sample(S,float2(.02,.04)).rgb; c=here; float reach=am*(.35+.65*h21(float2(id,3.))); float best=0; float3 bc=0; for(int k=1;k<=22;k++){ float t=k/22.; float2 q2=float2(cx,r.y+t*reach); float3 z=s.sample(S,rot(q2,-an)/asp+.5).rgb; float mk=smoothstep(.10,.30,distance(sqrt(z),sqrt(bgc))); float pr=mk*pow(1-t,1.7); if(pr>best){best=pr;bc=z;} } float cy=floor(r.y*n*1.0); float on=step(h21(float2(id,cy)),best*.95); float2 dd=float2(r.x*n-id-.5,r.y*n-cy-.5); float dot_=smoothstep(.40,.22,length(dd*float2(1,mix(1.,.45,best)))); float mh=smoothstep(.10,.30,distance(sqrt(here),sqrt(bgc))); c=mix(here,bc,on*dot_*(1-mh)); float st=h21(float2(id,1.)); c=mix(c,s.sample(S,rot(float2(cx,r.y+st*reach*.25),-an)/asp+.5).rgb,mh*.55*ex); break; }
  case 17:{ // engraving: wavy lines in two inks
    float2 r=rot(p,an); float wv=sin(r.x*ex*PI2+sin(r.x*ex*2.3)*1.5)*.5+sin(r.x*ex*1.7*PI2+2.)*.25; float y=(r.y+wv*.010)*sz; float ln=floor(y)+.5; float2 su=rot(float2(r.x,ln/sz-wv*.010),-an)/asp+.5; float v=pow(saturate(luma(s.sample(S,mix(uv,su,.7)).rgb)),.45); v=saturate((v-.5)*(1+am)+.5); float f=abs(fract(y)-.5)*2; float th=1-v; float aa=sz/q.size.y*2.2; float m=smoothstep(th+aa,th-aa,1-f)*step(.02,th); m=max(m,smoothstep(.10+aa,.10-aa,1-f)*0.55); c=mix(q.pal[5].rgb,q.pal[6].rgb,m); break; }
  case 18:{ // riso: three inks, printed a little off
    c=q.pal[5].rgb*(1-.03*vn(float2(px)*.02)); for(int k=0;k<3;k++){ float2 off=(h22(float2(k,q.seed))-.5)*am*.02; float3 z=s.sample(S,uv+off/asp).rgb; float v=pow(saturate(luma(z)),.45); float lo=k==0?1-smoothstep(.12,.52,v):k==1?smoothstep(.12,.42,v)*(1-smoothstep(.5,.85,v)):smoothstep(.45,.70,v)*(1-smoothstep(.80,1.,v)); float2 r=rot(p,15.+30.*k)*sz; float2 f=fract(r)-.5; float aa=sz/q.size.y*1.3; float rad=sqrt(saturate(lo))*.74; float m=smoothstep(rad+aa,rad-aa,length(f)); float2 wp=float2(px)/q.size.y*1200.; float worn=smoothstep(.10,.30,vn(wp*.45+k*9.)*.5+vn(wp*1.4)*.5); float3 ink=q.pal[6+k].rgb; c*=mix(float3(1),mix(ink,float3(1),.04),m*mix(1.,worn,ex)); } break; }
  case 19:{ // paper: fibres, worn ink, dust
    float2 g2=float2(px)/q.size.y*1200.; float fib=fbm(g2*float2(.018,.11),3)*.5+fbm(g2*float2(.13,.021)+7.,3)*.5; float tooth=vn(g2*.55)*.5+vn(g2*1.3)*.5; float v=luma(c); float worn=smoothstep(.74,.92,vn(g2*1.1)*.6+vn(g2*2.3)*.4); c=mix(c,mix(c,q.pal[5].rgb,.34),worn*am*(1-smoothstep(.25,.7,v))); c*=1+(fib-.45)*.55*am+(tooth-.5)*.22*am; float fold=exp(-abs(uv.x-.5)*700.)+exp(-abs(uv.y-.5)*520.); c*=1-fold*.16*ex; break; }
  case 20:{ // streaks: the picture dragged sideways in bands
    float2 r=rot(p,an); float b1=vn(float2(r.y*sz,1.7)),b2=vn(float2(r.y*sz*4.3,7.7)); float L=am*(.05+.55*pow(b1*.65+b2*.35,2.2)); float3 z=0; float wt=0; for(int k=0;k<28;k++){ float t=(k+h21(float2(px)+k))/28.; float w=1-t*.75; z+=s.sample(S,rot(r+float2(t*L*(ex>.5?-1.:1.),0),-an)/asp+.5).rgb*w; wt+=w; } c=z/wt; c*=.82+.36*b2; break; }
  case 21:{ // recolour: brightness picks the colour
    float v=pow(saturate(luma(c)),.45); v=saturate((v-.5)*(1+sz)+.5+an); c=mix(c,pal(q,v),am); break; }
  case 22:{ // ink layer: type and shapes. mode 0 over, 1 multiply, 2 screen, 3 invert, 4 clear window
    float4 t=x.sample(S0,uv); float3 tc=pow(max(t.rgb/max(t.a,1e-3),0.),2.2); int m=int(ex); float3 o2=m==1?c*tc:m==2?1-(1-saturate(c))*(1-tc):m==3?saturate(1.05-c*1.1):tc; c=mix(c,o2,t.a*am); break; }
  default: break; } M(if(q.kind!=0&&q.b.w<1) c=mix(s.sample(S,uv).rgb,c,q.b.w);)
  o.write(float4(max(c,0),al),px); }

kernel void finish(texture2d<float> s [[texture(0)]],texture2d<float,access::write> o [[texture(1)]],constant P&q [[buffer(0)]],uint2 px [[thread_position_in_grid]]){
  if(px.x>=uint(q.size.x)||px.y>=uint(q.size.y)) return; float2 d=1/q.size,uv=(float2(px)+.5)*d; float3 c=0; for(int y=0;y<2;y++)for(int x=0;x<2;x++) c+=min(s.sample(S,uv+(float2(x,y)-.5)*.5*d).rgb,4.); c/=4;
  float2 v=(uv-.5)*float2(1,.9); c*=1-q.a.y*dot(v,v)*1.6; float m=max(max(c.r,c.g),c.b); if(m>.8){ float k=.8+.2*(1-exp(-(m-.8)/.2)); c*=k/m; c=mix(c,float3(k),saturate((m-1)*.22)); }
  c=pow(saturate(c),1/2.2); float n=h21(float2(px)+.37)+h21(float2(px)*1.31+9.1)-1; float n2=h21(floor(float2(px)/2.)+.7)-.5; float lm=luma(c); c+=(n*.6+n2*.6)*q.a.x*.24*(1-.55*abs(lm*2-1))+(h21(float2(px)+3.3)-.5)/255; o.write(float4(saturate(c),1),px); }

// The average colour of each cell of a small grid: what is behind a word.
kernel void probe(texture2d<float> s [[texture(0)]],texture2d<float,access::write> o [[texture(1)]],uint2 px [[thread_position_in_grid]]){
  float2 n=float2(o.get_width(),o.get_height()); if(px.x>=o.get_width()||px.y>=o.get_height()) return; float3 c=0; for(int y=0;y<8;y++)for(int x=0;x<8;x++) c+=saturate(s.sample(S,(float2(px)+(float2(x,y)+.5)/8)/n).rgb); o.write(float4(c/64,1),px); }