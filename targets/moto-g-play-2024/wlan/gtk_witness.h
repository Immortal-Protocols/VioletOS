#pragma once

// WMI echoes the key slot and flags, but no install cookie. Only the first
// submitted group install for a slot can ever have an unambiguous completion.
// Remember spent slots for the Radio lifetime, including those used at join.
struct FgGtkWitness {
    unsigned used, pending;
};

static inline void fg_gtk_submitted(struct FgGtkWitness *w, unsigned slot,
                                    unsigned flags, int authorized)
{
    if (slot >= 4 || flags != 1) return;
    unsigned bit = 1u << slot;
    if (authorized && !(w->used & bit)) w->pending |= bit;
    else w->pending &= ~bit;
    w->used |= bit;
}

static inline void fg_gtk_left(struct FgGtkWitness *w)
{
    w->pending = 0;
}

static inline int fg_gtk_completed(struct FgGtkWitness *w, unsigned slot,
                                   unsigned flags, unsigned vdev, int same_peer,
                                   int authorized, unsigned status)
{
    if (slot >= 4 || flags != 1 || vdev != 0 || !same_peer) return 0;
    unsigned bit = 1u << slot;
    if (!(w->pending & bit)) return 0;
    w->pending &= ~bit;
    return authorized && status == 0;
}
