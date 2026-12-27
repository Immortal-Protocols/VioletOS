#ifndef ARRAKIS_GAME_HUD_DIRTY_H
#define ARRAKIS_GAME_HUD_DIRTY_H
#include <stdint.h>
typedef struct {uint32_t x,y,w,h;} ArGameRect;
/* Source720x1528 pixel coordinates. Up to2 full-width row bands. Damage
 * includes erased old pixels. On first frame or target recreation, full HUD.
 * Call during arrakis_vulkan_frame. The ArFrame HUD remains complete.
 * A failed frame keeps pending damage for retry. */
unsigned arrakis_game_hud_damage(ArGameRect out[2]);
uint32_t arrakis_game_hud_epoch(void);
#endif
