Gradium ptts 0.10.2, copied from the crates.io package with SHA-256
`f5bde1b3a916ccd43a33483266bde3a1a117cbb55650529da9d6167b4a4f6301`.
The upstream licenses and README are included. Examples and tests are omitted.

The private Agent trial enables the added `fogona` feature. It caps queued
decoder batches at four latent frames and offers a callback at the start
of the Flow and decoder threads. The callback is registered only on the
phone and requests CPU placement through the runtime. The tensor library,
weights, text, voice, codec and sample rate are unchanged.
