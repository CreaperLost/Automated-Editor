# Model files

`bandit-v2-effects.onnx` is the network of BandIt v2 (K. N. Watcharasupat, C.-W. Wu, I. Orife,
"Remastering Divide and Remaster", arXiv 2407.07275; code Apache-2.0), cut down to its sound
effects output and exported to ONNX with the audio transforms inside. It holds no trained
weights. `bandit-v2-effects.ranges` says where those are in the authors' own file: pairs of
little-endian u32 (offset, length), in the order the graph expects them.

The app downloads the weights from the authors (https://zenodo.org/records/12701995, licence
CC BY-SA 4.0) and keeps only those parts. A copy of the weights, or a changed one, stays under
that licence and names them.
