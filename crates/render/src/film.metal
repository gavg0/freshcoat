// Puts a frame of the film together: one or two faces, and how the second takes the place of the first. `done` 0 is exactly the
// first and 1 exactly the second, and every way there begins and ends on them without a step.
#include <metal_stdlib>
using namespace metal;
constant float PI2 = 6.2831853;
// David Hoskins' hash12 (shadertoy.com/view/4djSRW), MIT, see THIRD_PARTY_NOTICES.md.
static float h21(float2 p){ float3 q=fract(float3(p.xyx)*.1031); q+=dot(q,q.yzx+33.33); return fract((q.x+q.y)*q.z); }
static float vn(float2 p){ float2 i=floor(p),f=fract(p),u=f*f*f*(f*(f*6-15)+10);
  return mix(mix(h21(i),h21(i+float2(1,0)),u.x),mix(h21(i+float2(0,1)),h21(i+1),u.x),u.y); }
static float fbm(float2 p,int o){ float a=.5,s=0; float2x2 m=float2x2(.8,.6,-.6,.8); for(int i=0;i<o;i++){ s+=a*vn(p); p=m*p*2.03+17.1; a*=.5; } return s; }
constexpr sampler S(filter::linear,address::mirrored_repeat);
constexpr sampler N(filter::nearest,address::mirrored_repeat);

enum Kind : int { BLACK, CLEAR, PICTURE, STRIPS, HELD, GREY };
struct Side { int kind; int under; float grain; float vignette; };
struct J { float2 size; float2 at; float done; int way; float2 rough; float4 ground; Side side[2]; };

// Colour is linear and multiplied by `a`, what isn't covered. `raw` is 0 for a frame that went through all of this before.
struct Look { float3 c; float a; float grain; float raw; };
// Which face a place shows, from how far beside it, and the light on it.
// `clear` is how much of the grain in it the glass over it takes away, `rim` a light of the glass itself.
struct Part { int w; float2 from; float2 split; float dim; float glow; float clear; float rim; };

static float3 untone(float3 c){ c=pow(c,2.2); float k=max(max(c.r,c.g),c.b); if(k>.8) c*=(.8-.2*log(max(1-(k-.8)/.2,.01)))/k; return c; }
static Look held(texture2d<float> h,float2 uv,float moved){ float4 t=h.sample(N,uv); if(moved>0) t=mix(t,h.sample(S,uv),moved); return Look{untone(t.rgb)*t.a,t.a,0,0}; }
// Lighter at the top left, and a little darker towards the bottom.
static float3 grey(float2 uv){ float k=saturate(.62*uv.y+.2*uv.x); return pow(mix(float3(.605,.632,.652),float3(.392,.41,.425),k),2.2); }
static Look plain(int kind,constant J&j,texture2d<float> h,float2 uv,float moved){ if(kind==BLACK) return Look{j.ground.rgb,1,0,0}; if(kind==GREY) return Look{grey(uv),1,.03,1}; if(kind==HELD) return held(h,uv,moved); return Look{float3(0),0,0,0}; }

// Through the thick of the glass red and blue come from a little further apart, as a run of colours and not as three copies.
static float4 spread(texture2d<float> f,float2 at,float2 split){ float4 t=f.sample(S,at); if(all(split==0)) return t; float3 c=t.rgb*float3(.15,.5,.15);
  c+=f.sample(S,at-split).rgb*float3(.5,0,0)+f.sample(S,at-split*.5).rgb*float3(.35,.25,0)+f.sample(S,at+split*.5).rgb*float3(0,.25,.35)+f.sample(S,at+split).rgb*float3(0,0,.5); return float4(c,t.a); }

// The same picture a few dozen cells high: no grain is left in it. Smooth between its cells, however far a lens draws it out.
static float3 smooth(texture2d<float> f,float2 at){ float2 size=float2(f.get_width(),f.get_height()),p=at*size-.5,i=floor(p),x=p-i,x2=x*x,x3=x2*x; float2 w0=(1-3*x+3*x2-x3)/6,w1=(4-6*x2+3*x3)/6,w3=x3/6,g=w0+w1;
  float2 l=(i-.5+w1/g)/size,r=(i+1.5+w3/(1-g))/size; return mix(mix(f.sample(S,r).rgb,f.sample(S,float2(l.x,r.y)).rgb,g.x),mix(f.sample(S,float2(r.x,l.y)).rgb,f.sample(S,l).rgb,g.x),g.y); }

