# Model files

`bandit-v2-split.onnx` is the network of BandIt v2 (K. N. Watcharasupat, C.-W. Wu, I. Orife,
"Remastering Divide and Remaster", arXiv 2407.07275; code Apache-2.0), cut down to its sound
effects and music outputs and exported to ONNX with the audio transforms inside. It holds no
trained weights. The two outputs share everything up to their mask estimators.

`bandit-v2-effects.ranges` says where the weights of the shared part and the effects output are
in the authors' own file, and `bandit-v2-music.ranges` where the music output's are: pairs of
little-endian u32 (offset, length), in the order the graph expects them. The graph reads the
first from `bandit-v2-effects.weights` and the second from `bandit-v2-music.weights`.
`scripts/bandit_split_graph.py` made this graph from the effects-only one and checked that both
outputs match the original network.

The app downloads the weights from the authors (https://zenodo.org/records/12701995, licence
CC BY-SA 4.0) and keeps only those parts. A copy of the weights, or a changed one, stays under
that licence and names them.
