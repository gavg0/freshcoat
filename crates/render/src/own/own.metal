// Around a shape or an effect from a file. What stands in it are members of `own_Shape`, which counts what they cost.
template<typename T,int N> static int own_ix(thread const T(&)[N],int i){ return clamp(i,0,N-1); }
template<typename T,int N> static int own_ix(constant const T(&)[N],int i){ return clamp(i,0,N-1); }
template<typename T,int N> static int own_ix(vec<T,N>,int i){ return clamp(i,0,N-1); }
template<typename T,int C,int R> static int own_ix(matrix<T,C,R>,int i){ return clamp(i,0,C-1); }
static float4 own_clean(float4 c){ return clamp(select(c,float4(0),(as_type<uint4>(c)&0x7f800000u)==0x7f800000u),-64.,64.); }
//OUTSIDE
struct own_Shape { uint own_spent; int own_where;
bool own_go(uint n,int at){ own_spent=min(own_spent+n,own_LIMIT); if(own_spent<own_LIMIT) return true; if(own_where==0) own_where=at; return false; }
float fbm(float2 p,int o){ o=clamp(o,0,12); return own_go(uint(o)*62u,0)?::fbm(p,o):0; }
float ridged(float2 p,int o){ o=clamp(o,0,12); return own_go(uint(o)*68u,0)?::ridged(p,o):0; }
//INSIDE
};
#ifdef own_EFFECT
static float3 own_draw(thread own_Shape&own_it,texture2d<float> s,constant P&q,uint2 px){ float2 asp=float2(q.size.x/q.size.y,1),uv=(float2(px)+.5)/q.size; return own_it.own_MAIN(s.sample(S,uv).rgb,uv,(uv-.5)*asp,px,s,q); }
kernel void own_run(texture2d<float> s [[texture(0)]],texture2d<float,access::write> o [[texture(1)]],constant P&q [[buffer(0)]],uint2 g [[thread_position_in_grid]]){
  uint2 px=g+uint2(q.offset); if(px.x>=uint(q.size.x)||px.y>=uint(q.size.y)) return; own_Shape own_it; own_it.own_spent=0; own_it.own_where=0;
  float4 was=s.sample(S,(float2(px)+.5)/q.size); float3 c=own_clean(float4(own_draw(own_it,s,q,px),1)).rgb; M(if(q.b.w<1) c=mix(was.rgb,c,q.b.w);) o.write(float4(max(c,0),was.a),px); }
#else
static float4 own_draw(thread own_Shape&own_it,constant P&q,uint2 px){ float2 u=(float2(px)+.5-q.size*.5)/(q.size.y*.5); u.y=-u.y; M(HAND) return own_it.own_MAIN(u,q); }
kernel void own_run(texture2d<float,access::write> o [[texture(0)]],constant P&q [[buffer(0)]],uint2 g [[thread_position_in_grid]]){
  uint2 px=g+uint2(q.offset); if(px.x>=uint(q.size.x)||px.y>=uint(q.size.y)) return; own_Shape own_it; own_it.own_spent=0; own_it.own_where=0;
  float4 c=own_clean(own_draw(own_it,q,px)); o.write(float4(max(c.rgb,0),c.a),px); }
#endif
#ifdef own_TRYING
// What the trial wants to know: how much it cost, where it was too much, and whether there is a colour at all.
kernel void own_try(texture2d<float> s [[texture(0)]],texture2d<float,access::write> o [[texture(1)]],constant P&q [[buffer(0)]],uint2 g [[thread_position_in_grid]]){
  uint2 px=g+uint2(q.offset); own_Shape own_it; own_it.own_spent=0; own_it.own_where=0;
#ifdef own_EFFECT
  float4 c=float4(own_draw(own_it,s,q,px),1);
#else
  float4 c=own_draw(own_it,q,px);
#endif
  o.write(float4(float(own_it.own_spent),float(own_it.own_where),any((as_type<uint3>(c.rgb)&0x7f800000u)==0x7f800000u)?1:0,0),g); }
#endif