// What `stamp` left in alpha: how much is covered, and the grain. Apart from each other before they are mixed: a covered pixel full of
// grain next to an empty one would still count as covered. Asked in the middle of the four, or it could take others than `f` is for.
static float2 covered(texture2d<float> t,float2 at){ float2 size=float2(t.get_width(),t.get_height()),p=at*size-.5,i=floor(p),f=p-i; float4 a=t.gather(S,(i+1)/size,int2(0),component::w),c=min(a,1.),g=max(a-1,0.);
  return mix(mix(float2(c.w,g.w),float2(c.z,g.z),f.x),mix(float2(c.x,g.x),float2(c.y,g.y),f.x),f.y); }

static Look look(constant J&j,thread const Part&p,texture2d<float> a,texture2d<float> b,texture2d<float> h,texture2d<float> sa,texture2d<float> sb,float2 uv,float fall){
  Side s=j.side[p.w]; float2 at=uv+p.from; float clear=p.clear*j.rough[p.w];
  if(s.kind!=PICTURE&&s.kind!=STRIPS){ Look l=plain(s.kind,j,h,at,saturate(length(p.from*j.size)-.5)); if(clear>0) l.c=mix(l.c,untone(p.w==0?smooth(sa,at):smooth(sb,at))*l.a,clear); return l; }
  float4 t=p.w==0?spread(a,at,p.split):spread(b,at,p.split); if(clear>0) t.rgb=mix(t.rgb,p.w==0?smooth(sa,at):smooth(sb,at),clear);
  if(s.kind==PICTURE) return Look{min(t.rgb,4.)*(1-s.vignette*fall),1,s.grain*(1-clear),1};
  float2 laid=p.w==0?covered(a,at):covered(b,at); float cover=laid.x; Look l=Look{t.rgb,cover,laid.y,cover}; if(cover<1){ Look u=plain(s.under,j,h,at,0); l.c+=u.c*(1-cover); l.a+=u.a*(1-cover); } return l; }

// Slats of glass turn over, one after the other, and bend what is behind them.
static Part glass(float2 uv,float2 u,float asp,float t){ const float n=16; float x=uv.x*n,id=floor(x),f=x-id,l=smoothstep(0.,1.,saturate(t*2.1-id/n*1.1)),b=sin(l*PI2/2); Part p; p.clear=p.rim=0; p.w=(f<l||l>=1)&&l>0?1:0;
  p.from=float2((f-.5)*b*(.55+.5*f)*6/n*asp,b*(h21(float2(id,4))-.5)*.35); p.split=float2((f-.5)*b*.011,0); p.dim=1-.45*b*smoothstep(.3,.5,abs(f-.5)); p.glow=1.6*b*exp(-pow((f-l)*9,2.)); return p; }

// The next one opens under the hand, with a lens for an edge. It grows out of nothing and ends past the farthest corner.
static Part opening(float2 u,float2 at,float asp,float t){ float2 d=u-at; float r=length(d),far=length(float2(asp,1)+abs(at)),R=mix(-.05,far+.5,t*t*(3-2*t)),e=r-R,k=smoothstep(0.,.16,t); float2 out=d/max(r,.001); float lens=exp(-e*e*26)*k; Part p; p.clear=p.rim=0; p.w=e<0?1:0;
  p.from=-out*lens*.42*(1-t*.6); p.split=out*lens*.008; p.dim=1-.45*k*exp(-max(e,0.)*7)*step(0.,e); p.glow=1.5*k*exp(-e*e*420);
  p.clear=smoothstep(.01,.17,lens); p.rim=k*(.13*exp(-e*e*7000)+.018*exp(-e*e*220)*step(e,0.)); return p; }

// It blows away, speck by speck.
static Part specks(float2 px,float2 uv,float cloud,float rows,float t){ float2 g=floor(px/max(2.,rows/330)); float n=h21(g)*.38+cloud*.75+(1-uv.y)*.28,k=saturate((t*1.75-n+.12*smoothstep(0.,.1,t))*3.2); Part p; p.clear=p.rim=0; p.w=k>=.98||h21(g+1.7)<k?1:0;
  float2 fly=float2(h21(g+7)-.35,h21(g+3)-.2)*k*k*1.1; p.from=p.w==1?float2(0):float2(-fly.x,.7*fly.y); p.split=0; p.dim=1; p.glow=.7*smoothstep(0.,.05,k)*step(k,.6)*h21(g+9); return p; }

