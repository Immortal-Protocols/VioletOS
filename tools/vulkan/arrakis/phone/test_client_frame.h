#include <stdint.h>
#define AR_WIDTH 720
#define AR_HEIGHT 1528
typedef struct {uint32_t tick;} ArFrame;
static int ar_init(void);
static int arrakis_record_game(const ArFrame *);
static int ar_submit(void *,size_t);
