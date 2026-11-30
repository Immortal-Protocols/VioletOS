static int wlan_dma_context(void (*log_value)(const char *, unsigned long))
{
    unsigned id0=*word(WLAN_SMMU+0x20), id1=*word(WLAN_SMMU+0x24), control=*word(WLAN_SMMU);
    if (id0 != 0x4c017e32 || id1 != 0x50000030 || !(control&1024) || (control&9)) {
        log_value("wlan DMA: incompatible SMMU control ", control);
        return 0;
    }
    unsigned slot=50;
    unsigned long used=0;
    for (unsigned i=0; i<50; ++i) {
        unsigned match=*word(WLAN_SMMU+0x800+4*i);
        unsigned route=*word(WLAN_SMMU+0xc00+4*i);
        if (!(match&0x80000000u)) {
            if (slot==50) slot=i;
            continue;
        }
        unsigned id=match&0x7fff, mask=(match>>16)&0x7fff;
        if (!((id^0x1a0)&~mask) || !((id^0x1a1)&~mask)) {
            log_value("wlan DMA: stream already assigned ", ((unsigned long)match<<32)|route);
            return 0;
        }
        unsigned cb=route&255;
        if (((route>>16)&3)==0 && cb<48) used |= 1ul<<cb;
    }
    if (slot==50) {
        log_value("wlan DMA: no free stream entry ", slot);
        return 0;
    }
    log_value("wlan DMA: existing SMMU contexts ", used);
    unsigned context=48;
    while (context) {
        --context;
        if (!(used&(1ul<<context)) && (*word(WLAN_SMMU+0x40000+context*4096)&1)==0) break;
    }
    if (!context) {
        log_value("wlan DMA: no inactive SMMU context ", 0);
        return 0;
    }
    log_value("wlan DMA: inactive SMMU context ", context);

    /* Like the Android driver's DMA API, keep the CE buffer AP-owned.
       The SMMU route restricts both WLAN stream IDs to this range. */
    volatile unsigned long *l1=(volatile unsigned long *)WLAN_DMA_L1;
    volatile unsigned long *l2=(volatile unsigned long *)WLAN_DMA_L2;
    for (unsigned i=0; i<512; ++i) { l1[i]=0; l2[i]=0; }
    l1[WLAN_DMA_IOVA>>30]=WLAN_DMA_L2 | 3;
    l2[(WLAN_DMA_IOVA>>21)&511]=WLAN_DMA_PA | (1ul<<6) | (3ul<<8) | (1ul<<10) | (1ul<<53) | (1ul<<54) | 1;
    fence();

    const unsigned cb = WLAN_SMMU+0x40000+context*4096;
    const unsigned gr1 = WLAN_SMMU+4096;
    dma_write(gr1+0x800+context*4,1); /* VA64 */
    dma_write(gr1+context*4,0x1f300); /* Stage 1 translates, no stage-2 context. */
    dma_write(cb+0x10,0x38010);       /* 16-bit ASID, 32-bit physical addresses. */
    dma_write(cb+0x30,0x803020);      /* TTBR0 only, 4 KiB granule, 32-bit input. */
    wlan_word64(cb+0x20,((0x100ul+context)<<48)|WLAN_DMA_L1);
    wlan_word64(cb+0x28,0);
    dma_write(cb+0x38,0x44);       /* Normal noncacheable DMA buffer. */
    dma_write(cb+0x3c,0);
    dma_write(cb,0x1027);         /* Translate, report faults. */
    if (!(*word(cb)&1)) return 0;
    unsigned actual_cbar=*word(gr1+context*4);
    unsigned actual_cba2r=*word(gr1+0x800+context*4);
    unsigned actual_tcr=*word(cb+0x30);
    unsigned actual_tcr2=*word(cb+0x10);
    unsigned long actual_ttbr=*(volatile const unsigned long *)(unsigned long)(cb+0x20);
    log_value("wlan DMA: context type and width ", ((unsigned long)actual_cbar<<32)|actual_cba2r);
    log_value("wlan DMA: TCR and TCR2 ", ((unsigned long)actual_tcr<<32)|actual_tcr2);
    log_value("wlan DMA: TTBR0 ", actual_ttbr);
    if ((actual_cbar&0x30000)!=0x10000 || !(actual_cba2r&1) || actual_tcr!=0x803020 ||
        (actual_ttbr&0x0000fffffffff000ul)!=WLAN_DMA_L1) {
        dma_write(cb,0);
        return 0;
    }
    if (!(id0&(1u<<26))) {
        const unsigned long expected[] = {WLAN_DMA_PA, 1};
        for (unsigned i=0; i<2; ++i) {
            wlan_word64(cb+0x800, WLAN_DMA_IOVA+i*WLAN_DMA_BYTES);
            unsigned long stop=read_counter()+read_cntfrq()/10;
            while ((*word(cb+0x8f0)&1) && read_counter()<stop) {}
            unsigned long result=*(volatile const unsigned long *)(unsigned long)(cb+0x50);
            log_value("wlan DMA: SMMU translation result ", result);
            int valid = i ? (result&1)!=0 : (result&0x000000fffffff001ul)==expected[i];
            if (!valid || (*word(cb+0x8f0)&1)) {
                dma_write(cb,0);
                return 0;
            }
        }
    } else {
        log_value("wlan DMA: nonsecure translation queries unavailable ",1);
    }
    dma_write(WLAN_SMMU+0xc00+slot*4,context);
    dma_write(WLAN_SMMU+0x800+slot*4,0x800101a0);  /* IDs 0x1a0 and 0x1a1. */
    if (*word(WLAN_SMMU+0x800+slot*4)!=0x800101a0) return 0;
    wlan_context_base=cb;
    log_value("wlan DMA: SMMU context ", context);
    log_value("wlan DMA: SMMU stream entry ", slot);
    return 1;
}
