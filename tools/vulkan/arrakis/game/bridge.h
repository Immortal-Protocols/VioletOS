/* Vulkan resource shadow and scene adapter. Does no software rendering. */
#include "../renderer/arrakis.h"
#include <assert.h>
#include "hud_dirty.h"
#ifndef AR_BRIDGE_FAST
#define AR_BRIDGE_FAST 1
#endif
static ArFrame ar_game_frame;
#if AR_REUSE
// The game's staging array remains live through synchronous submission.
// Retain only spans into this frame. No pointers cross the driver boundary.
static ArBatches ar_batches;
static uint32_t ar_stage_bytes;
int arrakis_record_game(const ArFrame *f){
 assert(f==&ar_game_frame);
 return ar_record_shared(f,&ar_batches);
}
#endif
typedef struct{unsigned kind,w,h,size;unsigned char *data;unsigned dirty0,dirty1,quad_valid;} ArResource;
static ArResource ar_res[32];
static unsigned ar_hud_first=1,ar_hud_generation=1,ar_hud_ok=1;
static unsigned ar_visible0[2],ar_visible1[2],ar_dirty0[2],ar_dirty1[2];
unsigned arrakis_game_hud_damage(ArGameRect out[2]){unsigned n=0;for(unsigned i=0;i<2;i++)if(ar_dirty0[i]<ar_dirty1[i])out[n++]=(ArGameRect){0,ar_dirty0[i],720,ar_dirty1[i]-ar_dirty0[i]};return n;}
uint32_t arrakis_game_hud_epoch(void){return ar_hud_generation;}
static void ar_damage(unsigned i,unsigned y0,unsigned y1){if(y0>=y1)return;if(ar_dirty0[i]>=ar_dirty1[i]){ar_dirty0[i]=y0;ar_dirty1[i]=y1;}else{if(y0<ar_dirty0[i])ar_dirty0[i]=y0;if(y1>ar_dirty1[i])ar_dirty1[i]=y1;}}
static void ar_hud_assemble(void){
 if(ar_hud_ok)memset(ar_dirty0,0,sizeof ar_dirty0),memset(ar_dirty1,0,sizeof ar_dirty1);
 for(unsigned i=0;i<2;i++){
  unsigned base=i*764,y0=base,y1=base;ArResource*r=0;
  if(gpu_st.tex_hud[i])r=&ar_res[gpu_st.tex_hud[i]];
  if(gpu_st.hud_has_pixels[i]&&r){assert(r->w==720&&r->h==764);y0=gpu_st.hud_prev_y0[i];y1=gpu_st.hud_prev_y1[i];assert(y0>=base&&y1<=base+764&&y0<=y1);}
  if(ar_hud_first)ar_damage(i,base,base+764);
  else if(y0!=ar_visible0[i]||y1!=ar_visible1[i]){ar_damage(i,ar_visible0[i],ar_visible1[i]);ar_damage(i,y0,y1);}
  else if(r&&r->dirty0<r->dirty1){unsigned a=base+r->dirty0,b=base+r->dirty1;if(a<y0)a=y0;if(b>y1)b=y1;ar_damage(i,a,b);}
  for(unsigned y=ar_dirty0[i];y<ar_dirty1[i];y++){
   unsigned char*dst=ar_game_frame.hud+y*720*4;
   if(r&&y>=y0&&y<y1)memcpy(dst,r->data+(y-base)*720*4,720*4);else memset(dst,0,720*4);
  }
  if(r)r->dirty0=r->dirty1=0;
  ar_visible0[i]=y0;ar_visible1[i]=y1;
 }
 ar_hud_first=0;
}
extern int arrakis_vulkan_frame(const ArFrame *);
extern int arrakis_vulkan_present(unsigned safe_y);
extern void arrakis_vulkan_release(void);
static unsigned ar_new(unsigned kind,unsigned w,unsigned h,unsigned size){for(unsigned i=1;i<32;i++)if(!ar_res[i].kind){ar_res[i]=(ArResource){kind,w,h,size,size?calloc(1,size):0};assert(!size||ar_res[i].data);return i;}abort();}
int gpu_mock_open(void){return 42;}
int gpu_mock_get_caps(int fd,struct violet_gpu_caps *c){memset(c,0,sizeof(*c));c->abi_ver=VIOLET_GPU_ABI_VERSION;c->chip_id=0x06010000;c->pool_total_bytes=20*1024*1024;c->max_tex_dim=1024;c->max_buf_bytes=1024*1024;c->max_draws_per_pass=64;return 0;}
int gpu_mock_create_buf(int fd,uint32_t size,uint32_t usage,uint32_t*h){*h=ar_new(1,0,0,size);return 0;}
int gpu_mock_upload_buf(int fd,uint32_t h,uint32_t off,const void*s,uint32_t len){assert(h<32&&ar_res[h].kind==1&&off<=ar_res[h].size&&len<=ar_res[h].size-off);
#if AR_REUSE
 if(h==gpu_st.vb){
  assert(s==gpu_vb_stage && !off && len<=sizeof gpu_vb_stage);
  ar_stage_bytes=len;
  return 0;
 }
#endif
 memcpy(ar_res[h].data+off,s,len);
#if AR_BRIDGE_FAST
 ar_res[h].quad_valid=0;
 if(h==gpu_st.quad_ib&&off==0&&len==GPU_MAX_QUAD_IDX*2){const uint16_t*idx=(const uint16_t*)ar_res[h].data;unsigned ok=1;for(unsigned q=0;q<GPU_MAX_QUAD_IDX/6;q++){unsigned v=q*4;ok&=idx[q*6]==v&&idx[q*6+1]==v+1&&idx[q*6+2]==v+2&&idx[q*6+3]==v&&idx[q*6+4]==v+2&&idx[q*6+5]==v+3;}ar_res[h].quad_valid=ok;}
#endif
 return 0;}
