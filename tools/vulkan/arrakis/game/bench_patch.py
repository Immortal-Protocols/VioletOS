"""Identical opt-in phone timing/replay instrumentation for both renderers."""
def instrument(data, backend):
 def sub(old,new):
  nonlocal data
  assert data.count(old)==1,(old,data.count(old))
  data=data.replace(old,new)
 data='#define AR_BACKEND "'+backend+'"\n'+data
 sub(' int data=open(FILE_PATH,O_RDONLY);',' #ifndef AR_BENCH\n int data=open(FILE_PATH,O_RDONLY);')
 sub(' uint64_t saved=0;',' #else\n #ifdef AR_SHOTS\n advance(.0167f);menuAction(PRIMARY);\n #else\n begin(1);\n #endif\n if(!gpu_active)return 72;\n #endif\n uint64_t saved=0;')
 sub(' int gpu_errs=0;',''' int gpu_errs=0;
#ifdef AR_BENCH
#ifndef AR_BENCH_FRAMES
#define AR_BENCH_FRAMES 600
#endif
 unsigned ar_bench_frame=0,ar_bench_count=0;
 uint64_t ar_bench_t0=micros(),ar_sim_us=0,ar_audio_us=0,ar_submit_us=0,ar_work_us=0,ar_wall_us=0;
#endif''')
 sub(' while(!stop){',''' while(!stop){
#ifdef AR_BENCH
  uint64_t ar_frame0=micros();
#endif''')
 sub('   event(e);','''#ifdef AR_BENCH
   if(e.type>=1&&e.type<=3)continue; /* replay owns touch input */
#endif
   event(e);''')
 sub('  advance(dt);releaseDrag(dt);','''#ifdef AR_BENCH
  dt=1.f/60.f;
#ifndef AR_CLOSEUP
  unsigned replay=ar_bench_frame%240;
  if(replay==60)event((Event){0,1,0,348,1107,0});
  if(replay==61)event((Event){0,2,0,510,1108,0});
  if(replay==90)event((Event){0,3,0,510,1108,0});
  if(replay==120)event((Event){0,1,0,360,900,0});
  if(replay==121)event((Event){0,2,0,360,1250,0});
  if(replay==150)event((Event){0,3,0,360,1250,0});
  if(replay==180)event((Event){0,1,0,360,1100,0});
  if(replay==181)event((Event){0,2,0,210,1100,0});
  if(replay==210)event((Event){0,3,0,210,1100,0});
#endif
  uint64_t ar_sim0=micros();
#endif
  advance(dt);releaseDrag(dt);''')
 sub('  uint32_t f_gpu_us=0,','''#ifdef AR_BENCH
  uint64_t ar_submit0=micros();
  ar_sim_us+=after_cpu-ar_sim0;ar_audio_us+=ar_submit0-after_cpu;
#endif
  uint32_t f_gpu_us=0,''')
 sub('  if(mode!=COVER&&(now-saved>2500000||mode>=PAUSE)){','''#ifdef AR_BENCH
  if(!gpu_active||gpu_errs)return 73; /* failed frames cannot qualify */
  ar_submit_us+=micros()-ar_submit0;
#else
  if(mode!=COVER&&(now-saved>2500000||mode>=PAUSE)){''')
 sub('  uint64_t spent=micros()-now;','''#endif
  uint64_t spent=micros()-now;
#ifdef AR_BENCH
  ar_work_us+=micros()-ar_frame0;
#endif''')
 sub('\n }\n#ifdef VIOLET_GPU_ENABLED\n gpu_shutdown();','''
#ifdef AR_BENCH
#ifdef AR_CLOSEUP
  if(ar_bench_frame>=360 && ar_bench_frame<480 && scene.type!=EAT_RIG)return 74;
#endif
#ifdef AR_SHOTS
  // Frozen presentation is for image comparison only. Do not score FPS.
  ar_bench_frame++;
  switch(ar_bench_frame){
   case 30: case 180: case 330: case 360: case 390: case 420:
   case 450: case 480: case 510: case 540: {
    printf("arshot %s %u %u %.6f %.5f %.5f\\n",AR_BACKEND,ar_bench_frame,scene.type,scene.phase,distRun,mass);
    fflush(stdout);
    struct timespec hold={2,0};
    nanosleep(&hold,0);
    break;
   }
  }
#else
  ar_wall_us+=micros()-ar_frame0;ar_bench_count++;ar_bench_frame++;
  if(ar_bench_count>=60||ar_bench_frame>=AR_BENCH_FRAMES){
   uint64_t elapsed=micros()-ar_bench_t0;
   double n=(double)ar_bench_count*1000.;
   printf("arrbench: backend=%s frame=%u fps=%.3f frame_ms=%.3f sim_ms=%.3f audio_ms=%.3f submit_ms=%.3f work_ms=%.3f wait_ms=%.3f sim_t=%.3f state=%d gpu=%d heading=%.6f\\n",AR_BACKEND,ar_bench_frame,ar_bench_count*1.e6/(double)elapsed,ar_wall_us/n,ar_sim_us/n,ar_audio_us/n,ar_submit_us/n,ar_work_us/n,(ar_wall_us-ar_work_us)/n,ar_bench_frame/60.,mode,gpu_active,heading);
   fflush(stdout);ar_bench_t0=micros();ar_bench_count=0;ar_sim_us=ar_audio_us=ar_submit_us=ar_work_us=ar_wall_us=0;
  }
#endif
  if(ar_bench_frame>=AR_BENCH_FRAMES)stop=1;
#endif
 }
#ifdef VIOLET_GPU_ENABLED
 gpu_shutdown();''')
 return data