// It runs down, and the next one was behind it.
static Part running(float2 uv,float2 u,float t){ float n=vn(float2(uv.x*7,2))*.6+vn(float2(uv.x*23,5))*.22,s=max(0.,t*2.1-n*1.05),y=u.y+s*s*1.1+s*.55,edge=1-y; Part p; p.clear=p.rim=0; p.split=0; p.w=edge>0?0:1;
  if(p.w==0){ float bead=exp(-edge*22)*smoothstep(0.,.2,s); p.from=float2(sin(y*3+uv.x*9)*.03*s,(y-u.y)*.9-bead*.06); p.dim=1; p.glow=1.3*bead; } else { p.from=-u*.12*(1-t); p.dim=1-.5*exp(edge*7)*smoothstep(1.,.8,t); p.glow=0; } return p; }

// Bands pull apart, each its own way.
static Part bands(float2 uv,float2 u,float asp,float t){ const float n=9; float id=floor(uv.y*n),f=uv.y*n-id,l=saturate(t*1.7-h21(float2(id,3))*.7); l=l*l*(3-2*l); float s=fmod(id,2.)>.5?1:-1,x=-s*l*asp*2; Part p; p.clear=p.rim=0; p.w=abs(u.x+x)<asp?0:1;
  p.from=float2(p.w==0?x:x+s*asp*2,0); p.split=0; p.dim=1-.5*sin(l*PI2/2)*(exp(-f*9)+exp(-(1-f)*9)); p.glow=0; return p; }

// A colour soaks into it from where it fell, with a ragged soft edge that pushes the picture ahead of it a little. How far it is there,
// 0 to 1: the only way that mixes both faces, because they are one picture in two colours.
static float soaked(constant J&j,float2 px,thread Part&p){ const float SOFT=.42,RAG=.31; float2 uv=px/j.size; uv.y=1-uv.y; float asp=j.size.x/j.size.y,t=j.done; float2 u=(uv-.5)*2*float2(asp,1),d=u-j.at; float r=length(d),far=length(float2(asp,1)+abs(j.at));
  float rag=clamp((fbm(u*1.15+float2(3.7,9.1),3)-.44)*.8,-RAG,RAG),at=r+rag*min(1.,r*1.6),R=t*(far+RAG+SOFT),e=at-R+SOFT*.6,push=exp(-e*e*30)*smoothstep(0.,.08,t)*(1-t);
  p=Part{0,-d/max(r,.001)*push*.07*float2(.5/asp,-.5),0,1,.16*push,0,0}; return 1-smoothstep(R-SOFT,R,at); }

// Wet paint from the right. Its edge hangs in waves, thick like a bead: it bends the picture in it, has a light where it faces up and
// left, and throws a shadow on what it hasn't reached.
static float hangs(float y,float turn,float by){ float d=(y-by)/.4; return -.3*exp(-d*d)+.115*sin(y*3.3+turn+.6)+.05*sin(y*7.1-turn*2+1.9)+.016*sin(y*14.3+turn*3); }
// The edge of wet paint, `e` from it into the next picture, `out` away from that.
static Part wet(float e,float2 out){ Part p; p.clear=0; p.split=0; p.w=e>0?1:0; p.glow=p.rim=0; p.dim=1; p.from=0; if(e<=0){ p.dim=1-.5*exp(e*13)-.16*exp(e*4.5); return p; }
  float up=saturate(dot(out,normalize(float2(-.72,.69)))),thick=exp(-e*e*150); p.from=-out*thick*.075; p.split=out*thick*.003; p.dim=1-.55*exp(-pow((e-.098)*26,2.));
  p.rim=.55*exp(-pow(e*330-1.1,2.))+(.05+.42*up*up)*exp(-pow((e-.036)*62,2.))+.05*thick; return p; }
static Part coat(float2 u,float2 at,float asp,float t){ float turn=(at.x/asp+1)*PI2/2,x=mix(asp+.75,-asp-.5,t)+hangs(u.y,turn,at.y),lean=(hangs(u.y+.01,turn,at.y)-hangs(u.y-.01,turn,at.y))/.02,len=sqrt(1+lean*lean),e=(u.x-x)/len; float2 out=float2(-1,lean)/len;
  return wet(e,out); }

// The next one is pulled over it like a sheet of wet paint, with an edge that leans.
static Part pull(float2 u,float2 at,float asp,float t){ float turn=at.x*PI2+t*3.4,x=mix(asp+.6,-asp-.6,t)+.13*u.y+.017*sin(u.y*2.7+turn)+.006*sin(u.y*6.3-turn*1.6),lean=.13+.046*cos(u.y*2.7+turn)+.038*cos(u.y*6.3-turn*1.6),len=sqrt(1+lean*lean); return wet((u.x-x)/len,float2(-1,lean)/len); }

