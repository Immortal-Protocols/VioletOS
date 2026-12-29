#ifndef VIOLET_ARRAKIS_H
#define VIOLET_ARRAKIS_H
#include <stdint.h>
#include <stddef.h>
#define AR_WIDTH 720
#define AR_HEIGHT 1528
#if defined(SUNSLIP_VK) && AR_REUSE
// The service checks expanded draw counts against the declared input span.
#define AR_OPAQUE 240000
#define AR_ALPHA 22002
#define AR_ADDITIVE 1536
#elif defined(SUNSLIP_VK)
#define AR_OPAQUE 180000
#define AR_ALPHA 60000
#define AR_ADDITIVE 24000
#else
#define AR_OPAQUE 81918
#define AR_ALPHA 30432
#define AR_ADDITIVE 9744
#endif
#define AR_SKY_BYTES (96*128*4)
#define AR_HUD_BYTES (720*1528*4)
#define AR_RGBA_BYTES (AR_WIDTH*AR_HEIGHT*4)
typedef struct {float x,y,z,pad,r,g,b,a;} ArVertex;
/* Every unused vertex must be zeroed. Lists must be triangle aligned.
 * MVP uses column major matrices, original Arrakis positions. sky_end in
 * original 1528 high game canvas pixels. clear_color packed AARRGGBB. */
typedef struct {
 float mvp[16]; float sky_end; uint32_t clear_color;
 uint32_t opaque_count,alpha_count,additive_count;
 ArVertex opaque[AR_OPAQUE],alpha[AR_ALPHA],additive[AR_ADDITIVE],wash[6];
 uint8_t sky[AR_SKY_BYTES],hud[AR_HUD_BYTES];
} ArFrame;
/* Call before ar_init. NULL or empty disables caching. Parent directory must exist. */
int ar_cache_configure(const char *path);
int ar_init(void);
int ar_record(const ArFrame *frame);
#if AR_REUSE
// Per batch: number of grid indices, grid columns, first standalone
// triangle offset in the draw, and compact grid vertex count.
typedef struct { uint32_t grid, columns, triangles, points; } ArTopology;
typedef struct {
 ArTopology layout[3];
#ifdef SUNSLIP_VK
 // Opaque domes follow terrain and precede ordinary quads.
 uint32_t domes;
#endif
#if AR_DETAIL
 float camera[4], half_width_over_focal;
#endif
 const unsigned char *vertices[3];
 uint32_t count[3];
} ArBatches;
int ar_record_shared(const ArFrame *,const ArBatches *);
int arrakis_record_game(const ArFrame *);
#else
#define arrakis_record_game ar_record
#endif
int ar_submit(void *rgba,size_t length);
int ar_capture(void);
int ar_close(void);
#endif
