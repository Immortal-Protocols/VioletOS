/* Host-only offline cache experiment. The phone calls ar_cache_configure itself. */
#define AR_LIBRARY 1
#include "main.c"
int main(int argc,char **argv){
 if(argc!=3||ar_cache_configure(argv[1]))return 2;
 ArFrame *frame=malloc(sizeof *frame);if(!frame)return 1;
 FILE *f=fopen(argv[2],"rb");if(!f||fread(frame,sizeof *frame,1,f)!=1)return 2;fclose(f);
 int r=ar_init();if(r)return r;r=ar_record(frame);if(r)return r;return ar_capture();
}