int gpu_mock_create_tex(int fd,uint32_t w,uint32_t h,uint32_t flags,uint32_t*o,uint32_t*p){*o=ar_new(2,w,h,w*h*4);*p=w*4;return 0;}
int gpu_mock_upload_tex(int fd,uint32_t h,uint32_t y,uint32_t rows,uint32_t stride,const void*s){assert(h<32&&ar_res[h].kind==2&&y+rows<=ar_res[h].h&&stride>=ar_res[h].w*4);for(unsigned r=0;r<rows;r++)memcpy(ar_res[h].data+(y+r)*ar_res[h].w*4,(const char*)s+r*stride,ar_res[h].w*4);if(rows){if(ar_res[h].dirty0>=ar_res[h].dirty1){ar_res[h].dirty0=y;ar_res[h].dirty1=y+rows;}else{if(y<ar_res[h].dirty0)ar_res[h].dirty0=y;if(y+rows>ar_res[h].dirty1)ar_res[h].dirty1=y+rows;}}return 0;}
int gpu_mock_create_target(int fd,uint32_t w,uint32_t h,uint32_t flags,uint32_t*o){*o=ar_new(3,w,h,0);return 0;}
int gpu_mock_destroy(int fd,uint32_t h){assert(h<32&&ar_res[h].kind);if(ar_res[h].kind==3){arrakis_vulkan_release();ar_hud_first=1;ar_hud_generation++;}free(ar_res[h].data);memset(&ar_res[h],0,sizeof(ar_res[h]));return 0;}
int gpu_mock_present(int fd,uint32_t target,uint32_t y,uint32_t h){return arrakis_vulkan_present(y);}
int gpu_mock_submit_pass(int fd,uint32_t target,const void*stream,uint32_t len,uint32_t*fence,uint32_t*us){
 const unsigned char*p=stream;struct violet_gpu_pass_header hdr;memcpy(&hdr,p,sizeof hdr);assert(hdr.magic==VIOLET_GPU_PASS_MAGIC);
#if !AR_REUSE
 memset(ar_game_frame.opaque,0,ar_game_frame.opaque_count*sizeof(ArVertex));memset(ar_game_frame.alpha,0,ar_game_frame.alpha_count*sizeof(ArVertex));memset(ar_game_frame.additive,0,ar_game_frame.additive_count*sizeof(ArVertex));
#endif
 memset(ar_game_frame.wash,0,sizeof ar_game_frame.wash);memset(&ar_game_frame,0,offsetof(ArFrame,opaque));ar_game_frame.clear_color=hdr.clear_color;ar_game_frame.sky_end=gpu_st.sky_end;
 memcpy(ar_game_frame.sky,ar_res[gpu_st.tex_sky].data,AR_SKY_BYTES);
 ar_hud_assemble();
#if AR_REUSE
 memset(&ar_batches,0,sizeof ar_batches);
#if AR_DETAIL
 ar_batches.camera[0]=cam.x; ar_batches.camera[1]=cam.z;
 ar_batches.camera[2]=fwd.x; ar_batches.camera[3]=fwd.z;
 ar_batches.half_width_over_focal=CX/F;
#endif
#endif
 unsigned pipe=0,state=0,vb=0,vo=0,vs=0,ib=0,io=0;struct violet_gpu_uniforms u;memset(&u,0,sizeof u);
 for(unsigned off=sizeof hdr;off<len;){struct violet_gpu_tlv tl;memcpy(&tl,p+off,sizeof tl);assert(tl.size_bytes>=4&&off+tl.size_bytes<=len);
 switch(tl.tag){
 case VIOLET_GPU_CMD_PIPELINE:{struct violet_gpu_cmd_pipeline c;memcpy(&c,p+off,sizeof c);pipe=c.pipeline_id;state=c.state_flags;break;}
 case VIOLET_GPU_CMD_UNIFORMS:{struct violet_gpu_cmd_uniforms c;memcpy(&c,p+off,sizeof c);u=c.u;if(pipe==VIOLET_GPU_PIPE_UNLIT_COLOR)memcpy(ar_game_frame.mvp,u.mvp,sizeof u.mvp);break;}
 case VIOLET_GPU_CMD_BIND_VB:{struct violet_gpu_cmd_bind_vb c;memcpy(&c,p+off,sizeof c);vb=c.buf_handle;vo=c.offset_bytes;vs=c.stride_bytes;break;}
 case VIOLET_GPU_CMD_BIND_IB:{struct violet_gpu_cmd_bind_ib c;memcpy(&c,p+off,sizeof c);ib=c.buf_handle;io=c.offset_bytes;assert(c.index_type==VIOLET_GPU_INDEX_U16);break;}
 case VIOLET_GPU_CMD_DRAW:case VIOLET_GPU_CMD_DRAW_INDEXED:{
 if(pipe!=VIOLET_GPU_PIPE_UNLIT_COLOR)break;
 unsigned first,count;int base=0,indexed=tl.tag==VIOLET_GPU_CMD_DRAW_INDEXED;
 if(indexed){struct violet_gpu_cmd_draw_indexed c;memcpy(&c,p+off,sizeof c);first=c.first_index;count=c.index_count;base=c.base_vertex;}
 else{struct violet_gpu_cmd_draw c;memcpy(&c,p+off,sizeof c);first=c.first_vertex;count=c.vertex_count;}
 ArVertex*dst;unsigned*used,capacity;unsigned wash_count=0;
 if(state&VIOLET_GPU_STATE_BLEND_ADD){dst=ar_game_frame.additive;used=&ar_game_frame.additive_count;capacity=AR_ADDITIVE;}
 else if((state&VIOLET_GPU_STATE_BLEND_ALPHA)&&!(state&VIOLET_GPU_STATE_DEPTH_TEST)){dst=ar_game_frame.wash;used=&wash_count;capacity=6;}
 else if(state&VIOLET_GPU_STATE_BLEND_ALPHA){dst=ar_game_frame.alpha;used=&ar_game_frame.alpha_count;capacity=AR_ALPHA;}
 else{dst=ar_game_frame.opaque;used=&ar_game_frame.opaque_count;capacity=AR_OPAQUE;}
 assert(*used+count<=capacity&&count%3==0&&vs==sizeof(ArVertex));
#if AR_REUSE
 assert(vb==gpu_st.vb && first==0 && base==0);
 const unsigned char *stage=(const unsigned char*)gpu_vb_stage;
 if(dst==ar_game_frame.wash){
  assert(!indexed && count==6 && (uint64_t)vo+6*vs<=ar_stage_bytes);
  memcpy(dst,stage+vo,6*vs);
  break;
 }else{
  unsigned slot=dst==ar_game_frame.opaque?0:dst==ar_game_frame.alpha?1:2;
  ArTopology *batch=&ar_batches.layout[slot];
  unsigned points=count;
  if(indexed){
   assert(io==0 && count%6==0 && *used==batch->triangles);
   if(ib==gpu_st.dune_ib){
    assert(slot==0 && !*used && gpu_dune_cols>0 && gpu_dune_rows>1);
    assert(count==6u*gpu_dune_cols*(gpu_dune_rows-1));
    batch->grid=count;
    batch->columns=gpu_dune_cols;
    points=batch->points=(gpu_dune_cols+1)*gpu_dune_rows;
    assert(points==(unsigned)gpu_dune_n);
   }else{
    assert(ib==gpu_st.quad_ib && ar_res[ib].quad_valid);
    points=count/6*4;
   }
   batch->triangles+=count;
  }
  assert(ar_batches.count[slot]+points<=capacity && (uint64_t)vo+points*vs<=ar_stage_bytes);
  if(!ar_batches.count[slot])ar_batches.vertices[slot]=stage+vo;
  assert(ar_batches.vertices[slot]+ar_batches.count[slot]*vs==stage+vo);
  ar_batches.count[slot]+=points;
  *used+=count;
  break;
 }
#else
#if AR_BRIDGE_FAST
 if(!indexed){assert(vo+((uint64_t)first+count)*vs<=ar_res[vb].size);memcpy(dst+*used,ar_res[vb].data+vo+first*vs,count*sizeof(ArVertex));*used+=count;break;}
 if(indexed&&ar_res[ib].quad_valid&&first%6==0&&count%6==0&&base==0){
  unsigned start=(first/6)*4,vertices=(count/6)*4;assert((uint64_t)vo+(uint64_t)(start+vertices)*vs<=ar_res[vb].size);
  const ArVertex*in=(const ArVertex*)(ar_res[vb].data+vo+start*vs);ArVertex*out=dst+*used;
  for(unsigned q=0;q<count/6;q++){memcpy(out,in,3*sizeof(ArVertex));memcpy(out+3,in,sizeof(ArVertex));memcpy(out+4,in+2,sizeof(ArVertex));memcpy(out+5,in+3,sizeof(ArVertex));in+=4;out+=6;}
  *used+=count;break;
 }
#endif
 for(unsigned k=0;k<count;k++){unsigned vi=first+k;if(indexed){uint16_t raw;assert(io+vi*2+2<=ar_res[ib].size);memcpy(&raw,ar_res[ib].data+io+vi*2,2);vi=raw+base;}assert(vo+vi*vs+sizeof(ArVertex)<=ar_res[vb].size);memcpy(dst+(*used)++,ar_res[vb].data+vo+vi*vs,sizeof(ArVertex));}break;
#endif
 }
 default:break;
 }off+=tl.size_bytes;}
 static unsigned frames;*fence=++frames;*us=0;int result=arrakis_vulkan_frame(&ar_game_frame);ar_hud_ok=(result==0);return result;
}
