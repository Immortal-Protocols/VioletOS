// The values shared between the supervisor, Open and the warm-reset console.
#include <assert.h>
#include <stdio.h>
#include "../incident.h"
#include "../../../targets/moto-g-play-2024/reset_trace.h"

int main(void) {
    const unsigned char a64[] = {0x56, 0, 0, 0};
    const unsigned char arm[] = {0xf6, 0x05, 0xf0, 0xe7};
    const unsigned char thumb[] = {0x56, 0xde};
    assert(vr_panic(a64, 4, VR_LINK, true, false));
    assert(vr_panic(arm, 4, VR_LINK, false, false));
    assert(vr_panic(thumb, 2, VR_LINK, false, true));
    assert(!vr_panic(thumb, 2, VR_LINK, false, false));
    assert(!vr_panic(arm, 4, VR_LINK, true, false));
    assert(!vr_panic(a64, 4, VR_LINK + 1, true, false));
    assert(!vr_site(0x100100000ull, 4096)); // no truncation to a plausible address
    assert(!vr_site(VR_LINK + 4096, 4096));
    assert(!vr_site(VR_LINK, VR_MAX_CODE + 4096));
    volatile unsigned page[VR_WORDS + 1] = {0};
    struct vr_note note = {.serial = 2, .kind = VR_PANIC, .id = 24, .pc = VR_LINK, .hash = {0, 1, 2, 3, 4, 5, 6, 7}};
    vr_publish(page, &note);
    assert(page[0] == 2 && page[1] == VR_MAGIC && page[2] == VR_PANIC && page[3] == 24);
    assert(page[4] == VR_LINK && page[12] == 7 && !page[13]);
    note = (struct vr_note){.serial = 4, .kind = VR_STALL, .id = 3};
    vr_publish(page, &note);
    for (unsigned i = 4; i < VR_WORDS; i++) assert(page[i] == 0);
    volatile struct fg_reset_note saved = {0};
    assert(!fg_note_take(&saved, 1));
    fg_note_store(&saved, 2, VR_TRIAL);
    fg_note_store(&saved, 2, VR_TRIAL);
    assert(fg_note_take(&saved, 2) == VR_TRIAL);
    assert(!fg_note_take(&saved, 2));
    fg_note_store(&saved, 2, VR_STALL);
    assert(!fg_note_take(&saved, 3));
    fg_note_store(&saved, 4, VR_PANIC);
    saved.check++;
    assert(!fg_note_take(&saved, 4));
    fg_note_store(&saved, 4, 7);
    assert(!fg_note_take(&saved, 4));
    puts("incident record: ok");
}
