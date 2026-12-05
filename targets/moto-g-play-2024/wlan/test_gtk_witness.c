#include <assert.h>
#include "gtk_witness.h"

// This tests only install bookkeeping and firmware completion metadata.
int main(void)
{
    struct FgGtkWitness w = {0};

    // An initial group key and a pairwise install never establish this witness.
    fg_gtk_submitted(&w, 1, 1, 0);
    assert(!fg_gtk_completed(&w, 1, 1, 0, 1, 1, 0));
    fg_gtk_submitted(&w, 0, 0, 1);
    assert(!fg_gtk_completed(&w, 0, 0, 0, 1, 1, 0));
    // Reusing the initial group index cannot distinguish a delayed completion.
    fg_gtk_submitted(&w, 1, 1, 1);
    assert(!fg_gtk_completed(&w, 1, 1, 0, 1, 1, 0));

    // Independent first uses may overlap; match each result to its own slot.
    fg_gtk_submitted(&w, 2, 1, 1);
    fg_gtk_submitted(&w, 3, 1, 1);
    assert(!fg_gtk_completed(&w, 2, 0, 0, 1, 1, 0));
    assert(!fg_gtk_completed(&w, 2, 1, 1, 1, 1, 0));
    assert(!fg_gtk_completed(&w, 2, 1, 0, 0, 1, 0));
    assert(!fg_gtk_completed(&w, 4, 1, 0, 1, 1, 0));
    assert(!fg_gtk_completed(&w, 3, 1, 0, 1, 1, 5));
    assert(!fg_gtk_completed(&w, 3, 1, 0, 1, 1, 0));
    assert(fg_gtk_completed(&w, 2, 1, 0, 1, 1, 0));
    assert(!fg_gtk_completed(&w, 2, 1, 0, 1, 1, 0));

    // Overlap on the same slot retires its pending observation.
    fg_gtk_submitted(&w, 0, 1, 1);
    fg_gtk_submitted(&w, 0, 1, 1);
    assert(!fg_gtk_completed(&w, 0, 1, 0, 1, 1, 0));

    struct FgGtkWitness reconnect = {0};
    fg_gtk_submitted(&reconnect, 2, 1, 1);
    fg_gtk_left(&reconnect);
    assert(!fg_gtk_completed(&reconnect, 2, 1, 0, 1, 1, 0));
    fg_gtk_submitted(&reconnect, 2, 1, 1);
    assert(!fg_gtk_completed(&reconnect, 2, 1, 0, 1, 1, 0));
    fg_gtk_submitted(&reconnect, 1, 1, 1);
    assert(!fg_gtk_completed(&reconnect, 1, 1, 0, 1, 0, 0));
    assert(!fg_gtk_completed(&reconnect, 1, 1, 0, 1, 1, 0));
    fg_gtk_submitted(&reconnect, 3, 1, 1);
    assert(fg_gtk_completed(&reconnect, 3, 1, 0, 1, 1, 0));
    return 0;
}