static Part part(constant J&j,float2 px,float cloud){ float2 uv=px/j.size; if(j.done<=0||j.done>=1) return Part{j.done>=1?1:0,0,0,1,0,0,0}; uv.y=1-uv.y; float asp=j.size.x/j.size.y,t=j.done; float2 u=(uv-.5)*2*float2(asp,1); Part p;
  switch(j.way){ case 0:p=glass(uv,u,asp,t);break; case 1:p=opening(u,j.at,asp,t);break; case 2:p=specks(px,uv,cloud,j.size.y,t);break; case 3:p=running(uv,u,t);break; case 6:p=coat(u,j.at,asp,t);break; case 7:p=pull(u,j.at,asp,t);break; default:p=bands(uv,u,asp,t);break; }
  float2 k=float2(.5/asp,-.5); p.from*=k; p.split*=k; return p; }

// The last touch: bright colours keep their hue, then the grain.
static float3 touched(float3 c,float2 px,float grain,float raw){ float m=max(max(c.r,c.g),c.b); if(m>.8){ float k=.8+.2*(1-exp(-(m-.8)/.2)); c*=k/m; c=mix(c,float3(k),saturate((m-1)*.22)*raw); }
  c=pow(saturate(c),1/2.2); float n=h21(px+.37)+h21(px*1.31+9.1)-1,n2=h21(floor(px/2)+.7)-.5,lm=dot(c,float3(.2126,.7152,.0722)); c+=(n*.6+n2*.6)*grain*.24*(1-.55*abs(lm*2-1))+(h21(px+3.3)-.5)/255*raw; return saturate(c); }

kernel void join(texture2d<float> a [[texture(0)]],texture2d<float> b [[texture(1)]],texture2d<float> h [[texture(2)]],texture2d<float> sa [[texture(3)]],texture2d<float> sb [[texture(4)]],constant J&j [[buffer(0)]],device uint*o [[buffer(1)]],uint2 g [[thread_position_in_grid]]){
  float2 px=float2(g),v=((px+.5)/j.size-.5)*float2(1,.9); float fall=dot(v,v)*1.6; float3 c=0; float al=0,grain=0,raw=0;
  bool blows=j.way==2&&j.done>0&&j.done<1; float2 mid=((px+.5)/j.size-.5)*2; float cloud=blows?fbm(float2(mid.x*j.size.x/j.size.y,-mid.y)*1.3+3,3):0; // the same for all four, it is as slow as the rest together
  Part soak; float wet=j.way==5&&j.done>0&&j.done<1?soaked(j,px+.5,soak):-1;
  for(int y=0;y<2;y++)for(int x=0;x<2;x++){ float2 q=px+.5+(float2(x,y)-.5)*.5; Part p=wet<0?part(j,q,cloud):soak; if(wet>=1) p.w=1; Look l=look(j,p,a,b,h,sa,sb,q/j.size,fall);
    if(wet>0&&wet<1){ p.w=1; Look m=look(j,p,a,b,h,sa,sb,q/j.size,fall); l=Look{mix(l.c,m.c,wet),mix(l.a,m.a,wet),mix(l.grain,m.grain,wet),mix(l.raw,m.raw,wet)}; }
    // Where nothing covers the window the glass still has its shade and its edge.
    float gap=1-l.a,shade=gap*(1-p.dim),shine=gap*min(p.glow*.16,1.); l.c=l.c*p.dim*(1+p.glow)+p.rim*l.a+shine; c+=l.c; al+=l.a+shade+shine*(1-shade); grain+=l.grain; raw+=l.raw; }
  c/=4; al/=4; grain/=4; raw/=4; if(al<=.001){ o[g.y*uint(j.size.x)+g.x]=0; return; } c/=al;
  o[g.y*uint(j.size.x)+g.x]=pack_float_to_unorm4x8(float4(touched(c,px,grain,raw).bgr,saturate(al))); }

struct R { float2 size; float2 offset; float4 edge; float shift; float grain; float vignette; float pad; };

kernel void wipe(texture2d<float,access::write> o [[texture(0)]],constant R&r [[buffer(0)]],uint2 px [[thread_position_in_grid]]){ o.write(float4(0),px); }

