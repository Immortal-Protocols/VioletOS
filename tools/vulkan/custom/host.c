// Preview driver for the shared play renderer (tools/vulkan/play/main.c built
// with PLAY_LIBRARY) and one trusted game model.
// stdin = four float32 per frame (dt, x, y, pressed; negative pressed resets).
// stdout = float32 score, ended, elapsed, render_ms, then RGBA8 top-down pixels.
#define _POSIX_C_SOURCE 200809L
#define _DARWIN_C_SOURCE 1
#include <math.h>
#include <stdio.h>
#include <string.h>
#include <time.h>
#include <unistd.h>
#include "play.h"
extern void game_reset(void),game_update(float,float,float,int),game_uniforms(float *);
extern int game_over(void),game_score(void);
static unsigned char rgba[PLAY_BYTES];
static double now(void){
 struct timespec t;clock_gettime(CLOCK_MONOTONIC,&t);
 return t.tv_sec*1000.+t.tv_nsec/1e6;
}
int main(void){
 // The renderer and driver print text to stdout. Keep the frame stream apart.
 int fd=dup(STDOUT_FILENO);
 if(fd<0||dup2(STDERR_FILENO,STDOUT_FILENO)<0)return 1;
 FILE *frames=fdopen(fd,"wb");
 if(!frames)return 1;
 int r=play_init();
 if(r)return r;
 float push[16]={PLAY_WIDTH,PLAY_HEIGHT},in[4];
 game_reset();
 for(int frame=1;fread(in,sizeof in,1,stdin)==1;frame++){
  for(int i=0;i<4;i++)if(!isfinite(in[i]))return 4;
  if(in[3]<0){game_reset();push[2]=0;}
  else if(!game_over()&&in[0]>0){
   float dt=fminf(.05f,in[0]);
   game_update(dt,in[1],in[2],in[3]>0);push[2]+=dt;
  }
  game_uniforms(push+4);
  double start=now();
  for(int i=0;i<16;i++)if(!isfinite(push[i])){
   fprintf(stderr,"Game set a non-finite uniform at frame %d\n",frame);return 1;
  }
  if((r=play_record(push))||(r=play_submit_readback(rgba,sizeof rgba))){
   fprintf(stderr,"Rendering failed at frame %d\n",frame);return r;
  }
  float status[4]={(float)game_score(),(float)game_over(),push[2],(float)(now()-start)};
  if(fwrite(status,sizeof status,1,frames)!=1||fwrite(rgba,sizeof rgba,1,frames)!=1||fflush(frames))return 1;
 }
 return play_close();
}
