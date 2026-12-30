# SpeexDSP 1.2.1 echo canceller

Source: https://downloads.xiph.org/releases/speex/speexdsp-1.2.1.tar.gz
SHA-256: `8c777343e4a6399569c72abc38a95b24db56882c83dbdb6c6424a5f4aeb54d3d`.

This directory contains the upstream echo canceller (`mdf.c`), small FFT (`smallft.c`), FFT wrapper (`fftwrap.c`), and their upstream headers. Files retain their original license notices; COPYING is included in the Fogona image. The only generated header is `include/speex/speexdsp_config_types.h`, using fixed-width Linux integer types from stdint.h instead of running host configure.

`tools/build_speexdsp.py` builds the same three C translation units as the R4 handset trial: O3, PIC, FLOATING_POINT, USE_SMALLFT, empty EXPORT, no stack protector or fortified wrappers. It uses the target musl headers and discovered LLVM tools. No host configure output, prebuilt archive, private cache or machine path is required. Cargo enables this only through the opt-in `speaker-aec` feature; the image builder selects that feature only for AArch64 Moto G Play 2024.