// Lays a picture into a strip of a face. Alpha holds what is covered and, above 1, the picture's grain. `edge` is left, right,
// top and bottom in pixels. To the right it goes a pixel further, under the next strip, so nothing shines through between two.
// A pixel that is covered in part has no grain: with it, it would count as covered.
kernel void stamp(texture2d<float> s [[texture(0)]],texture2d<float,access::read_write> o [[texture(1)]],constant R&r [[buffer(0)]],uint2 g [[thread_position_in_grid]]){
  uint2 at=g+uint2(r.offset); float2 px=float2(at); if(any(px>=r.size)) return; float cover=saturate(px.x+1-r.edge.x)*saturate(r.edge.y+1-px.x)*saturate(px.y+1-r.edge.z)*saturate(r.edge.w-px.y); if(cover<=0) return;
  float2 uv=(px+.5)/r.size; uv.x-=r.shift; float2 v=(uv-.5)*float2(1,.9); float3 c=min(s.sample(S,uv).rgb,4.)*(1-r.vignette*dot(v,v)*1.6); float4 old=o.read(at);
  float all=mix(min(old.a,1.),1.,cover),grain=mix(max(old.a-1,0.),r.grain,cover); o.write(float4(mix(old.rgb,c,cover),all<1?all:1+grain),at); }

struct C { float2 size; float2 offset; float2 at; float2 half_; float2 turn; float curve; float radius; float rim; float shadow; float light; float shown; float grain; float vignette; float raw; float pad; };
constant float3 CREAM=float3(.953,.929,.886);

// Where a pixel is on a card, from its middle, and how far outside of its edge. Bent, a card is a piece of a ring: as wide as it is
// at its middle, and its sides point at the middle of the ring.
struct On { float2 at; float out; };
static On on(constant C&c,float2 px){ float2 d=px-c.at,l=float2(d.x*c.turn.x+d.y*c.turn.y,d.y*c.turn.x-d.x*c.turn.y); float wide=1;
  if(c.curve>1e-7){ float R=1/c.curve; float2 m=float2(l.x,R-l.y); float r=length(m); l=float2(atan2(m.x,m.y)*R,R-r); wide=r/R; }
  float2 q=float2(abs(l.x)*wide,abs(l.y))-float2(c.half_.x*wide,c.half_.y)+c.radius; return On{l,length(max(q,0.))+min(max(q.x,q.y),0.)-c.radius}; }

kernel void card(texture2d<float> s [[texture(0)]],constant C&c [[buffer(0)]],device uint*o [[buffer(1)]],uint2 g [[thread_position_in_grid]]){
  uint2 to=g+uint2(c.offset); if(any(float2(to)>=c.size)) return; float2 px=float2(to)+.5; On p=on(c,px); float cover=saturate(.5-p.out)*c.shown,shade=0;
  if(c.shadow>0&&cover<1){ float reach=c.size.y*.036; float away=saturate(1-(on(c,px-float2(0,c.size.y*.007)).out+reach*.2)/reach); shade=c.shadow*c.shown*away*away; }
  if(cover<=0&&shade<=.002) return; device uint&spot=o[to.y*uint(c.size.x)+to.x]; float4 old=unpack_unorm4x8_to_float(spot); float3 ink=0;
  if(cover>0){ float2 whole=float2(s.get_width(),s.get_height()); float fit=max(2*c.half_.x/whole.x,2*c.half_.y/whole.y); float2 uv=.5+p.at/(whole*fit);
    // Several looks for a pixel, as in `look`, and more for a print that is shown small, or fine stripes flicker.
    // A plate that lies straight and as large as it was drawn is taken pixel by pixel. Only plates have holes.
    bool plain=c.raw<=0&&c.turn.y==0&&abs(fit-1)<1e-4; int n=plain?1:clamp(int(ceil(.5/fit)),2,6); float2 step=1/(whole*fit)/n; float4 sum=0; for(int y=0;y<n;y++)for(int x=0;x<n;x++) sum+=min(s.sample(S,uv+(float2(x,y)-(n-1)*.5)*step),4.); sum/=n*n; ink=sum.rgb;
    if(c.raw<=0){ ink/=max(sum.a,1e-3); cover*=sum.a; }
    if(c.raw>0){ float2 v=(uv-.5)*float2(1,.9); ink=touched(ink*(1-c.vignette*dot(v,v)*1.6),px-.5,c.grain*saturate(fit*2-1),1); }
    ink*=c.light; if(c.rim>0) ink=mix(ink,CREAM,saturate(p.out+c.rim+.5)*saturate(c.rim)); }
  float under=old.a*(1-cover); float al=cover+under; float ground=shade*(1-cover); float3 was=old.bgr*(1-shade); al=max(al,cover+ground+under*(1-shade)); float3 rgb=al>0?(ink*cover+was*under)/al:float3(0);
  spot=pack_float_to_unorm4x8(float4(saturate(rgb.bgr),saturate(al))); }
