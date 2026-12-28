#include <stddef.h>
void *memcpy(void *v,const void *s,size_t n) { unsigned char *d=v; const unsigned char *p=s; while(n--) *d++=*p++; return v; }
// Rust's own is 1 KB in every service that moves a list along. Whole words
// where both ends share an alignment, as the rows of a table do.
typedef size_t __attribute__((may_alias)) word;
void *memmove(void *v,const void *s,size_t n) {
  enum { W=sizeof(word) };
  unsigned char *d=v; const unsigned char *p=s;
  int words=((size_t)d^(size_t)p)%W==0;
  if((size_t)d-(size_t)p>=n) {
    if(words) {
      while(n && (size_t)d%W) { *d++=*p++; --n; }
      for(; n>=W; n-=W, d+=W, p+=W) *(word *)d=*(const word *)p;
    }
    while(n--) *d++=*p++;
  } else {
    d+=n; p+=n;
    if(words) {
      while(n && (size_t)d%W) { *--d=*--p; --n; }
      for(; n>=W; n-=W) { d-=W; p-=W; *(word *)d=*(const word *)p; }
    }
    while(n--) *--d=*--p;
  }
  return v;
}
void *memset(void *v,int c,size_t n) { unsigned char *d=v; while(n--) *d++=c; return v; }
int memcmp(const void *v,const void *s,size_t n) { const unsigned char *a=v,*b=s; while(n--) { if(*a!=*b) return *a-*b; ++a; ++b; } return 0; }
void *memchr(const void *v,int c,size_t n) { const unsigned char *p=v; while(n--) { if(*p==(unsigned char)c) return (void *)p; ++p; } return NULL; }
size_t strlen(const char *s) { size_t n=0; while(s[n]) ++n; return n; }
size_t strnlen(const char *s,size_t max) { size_t n=0; while(n<max && s[n]) ++n; return n; }
int strcmp(const char *a,const char *b) { while(*a && *a==*b) { ++a; ++b; } return (unsigned char)*a-(unsigned char)*b; }
char *strrchr(const char *s,int c) { const char *found=NULL; do { if (*s==c) found=s; } while(*s++); return (char *)found; }
void __aeabi_memcpy(void *d,const void *s,size_t n) { memcpy(d,s,n); }
void __aeabi_memclr(void *d,size_t n) { memset(d,0,n); }
void __aeabi_memclr8(void *d,size_t n) { memset(d,0,n); }
