/* The three calls Alpine's libart.so makes into bionic_translation's
 * libdl_bio.so.0, answered by musl's own loader. The real library also maps
 * bionic-linked .so files (an APK's lib/arm64-v8a) itself; this one cannot,
 * and it leaves out Mesa and LLVM, which the real one links for EGL. */
#include <dlfcn.h>

void *bionic_dlopen(const char *name, int flags) { return dlopen(name, flags); }
void *bionic_dlsym(void *lib, const char *symbol) { return dlsym(lib, symbol); }
char *bionic_dlerror(void) { return dlerror(); }
